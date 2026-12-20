"""Host operations for the native recovery, private disk and APFS controllers."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
import errno
import fcntl
import gzip
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import socket
import subprocess
import sys
import tempfile
import time


def require(condition, why):
    if not condition:
        raise ValueError(why)


def chaos(tool, directory, *args, data=''):
    proc = subprocess.run([tool, *map(str, args)], cwd=directory, input=data, capture_output=True, text=True)
    require(proc.returncode == 0, proc.stderr.strip() or f'Store oracle exited {proc.returncode}')
    return json.loads(proc.stdout)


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


BUSY_DELAYS = (0.25, 0.5, 1, 2, None)
DISK_NODE = re.compile(r'(/dev/disk[0-9]+)(?:s[0-9]+)?')
HOLDER_TOOLS = re.compile(r'fsck|mds|apfs|diskimage|fseventsd|hdiutil|diskarbitration|storagekit',
                          re.IGNORECASE)


def command(*args, **kwargs):
    return subprocess.run(args, check=True, stdout=subprocess.PIPE, **kwargs).stdout


def image_error(error):
    diagnostic = error.stderr.decode(errors='replace').rstrip()
    print(diagnostic, file=sys.stderr, flush=True)
    return diagnostic


def image_busy(error, diagnostic):
    return (error.returncode in (1, errno.EBUSY)
            and any(line.startswith('hdiutil: ') and line.endswith(' - Resource busy')
                    for line in diagnostic.splitlines()))


def image_records(image):
    info = plistlib.loads(command('hdiutil', 'info', '-plist'))
    return [row for row in info['images'] if Path(row['image-path']).resolve() == image]


def record_devices(record):
    nodes = (DISK_NODE.fullmatch(row.get('dev-entry', '')) for row in record['system-entities'])
    return {node[1] for node in nodes if node}


def image_attached(image, device, sole=True):
    records = image_records(image)
    if not records:
        return False
    require(not sole or len(records) == 1, f'multiple attachments for {image}')
    require(any(device in record_devices(row) for row in records),
            f'{image} is no longer bound to its attached device {device}')
    return True


def probe(*args):
    try:
        proc = subprocess.run(args, capture_output=True, timeout=30)
        return (proc.stdout + proc.stderr).decode(errors='replace').rstrip() or f'(exit {proc.returncode})'
    except (OSError, subprocess.SubprocessError) as error:
        return f'({error})'


def holders(image, device, stage):
    """Name what keeps a busy image attached; best effort, never raises."""
    try:
        nodes = sorted({row['dev-entry'] for record in image_records(image)
                        for row in record['system-entities'] if row.get('dev-entry')} | {device})
    except Exception as error:  # noqa: BLE001 - the capture must not replace the busy error
        nodes = [device]
        print(f'image registry unavailable: {error}', file=sys.stderr)
    raw = [node.replace('/dev/disk', '/dev/rdisk', 1) for node in nodes]
    mounts = [line for line in probe('mount').splitlines()
              if any(line.startswith(f'{node} ') for node in nodes)]
    processes = [line for line in probe('ps', '-axo', 'pid,ppid,stat,etime,comm').splitlines()
                 if HOLDER_TOOLS.search(line.rsplit('/', 1)[-1])]
    return '\n'.join([f'APFS busy holders of {image} at {device} ({stage}); nodes {nodes}',
                      f'mounted: {mounts or "no"}',
                      'lsof:', probe('sudo', '-n', 'lsof', '-n', '--', *nodes, *raw),
                      'disk daemons:', *processes])


def detach(image, device, sole=True, stage='detach'):
    require(image_attached(image, device, sole), f'{image} disappeared before detach of {device}')
    captured = None
    for delay in BUSY_DELAYS:
        # The last bounded attempt forces the ejection.
        force = ('-force',) if delay is None else ()
        try:
            command('hdiutil', 'detach', *force, device, stderr=subprocess.PIPE)
        except subprocess.CalledProcessError as error:
            diagnostic = image_error(error)
            busy = image_busy(error, diagnostic)
            missing = diagnostic == 'hdiutil: detach failed - No such file or directory'
            if not (busy or missing):
                raise
            if not image_attached(image, device, sole):
                return
            if busy and captured is None:
                # The first busy names the holder, even when a later attempt recovers.
                captured = holders(image, device, stage)
                print(captured, file=sys.stderr, flush=True)
            if not busy or delay is None:
                if captured is not None:
                    error.add_note(captured)
                raise
            time.sleep(delay)
            if not image_attached(image, device, sole):
                return
        else:
            require(not image_attached(image, device, sole), f'{image} is still attached at {device}')
            return


def release_image(image):
    """Eject every attachment that a failed create or attach left on this path."""
    for record in image_records(image):
        devices = sorted(record_devices(record))
        print(f'releasing stale attachment of {image}: {devices}', file=sys.stderr, flush=True)
        for device in devices:
            if image_attached(image, device, sole=False):
                detach(image, device, sole=False)
    require(not image_records(image), f'{image} is still attached after release')
    image.unlink(missing_ok=True)


def create_image(root, name):
    # A busy create can leave its formatting attachment behind. Release it and
    # format a fresh path, so no retry ever shares an image with a failed attempt.
    for attempt, delay in enumerate(BUSY_DELAYS):
        image = root / f'scratch-{attempt}.sparseimage'
        try:
            command('hdiutil', 'create', '-size', '96m', '-type', 'SPARSE', '-fs', 'APFS',
                    '-volname', name, image, stderr=subprocess.PIPE)
            return image
        except subprocess.CalledProcessError as error:
            if not image_busy(error, image_error(error)) or delay is None:
                raise
            release_image(image)
            time.sleep(delay)


def attach(image, volume):
    require(not image_records(image), f'refusing to attach {image} over a stale attachment')
    command('hdiutil', 'attach', '-nobrowse', '-mountpoint', volume, image)
    info = plistlib.loads(command('diskutil', 'info', '-plist', volume))
    require(info['FilesystemType'] == 'apfs' and Path(info['MountPoint']).resolve() == volume,
            f'expected a mounted APFS image at {volume}')
    # The first attach entity can be a synthesized APFS volume. Eject the physical
    # backing disk, which survives the volume unmount phase of hdiutil detach.
    stores = info['APFSPhysicalStores']
    require(len(stores) == 1, f'expected a single APFS physical store at {volume}: {stores}')
    node = DISK_NODE.fullmatch(f"/dev/{stores[0]['APFSPhysicalStore']}")
    require(node, f'invalid APFS physical store at {volume}: {stores}')
    device = node[1]
    require(image_attached(image, device), f'attachment of {image} to {device} was not registered')
    return device


@contextmanager
def scratch_image(root, case):
    volume = root / 'volume'
    volume.mkdir()
    image = create_image(root, f'Hirsel APFS {root.name}')
    device = None

    def remount():
        nonlocal device
        previous, device = device, None
        detach(image, previous, stage=f'{case} remount')
        device = attach(image, volume)

    try:
        device = attach(image, volume)
        yield volume, remount
    finally:
        if device is not None:
            detach(image, device, stage=f'{case} release')
        else:
            release_image(image)


def apfs_fixture(image, store, mode, fault, ops):
    data = bytes(ops)
    if mode in ('init', 'dump'):
        proc = subprocess.run([image, mode], input=data, cwd=store, capture_output=True)
        return dict(status=proc.returncode, output=proc.stdout.decode(), error=proc.stderr.decode(errors='replace'),
                    trace=[], events=[])
    with DiskController(image.with_name('store-chaos'), image, store.parent, store, 'apfs', fault) as controller:
        with subprocess.Popen([image, controller.argument(), mode], cwd=store, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              pass_fds=(controller.peer.fileno(),)) as proc:
            controller.start()
            try:
                out, err = proc.communicate(data, timeout=300)
            except subprocess.TimeoutExpired:
                if proc.poll() is None:
                    name = command('ps', '-o', 'comm=', '-p', str(proc.pid)).decode().strip()
                    require(Path(name).name == image.name, f'unexpected fixture PID {proc.pid}: {name}')
                    proc.kill()
                proc.communicate()
                raise
        report = controller.finish()
        return dict(status=proc.returncode, output=out.decode(), error=err.decode(errors='replace'),
                    trace=report['trace'], events=report['events'])


def run_apfs(executable, output, mode, shard):
    output.mkdir(parents=True)
    command('codesign', '--force', '--sign', '-', executable)
    command('codesign', '--verify', '--strict', executable)
    root = Path(tempfile.mkdtemp(prefix='hirsel-apfs-')).resolve()
    cmd = [executable.with_name('store-chaos'), 'apfs', mode, str(shard)]
    done = None
    with ((output / 'cases.ndjson').open('x') as receipts, ExitStack() as mounts,
          subprocess.Popen(cmd, cwd=root, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as checker):
        volume = None
        for line in checker.stdout:
            action, *args = json.loads(line)
            result = None
            if action == 'mount':
                name, case = args
                require(volume is None and name not in ('', '.', '..') and Path(name).name == name,
                        'invalid APFS scratch directory')
                volume, remount = mounts.enter_context(scratch_image(root / name, case))
                (volume / 'store').mkdir()
            elif action == 'fixture':
                result = apfs_fixture(executable, volume / 'store', *args)
            elif action == 'remount':
                remount()
            elif action == 'close':
                mounts.close()
                require(not volume.is_mount(), 'APFS volume is still mounted')
                volume = None
                result = True
            elif action == 'row':
                print(json.dumps(args[0]), file=receipts, flush=True)
            elif action == 'missed':
                print(f'APFS cycle {args[0]} enospc: pressure not established in image {args[1]}', flush=True)
            elif action == 'cycle':
                print(f'APFS cycle {args[0]}: {args[1]} cases passed, {args[2]:.1f} seconds elapsed', flush=True)
            elif action == 'done':
                done, = args
                break
            else:
                raise ValueError(f'unknown APFS host request {action}')
            print(json.dumps(result, allow_nan=False), file=checker.stdin, flush=True)
        checker.stdin.close()
        require(checker.wait() == 0 and done is not None and volume is None, 'incomplete APFS qualification')
    root.rmdir()
    (output / 'completed.json').write_text(json.dumps(done) + '\n')


def run_linux(call, directory, hirsel, systems, faults):
    tool = Path(os.environ.get('HIRSEL_CHAOS_TOOL', Path(__file__).resolve().parents[2] / 'target/store-chaos'))
    with (tempfile.TemporaryFile(mode='w+') as errors,
          subprocess.Popen([tool.resolve(), 'linux', systems, faults], cwd=directory, text=True,
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors) as checker):
        done = False
        for line in checker.stdout:
            action, *args = json.loads(line)
            if action == 'done':
                done = True
                break
            try:
                if action in ('seed', 'image'):
                    target, cut = args
                    require(target not in ('', '.', '..') and Path(target).name == target, 'invalid image name')
                    result = call(action, cut)
                    verify_copy(result['image'] if action == 'seed' else result, directory / target, hirsel)
                    result = result['native'] if action == 'seed' else None
                else:
                    result = call(action, *args)
                reply = json.dumps(dict(ok=result), allow_nan=False)
            except Exception as exc:
                reply = json.dumps(dict(error=str(exc)))
            print(reply, file=checker.stdin, flush=True)
        checker.stdin.close()
        status = checker.wait()
        require(status or done, 'Linux qualification stopped before completion')
        errors.seek(0)
        return status, errors.read().strip()


def linux_host(argv):
    directory = Path(os.environ['HIRSEL_CHAOS_RECEIPTS']).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    hirsel = Path(os.environ['HIRSEL_CHAOS_DRIVER']).resolve()
    systems, faults = (' '.join(os.getenv('HIRSEL_CHAOS_' + key, '*').split()) for key in ('FILESYSTEMS', 'FAULTS'))
    with subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as guest:
        def call(*args):
            print(json.dumps(args), file=guest.stdin, flush=True)
            line = guest.stdout.readline()
            require(line, 'Linux guest disconnected')
            reply = json.loads(line)
            if 'error' in reply:
                raise ValueError(reply['error'])
            return reply['ok']
        status, errors = run_linux(call, directory, hirsel, systems, faults)
        guest.stdin.close()
        if errors:
            print(errors, file=sys.stderr)
        require(guest.wait() == 0, 'guest command failed')
        return status


if __name__ == '__main__':
    if len(sys.argv) >= 3 and sys.argv[1] == 'linux':
        sys.exit(linux_host(sys.argv[2:]))
    if len(sys.argv) != 6 or sys.argv[1] != 'apfs':
        sys.exit('usage: recover.py linux GUEST_COMMAND ... | apfs FIXTURE OUTPUT MODE SHARD')
    run_apfs(Path(sys.argv[2]).resolve(), Path(sys.argv[3]), sys.argv[4], int(sys.argv[5]))
