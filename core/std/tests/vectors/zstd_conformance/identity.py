#!/usr/bin/env python3
"""Stage a portable std test, or compare its stdout captures from the same revision."""
import argparse
import ctypes as c
import hashlib
import json
from pathlib import Path
import sys

# Only the synthetic plain bytes are fixed. The encoded bytes can change between revisions.
CASES = (
    ("closure_chunk", 267891, "3daf7eaea4502117047f0313169ef4f461f13f500997ebaf8e402ed18896339b"),
    ("release_std", 518287, "542e6ffd75e41c2337cb9d6faadffa0abde56d859dedb71fda163189e477ba18"),
)


def stage(directory):
    root = Path(__file__).resolve().parents[5]
    sys.path.insert(0, str(root / "core/tools"))
    from contract_exec import fixture_source, source_manifest

    directory.mkdir(parents=True, exist_ok=True)
    source = directory.resolve() / "identity.hirsel"
    fixture = root / "core/std/tests/zstd_conformance.hirsel"
    body = fixture_source(fixture)
    body += "\n@test\npub fn native_contract(out: Stdout) -> Result[(), ()] waits {\n"
    for case, _, _ in CASES:
        body += f"    result.unwrap(stdout.write_bytes(out, {case}_frame()))\n"
    source.write_text(body + "    Ok(())\n}\n")
    inputs = source_manifest(root, "std", ["tests", fixture.stem], source)
    (directory / "inputs.json").write_text(json.dumps(inputs))


def compare(library, captures):
    if len({path.resolve() for path in captures}) < 2:
        raise ValueError("two separate target captures are required")
    ref = c.CDLL(str(library.resolve()))
    if ref.ZSTD_versionNumber() != 10507:
        raise ValueError("expected libzstd 1.5.7")
    length = ref.ZSTD_findFrameCompressedSize
    length.argtypes = c.c_void_p, c.c_size_t
    length.restype = c.c_size_t
    decode = ref.ZSTD_decompress
    decode.argtypes = c.c_void_p, c.c_size_t, c.c_void_p, c.c_size_t
    decode.restype = c.c_size_t
    baseline = {}
    for path in captures:
        data = path.read_bytes()
        for case, size, expected in CASES:
            n = length(data, len(data))
            if not 0 < n <= len(data):
                raise ValueError(f"{path}: missing or invalid {case} frame")
            wire, data = data[:n], data[n:]
            plain = c.create_string_buffer(size)
            if decode(plain, size, wire, n) != size or hashlib.sha256(plain.raw).hexdigest() != expected:
                raise ValueError(f"{path}: wrong {case} output")
            digest = hashlib.sha256(wire).hexdigest()
            print(path, case, n, digest)
            if wire != baseline.setdefault(case, wire):
                raise ValueError(f"{path}: {case} bytes differ from {captures[0]}")
        if data:
            raise ValueError(f"{path}: trailing bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("stage").add_argument("directory", type=Path)
    check = commands.add_parser("compare")
    check.add_argument("library", type=Path)
    check.add_argument("captures", nargs="+", type=Path)
    args = parser.parse_args()
    if args.command == "stage":
        stage(args.directory)
    else:
        compare(args.library, args.captures)
