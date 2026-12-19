"""Byte-exact parity and refusal checks for the checked Hirsel `prof-image export-pprof` reader."""

import argparse
import json
import os
import pathlib
import sqlite3
import struct
import subprocess
import sys
import tempfile
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.compiler_cycle.cache import find_hirsel_seed

MAGIC = b"HPROF\x00\x00\x01"
SEC_RUN_META = 1
SEC_MAPPINGS = 2
SEC_THREADS = 3
SEC_FUNCTIONS = 4
SEC_FRAMES = 5
SEC_CALLSITES = 6
SEC_CPU_SAMPLES = 7


def _u8(v: int) -> bytes:
    return struct.pack("<B", v)


def _u16(v: int) -> bytes:
    return struct.pack("<H", v)


def _u32(v: int) -> bytes:
    return struct.pack("<I", v)


def _u64(v: int) -> bytes:
    return struct.pack("<Q", v)


def _str(s: str) -> bytes:
    b = s.encode("utf-8")
    return _u32(len(b)) + b


def _opt_str(s: str | None) -> bytes:
    return b"\x00" if s is None else b"\x01" + _str(s)


def _opt_u32(v: int | None) -> bytes:
    return b"\x00" if v is None else b"\x01" + _u32(v)


def _opt_u64(v: int | None) -> bytes:
    return b"\x00" if v is None else b"\x01" + _u64(v)


def encode_hprof_v1(
    meta: list[tuple[str, str, bool]],
    mappings: list[tuple] = (),
    threads: list[tuple] = (),
    functions: list[tuple] = (),
    frames: list[tuple] = (),
    callsites: list[tuple] = (),
    samples: list[tuple] = (),
) -> bytes:
    sections: list[tuple[int, bytes]] = []

    p = bytearray(_u32(len(meta)))
    for k, v, is_u64 in meta:
        p += _str(k) + _str(v) + _u8(1 if is_u64 else 0)
    sections.append((SEC_RUN_META, bytes(p)))

    if mappings:
        p = bytearray(_u32(len(mappings)))
        for mid, start, end, off, path, bid, digest, sns, ens in mappings:
            p += _u64(mid) + _u64(start) + _u64(end) + _u64(off) + _str(path)
            p += _opt_str(bid) + _opt_str(digest) + _u64(sns) + _opt_u64(ens)
        sections.append((SEC_MAPPINGS, bytes(p)))

    if threads:
        p = bytearray(_u32(len(threads)))
        for tid_id, pid, tid, name, sns, ens in threads:
            p += _u64(tid_id) + _u32(pid) + _u32(tid) + _str(name) + _u64(sns) + _opt_u64(ens)
        sections.append((SEC_THREADS, bytes(p)))

    if functions:
        p = bytearray(_u32(len(functions)))
        for fid, def_path, inst, name, kind in functions:
            p += _u64(fid) + _opt_str(def_path) + _str(inst) + _str(name) + _str(kind)
        sections.append((SEC_FUNCTIONS, bytes(p)))

    if frames:
        p = bytearray(_u32(len(frames)))
        for frid, mid, rel, fid, file_, line, col, inl in frames:
            p += _u64(frid) + _opt_u64(mid) + _opt_u64(rel) + _opt_u64(fid)
            p += _opt_str(file_) + _opt_u32(line) + _opt_u32(col) + _u8(1 if inl else 0)
        sections.append((SEC_FRAMES, bytes(p)))

    if callsites:
        p = bytearray(_u32(len(callsites)))
        for cid, pid, frid, depth in callsites:
            p += _u64(cid) + _opt_u64(pid) + _u64(frid) + _u32(depth)
        sections.append((SEC_CALLSITES, bytes(p)))

    if samples:
        p = bytearray(_u32(len(samples)))
        for sid, ts, thid, cpu, task, cid, raw_pc, ev, period, sroot, ustat in samples:
            p += _u64(sid) + _u64(ts) + _u64(thid) + _opt_u32(cpu) + _opt_u64(task)
            p += _u64(cid) + _u64(raw_pc) + _str(ev) + _u64(period) + _str(sroot) + _str(ustat)
        sections.append((SEC_CPU_SAMPLES, bytes(p)))

    body = bytearray(MAGIC + _u32(1) + _u32(0) + _u32(len(sections)))
    for tag, payload in sections:
        body += _u16(tag) + _u16(0) + _u64(len(payload)) + payload
    crc = zlib.crc32(body) & 0xFFFFFFFF
    return bytes(body) + _u32(crc)


# Independent spec-level protobuf encoder matching retired crates/hirsel-prof/src/pprof.rs.
def _varint(n: int) -> bytes:
    out = bytearray()
    while n >= 0x80:
        out.append((n & 0x7F) | 0x80)
        n >>= 7
    out.append(n)
    return bytes(out)


def _pb_num(tag: int, n: int) -> bytes:
    return _varint(tag << 3) + _varint(n)


def _pb_field(tag: int, data: bytes) -> bytes:
    return _varint((tag << 3) | 2) + _varint(len(data)) + data


def _pb_packed(tag: int, nums: list[int]) -> bytes:
    return _pb_field(tag, b"".join(_varint(n) for n in nums))


def reference_pprof(primary: str, unit: str, duration: int, mappings, functions, frames, callsites, samples) -> bytes:
    strings = [""]
    str_ids = {"": 0}

    def sid(s: str) -> int:
        if s not in str_ids:
            str_ids[s] = len(strings)
            strings.append(s)
        return str_ids[s]

    events = [primary] + sorted({s[7] for s in samples if s[7] != primary})
    ev_idx = {e: i for i, e in enumerate(events)}
    out = bytearray()
    primary_vt = b""
    for i, ev in enumerate(events):
        eu = unit if i == 0 else ("nanoseconds" if ev == "cpu-clock" else ev)
        vt = _pb_num(1, sid(ev)) + _pb_num(2, sid(eu))
        if i == 0:
            primary_vt = vt
        out += _pb_field(1, vt)
    out += _pb_field(11, primary_vt)
    out += _pb_num(10, duration)
    out += _pb_num(14, sid(primary))

    for fid, _dp, inst, name, _kind in functions:
        msg = bytearray(_pb_num(1, fid) + _pb_num(2, sid(name)) + _pb_num(3, sid(inst)))
        cands = sorted(
            (fr[4], fr[5] if fr[5] is not None else 0)
            for fr in frames
            if fr[3] == fid and fr[4] is not None
        )
        if cands:
            msg += _pb_num(4, sid(cands[0][0]))
        out += _pb_field(5, bytes(msg))

    map_start = {m[0]: m[1] for m in mappings}
    for mid, start, end, off, path, bid, *_ in mappings:
        msg = bytearray(
            _pb_num(1, mid) + _pb_num(2, start) + _pb_num(3, end) + _pb_num(4, off) + _pb_num(5, sid(path))
        )
        if bid is not None:
            msg += _pb_num(6, sid(bid))
        if any(fr[1] == mid and fr[3] is not None for fr in frames):
            msg += _pb_num(7, 1)
        if any(fr[1] == mid and fr[4] is not None for fr in frames):
            msg += _pb_num(8, 1)
        if any(fr[1] == mid and fr[5] is not None for fr in frames):
            msg += _pb_num(9, 1)
        if any(fr[1] == mid and fr[7] for fr in frames):
            msg += _pb_num(10, 1)
        out += _pb_field(3, bytes(msg))

    cs_by_id = {c[0]: c for c in callsites}
    fr_by_id = {f[0]: f for f in frames}
    locs: dict[tuple[int, tuple[int, ...]], int] = {}

    for _sid, _ts, _th, _cpu, _task, cid, raw_pc, ev, period, _sr, _us in samples:
        pc: int | None = raw_pc
        cur: int | None = cid
        refs: list[int] = []
        group = []
        while cur is not None:
            _, parent, frid, _ = cs_by_id[cur]
            fr = fr_by_id[frid]
            group.append(fr)
            cur = parent
            if not fr[7] or cur is None:
                first = group[0]
                addr = (map_start[first[1]] + first[2]) if (first[1] is not None and first[2] is not None) else (pc or 0)
                pc = None
                key = (addr, tuple(g[0] for g in group))
                if key not in locs:
                    lid = len(locs) + 1
                    lmsg = bytearray(_pb_num(1, lid))
                    if first[1] is not None:
                        lmsg += _pb_num(2, first[1])
                    lmsg += _pb_num(3, addr)
                    for g in group:
                        if g[3] is not None:
                            ln = bytearray(_pb_num(1, g[3]))
                            if g[5] is not None:
                                ln += _pb_num(2, g[5])
                            if g[6] is not None:
                                ln += _pb_num(3, g[6])
                            lmsg += _pb_field(4, bytes(ln))
                    out += _pb_field(4, bytes(lmsg))
                    locs[key] = lid
                refs.append(locs[key])
                group = []
        weights = [0] * len(events)
        weights[ev_idx[ev]] = period
        out += _pb_field(2, _pb_packed(1, refs) + _pb_packed(2, weights))

    for s in strings:
        out += _pb_field(6, s.encode("utf-8"))
    return bytes(out)


def _base_meta(duration_ns: int, samples_total: int) -> list[tuple[str, str, bool]]:
    return [
        ("capture_mode", "run", False),
        ("target", "x86_64-unknown-linux-gnu", False),
        ("cmdline", "[]", False),
        ("build_id", "abcd", False),
        ("image_digest", "", False),
        ("symbol_tier", "full_dwarf", False),
        ("clock", "CLOCK_MONOTONIC", False),
        ("primary_event", "instructions", False),
        ("primary_unit", "instructions", False),
        ("freq_hz", "997", True),
        ("fallback_reason", "", False),
        ("start_ns", "0", True),
        ("duration_ns", str(duration_ns), True),
        ("samples_lost", "0", True),
        ("samples_total", str(samples_total), True),
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=pathlib.Path, help="pre-materialized prof-image executable")
    args = parser.parse_args()
    staged_tmp = None
    try:
      with tempfile.TemporaryDirectory(prefix="hirsel-pprof-parity-") as tmp:
        d = pathlib.Path(tmp)
        if args.binary is not None:
            binary = args.binary.resolve()
            digest = "provided"
        else:
            rel_out = f"target/prof-image-pprof-{os.getpid()}"
            staged_tmp = ROOT / rel_out
            hirsel = find_hirsel_seed(ROOT)
            built = subprocess.run(
                [str(hirsel), "self-host", "prof-image", "--out", rel_out],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            binary = staged_tmp
            digest = json.loads(built.stdout)["sha256"][:12]
        print(f"prof-image {digest}")

        # Case 1: exact pprof.rs unit test fixture (ordered inline frames sharing one Location)
        m1 = _base_meta(25, 1)
        map1 = [(1, 0x1000, 0x2000, 0, "/fixture", "abcd", None, 0, None)]
        th1 = [(1, 1, 1, "main", 0, None)]
        fn1 = [(1, "app/outer", "outer@x", "outer", "hirsel"), (2, "app/inline", "inline@x", "inline", "hirsel")]
        fr1 = [(1, 1, 32, 1, "fixture.hirsel", 10, 1, False), (2, 1, 32, 2, "fixture.hirsel", 13, 3, True)]
        cs1 = [(1, None, 1, 0), (2, 1, 2, 1)]
        s1 = [(1, 1, 1, None, None, 2, 0x1020, "instructions", 23, "fiber", "fiber_root")]
        f1 = d / "inline_pair.hprof"
        f1.write_bytes(encode_hprof_v1(m1, map1, th1, fn1, fr1, cs1, s1))
        r1 = subprocess.run([str(binary), "export-pprof", f1.name], cwd=d, capture_output=True)
        assert r1.returncode == 0, r1.stderr.decode()
        exp1 = reference_pprof("instructions", "instructions", 25, map1, fn1, fr1, cs1, s1)
        assert r1.stdout == exp1, f"inline_pair mismatch:\ngot={r1.stdout.hex()}\nexp={exp1.hex()}"
        assert bytes([0x22, 0x17, 0x08, 1, 0x10, 1, 0x18, 0xA0, 0x20, 0x22, 6, 0x08, 2, 0x10, 13, 0x18, 3, 0x22, 6, 0x08, 1, 0x10, 10, 0x18, 1]) in r1.stdout
        assert bytes([0x12, 6, 0x0A, 1, 1, 0x12, 1, 23]) in r1.stdout

        # Case 2: multi-event + dedup + fallback PC + optional build_id/line/col + (file, line) picking
        m2 = _base_meta(999999, 4)
        map2 = [
            (1, 0x400000, 0x410000, 4096, "/app/bin", "deadbeef", None, 0, None),
            (2, 0x7F0000, 0x7F2000, 0, "/lib/libc.so.6", None, None, 0, None),
        ]
        th2 = [(1, 10, 10, "main", 0, None), (2, 10, 11, "worker", 5, None)]
        fn2 = [
            (1, "app/root", "root@1", "root", "hirsel"),
            (2, "app/work", "work@1", "work", "hirsel"),
            (3, None, "memcpy", "memcpy", "foreign"),
        ]
        fr2 = [
            (1, 1, 16, 1, "z.hirsel", 50, 1, False),
            (2, 1, 32, 1, "a.hirsel", 20, None, False),
            (3, 1, 32, 2, "a.hirsel", 25, 4, True),
            (4, 2, 64, 3, None, None, None, False),
            (5, None, None, None, None, None, None, False),
        ]
        cs2 = [(1, None, 1, 0), (2, 1, 2, 1), (3, 2, 3, 2), (4, 3, 4, 3), (5, None, 5, 0)]
        s2 = [
            (1, 100, 1, 0, None, 4, 0x7F0040, "instructions", 100, "fiber", "ok"),
            (2, 200, 2, 1, None, 4, 0x7F0040, "cpu-clock", 5000, "fiber", "ok"),
            (3, 300, 1, 0, None, 3, 0x400020, "cycles", 77, "fiber", "ok"),
            (4, 400, 2, 1, None, 5, 0xDEADCAFE, "instructions", 1, "host", "unresolved"),
        ]
        f2 = d / "multi_event.hprof"
        f2.write_bytes(encode_hprof_v1(m2, map2, th2, fn2, fr2, cs2, s2))
        r2 = subprocess.run([str(binary), "export-pprof", f2.name], cwd=d, capture_output=True)
        assert r2.returncode == 0, r2.stderr.decode()
        exp2 = reference_pprof("instructions", "instructions", 999999, map2, fn2, fr2, cs2, s2)
        assert r2.stdout == exp2, f"multi_event mismatch:\ngot={r2.stdout.hex()}\nexp={exp2.hex()}"

        # Refusal 1: SQLite v9 file
        sq = d / "legacy.sqlite.hprof"
        db = sqlite3.connect(sq)
        db.execute("CREATE TABLE t(x)")
        db.commit()
        db.close()
        rs = subprocess.run([str(binary), "export-pprof", sq.name], cwd=d, capture_output=True)
        assert rs.returncode == 2 and not rs.stdout, (rs.returncode, rs.stderr)

        # Refusal 2: corrupt CRC-32
        bad = bytearray(f1.read_bytes())
        bad[-1] ^= 0xFF
        fb = d / "bad_crc.hprof"
        fb.write_bytes(bytes(bad))
        rb = subprocess.run([str(binary), "export-pprof", fb.name], cwd=d, capture_output=True)
        assert rb.returncode == 2 and not rb.stdout, (rb.returncode, rb.stderr)

        # Refusal 3: missing file
        rm = subprocess.run([str(binary), "export-pprof", "missing.hprof"], cwd=d, capture_output=True)
        assert rm.returncode == 2 and not rm.stdout, (rm.returncode, rm.stderr)

        # Refusal 4: duration > i64::MAX
        m_ov = _base_meta((1 << 63), 0)
        fo = d / "dur_overflow.hprof"
        fo.write_bytes(encode_hprof_v1(m_ov))
        ro = subprocess.run([str(binary), "export-pprof", fo.name], cwd=d, capture_output=True)
        assert ro.returncode == 2 and not ro.stdout, (ro.returncode, ro.stderr)

        # Refusal 5: parent traversal outside ReadOnlyDir(".")
        sub = d / "sub"
        sub.mkdir()
        rt = subprocess.run([str(binary), "export-pprof", "../inline_pair.hprof"], cwd=sub, capture_output=True)
        assert rt.returncode == 2 and not rt.stdout, (rt.returncode, rt.stderr)

    finally:
        if staged_tmp is not None:
            staged_tmp.unlink(missing_ok=True)

    print(f"PASS prof_export_pprof parity (inline_pair={len(exp1)}B, multi_event={len(exp2)}B) + 5 refusals")


if __name__ == "__main__":
    main()
