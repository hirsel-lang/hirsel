"""Run the native recovery oracle and verify preserved offline images."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import errno
import fcntl
import gzip
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess


def require(condition, why):
    if not condition:
        raise ValueError(why)


def chaos(tool, directory, *args, data=''):
    proc = subprocess.run([tool, *map(str, args)], cwd=directory, input=data, capture_output=True, text=True)
    require(proc.returncode == 0, proc.stderr.strip() or f'Store oracle exited {proc.returncode}')
    return json.loads(proc.stdout)


class History:
    def __init__(self, path, base, *, tool):
        self.tool = tool
        self.path = path
        self.command('base', base)

    def command(self, name, *args, data=''):
        return chaos(self.tool, self.path.parent, name, self.path.name, *args, data=data)

    def invoke(self, op):
        self.command('invoke', op)

    def returned(self, op, lines):
        self.command('reply', op, data=lines)

    def verify(self, dump):
        return self.command('verify', data=dump)


def verify_copy(files, target, hirsel, release=None):
    target.mkdir()
    for name, packed in files.items():
        if name in ('', '.', '..') or Path(name).name != name:
            raise ValueError('invalid Store filename')
        (target / name).write_bytes(gzip.decompress(base64.b64decode(packed, validate=True)))
    cmd = [hirsel, 'store', 'verify', target]
    if release:
        cmd.extend(['--release', release])
    result = subprocess.run(cmd, capture_output=True, text=True)
    (target.parent / (target.name + '.verify')).write_text(result.stdout + result.stderr)
    if result.returncode:
        raise ValueError(f'offline verification failed ({result.returncode}) at {target}')


class DiskController:
    """Pass the private socket to the fixture and let the native checker read its receipts."""

    def __init__(self, tool, image, mount, store, fs, fault):
        self.mount, self.store, self.fs, self.fault = mount, store, fs, fault
        identity = store.stat()
        cmd = [tool.resolve(), 'disk-peer', image.name, fs, fault,
               str(secrets.randbelow(2**64 - 1) + 1), str(identity.st_dev), str(identity.st_ino)]
        with ExitStack() as stack:
            link, peer = socket.socketpair()
            self.link = stack.enter_context(link)
            with peer:
                fd = fcntl.fcntl(peer, fcntl.F_DUPFD_CLOEXEC, 32)
                self.peer = stack.enter_context(socket.socket(fileno=fd))
            self.proc = stack.enter_context(subprocess.Popen(
                cmd, cwd=image.parent, stdin=link, stdout=subprocess.PIPE, stderr=subprocess.PIPE))
            self.pool = stack.enter_context(ThreadPoolExecutor(max_workers=1))
            stack.callback(self.disconnect)
            plan = self.proc.stdout.read(64)
            if len(plan) != 64:
                raise ValueError(self.proc.stderr.read().decode().strip() or 'missing native disk plan')
            link.sendall(plan)
            self.stack = stack.pop_all()

    def argument(self):
        return f'--hirsel-fault-disk={self.peer.fileno()}'

    def start(self):
        self.peer.close()
        self.report = self.pool.submit(self.read)

    def arm(self):
        require(self.fs != 'apfs' and self.fault != 'observe', 'disk fault plan has no deferred action')
        self.link.sendall(b'\x01')

    def disconnect(self):
        try:
            self.link.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass

    def read(self):
        fill = None
        try:
            for line in self.proc.stdout:
                row = json.loads(line)
                if 'source' not in row:
                    require(self.proc.wait() == 0, 'disk checker failed')
                    if fill:
                        row['fill'] = fill
                        if self.fs == 'apfs':
                            row['trace'][row['trace'].index('FILL')] = (
                                'FILL {bytes} {errno} {rounds} {available}'.format(**fill))
                    return row
                target = (self.store / row['source']).lstat()
                require((target.st_dev, target.st_ino) == (row['device'], row['inode']),
                        'disk hold selected the wrong inode')
                fill = fill_volume(self.mount, self.store, row, apfs=self.fs == 'apfs')
                self.link.sendall(b'\x02')
            raise ValueError(self.proc.stderr.read().decode().strip() or 'missing native disk report')
        finally:
            self.disconnect()

    def finish(self):
        return self.report.result()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.stack.close()


def fill_volume(mount, store, event, *, apfs):
    """Fill a new file opened relative to the disposable mount's pinned directory."""
    if store.parent != mount or not mount.is_mount():
        raise ValueError(f'refusing to fill outside a private mount at {mount}')
    root = os.open(mount, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        if os.fstat(root).st_dev != event['device'] or mount.parent.stat().st_dev == event['device']:
            raise ValueError(f'wrong mounted volume for disk hold: {event}')
        fd = os.open('fill', os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=root)
        try:
            leave = event['leave']
            total = 0
            for rounds in range(1, 33):
                added = 0
                for chunk in event['chunks']:
                    block = b"\x01" + bytes(chunk - 1) if apfs else bytes(chunk)
                    while True:
                        try:
                            n = os.write(fd, block)
                        except OSError as error:
                            if error.errno != errno.ENOSPC:
                                raise
                            break
                        if n <= 0:
                            raise ValueError('volume filler made no progress')
                        added += n
                total += added
                try:
                    if apfs:
                        fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
                    else:
                        os.fsync(fd)
                except OSError as error:
                    if error.errno != errno.ENOSPC:
                        raise
                    break
                if not apfs or not added:
                    break
            else:
                raise ValueError(f'APFS filler did not converge after {total} bytes')
            if leave:
                os.ftruncate(fd, max(0, total - leave))
                os.fsync(fd)
            if total <= 0:
                raise ValueError('disposable volume had no space before filling')
            space = os.fstatvfs(fd)
            return dict(bytes=total, errno=errno.ENOSPC, rounds=rounds,
                        available=space.f_bavail * space.f_frsize)
        finally:
            try:
                os.close(fd)
            except OSError as error:
                if error.errno != errno.ENOSPC:
                    raise
    finally:
        os.close(root)
