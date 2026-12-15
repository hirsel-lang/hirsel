"""Pin a runtime archive to the source worker its toolchain stages.

usage: source_pin.py ARCHIVE WORKER

A program granted a Compiler supervises the source worker itself, through the
runtime it links, so the pin lives in the runtime archive: this writes the
worker's digest into every reserved pin record of ARCHIVE in place.
`hirsel_compiler::read_source::pin` reads it back and `Pinned::verify` checks
each launch of the worker against it. The worker is linked against the
unpinned archive, so its digest never depends on the pin. The digest is the
domain-separated SHA-256 of `hirsel_compiler::worker_digest`.
"""
import hashlib
import mmap
import struct
import sys
from pathlib import Path

MAGIC = b"HIRSEL-SRC-PIN\0\x01"
EMPTY = MAGIC + bytes(32)
DOMAIN = b"hirsel.worker.v1"


def worker_digest(data):
    return hashlib.sha256(struct.pack("<Q", len(DOMAIN)) + DOMAIN +
                          struct.pack("<Q", len(data)) + data).digest()


def stamp(archive, worker):
    if archive.is_symlink() or not archive.is_file():
        raise ValueError(f"expected a regular runtime archive at {archive}")
    digest = worker_digest(worker.read_bytes())
    with archive.open("r+b") as stream, mmap.mmap(stream.fileno(), 0) as binary:
        records = binary[:].count(MAGIC)
        offsets = []
        offset = binary.find(EMPTY)
        while offset >= 0:
            offsets.append(offset)
            offset = binary.find(EMPTY, offset + len(EMPTY))
        if not offsets or len(offsets) != records:
            raise ValueError(f"{archive} must hold source worker pins, all empty")
        for offset in offsets:
            binary[offset + len(MAGIC):offset + len(EMPTY)] = digest


if __name__ == "__main__":
    stamp(Path(sys.argv[1]), Path(sys.argv[2]))
