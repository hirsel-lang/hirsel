"""JSON-lines worker, run as root inside the disposable Linux guest or private mount namespace."""
import base64
from contextlib import ExitStack
from dataclasses import asdict
import errno
import gzip
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import sys
import time

import fault_disk as disk
from linux_devices import Volume, run
from log_writes import recovery_cases

HERE = Path(__file__).resolve().parent
FIXTURE = Path(os.environ.get('HIRSEL_CHAOS_FIXTURE', str(HERE / 'fixture')))


def pack(path):
    return base64.b64encode(gzip.compress(path.read_bytes(), compresslevel=1)).decode()


def frame(reply):
    row, = [line for line in reply.splitlines() if line.startswith('FRAME ')]
    seq, end = map(int, row.split()[1:])
    return seq, end


def torn_tail(store, seed, floor, last):
    seq, start = floor
    number, end = last
    journal = f'j-{seq}'
    covered = struct.unpack_from('<Q', (seed / (journal + '.end')).read_bytes(), 88)[0]
    raw = (store / journal).read_bytes()
    kind, flags, length = struct.unpack_from('<HHI', raw, start)
    if (number != seq or not 72 <= covered <= start or kind not in (0x11, 0x14) or flags != 1 or
            not length or start + 16 + length != end or end > len(raw) or
            (seed / journal).read_bytes()[:start] != raw[:start]):
        raise ValueError('timeout frame does not extend the acknowledged prefix')
    (seed / journal).write_bytes(raw[:end - 1])
    return dict(segment=seq, valid_end=start, covered=covered, frame_end=end)


class Guest:
    def __init__(self):
        self.stack = ExitStack()
        self.writer = None
        self.controller = None

    def setup(self, fs, fault):
        self.fault = fault
        self.recovery = fs == 'delalloc' and fault == 'log-writes'
        target = ('dust' if fault.startswith('dust') else 'flakey' if fault.startswith('flakey')
                  else 'log-writes' if fault == 'log-writes' else 'linear')
        # dmsetup targets lists loaded targets only. Request this one before checking.
        subprocess.run(['modprobe', 'dm_' + target.replace('-', '_')], capture_output=True)
        if target not in run('dmsetup', 'targets').decode().split():
            return dict(reason=f'unavailable dm-{target}')
        if fault == 'ring':
            version = tuple(map(int, platform.release().split('-')[0].split('.')[:2]))
            if version < (6, 13):
                return dict(reason=f'{platform.release()} selects epoll')
            if not shutil.which('bpftrace'):
                return dict(reason='bpftrace required for native ring CQEs')
        self.vol = Volume(fs, fault, self.stack)
        self.trace = self.vol.root / 'syscalls'
        init = run(FIXTURE, 'init', cwd=self.vol.store).decode()
        reactor = os.environ.get('HIRSEL_CHAOS_REACTOR', 'auto' if fault == 'ring' else 'epoll')
        backend = {'epoll': 'Epoll', 'auto': 'Auto', 'io_uring': 'IoUring'}[reactor]
        settings = self.vol.root / 'network.hcfg'
        settings.write_text(f'host_v1.Network(udp: Some(UdpSettings(backend: Some({backend}))))')
        self.env = dict(os.environ, HIRSEL_NETWORK_SETTINGS=str(settings))
        cmd = [str(FIXTURE), 'serve']
        rules = {'space-journal': disk.JOURNAL_POSITIONED if fs == 'xfs' else disk.JOURNAL_WRITE,
                 'space-pack': disk.PACK_WRITE, 'space-manifest': disk.MANIFEST_WRITE,
                 'space-rename': disk.RENAME_SLOT, 'ring': disk.RING_JOURNAL}
        self.controller = None
        pass_fds = ()
        if fault in rules:
            def fill(event):
                return disk.fill_volume(self.vol.mount, self.vol.store, event,
                                        leave=4096 if fault == 'ring' else 0)

            self.controller = self.stack.enter_context(disk.Controller(
                FIXTURE, self.vol.store, rules[fault], ordinal=1, deferred=True, fill=fill))
            cmd.insert(1, self.controller.argument())
            pass_fds = (self.controller.peer.fileno(),)
        if fault != 'ring':
            cmd = ['strace', '-D', '-f', '-yy', '-s', '128', '-o', self.trace, '-e',
                   'trace=openat,openat2,close,pwrite64,pwritev,pwritev2,write,fsync,fdatasync,renameat,renameat2',
                   *cmd]
        else:
            from ring import Ring
            self.ring = Ring(self.vol.root, self.stack)
        self.writer = subprocess.Popen(cmd, cwd=self.vol.store, stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, stderr=sys.stderr, env=self.env, pass_fds=pass_fds)
        self.stack.callback(self.stop)
        if self.controller:
            self.controller.start()
        if self.writer.stdout.readline() != b'READY\n':
            raise RuntimeError('fixture failed to open')
        if fault == 'ring':
            self.ring.start(self.writer.pid)
        return dict(base=int(init.split()[1]), kernel=platform.release())

    def stop(self):
        if self.writer and self.writer.poll() is None:
            try:
                comm = Path(f'/proc/{self.writer.pid}/comm').read_text().strip()
            except FileNotFoundError:
                comm = FIXTURE.name
            if comm != FIXTURE.name:
                raise RuntimeError(f'fixture PID has unexpected comm {comm}')
            self.writer.kill()
            self.writer.wait()
        if self.writer:
            self.writer.stdin.close()
            self.writer.stdout.close()
            self.writer = None

    def tx(self, op, ambiguous=False, crash=False):
        try:
            self.writer.stdin.write(bytes([op]))
            self.writer.stdin.flush()
        except BrokenPipeError:
            return ''
        reply = self.read_reply()
        if self.recovery and op == 2:
            self.floor = frame(reply)
        if self.recovery and ambiguous:
            self.tear = torn_tail(self.vol.store, self.torn, self.floor, frame(reply))
        if crash:
            self.stop()
        return '' if ambiguous else reply

    def read_reply(self):
        rows = []
        while True:
            line = self.writer.stdout.readline().decode()
            if not line:
                break
            rows.append(line)
            if line.startswith(('ACK ', 'CUT')):
                break
        return ''.join(rows)

    def arm(self):
        if self.controller:
            self.controller.arm()
        if self.fault == 'log-writes':
            if self.recovery:
                self.source = self.vol
                self.torn = self.vol.root / 'torn'
                shutil.copytree(self.vol.store, self.torn)
            self.vol.mark('ack-floor')
        if self.fault == 'flakey-drop':
            self.stop()
            self.vol.flakey('drop_writes')
            return self.vol.drop_witness()
        if self.fault == 'flakey-eio':
            self.vol.flakey('error_writes')
        if self.fault == 'damage-D6':
            # Let op 2's 10 ms END cadence flush so op 3 starts a fresh END window.
            time.sleep(0.05)
        return {}

    def cold(self):
        self.stop()
        if self.controller:
            self.controller.finish()
        if self.fault == 'log-writes':
            return dict(cases=self.vol.finish_log())
        if self.fault.startswith('flakey'):
            self.vol.heal()
        (self.vol.mount / 'fill').unlink(missing_ok=True)
        self.vol.unmount()
        self.vol.cold_mount(self.vol.device)
        return {}

    def image(self, case=None):
        if case is not None:
            self.vol.open_replay(case)
        return {p.name: pack(p) for p in self.vol.store.iterdir() if p.is_file()}

    def seed(self, split):
        if not self.recovery:
            raise ValueError('unexpected recovery cell')
        if split is None:
            source = self.torn
        else:
            self.source.open_replay(split)
            source = self.source.store
        self.vol = Volume('delalloc', 'log-writes', self.stack)
        shutil.copytree(source, self.vol.store, dirs_exist_ok=True)
        run('sync', '-f', self.vol.store)
        return dict(image=self.image(), native=split or self.tear)

    def recover(self):
        self.controller = self.stack.enter_context(disk.Controller(FIXTURE, self.vol.store))
        self.vol.mark('open-start')
        self.writer = subprocess.Popen([FIXTURE, self.controller.argument(), 'serve', 'recover'],
                                       cwd=self.vol.store, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                       env=self.env, pass_fds=(self.controller.peer.fileno(),))
        self.stack.callback(self.stop)
        self.controller.start()
        rows = []
        for line in self.writer.stdout:
            if line == b'READY\n':
                self.vol.mark('open-ready')
                return b''.join(rows).decode()
            rows.append(line)
        raise ValueError(f'recovery failed before reply: {rows}')

    def observed(self):
        self.vol.mark('open-reply')

    def continuation(self, first, second):
        self.writer.stdin.write(bytes([first, second]))
        self.writer.stdin.flush()
        return [self.read_reply(), self.read_reply()]

    def finish_recovery(self):
        self.vol.mark('continued')
        self.stop()
        self.controller.finish()
        return dict(cases=self.vol.finish_log(recovery_cases),
                    events=[asdict(e) for e in self.controller.events if e.phase == disk.AFTER])

    def dump(self):
        return run(FIXTURE, 'dump', cwd=self.vol.store).decode()

    def witness(self):
        if self.fault == 'ring':
            native = self.ring.witness()
        else:
            patterns = {'space-journal': r'(?:pwritev2?|pwrite64)\(.*?/j-\d+>',
                        'space-pack': r'(?:pwrite64|pwritev2?|write|fsync|fdatasync)\(.*?/p-\d+[^>]*>',
                        'space-manifest': r'(?:pwrite64|pwritev2?|write|fsync|fdatasync)\(.*?/MANIFEST\.tmp>',
                        'space-rename': r'renameat2?\(.*"MANIFEST\.tmp".*"MANIFEST\.[ab]"',
                        'flakey-eio': r'(?:fsync|fdatasync|pwrite64|pwritev2?|write)\('}
            pattern = patterns[self.fault]
            err = 'EIO' if self.fault == 'flakey-eio' else 'ENOSPC'
            native = [s for s in self.trace.read_text().splitlines()
                      if re.search(pattern, s) and re.search(r'= -1 ' + err + r'\b', s)]
        if not self.controller or not native:
            return native
        hold = self.controller.selected
        # The independent trace must witness space exhaustion after the held
        # call. The journal may exhaust a later segment after its rollover.
        after = [e for e in self.controller.events if e.phase == disk.AFTER and
                 e.sequence > hold.sequence and e.role == hold.role and
                 (e.name == hold.name or hold.role == disk.JOURNAL)]
        exhausted = [e for e in after if e.errno == errno.ENOSPC]
        if self.fault == 'ring':
            native = [entry for entry in native if any(e.name == entry['file'] for e in exhausted)]
        else:
            native = [line for line in native if any(
                (f'/{e.name}>' in line or f'"{e.name}"' in line) for e in exhausted)]
        if not native:
            return []
        return [dict(kernel=native, fill=self.controller.filler, hold=asdict(hold),
                     completed=[asdict(e) for e in after if e.errno == errno.ENOSPC or
                                e.short_write() or e.key() == hold.key()])]

    def dust(self, kind):
        self.stop()
        pattern = 'p-*' if kind == 'pack' else 'j-*'
        files = [p for p in self.vol.store.glob(pattern) if p.name[2:].isdecimal()]
        target = max(files, key=lambda p: int(p.name[2:]))
        mapping = run('filefrag', '-v', '-b4096', target).decode()
        found = re.search(r'^\s*0:\s*0\.\.\s*\d+:\s*(\d+)\.\.', mapping, re.M)
        if not found:
            return []
        bad = found[1]
        self.vol.unmount()
        run('dmsetup', 'message', self.vol.name, '0', 'addbadblock', bad)
        run('dmsetup', 'message', self.vol.name, '0', 'enable')
        self.vol.cold_mount(self.vol.device)
        dd = subprocess.run(['dd', f'if={self.vol.device}', 'bs=4096', f'skip={bad}', 'count=1',
                             'iflag=direct', 'status=none', 'of=/dev/null'], capture_output=True)
        proc = subprocess.run([FIXTURE, 'dump'], cwd=self.vol.store, capture_output=True)
        if dd.returncode == 0:
            return []
        if proc.returncode != 4 or proc.stdout.strip() not in (b'OPEN Io', b'OPEN Corrupt'):
            raise ValueError('bad sector reached, Store open failed to report a typed error')
        return [dict(file=target.name, block=int(bad), device=dd.stderr.decode(), store=proc.stdout.decode())]

    def damage(self, seq, end):
        segment = self.vol.store / f'j-{seq}'
        covered = struct.unpack_from('<Q', segment.with_suffix('.end').read_bytes(), 88)[0]
        if covered >= end:
            return {}
        with segment.open('r+b', buffering=0) as f:
            f.seek(end - 1)
            old = f.read(1)
            if not old:
                raise ValueError('acked frame past file')
            f.seek(end - 1)
            f.write(bytes([old[0] ^ 1]))
            os.fsync(f.fileno())
        return dict(segment=seq, covered=covered, synced_end=end, flip=end - 1)

    def close(self):
        self.stack.close()
        return {}


def main():
    guest = Guest()
    try:
        for line in sys.stdin:
            action, *args = json.loads(line)
            try:
                if action.startswith('_') or action not in ('setup', 'tx', 'arm', 'cold', 'image', 'dump',
                                                             'witness', 'dust', 'damage', 'close',
                                                             'seed', 'recover', 'observed', 'continuation',
                                                             'finish_recovery'):
                    raise ValueError('unknown action')
                response = dict(ok=getattr(guest, action)(*args))
            except Exception as exc:
                response = dict(error=str(exc))
            print(json.dumps(response), flush=True)
    finally:
        guest.close()


if __name__ == '__main__':
    main()
