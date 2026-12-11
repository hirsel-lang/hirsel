"""Controller peer for the private native Store fixture protocol."""

from dataclasses import dataclass
import errno
import fcntl
import hashlib
import os
import secrets
import socket
import struct
import threading

MIN_FD = 32
PLAN = struct.Struct('<4sQ32sQQBBBB')
EVENT = struct.Struct('<BBBBBBQQQQQqQqi')
OBSERVE, JOURNAL_WRITE, JOURNAL_POSITIONED, PACK_WRITE, MANIFEST_WRITE, RENAME_SLOT, CUT_BEFORE, CUT_AFTER, RING_JOURNAL = range(9)
WRITE, WRITEV, RENAME, DATA_SYNC, DIR_SYNC, FULL_SYNC = range(1, 7)
ROOT, JOURNAL, PACK, MANIFEST, SLOT = range(1, 6)
BEFORE, AFTER = 1, 2
HOLD, EXIT = 1, 2


@dataclass(frozen=True)
class Event:
    operation: int
    role: int
    phase: int
    action: int
    ring: int
    invocation: int
    sequence: int
    ordinal: int
    device: int
    inode: int
    offset: int
    offered: int
    result: int
    errno: int
    name: str

    def key(self):
        return self.operation, self.role, self.ordinal

    def short_write(self):
        return self.phase == AFTER and self.operation in (WRITE, WRITEV) and 0 < self.result < self.offered


def read_exact(sock, size, allow_eof=False):
    data = bytearray()
    while len(data) < size:
        block = sock.recv(size - len(data))
        if not block:
            if allow_eof and not data:
                return None
            raise ValueError('truncated disk fault receipt')
        data.extend(block)
    return bytes(data)


def expected_hold(rule, event):
    write = event.operation in (WRITE, WRITEV)
    if rule == JOURNAL_WRITE:
        return event.role == JOURNAL and (event.operation == WRITEV or
                                          event.operation == WRITE and event.offset >= 4096) and not event.ring
    if rule == JOURNAL_POSITIONED:
        return event.role == JOURNAL and event.operation == WRITE and event.offset >= 4096 and not event.ring
    if rule == PACK_WRITE:
        return event.role == PACK and write
    if rule == MANIFEST_WRITE:
        return event.role == MANIFEST and write
    if rule == RENAME_SLOT:
        return event.role == SLOT and event.operation == RENAME
    return rule == RING_JOURNAL and event.role == JOURNAL and write and event.ring


class Controller:
    def __init__(self, image, store, rule=OBSERVE, ordinal=0, deferred=False, fill=None):
        digest = hashlib.sha256()
        with image.open('rb') as binary:
            for chunk in iter(lambda: binary.read(1 << 20), b''):
                digest.update(chunk)
        self.store = store
        self.store_stat = store.stat()
        self.rule = rule
        self.ordinal = ordinal
        self.deferred = deferred
        self.fill = fill
        self.invocation = secrets.randbelow(2**64 - 1) + 1
        self.socket, peer = socket.socketpair()
        with peer:
            self.peer = socket.socket(fileno=fcntl.fcntl(peer, fcntl.F_DUPFD_CLOEXEC, MIN_FD))
        self.socket.settimeout(300)
        self.socket.sendall(PLAN.pack(b'HFD1', self.invocation, digest.digest(), self.store_stat.st_dev,
                                     self.store_stat.st_ino, rule, ordinal, int(deferred), 0))
        self.events = []
        self.selected = None
        self.filler = None
        self.error = None
        self.thread = None

    def argument(self):
        return f'--hirsel-fault-disk={self.peer.fileno()}'

    def start(self):
        self.peer.close()
        self.thread = threading.Thread(target=self.read, name='store disk controller')
        self.thread.start()

    def arm(self):
        if not self.deferred:
            raise ValueError('disk fault plan has no deferred action')
        self.socket.sendall(b'\x01')

    def read(self):
        try:
            if read_exact(self.socket, 8) != struct.pack('<Q', self.invocation):
                raise ValueError('wrong disk fixture handshake')
            self.read_events()
        except Exception as error:
            self.error = error
            try:
                self.socket.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def read_events(self):
        pending = {}
        ordinals = {}
        while (raw := read_exact(self.socket, EVENT.size, allow_eof=True)) is not None:
            op, role, phase, action, ring, length, *words = EVENT.unpack(raw)
            if not 1 <= length <= 255:
                raise ValueError('invalid disk receipt name length')
            name = read_exact(self.socket, length).decode('ascii')
            event = Event(op, role, phase, action, ring, *words, name)
            self.validate(event, pending, ordinals)
            self.events.append(event)
            if action != 0:
                if self.selected is not None:
                    raise ValueError('disk fault action repeated')
                self.selected = event
                if action == HOLD:
                    if not expected_hold(self.rule, event) or self.fill is None:
                        raise ValueError(f'unexpected disk hold: {event}')
                    source = 'MANIFEST.tmp' if op == RENAME else name
                    target = (self.store / source).lstat()
                    if (target.st_dev, target.st_ino) != (event.device, event.inode):
                        raise ValueError(f'disk hold selected the wrong inode: {event}')
                    self.filler = self.fill(event)
                    self.socket.sendall(b'\x02')
                elif not (
                    op == RENAME and event.ordinal == self.ordinal and
                    (self.rule == CUT_BEFORE and phase == BEFORE or
                     self.rule == CUT_AFTER and phase == AFTER and event.result == 0)
                ):
                    raise ValueError(f'unexpected disk cut: {event}')

    def validate(self, event, pending, ordinals):
        if (event.invocation != self.invocation or event.sequence != len(self.events) + 1 or
                event.device != self.store_stat.st_dev or event.inode == 0 or
                event.operation not in range(WRITE, FULL_SYNC + 1) or
                event.role not in range(ROOT, SLOT + 1) or
                event.ring not in (0, 1) or
                '/' in event.name or event.name == '..' or
                event.role == ROOT and (event.name != '.' or event.inode != self.store_stat.st_ino)):
            raise ValueError(f'invalid disk receipt identity: {event}')
        key = event.key()
        family = key[:2]
        if event.phase == BEFORE:
            if event.action not in (0, HOLD, EXIT) or event.result or event.errno or event.ordinal != ordinals.get(family, 0) + 1:
                raise ValueError(f'invalid disk issue: {event}')
            ordinals[family] = event.ordinal
            pending[key] = event
        elif event.phase == AFTER:
            before = pending.pop(key, None)
            if (before is None or event.action not in (0, EXIT) or
                    (event.ring, event.inode, event.name, event.offset, event.offered) !=
                    (before.ring, before.inode, before.name, before.offset, before.offered) or
                    (event.result == -1) != (event.errno > 0) or
                    not -1 <= event.result <= event.offered):
                raise ValueError(f'invalid disk completion: {event}')
        else:
            raise ValueError(f'invalid disk phase: {event}')

    def finish(self):
        self.thread.join()
        if self.error is not None:
            raise self.error
        if self.rule != OBSERVE and self.selected is None:
            raise ValueError('disk fault point was never reached')
        if self.selected and self.selected.action == HOLD and not any(
            e.phase == AFTER and e.key() == self.selected.key() for e in self.events
        ):
            raise ValueError('held disk operation never completed')

    def close(self):
        self.peer.close()
        if self.thread is not None and self.thread.is_alive():
            try:
                self.socket.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            self.thread.join()
        self.socket.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


def fill_volume(mount, store, event, *, apfs=False, leave=0):
    """Fill a new file opened relative to the disposable mount's pinned directory."""
    if store.parent != mount or not mount.is_mount():
        raise ValueError(f'refusing to fill outside a private mount at {mount}')
    root = os.open(mount, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        if os.fstat(root).st_dev != event.device or mount.parent.stat().st_dev == event.device:
            raise ValueError(f'wrong mounted volume for disk hold: {event}')
        fd = os.open('fill', os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=root)
        try:
            if apfs:
                chunks = (1 << 20, 1 << 16, 4096)
                if 0 < event.offered < 4096:
                    chunks += (event.offered,)
            else:
                chunks = (65536, 16384, 4096)
                if not leave:
                    chunks += (1024, 256)
            total = 0
            for rounds in range(1, 33):
                added = 0
                for chunk in chunks:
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
