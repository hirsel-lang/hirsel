#!/usr/bin/env python3
"""Emit offline fixtures. Refresh with --reference pointing at libzstd 1.5.7 linked with programs/datagen.c."""
import argparse
import ctypes as c
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).parent
FIXTURES = HERE / "reference.json"


def refresh(library):
    ref = c.CDLL(str(library.resolve()))
    if ref.ZSTD_versionNumber() != 10507:
        raise ValueError("expected Zstandard 1.5.7")
    ref.RDG_genBuffer.argtypes = c.c_void_p, c.c_size_t, c.c_double, c.c_double, c.c_uint
    ref.RDG_genBuffer.restype = None

    def rdg(size, match, literal, seed):
        buf = c.create_string_buffer(size)
        ref.RDG_genBuffer(buf, size, match / 100, literal / 100, seed)
        return buf.raw

    recipes = [
        (1, 50, 0, 0), (4096, 0, 0, 0), (8192, 5, 0, 0),
        (131073, 0, 0, 0), (131073, 50, 0, 0), (131073, 95, 0, 0),
        (131073, 100, 0, 0), (131072, 100, 0, 6),
        (4096, 10, 50, 1), (8193, 50, 50, 0xcafebabe),
    ]
    rows = [[*r, hashlib.sha256(rdg(*r)).hexdigest()] for r in recipes]
    FIXTURES.write_text(json.dumps(dict(samples=rows), indent=2) + "\n")


def literal(raw):
    return 'b"' + ''.join(f'\\x{b:02x}' for b in raw) + '"'


def emit():
    fixtures = json.loads(FIXTURES.read_text())
    print((HERE / "datagen.hirsel").read_text())
    print("fn reference_samples() -> List[(u64, u64, u64, u32, Bytes)] {")
    print("    let mut rows: List[(u64, u64, u64, u32, Bytes)] = list.new()")
    for size, match, lit, seed, digest in fixtures["samples"]:
        print(f"    list.push(mut rows, ({size}, {match}, {lit}, {seed}, {literal(bytes.fromhex(digest))}))")
    print("    take rows\n}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path)
    args = parser.parse_args()
    if args.reference:
        refresh(args.reference)
    else:
        emit()
