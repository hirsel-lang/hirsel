#!/usr/bin/env python3
"""Emit offline fixtures. Refresh with --reference pointing at libzstd 1.5.7 linked with programs/datagen.c."""
import argparse
import ctypes as c
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).parent
FIXTURES = HERE / "reference.json"


def reference_frames(ref, rdg):
    ptr, size = c.c_void_p, c.c_size_t

    def bind(name, result, *args):
        f = getattr(ref, "ZSTD_" + name)
        f.argtypes = args
        f.restype = result
        return f

    error = bind("isError", c.c_uint, size)
    error_name = bind("getErrorName", c.c_char_p, size)
    create = bind("createCCtx", ptr)
    free = bind("freeCCtx", size, ptr)
    param = bind("CCtx_setParameter", size, ptr, c.c_int, c.c_int)
    load = bind("CCtx_loadDictionary", size, ptr, ptr, size)
    compress = bind("compress2", size, ptr, ptr, size, ptr, size)
    decode = bind("decompress", size, ptr, size, ptr, size)
    create_decoder = bind("createDCtx", ptr)
    free_decoder = bind("freeDCtx", size, ptr)
    with_dict = bind("decompress_usingDict", size, ptr, ptr, size, ptr, size, ptr, size)

    def checked(n):
        if error(n):
            raise ValueError(error_name(n))
        return n

    def frame(data, dictionary=b"", content_size=True, level=1):
        ctx = create()
        dctx = create_decoder()
        try:
            checked(param(ctx, 100, level))
            checked(param(ctx, 200, content_size))
            checked(param(ctx, 201, 1))
            checked(load(ctx, dictionary, len(dictionary)))
            buf = c.create_string_buffer(len(data) * 2 + 128)
            n = checked(compress(ctx, buf, len(buf), data, len(data)))
            wire = buf.raw[:n]
            dst = c.create_string_buffer(len(data))
            got = checked(with_dict(dctx, dst, len(dst), wire, n, dictionary, len(dictionary)))
            if got != len(data) or dst.raw != data:
                raise ValueError("incorrect reference output")
            if dictionary and not error(decode(dst, len(dst), wire, n)):
                raise ValueError("dictionary is not required")
            if not error(with_dict(dctx, dst, len(dst), wire, n - 1, dictionary, len(dictionary))):
                raise ValueError("accepted truncated trailer")
            bad = bytearray(wire)
            bad[-1] ^= 1
            if error_name(with_dict(dctx, dst, len(dst), bytes(bad), n, dictionary, len(dictionary))) != b"Restored data doesn't match checksum":
                raise ValueError("missing checksum refusal")
            return wire.hex()
        finally:
            free_decoder(dctx)
            free(ctx)

    source = rdg(131073, 50, 0, 0)
    negative = rdg(65536, 50, 0, 309)[11333:11333 + 29336]
    (HERE / "negative.zst").write_bytes(bytes.fromhex(frame(negative, level=-6)))
    return dict(dictionary_frame=frame(source, source[:131072]),
                unsized_frame=frame(rdg(1024, 50, 0, 0), content_size=False))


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
    FIXTURES.write_text(json.dumps(dict(samples=rows, **reference_frames(ref, rdg)), indent=2) + "\n")


def literal(raw):
    return 'b"' + ''.join(f'\\x{b:02x}' for b in raw) + '"'


def emit():
    fixtures = json.loads(FIXTURES.read_text())
    print((HERE / "datagen.hirsel").read_text())
    for name in ("dictionary_frame", "unsized_frame"):
        print(f"fn {name}() -> Bytes {{ {literal(bytes.fromhex(fixtures[name]))} }}")
    print("fn negative_frame() -> Bytes {")
    print("    let mut wire: Bytes = list.new()")
    negative = (HERE / "negative.zst").read_bytes()
    for at in range(0, len(negative), 4096):
        print(f"    list.append(mut wire, {literal(negative[at:at + 4096])})")
    print("    take wire\n}")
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
