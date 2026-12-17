"""Run the native receipt reader against a disposable local operator peer."""
import hashlib
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import unittest


def u32(value):
    return struct.pack('<I', value)


def field(data):
    return u32(len(data)) + data


def u64(value):
    return struct.pack('<Q', value)


CATALOG = u64(4) + u64(5)
REQUEST = bytes(range(16))
HOST = b'withdraw.test'
RELEASE = b'\x22' * 32
GROUP = field(b'holder') + u64(1)
POLICY = u32(0) * 2 + u32(1) + field(b'GET') + b'\0' + u32(0) * 6 + b'\1'
ORIGIN = (u64(1) + u64(2) + field(b'edge') + u64(3) + u32(1) + field(HOST) + u32(1)
          + field(HOST) + u32(0) + CATALOG + GROUP + u32(0) + field(b'\x11' * 32) + field(RELEASE)
          + u32(1) + POLICY + b'\1' + u32(1) + u32(2) + u32(0) * 2)
DIGEST = hashlib.sha256(field(b'hirsel fleet origin') + field(ORIGIN)).digest()
KEY = CATALOG + field(REQUEST) + DIGEST
SCOPE = field(u32(0) + GROUP)
PREDECESSOR = GROUP + u32(0) + field(b'') + u32(0) + field(b'\x33' * 32)
INSTALLED = u32(7) + u64(8) + field(b'\x55' * 32)
REPORT = u32(0) * 11
ANSWER = u32(71) + u32(1)


def row(place=1, role=1, key=KEY, origin=ORIGIN, phase=INSTALLED + REPORT):
    return (key + origin + SCOPE + u64(place) + u32(0) + u32(role) + PREDECESSOR
            + field(b'\x44' * 32) + GROUP + phase)


class ReceiptTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.hub = root / 'hub-a'
        state = self.hub / 'state'
        state.mkdir(parents=True)
        self.server = self.enterContext(socket.socket(socket.AF_UNIX))
        self.server.bind(str(state / 'operator.sock'))
        self.server.listen()
        self.server.settimeout(10)

    def lookup(self, reply, *, host=HOST, release=RELEASE):
        args = [READER, '0000000000000004', '0000000000000005', REQUEST.hex(),
                DIGEST.hex(), host.decode(), release.hex()]
        with subprocess.Popen(args, cwd=self.hub, stdout=subprocess.PIPE) as proc:
            conn, _ = self.server.accept()
            with conn, conn.makefile('rb') as stream:
                conn.settimeout(10)
                ask = field(u32(11) + CATALOG + field(u32(99) + field(REQUEST) + DIGEST))
                self.assertEqual(stream.read(len(ask)), ask)
                conn.sendall(field(reply))
            out, _ = proc.communicate()
            return proc.returncode, out

    def test_exact_row_including_place(self):
        for place in (1, 2):
            raw = row(place)
            self.assertEqual(self.lookup(ANSWER + raw), (0, hashlib.sha256(raw).hexdigest().encode() + b'\n'))

    def test_only_absent_receipt_is_open(self):
        self.assertEqual(self.lookup(u32(71) + u32(0)), (0, b'absent\n'))
        for reply in [u32(4) + u32(1) + field(b'denied'), ANSWER + row()[:-1], ANSWER + row() + b'\0',
                      ANSWER + row(phase=u32(10)), ANSWER + row(phase=INSTALLED + u32(0) * 3
                                                              + u32(4) + field(b'failed') + u32(0) * 7)]:
            with self.subTest(length=len(reply)):
                self.assertEqual(self.lookup(reply), (1, b''))

    def test_refuse_substitution(self):
        for offset in (0, 8, 20, 36):
            changed = bytearray(KEY)
            changed[offset] ^= 1
            self.assertEqual(self.lookup(ANSWER + row(key=bytes(changed))), (1, b''))
        for raw in [row(role=0), row(place=0), row(origin=ORIGIN.replace(b'edge', b'peer'))]:
            self.assertEqual(self.lookup(ANSWER + raw), (1, b''))
        self.assertEqual(self.lookup(ANSWER + row(), host=b'survive.test'), (1, b''))
        self.assertEqual(self.lookup(ANSWER + row(), release=b'\x11' * 32), (1, b''))


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as out:
        if kit := os.environ.get('HIRSEL_PREPARED_INSTALL'):
            from build import compile_reader
            READER = compile_reader(Path(kit).absolute(), Path(out).absolute())
        else:
            READER = Path(sys.argv.pop(1)).resolve()
        unittest.main(verbosity=2)
