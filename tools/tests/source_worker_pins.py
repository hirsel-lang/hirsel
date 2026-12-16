"""Check the binding in the actual runtime outputs and every refusal before output."""
import hashlib
import mmap
import os
from pathlib import Path
import struct
import subprocess
import unittest


MARKER = b'HIRSEL-SRC-PIN\0\1'
EMPTY = MARKER + bytes(32)


def worker_digest(worker):
    return hashlib.sha256(struct.pack('<Q', 16) + b'hirsel.worker.v1'
                          + struct.pack('<Q', len(worker)) + worker).digest()


class SourcePins(unittest.TestCase):
    def test_base_and_contained_bind_the_same_worker_without_other_edits(self):
        digest = worker_digest(Path(os.environ['SOURCE_WORKER']).read_bytes())
        for variant in ('BASE', 'CONTAINED'):
            with self.subTest(variant=variant):
                raw = Path(os.environ[variant]).read_bytes()
                self.assertGreater(raw.count(EMPTY), 0)
                self.assertEqual(raw.count(MARKER), raw.count(EMPTY))
                with open(os.environ[variant + '_PINNED'], 'rb') as binary, \
                        mmap.mmap(binary.fileno(), 0, access=mmap.ACCESS_READ) as pinned:
                    self.assertTrue(memoryview(pinned) == raw.replace(EMPTY, MARKER + digest))

    def test_multiple_records_and_invalid_inputs(self):
        program = os.environ['SOURCE_BINDER']
        for worker in (b'a', b'b', EMPTY + b'w' * 65535):
            record = MARKER + worker_digest(worker)
            data = b'\x7fELF' + b'\0' * 65518 + EMPTY + b'\x80' + EMPTY

            def bind(binary, delta=0):
                return subprocess.run([program, str(len(worker)), str(len(binary) + delta)],
                                      input=worker + binary, capture_output=True)

            good = bind(data)
            self.assertEqual(good.returncode, 0, good.stderr)
            self.assertEqual(good.stdout, data.replace(EMPTY, record))
            for bad in (data[:32], data[:-1], data[:-1] + b'!', good.stdout, EMPTY + MARKER, record + EMPTY):
                result = bind(bad)
                self.assertEqual((result.returncode, result.stdout), (65, b''))
            for delta in (-1, 1):
                result = bind(data, delta)
                self.assertEqual((result.returncode, result.stdout), (65, b''))


if __name__ == '__main__':
    unittest.main()
