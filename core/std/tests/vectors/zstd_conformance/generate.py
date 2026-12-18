#!/usr/bin/env python3
# Copyright (c) Meta Platforms, Inc. and affiliates. All rights reserved.
# SPDX-License-Identifier: BSD-3-Clause
"""Emit offline fixtures. Refresh with --reference pointing at libzstd 1.5.7 linked with programs/datagen.c."""
import argparse
import ctypes as c
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).parent
FIXTURES = HERE / "reference.json"


def base_dictionary():
    corpus = json.loads((HERE.parent / "zstd" / "reference.json").read_text())
    return bytes.fromhex(corpus["dictionaries"][0])


def reference_frames(ref, rdg, workers):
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

    def require_dictionary_byte(ctx, wire, dst, dictionary, at):
        changed = bytearray(dictionary)
        changed[at] ^= 1
        got = with_dict(ctx, dst, len(dst), wire, len(wire), bytes(changed), len(changed))
        if error_name(got) != b"Restored data doesn't match checksum":
            raise ValueError(f"dictionary byte {at} not exercised")

    def frame(data, dictionary=b"", content_size=True, level=1, required_byte=None):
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
            if required_byte is not None:
                require_dictionary_byte(dctx, wire, dst, dictionary, required_byte)
            return wire.hex()
        finally:
            free_decoder(dctx)
            free(ctx)

    class Buffer(c.Structure):
        _fields_ = [("data", ptr), ("size", size), ("pos", size)]

    stream = bind("compressStream2", size, ptr, c.POINTER(Buffer), c.POINTER(Buffer), c.c_int)
    create_dict = bind("createCDict", ptr, ptr, size, c.c_int)
    free_dict = bind("freeCDict", size, ptr)
    use_dict = bind("CCtx_refCDict", size, ptr, ptr)

    if workers:
        class Params(c.Structure):
            _fields_ = [("window_log", c.c_uint), ("rest", c.c_uint * 6)]

        class Memory(c.Structure):
            _fields_ = [("alloc", ptr), ("free", ptr), ("opaque", ptr)]

        class Progress(c.Structure):
            _fields_ = [("ingested", c.c_ulonglong), ("consumed", c.c_ulonglong),
                        ("produced", c.c_ulonglong), ("flushed", c.c_ulonglong),
                        ("jobs", c.c_uint), ("active", c.c_uint)]

        train = ref.ZDICT_trainFromBuffer
        train.argtypes = ptr, size, ptr, c.POINTER(size), c.c_uint
        train.restype = size
        params = bind("getCParams", Params, c.c_int, c.c_ulonglong, size)
        advanced = bind("createCDict_advanced", ptr, ptr, size, c.c_int, c.c_int, Params, Memory)
        progress = bind("getFrameProgression", Progress, ptr)
        init = bind("initDStream_usingDict", size, ptr, ptr, size)
        step = bind("decompressStream", size, ptr, c.POINTER(Buffer), c.POINTER(Buffer))

        corpus = rdg(10 << 20, 50, 0, 0)
        count, tail = divmod(len(corpus) // 3, 16384)
        lengths = (size * (count + 1))(*([16384] * count), tail)
        trained = c.create_string_buffer(48 << 10)
        n = checked(train(trained, len(trained), corpus, lengths, len(lengths)))
        dictionary = trained.raw[:n]
        job, distance = 4 << 20, 600 << 10
        config = params(1, 4096, n)
        if n != len(trained) or 1 << config.window_log >= distance:
            raise ValueError("expected a full dictionary targeting a short window")

        # Keep the full jobs sparse except for dictionary history and a long repeat
        # straddling the worker boundary. The first job ends after its first byte.
        plain = bytearray(rdg(2 * job, 100, 0, 0))
        plain[:4096] = dictionary[-4096:]
        start = job + distance - 1
        plain[start:start + 2048] = rdg(2048, 0, 0, 0)
        plain[job - 1:job - 1 + 2048] = plain[start:start + 2048]
        plain = bytes(plain)
        cd = advanced(dictionary, n, 1, 2, config, Memory())
        ctx, dc = create(), create_decoder()
        if not cd or not ctx or not dc:
            raise ValueError("context creation failed")
        try:
            checked(param(ctx, 100, 3))  # compressionLevel
            checked(param(ctx, 400, 2))  # nbWorkers
            checked(param(ctx, 401, job))  # jobSize
            checked(use_dict(ctx, cd))
            buf = c.create_string_buffer(2 * len(plain))
            src = Buffer(c.cast(c.c_char_p(plain), ptr), len(plain), 0)
            dst = Buffer(c.addressof(buf), len(buf), 0)
            pending = checked(stream(ctx, c.byref(dst), c.byref(src), 2))
            state = progress(ctx)
            if pending or src.pos != len(plain) or state.jobs != 2 or state.consumed != len(plain):
                raise ValueError("expected two complete compression jobs")
            wire = buf.raw[:dst.pos]
            checked(init(dc, dictionary, n))
            out = c.create_string_buffer(len(plain))
            src = Buffer(c.addressof(buf), 1, 0)
            dst = Buffer(c.addressof(out), len(out), 0)
            if not checked(step(dc, c.byref(dst), c.byref(src))) or src.pos != 1 or dst.pos:
                raise ValueError("unexpected first-byte result")
            src.size = len(wire)
            if (checked(step(dc, c.byref(dst), c.byref(src))) or src.pos != len(wire)
                    or dst.pos != len(plain) or out.raw != plain):
                raise ValueError("incorrect dictionary decode")

            def flip(data, index):
                changed = bytearray(data)
                changed[index] ^= 1
                return bytes(changed)

            for data, history, room, reason in (
                (wire, b"", len(out), b"Dictionary mismatch"),
                (wire, flip(dictionary, 4), len(out), b"Dictionary mismatch"),
                (wire[:-1], dictionary, len(out), b"Src size is incorrect"),
                (wire, dictionary, len(out) - 1, b"Destination buffer is too small"),
            ):
                got = with_dict(dc, out, room, data, len(data), history, len(history))
                if error_name(got) != reason:
                    raise ValueError("unexpected dictionary refusal")

            # With no checksum, mutations show exactly which history bytes are read.
            probe = wire.index(plain[start + 15:start + 31])
            for data, history, expected in (
                (wire, flip(dictionary, n - 4096 + 128), flip(plain, 128)),
                (flip(wire, probe), dictionary, flip(flip(plain, job + 14), start + 15)),
            ):
                got = checked(with_dict(dc, out, len(out), data, len(data), history, len(history)))
                if got != len(expected) or out.raw != expected:
                    raise ValueError("missing dictionary or distant match")
            (HERE / "jobs.zst").write_bytes(wire)
            (HERE / "jobs.dict").write_bytes(dictionary)
        finally:
            free_decoder(dc)
            free(ctx)
            free_dict(cd)
        return

    def six_byte_blocks(dictionary):
        ctx = create()
        dctx = create_decoder()
        cd = create_dict(dictionary, len(dictionary), 3)
        if not cd:
            raise ValueError("invalid formatted dictionary")
        try:
            checked(use_dict(ctx, cd))
            checked(param(ctx, 201, 1))
            dst = c.create_string_buffer(1 << 20)
            out = Buffer(c.addressof(dst), len(dst), 0)

            def push(data, directive):
                buf = c.create_string_buffer(data)
                src = Buffer(c.addressof(buf), len(data), 0)
                remaining = checked(stream(ctx, c.byref(out), c.byref(src), directive))
                if remaining or src.pos != len(data):
                    raise ValueError("incomplete stream input")

            block = b"\xaa" * 6
            count = (262144 + 5) // 6
            for _ in range(count):
                push(block, 1)
            prefix = dst.raw[:out.pos]
            chunks = [dictionary[i:i+128] for i in range(1024, -1, -128)]
            for i, chunk in enumerate(chunks):
                push(chunk, 2 if i == len(chunks) - 1 else 0)
            wire = dst.raw[:out.pos]
            data = block * count + b"".join(chunks)
            plain = c.create_string_buffer(len(data))
            n = checked(with_dict(dctx, plain, len(data), wire, len(wire), dictionary, len(dictionary)))
            if n != len(data) or plain.raw != data:
                raise ValueError("bad dictionary stream")
            if prefix[10:] != (b"\x30\0\0" + block) * count:
                raise ValueError("unexpected flushed blocks")
            require_dictionary_byte(dctx, wire, plain, dictionary, 300)
            return prefix[:10].hex(), wire[len(prefix):].hex()
        finally:
            free_decoder(dctx)
            free(ctx)
            free_dict(cd)

    dictionary = base_dictionary() + rdg(4096, 50, 50, 17)
    raw = rdg(131072, 0, 0, 0)
    data = raw + rdg(130816, 5, 0, 0) + dictionary[256:384] + dictionary[128:256]
    two = bytes.fromhex(frame(data, dictionary, level=3, required_byte=250))
    if two[16:16 + len(raw)] != raw:
        raise ValueError("first block must be raw")
    (HERE / "second-block.bin").write_bytes(two[16 + len(raw):])
    start, tail = six_byte_blocks(dictionary)
    source = rdg(131073, 50, 0, 0)
    negative = rdg(65536, 50, 0, 309)[11333:11333 + 29336]
    (HERE / "negative.zst").write_bytes(bytes.fromhex(frame(negative, level=-6)))
    return dict(raw_header=two[:16].hex(), small_header=start, small_tail=tail,
                dictionary_frame=frame(source, source[:131072]),
                unsized_frame=frame(rdg(1024, 50, 0, 0), content_size=False))


def refresh(library, workers):
    ref = c.CDLL(str(library.resolve()))
    if ref.ZSTD_versionNumber() != 10507:
        raise ValueError("expected Zstandard 1.5.7")
    ref.RDG_genBuffer.argtypes = c.c_void_p, c.c_size_t, c.c_double, c.c_double, c.c_uint
    ref.RDG_genBuffer.restype = None

    def rdg(size, match, literal, seed):
        buf = c.create_string_buffer(size)
        ref.RDG_genBuffer(buf, size, match / 100, literal / 100, seed)
        return buf.raw

    frames = reference_frames(ref, rdg, workers)
    if workers:
        return

    recipes = [
        (1, 50, 0, 0), (4096, 0, 0, 0), (8192, 5, 0, 0),
        (131073, 0, 0, 0), (131073, 50, 0, 0), (131073, 95, 0, 0),
        (131073, 100, 0, 0), (131072, 100, 0, 6),
        (4096, 10, 50, 1), (8193, 50, 50, 0xcafebabe),
    ]
    rows = [[*r, hashlib.sha256(rdg(*r)).hexdigest()] for r in recipes]
    FIXTURES.write_text(json.dumps(dict(samples=rows, **frames), indent=2) + "\n")


def literal(raw):
    return 'b"' + ''.join(f'\\x{b:02x}' for b in raw) + '"'


def emit():
    fixtures = json.loads(FIXTURES.read_text())
    print((HERE / "datagen.hirsel").read_text())
    print(f"fn formatted_base() -> Bytes {{ {literal(base_dictionary())} }}")
    for name in ("dictionary_frame", "unsized_frame", "raw_header", "small_header", "small_tail"):
        print(f"fn {name}() -> Bytes {{ {literal(bytes.fromhex(fixtures[name]))} }}")
    for name, file in (("negative_frame", "negative.zst"), ("second_block", "second-block.bin"),
                       ("job_frame", "jobs.zst"), ("job_dictionary", "jobs.dict")):
        print(f"fn {name}() -> Bytes {{")
        print("    let mut wire: Bytes = list.new()")
        data = (HERE / file).read_bytes()
        for at in range(0, len(data), 4096):
            print(f"    list.append(mut wire, {literal(data[at:at + 4096])})")
        print("    take wire\n}")
    print("fn reference_samples() -> List[(u64, u64, u64, u32, Bytes)] {")
    print("    let mut rows: List[(u64, u64, u64, u32, Bytes)] = list.new()")
    for size, match, lit, seed, digest in fixtures["samples"]:
        print(f"    list.push(mut rows, ({size}, {match}, {lit}, {seed}, {literal(bytes.fromhex(digest))}))")
    print("    take rows\n}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path)
    parser.add_argument("--workers", action="store_true",
                        help="refresh only the two-job frame using a ZSTD_MULTITHREAD build")
    args = parser.parse_args()
    if args.workers and not args.reference:
        parser.error("--workers requires --reference")
    if args.reference:
        refresh(args.reference, args.workers)
    else:
        emit()
