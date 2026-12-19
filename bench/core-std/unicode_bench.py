#!/usr/bin/env python3
"""Unicode benchmark and conformance preflight for the core-std kit.

Commands (KIT is a core-std kit directory holding `core-std-hirsel` and `core-std-sota`):

    unicode_bench.py kit KIT                    write unicode/ and paired/ fixtures into KIT
    unicode_bench.py check KIT [--only ID...]   run every case once, untimed, against the oracle
    unicode_bench.py sweep KIT [--shard I/N]    exhaustive UTF-8 sweep through the Hirsel arm
    unicode_bench.py measure KIT --out DIR      gated timing of Hirsel-only cases (raw samples kept)
    unicode_bench.py paired KIT --out DIR       frozen control vs Hirsel on paired fixtures
    unicode_bench.py compare BEFORE AFTER --out DIR   matched Hirsel before/after, interleaved
    unicode_bench.py negative KIT               prove the harness refuses wrong, missing and incomplete rows

Timings and conformance are separate: `check` and `sweep` never time anything, and `measure`
refuses a case whose timed run disagrees with the oracle on the very inputs it timed (sentinel
mutations included). The oracle is independent of the code under test: an RFC 3629 table decoder
with maximal-subpart repair written here, cross-checked against Python's codec, plus Python's
unicodedata (Unicode 15.0) for normalization and str.casefold for full case folding.

Each case calls one operation once per input of a fixture group per iteration and folds a record
(a, b, c) per call. Units: `call` reports ns per call (short and early-error inputs), `bytes`
reports examined bytes per ns (complete scans), `request` reports ns per request (consumers).
Examined bytes stop at the end of the first failure; a rejected input never counts its whole length.

Timed commands belong on an approved drained host only. On a hybrid CPU, pin the whole command to
one performance core (`taskset -c N`): perf counts each core type separately and refuses a sample
whose counter was not active for the whole region.
"""
import argparse
import hashlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path[:0] = [str(HERE), str(ROOT / "bench/structures")]

import unicode_corpora  # noqa: E402
import structures_bench  # noqa: E402

ARMS = {"hirsel": "core-std-hirsel", "sota": "core-std-sota"}
FOLD_INIT = 0xCBF29CE484222325
M64 = (1 << 64) - 1
NONE = M64
OPS = ("validate", "view", "owned", "lossy", "append", "compose", "nfc", "nfd", "fold", "json", "sse", "ws")
TEXT_OPS = ("lossy", "append", "compose", "nfc", "nfd", "fold", "json")
# Repair ops, all producing the same text: `lossy` returns an owned String, `append` repairs
# straight into reused capacity with string.append_utf8_lossy, and `compose` is the composed
# push(lossy(x)) path that `append` measured before it (kept so that series stays comparable).
# Kits built before `append` switched run the composed path under the name `append`: compare them
# with `compare --before-op compose=append`.
REPAIR_OPS = ("lossy", "append", "compose")
SHORT = {"v-ident", "e-first", "e-lanes", "e-dense", "e-short", "f-words"} | {f"v-{c}-32" for c in unicode_corpora.CLASSES}
CONSUMER = {"json", "sse", "ws"}


def _cases():
    """Every Hirsel-only case: (id, op, group, sentinel, unit, budget bytes per sample)."""
    rows = []
    valid = [f"v-{c}-{s}" for c in unicode_corpora.CLASSES for s in ("32", "1k", "64k", "1m")]
    errors = ["e-first", "e-middle", "e-last", "e-trunc", "e-every4096", "e-every64", "e-dense", "e-lanes",
              "e-mixed", "e-short", "e-unaligned"]
    for g in valid + ["v-ident", "source", "events"] + errors:
        rows.append(("validate", g))
    for g in [f"v-{c}-64k" for c in ("ascii", "latin", "cjk", "markup")] + ["v-ident", "source", "e-last"]:
        rows += [("view", g), ("owned", g)]
    for g in ["v-markup-64k", "v-cjk-64k", "v-ident", "source"] + errors:
        rows += [(op, g) for op in REPAIR_OPS]
    rows += [("nfc", "n-decomposed"), ("nfc", "n-composed"), ("nfc", "n-ascii"), ("nfd", "n-composed"),
             ("fold", "f-full"), ("fold", "f-words"), ("fold", "v-cyrillic-64k"), ("fold", "v-ascii-64k"),
             ("json", "json"), ("sse", "sse"), ("ws", "ws")]
    out = []
    for op, g in rows:
        unit = "request" if op in CONSUMER else "call" if g in SHORT else "bytes"
        sentinel = op not in CONSUMER and g != "f-words"
        out.append(dict(id=f"{op}:{g}", op=op, group=g, sentinel=sentinel, unit=unit))
    return out


CASES = _cases()

# A small fixed regression selection for the nightly kit build: every operation and the
# input shapes most likely to move (real source, CJK, short identifiers, lane edges, dense errors).
REGRESSION = ("validate:source", "validate:v-cjk-64k", "validate:v-ident", "validate:e-lanes",
              "validate:e-every64", "lossy:e-dense", "append:e-every64", "compose:e-every64", "lossy:e-mixed",
              "append:e-short", "owned:source", "view:v-ident",
              "nfc:n-decomposed", "fold:f-full", "fold:f-words", "json:json", "sse:sse", "ws:ws")


def regression():
    return [c for c in CASES if c["id"] in REGRESSION]


# Fixtures the frozen control's utf8-validate case can run unchanged: nonempty, ASCII slot zero
# (both arms overwrite it), any failure after byte zero. The control only folds a Boolean, so it
# gets no credit for offsets or output.
PAIRED = ("source", "events", "ascii-64k", "latin-64k", "cyrillic-64k", "cjk-64k", "emoji-64k", "markup-64k",
          "arabic-64k", "zwj-64k", "alternating-64k", "combining-64k", "cjk-1k", "markup-1k", "markup-1m",
          "e-middle", "e-last", "e-every4096")


# ---------------------------------------------------------------------------------------------
# Oracle: RFC 3629 tables (Unicode 16.0 table 3-7) and maximal-subpart repair (section 3.9).

def _second(lead):
    """(width, low, high) of a lead byte's second byte, or None for a byte that cannot start a scalar."""
    if lead < 0x80:
        return (1, 0, 0)
    if 0xC2 <= lead <= 0xDF:
        return (2, 0x80, 0xBF)
    if lead == 0xE0:
        return (3, 0xA0, 0xBF)
    if 0xE1 <= lead <= 0xEC or lead in (0xEE, 0xEF):
        return (3, 0x80, 0xBF)
    if lead == 0xED:
        return (3, 0x80, 0x9F)
    if lead == 0xF0:
        return (4, 0x90, 0xBF)
    if 0xF1 <= lead <= 0xF3:
        return (4, 0x80, 0xBF)
    if lead == 0xF4:
        return (4, 0x80, 0x8F)
    return None


def scalar_at(b, i):
    """('ok', width) | ('bad', maximal subpart length) | ('eof', bytes present) at offset i."""
    head = _second(b[i])
    if head is None:
        return ("bad", 1)
    width, lo, hi = head
    for d in range(1, width):
        if i + d >= len(b):
            return ("eof", d)
        x = b[i + d]
        if (d == 1 and not lo <= x <= hi) or (d > 1 and x & 0xC0 != 0x80):
            return ("bad", d)
    return ("ok", width)


_ASCII = bytes(range(128))


def first_error(b):
    """None when valid, else (valid_up_to, error_len or None) exactly as std.utf8.validate reports."""
    try:
        b.decode("utf-8")
        return None
    except UnicodeDecodeError as e:
        start = e.start
    i = len(b) - len(b.lstrip(_ASCII))
    # Independent re-scan of the prefix Python accepted, then classify the failure from tables.
    while i < start:
        kind, k = scalar_at(b, i)
        if kind != "ok":
            raise AssertionError(f"oracle disagreement before {start}: {kind} at {i}")
        i += k
    kind, k = scalar_at(b, start)
    if kind == "ok":
        raise AssertionError(f"oracle disagreement: tables accept offset {start}")
    return (start, k if kind == "bad" else None)


def repair(b):
    """UTF-8 of `b` with each maximal ill-formed subpart replaced by one U+FFFD."""
    out, i, n = bytearray(), 0, len(b)
    while i < n:
        err = first_error(b[i:])
        if err is None:
            out += b[i:]
            break
        at, k = err
        out += b[i:i + at] + "\ufffd".encode()
        if k is None:
            break
        i += at + k
    out = bytes(out)
    if out != b.decode("utf-8", "replace").encode():
        raise AssertionError("repair oracle disagrees with Python's codec")
    return out


def fold(h, x):
    return ((h ^ (x & M64)) * 0x100000001B3) & M64


def text_rec(out, n):
    m = len(out)
    return (0, 0, 0, n) if m == 0 else (m, out[m // 2], out[m - 1], n)


def sse_oracle(stream, max_bytes=4096):
    """WHATWG HTML 'Interpreting an event stream' over the whole stream at once."""
    seen, events = bytearray(), 0
    data, name, last_id, pending, changed = bytearray(), bytearray(), b"", b"", False
    i, n, first = 0, len(stream), True
    lines = []
    start = 0
    while i < n:
        c = stream[i]
        if c in (0x0A, 0x0D):
            lines.append(stream[start:i])
            i += 2 if c == 0x0D and i + 1 < n and stream[i + 1] == 0x0A else 1
            start = i
        else:
            i += 1
    for line in lines:  # an unterminated final line is discarded at EOF
        if first:
            first = False
            if line.startswith(b"\xef\xbb\xbf"):
                line = line[3:]
        if not line:
            if changed:
                last_id, changed = pending, False
            if data:
                seen += (bytes(name) or b"message") + b"|" + bytes(data[:-1]) + b"|" + last_id + b"\n"
                events += 1
            data, name = bytearray(), bytearray()
            continue
        field, colon, value = line.partition(b":")
        if colon and value.startswith(b" "):
            value = value[1:]
        if field == b"data":
            data += repair(value) + b"\n"
        elif field == b"event":
            name = bytearray(repair(value))
        elif field == b"id" and b"\x00" not in value:
            pending, changed = repair(value), True
        if len(data) > max_bytes:
            raise AssertionError("SSE fixture exceeds the decoder bound")
    m = len(seen)
    rec = (0, events << 8, 0, n) if m == 0 else (m, seen[m // 2] ^ (events << 8), seen[m - 1], n)
    return rec, bytes(seen)


def ws_oracle(stream):
    """RFC 6455 server side: unmask, assemble fragmented text, fail fast (1007) on invalid UTF-8."""
    seen, texts, pings, code, i, msg = bytearray(), 0, 0, 0, 0, None
    while i < len(stream) and code == 0:
        b0, b1 = stream[i], stream[i + 1]
        fin, opcode, length, i = b0 & 0x80, b0 & 0x0F, b1 & 0x7F, i + 2
        if length == 126:
            length, i = int.from_bytes(stream[i:i + 2], "big"), i + 2
        elif length == 127:
            length, i = int.from_bytes(stream[i:i + 8], "big"), i + 8
        mask, i = stream[i:i + 4], i + 4
        payload = bytes(x ^ mask[k % 4] for k, x in enumerate(stream[i:i + length]))
        i += length
        if opcode == 9:
            pings += 1
            continue
        msg = payload if opcode == 1 else msg + payload
        err = first_error(msg)
        if err is not None and (err[1] is not None or fin):
            code = 1007
            break
        if fin:
            seen += msg + b"\n"
            texts += 1
    m = len(seen)
    mid = 0 if m == 0 else seen[m // 2]
    return (m, mid ^ (texts << 8) ^ (pings << 32), code, len(stream)), bytes(seen)


def json_oracle(doc):
    n = len(doc)
    try:
        text = doc.decode("utf-8")
    except UnicodeDecodeError:
        return (2, 0, 0, n), b""
    items = json.loads(text)
    try:
        out = "".join(s + "\n" for s in items).encode("utf-8")
    except UnicodeEncodeError:  # an unpaired surrogate escape: no UTF-8 string carries it
        return (1, 0, 0, n), b""
    a, b, c, _ = text_rec(out, n)
    return (a, b, c ^ (len(items) << 8), n), out


def expect(op, x):
    """(record, produced bytes or None) for one call of `op` on input `x`."""
    n = len(x)
    if op == "validate":
        err = first_error(x)
        if err is None:
            return (0, n, 0, n), None
        at, k = err
        return ((1, at, k, at + k) if k is not None else (1, at, NONE, n)), None
    if op in ("view", "owned"):
        return ((0, n, 0, n) if first_error(x) is None else (1, 0, 0, n)), None
    if op in REPAIR_OPS:
        out = repair(x)
        return text_rec(out, n), out
    if op == "json":
        return json_oracle(x)
    if op == "sse":
        return sse_oracle(x)
    if op == "ws":
        return ws_oracle(x)
    text = x.decode("utf-8")
    out = (unicodedata.normalize(op.upper(), text) if op in ("nfc", "nfd") else text.casefold()).encode()
    return text_rec(out, n), out


# Hand-derived full case folds (CaseFolding.txt status C and F); folding is not lowercasing.
FOLD_EXACT = {
    "Straße": b"strasse", "ẞ": b"ss", "İstanbul": b"i\xcc\x87stanbul", "ΣΑΣ": b"\xcf\x83\xce\xb1\xcf\x83",
    "σας": b"\xcf\x83\xce\xb1\xcf\x83", "ﬁle": b"file", "ŉ": b"\xca\xbcn", "ᾼ": b"\xce\xb1\xce\xb9",
    "\U00010400\U00010401": b"\xf0\x90\x90\xa8\xf0\x90\x90\xa9", "Ꭰ": "Ꭰ".encode(), "ꭰ": "Ꭰ".encode(),
}


def check_fold_table():
    for word, want in FOLD_EXACT.items():
        if word.casefold().encode() != want:
            raise AssertionError(f"casefold oracle disagrees with the hand-derived fold of {word!r}")
    if "ΣΑΣ".lower() == "ΣΑΣ".casefold():
        raise AssertionError("final sigma: lowercasing must differ from folding")


# ---------------------------------------------------------------------------------------------
# Fixtures.

def group_inputs(kit, group):
    d = Path(kit) / "unicode" / group
    names = (d / "list.txt").read_text().split()
    return [(d / name).read_bytes() for name in names]


def sentinel(x, i):
    return bytes([0x61 + (i & 1)]) + x[1:] if x else x


_EXPECTED = {}


def expected(kit, case, iters):
    key = (str(kit), case["id"], case["op"], case["group"], case["sentinel"], iters)
    if key not in _EXPECTED:
        _EXPECTED[key] = _expected(kit, case, iters)
    return _EXPECTED[key]


def _expected(kit, case, iters):
    """Oracle RESULT (bytes, checksum, extra) and per-input dump rows for the final iteration."""
    inputs = group_inputs(kit, case["group"])
    parities = (0, 1) if case["sentinel"] and iters > 1 else ((iters - 1) & 1,) if case["sentinel"] else (0,)
    per = {}
    for p in parities:
        f, examined, rows = FOLD_INIT, 0, []
        for x in inputs:
            rec, out = expect(case["op"], sentinel(x, p) if case["sentinel"] else x)
            for v in rec[:3]:
                f = fold(f, v)
            examined += rec[3]
            digest = int.from_bytes(hashlib.sha256(out).digest()[:8], "little") if out is not None else 0
            rows.append((*rec, digest))
        per[p] = (f, examined, rows)
    h, total = FOLD_INIT, 0
    for i in range(iters):
        f, examined, _ = per[i & 1 if case["sentinel"] else 0]
        h, total = fold(h, f), total + examined
    final = per[(iters - 1) & 1 if case["sentinel"] else 0][2]
    return (total, h, len(inputs)), final


def paired_dir(kit, name):
    return Path(kit) / "paired" / name


def compatible(data):
    """Whether the frozen control can run `data`: nonempty with an ASCII byte in slot zero."""
    return len(data) > 0 and data[0] < 0x80


def write(kit):
    kit = Path(kit)
    shutil.rmtree(kit / "unicode", ignore_errors=True)
    shutil.rmtree(kit / "paired", ignore_errors=True)
    lengths = unicode_corpora.write(kit)
    if not (kit / structures_bench.FILL).exists():
        (kit / structures_bench.FILL).write_bytes(bytes(4096))
    for name in PAIRED:
        data = unicode_corpora.paired_fixture(name)
        if not compatible(data):
            raise ValueError(f"paired fixture {name} is incompatible with the frozen control")
        d = paired_dir(kit, name)
        d.mkdir(parents=True)
        (d / "mixed.txt").write_bytes(data)
        (d / structures_bench.FILL).write_bytes(bytes(4096))
    digest = hashlib.sha256()
    for p in sorted((kit / "unicode").rglob("*")) + sorted((kit / "paired").rglob("mixed.txt")):
        if p.is_file():
            digest.update(str(p.relative_to(kit)).encode() + b"\0" + p.read_bytes())
    (kit / "unicode" / "fixtures.json").write_text(json.dumps(
        dict(sha256=digest.hexdigest(), lengths=lengths, source_revision=_revision()), indent=1))
    return lengths


def _revision():
    try:
        return subprocess.run(["git", "-C", ROOT, "rev-parse", "HEAD"], capture_output=True, text=True,
                              check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return None


# ---------------------------------------------------------------------------------------------
# Running and refusing rows.

def argv(kit, case, iters, gate, dump=False):
    name = f"u:{case.get('wire_op', case['op'])}:{case['group']}:{1 if case['sentinel'] else 0}"
    return [Path(kit) / ARMS["hirsel"], name, iters, gate, *(["dump"] if dump else [])]


def parse_dump(stdout):
    rows = [line.split()[1] if len(line.split()) > 1 else "" for line in stdout.splitlines()
            if line.startswith("DUMP")]
    if len(rows) != 1:
        raise ValueError(f"expected one DUMP line, got {len(rows)}")
    return [tuple(int(v) for v in line.split()) for line in bytes.fromhex(rows[0]).decode().splitlines()]


def refuse(case, iters, got, want, regions, ns, dump=None, final=None):
    """None when a run matches the oracle exactly, else the reason it does not."""
    if regions != 1:
        return f"timed {regions} regions, expected exactly one"
    if ns <= 0:
        return f"timed region is not positive ({ns} ns)"
    if got is None or len(got) != 4:
        return f"RESULT {got} is not <iters> <bytes> <checksum> <extra>"
    if got[0] != iters:
        return f"ran {got[0]} iterations, configured {iters}"
    if got[3] != want[2]:
        return f"called {got[3]} inputs per iteration, fixture has {want[2]}"
    if got[3] == 0 or got[1] == 0:
        return "zero-body row"
    if got[1] != want[0]:
        return f"examined {got[1]} bytes, oracle {want[0]}"
    if got[2] != want[1]:
        return f"checksum {got[2]:#x} differs from oracle {want[1]:#x}"
    if dump is not None:
        if len(dump) != len(final):
            return f"dump has {len(dump)} rows, fixture has {len(final)}"
        for k, (g, w) in enumerate(zip(dump, final)):
            if tuple(g) != tuple(w):
                return f"input {k}: got {g}, oracle {w}"
    return None


def run_case(kit, case, iters, gate_dir=None, dump=True):
    out = subprocess.run([str(a) for a in argv(kit, case, iters, structures_bench.FILL, dump)], cwd=kit,
                         capture_output=True, text=True)
    if out.returncode:
        raise RuntimeError(f"exit {out.returncode}: {out.stderr[-1500:]}")
    regions = [int(line.split()[1]) for line in out.stdout.splitlines() if line.startswith("DONE ")]
    got = structures_bench.last(out.stdout, "RESULT")
    return got, len(regions), sum(regions), parse_dump(out.stdout) if dump else None


def selected(only, pool):
    ids = [c["id"] for c in pool]
    if only is None:
        return pool
    unknown = [x for x in only if x not in ids]
    dup = sorted({x for x in only if only.count(x) > 1})
    if not only or unknown or dup:
        raise ValueError(f"--only needs known, distinct case ids; unknown {unknown}, duplicate {dup}")
    return [c for c in pool if c["id"] in only]


def check(kit, cases, iters=2):
    """Run each case untimed against the oracle; [(id, reason)] for every invalid row."""
    check_fold_table()
    bad = []
    for case in cases:
        try:
            want, final = expected(kit, case, iters)
            got, regions, ns, dump = run_case(kit, case, iters)
            reason = refuse(case, iters, got, want, regions, ns, dump, final)
        except (RuntimeError, OSError, ValueError, AssertionError, IndexError) as error:
            reason = " ".join(str(error).split())[-400:] or "failed"
        print(("ok   " if reason is None else "DIFF ") + case["id"] + ("" if reason is None else f" {reason}"),
              flush=True)
        if reason is not None:
            bad.append((case["id"], reason))
    print(f"unicode check: executed {len(cases)} case(s), {len(bad)} invalid", flush=True)
    return bad


# ---------------------------------------------------------------------------------------------
# Exhaustive sweep (conformance, untimed).

SWEEP_BOUNDARY = (0x00, 0x7F, 0x80, 0x8F, 0x90, 0x9F, 0xA0, 0xBF, 0xC0, 0xC1, 0xC2, 0xDF, 0xE0, 0xE1, 0xEC,
                  0xED, 0xEE, 0xEF, 0xF0, 0xF1, 0xF3, 0xF4, 0xF5, 0xFE, 0xFF)


SWEEP_LENGTHS = (1, 2, 3, 4)
SWEEP_PLACES = {0: "standalone", 1: "straddling a 64-byte block", 2: "ending a 128-byte buffer"}


def sweep_layout(length, place):
    if place == 0:
        return 0, 0
    return (63, 64) if place == 1 else (128 - length, 0)


def sweep_bucket(job):
    """Oracle fold of one leading-byte bucket of the sweep, in the Hirsel arm's input order."""
    op, length, place, lead = job
    prefix, suffix = sweep_layout(length, place)
    radix = 25 if length == 4 else 256
    alphabet = SWEEP_BOUNDARY if length == 4 else range(256)
    per = radix ** (length - 1)
    head, tail = b"a" * prefix, b"a" * suffix
    f, examined = FOLD_INIT, 0
    for rest in range(per):
        v, digits = lead * per + rest, []
        for _ in range(length):
            digits.append(alphabet[v % radix])
            v //= radix
        x = head + bytes(reversed(digits)) + tail
        if op == "validate":
            err = first_error(x)
            rec = (0, len(x), 0, len(x)) if err is None else (
                (1, err[0], err[1], err[0] + err[1]) if err[1] is not None else (1, err[0], NONE, len(x)))
            for value in rec[:3]:
                f = fold(f, value)
            examined += rec[3]
        else:
            out = x.decode("utf-8", "replace").encode()
            f = fold(f, len(out))
            for k in range(0, len(out), 8):
                f = fold(f, int.from_bytes(out[k:k + 8], "little"))
            examined += len(x)
    return lead, f, examined


def sweep(kit, ops, shard, shards, procs):
    """Exhaustive conformance: 16,843,008 inputs of length 1-3 plus 390,625 four-byte inputs over
    the 25 boundary bytes, each in three placements, compared bucket by bucket with the oracle."""
    import multiprocessing
    check_fold_table()
    runs = [(op, n, place) for op in ops for n in SWEEP_LENGTHS for place in SWEEP_PLACES]
    runs = runs[shard::shards]
    bad, inputs = [], 0
    with multiprocessing.Pool(procs) as pool:
        for op, n, place in runs:
            radix = 25 if n == 4 else 256
            pending = pool.map_async(sweep_bucket, [(op, n, place, lead) for lead in range(radix)])
            out = subprocess.run([str(Path(kit) / ARMS["hirsel"]), f"u:sweep:{op}:{n}:{place}", "1",
                                  structures_bench.FILL, "dump"], cwd=kit, capture_output=True, text=True)
            label = f"{op} length {n} {SWEEP_PLACES[place]}"
            want = pending.get()
            if out.returncode:
                bad.append((label, f"exit {out.returncode}: {out.stderr[-400:]}"))
                print("DIFF", label, bad[-1][1], flush=True)
                continue
            got = parse_dump(out.stdout)
            result = structures_bench.last(out.stdout, "RESULT")
            h = FOLD_INIT
            for _, f, _ in want:
                h = fold(h, f)
            count = radix ** n
            reason = None
            if [tuple(r) for r in got] != [(lead, f) for lead, f, _ in want]:
                leads = [w[0] for g, w in zip(got, want) if tuple(g) != (w[0], w[1])]
                reason = f"buckets differ for leading byte(s) {leads[:8]} (rows {len(got)}/{len(want)})"
            elif result != [1, sum(e for *_, e in want), h, count]:
                reason = f"RESULT {result} differs from oracle"
            inputs += count
            print(("ok   " if reason is None else "DIFF ") + f"{label}: {count} inputs" +
                  ("" if reason is None else f" {reason}"), flush=True)
            if reason:
                bad.append((label, reason))
    print(f"unicode sweep: executed {len(runs)} run(s), {inputs} inputs, {len(bad)} invalid", flush=True)
    return bad


# ---------------------------------------------------------------------------------------------
# Timing.

def host_identity():
    cpu = {}
    try:
        for line in subprocess.run(["lscpu"], capture_output=True, text=True).stdout.splitlines():
            key, _, value = line.partition(":")
            if key.strip() in ("Model name", "Architecture", "Flags"):
                cpu[key.strip()] = value.strip()
    except OSError:
        pass
    flags = set(cpu.get("Flags", "").split())
    return dict(host=platform.node(), arch=platform.machine(), cpu=cpu.get("Model name"),
                features=sorted(flags & {"sse4_2", "avx", "avx2", "bmi2", "avx512f", "avx512bw", "avx512vl",
                                         "asimd", "sve", "sve2"}),
                kernel=platform.release(), affinity=sorted(os.sched_getaffinity(0)))


def kit_identity(kit):
    kit = Path(kit)
    ident = dict(hirsel_sha256=hashlib.sha256((kit / ARMS["hirsel"]).read_bytes()).hexdigest(),
                 backend="llvm --release", fixtures=json.loads((kit / "unicode/fixtures.json").read_text()))
    if (kit / "revision").exists():
        ident["revision"] = (kit / "revision").read_text().strip()
    return ident


def calibrate(kit, case, work, target_ns):
    iters = 1
    while True:
        row = structures_bench.gated(Path(kit), argv(kit, case, iters, "gate"), None, work)
        if row["op_ns"] >= target_ns / 8 or iters >= 1 << 22:
            return max(1, int(iters * target_ns / max(row["op_ns"], 1)))
        iters *= 8


def time_case(kit, case, iters, perf, work):
    """One gated sample of `case`, refused unless it matches the oracle on its timed inputs."""
    row = structures_bench.gated(Path(kit), argv(kit, case, iters, "gate"), perf, work,
                                 count_cycles=bool(perf))
    want, _ = expected(kit, case, iters)
    reason = refuse(case, iters, row["result"], want, row["regions"], row["op_ns"])
    if reason:
        raise RuntimeError(reason)
    return row


def summarize(case, iters, rows):
    ns = [r["op_ns"] for r in rows]
    calls, examined = rows[0]["result"][3] * iters, rows[0]["result"][1]
    med = statistics.median(ns)
    s = dict(iters=iters, calls=calls, examined_bytes=examined, samples_ns=ns, median_ns=med,
             ns_per_call=med / calls)
    if case["unit"] == "bytes":
        s["gb_per_s"] = examined / med
    for key in ("instructions", "cycles"):
        if all(key in r for r in rows):
            s[key + "_per_call"] = statistics.median(r[key] for r in rows) / calls
    return s


def measure(kit, out, cases, samples, perf, target_ms):
    kit, out = Path(kit), Path(out)
    run_kit = out / "kit"
    if not run_kit.exists():
        shutil.copytree(kit, run_kit, symlinks=True, ignore=shutil.ignore_patterns("gate"))
    results = dict(host=host_identity(), kit=kit_identity(run_kit), samples=samples, rows={})
    for case in cases:
        work = out / "work" / case["id"].replace(":", "_")
        try:
            iters = calibrate(run_kit, case, work, target_ms * 1e6)
            rows = [time_case(run_kit, case, iters, perf, work) for _ in range(samples)]
            results["rows"][case["id"]] = dict(outcome="ok", unit=case["unit"], **summarize(case, iters, rows))
        except (RuntimeError, OSError, ValueError, AssertionError, IndexError) as error:
            results["rows"][case["id"]] = dict(outcome="invalid", reason=" ".join(str(error).split())[-400:])
        r = results["rows"][case["id"]]
        print(case["id"], json.dumps({k: v for k, v in r.items() if k != "samples_ns"}), flush=True)
    missing = [c["id"] for c in cases if results["rows"].get(c["id"], {}).get("outcome") != "ok"]
    results["incomplete"] = missing
    return results


def paired(kit, out, names, samples, perf, iters_by_size):
    """Frozen control vs Hirsel on the paired fixtures. Both arms run the existing utf8-validate
    case unchanged in an isolated fixture directory; only the Boolean fold is compared."""
    kit, out = Path(kit).resolve(), Path(out)
    rows = {}
    for name in names:
        fixture = paired_dir(kit, name)
        data = (fixture / "mixed.txt").read_bytes()
        try:
            if not compatible(data):
                raise ValueError("incompatible with the frozen control")
            iters = iters_by_size(len(data))
            want_h, want_bytes = FOLD_INIT, 0
            ok = [first_error(sentinel(data, p)) is None for p in (0, 1)]
            for i in range(iters):
                want_h, want_bytes = fold(want_h, int(ok[i & 1])), want_bytes + len(data)
            pairs = []
            for _ in range(samples):
                got = {}
                for arm in ARMS:
                    work = out / "work" / name / arm
                    gate = "gate" if arm == "hirsel" else str(fixture / "gate")
                    got[arm] = structures_bench.gated(fixture, [kit / ARMS[arm], "utf8-validate", iters, gate],
                                                      perf, work, count_cycles=bool(perf))
                    r = got[arm]
                    if r["regions"] != 1 or r["op_ns"] <= 0 or r["result"][:3] != [iters, want_bytes, want_h]:
                        raise RuntimeError(f"{arm} result {r['result']} differs from oracle "
                                           f"{[iters, want_bytes, want_h]} or bad region")
                pairs.append(got)
            h = statistics.median(p["hirsel"]["op_ns"] for p in pairs)
            s = statistics.median(p["sota"]["op_ns"] for p in pairs)
            ratios = sorted(p["hirsel"]["op_ns"] / p["sota"]["op_ns"] for p in pairs)
            rows[name] = dict(outcome="ok", bytes=len(data), iters=iters, valid=ok[0], hirsel_ns=h, sota_ns=s,
                              wall=h / s, ratio_min=ratios[0], ratio_max=ratios[-1],
                              hirsel_gb_per_s=want_bytes / h, sota_gb_per_s=want_bytes / s,
                              samples=[{a: p[a]["op_ns"] for a in ARMS} for p in pairs])
        except (RuntimeError, OSError, ValueError, AssertionError, IndexError) as error:
            rows[name] = dict(outcome="invalid", reason=" ".join(str(error).split())[-400:])
        print("paired", name, json.dumps({k: v for k, v in rows[name].items() if k != "samples"}), flush=True)
    return dict(host=host_identity(), kit=kit_identity(kit), rows=rows,
                incomplete=[n for n in names if rows[n]["outcome"] != "ok"])


def compare(before, after, out, cases, samples, perf, target_ms, before_op=None):
    """Matched Hirsel before/after: same iters, alternating arms per sample. `before_op` maps an
    op name to the name the before kit runs it under (same oracle output, checked on both arms)."""
    out = Path(out)
    before_op = before_op or {}
    rows = {}
    for case in cases:
        try:
            work = out / "work" / case["id"].replace(":", "_")
            arms = {"before": (before, dict(case, wire_op=before_op.get(case["op"], case["op"]))),
                    "after": (after, case)}
            iters = calibrate(before, arms["before"][1], work / "cal", target_ms * 1e6)
            pairs = []
            for k in range(samples):
                order = ("before", "after") if k % 2 == 0 else ("after", "before")
                got = {arm: time_case(arms[arm][0], arms[arm][1], iters, perf, work / arm) for arm in order}
                pairs.append(got)
            ratios = sorted(p["after"]["op_ns"] / p["before"]["op_ns"] for p in pairs)
            rows[case["id"]] = dict(outcome="ok", iters=iters, before_op=arms["before"][1]["wire_op"],
                                    ratio_median=statistics.median(ratios),
                                    ratio_min=ratios[0], ratio_max=ratios[-1],
                                    samples=[{a: p[a]["op_ns"] for a in p} for p in pairs])
        except (RuntimeError, OSError, ValueError, AssertionError, IndexError) as error:
            rows[case["id"]] = dict(outcome="invalid", reason=" ".join(str(error).split())[-400:])
        print("compare", case["id"], json.dumps({k: v for k, v in rows[case["id"]].items() if k != "samples"}),
              flush=True)
    return dict(host=host_identity(), before=kit_identity(before), after=kit_identity(after), rows=rows,
                incomplete=[c["id"] for c in cases if rows[c["id"]]["outcome"] != "ok"])


# ---------------------------------------------------------------------------------------------
# Negative checks: the harness must refuse each of these against a real built kit.

def negative(kit):
    """[(probe, refused reason or None)]: every probe must be refused."""
    kit = Path(kit)
    probes = []
    lossy = next(c for c in CASES if c["id"] == "lossy:e-dense")
    val = next(c for c in CASES if c["id"] == "validate:e-lanes")
    want_l, final_l = expected(kit, lossy, 2)
    got_l, regions_l, ns_l, dump_l = run_case(kit, lossy, 2)
    want_v, final_v = expected(kit, val, 2)
    got_v, regions_v, ns_v, dump_v = run_case(kit, val, 2)
    baseline = [refuse(lossy, 2, got_l, want_l, regions_l, ns_l, dump_l, final_l),
                refuse(val, 2, got_v, want_v, regions_v, ns_v, dump_v, final_v)]
    if any(baseline):
        raise RuntimeError(f"the unmodified rows must pass before negatives mean anything: {baseline}")
    # Same-length wrong output: flip the digest of one repaired text, length unchanged.
    wrong = [list(r) for r in dump_l]
    wrong[1][4] ^= 1
    probes.append(("same-length wrong repaired bytes", refuse(lossy, 2, got_l, want_l, regions_l, ns_l, wrong, final_l)))
    # Wrong error offset, then wrong error length, on a real lane-edge row.
    k = next(i for i, r in enumerate(dump_v) if r[0] == 1)
    for field, label in ((1, "wrong error offset"), (2, "wrong error length")):
        wrong = [list(r) for r in dump_v]
        wrong[k][field] += 1
        probes.append((label, refuse(val, 2, got_v, want_v, regions_v, ns_v, wrong, final_v)))
    probes.append(("missing dump row", refuse(val, 2, got_v, want_v, regions_v, ns_v, dump_v[:-1], final_v)))
    probes.append(("duplicate dump row", refuse(val, 2, got_v, want_v, regions_v, ns_v, dump_v + dump_v[-1:], final_v)))
    probes.append(("wrong checksum", refuse(val, 2, [got_v[0], got_v[1], got_v[2] ^ 1, got_v[3]], want_v, regions_v,
                                            ns_v, dump_v, final_v)))
    probes.append(("whole buffer credited for an early error",
                   refuse(val, 2, [got_v[0], 2 * sum(len(x) for x in group_inputs(kit, "e-lanes")), got_v[2], got_v[3]],
                          want_v, regions_v, ns_v, dump_v, final_v)))
    probes.append(("zero-body row", refuse(val, 2, [2, 0, got_v[2], 0], want_v, 1, ns_v)))
    probes.append(("no timed region", refuse(val, 2, got_v, want_v, 0, 0, dump_v, final_v)))
    probes.append(("two timed regions", refuse(val, 2, got_v, want_v, 2, ns_v, dump_v, final_v)))
    probes.append(("wrong iteration count", refuse(val, 3, got_v, expected(kit, val, 3)[0], regions_v, ns_v)))
    probes.append(("missing RESULT", refuse(val, 2, None, want_v, regions_v, ns_v)))
    # A real run of the binary on a different fixture than the oracle expects (wrong answer).
    other = dict(val, group="e-dense")
    got_o, regions_o, ns_o, dump_o = run_case(kit, other, 2)
    probes.append(("real run on a different fixture", refuse(val, 2, got_o, want_v, regions_o, ns_o, dump_o, final_v)))
    # A real run whose timed inputs skip the sentinel mutation the oracle replays.
    got_s, regions_s, ns_s, dump_s = run_case(kit, dict(lossy, sentinel=False), 2)
    probes.append(("real run with unchecked sentinel mutation",
                   refuse(lossy, 2, got_s, want_l, regions_s, ns_s, dump_s, final_l)))
    # Incomplete selections and incompatible control fixtures.
    try:
        selected(["validate:source", "validate:source"], CASES)
        probes.append(("duplicate --only row", None))
    except ValueError as e:
        probes.append(("duplicate --only row", str(e)))
    try:
        selected(["validate:nope"], CASES)
        probes.append(("unknown --only row", None))
    except ValueError as e:
        probes.append(("unknown --only row", str(e)))
    probes.append(("empty input for the control", None if compatible(b"") else "incompatible: empty"))
    probes.append(("first-byte fault for the control", None if compatible(b"\xff abc") else "incompatible: slot zero"))
    try:
        subprocess.run([str(kit / ARMS["hirsel"]), "u:validate:no-such-group:1", "1", structures_bench.FILL],
                       cwd=kit, capture_output=True, text=True, check=True)
        probes.append(("missing fixture group", None))
    except subprocess.CalledProcessError as e:
        probes.append(("missing fixture group", f"exit {e.returncode}"))
    return probes


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("kit")
    p.add_argument("kit", type=Path)
    for name in ("check", "measure"):
        p = sub.add_parser(name)
        p.add_argument("kit", type=Path)
        p.add_argument("--only", nargs="*")
        p.add_argument("--regression", action="store_true", help="the fixed regression selection")
        if name == "measure":
            p.add_argument("--out", type=Path, required=True)
            p.add_argument("--samples", type=int, default=5)
            p.add_argument("--perf")
            p.add_argument("--target-ms", type=float, default=100)
    p = sub.add_parser("sweep")
    p.add_argument("kit", type=Path)
    p.add_argument("--shard", default="0/1", help="I/N: run every Nth (op, length, placement) from I")
    p.add_argument("--ops", nargs="+", default=["validate", "lossy", "append"],
                   choices=["validate", "lossy", "append"])
    p.add_argument("--procs", type=int, default=min(16, os.cpu_count() or 1))
    p = sub.add_parser("paired")
    p.add_argument("kit", type=Path)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--samples", type=int, default=5)
    p.add_argument("--perf")
    p.add_argument("--only", nargs="*")
    p = sub.add_parser("compare")
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--samples", type=int, default=6)
    p.add_argument("--perf")
    p.add_argument("--only", nargs="*")
    p.add_argument("--regression", action="store_true")
    p.add_argument("--target-ms", type=float, default=100)
    p.add_argument("--before-op", nargs="*", default=[], metavar="OP=OLD",
                   help="run OP under the name OLD on the before kit, e.g. compose=append for kits "
                        "built before `append` called string.append_utf8_lossy")
    p = sub.add_parser("negative")
    p.add_argument("kit", type=Path)
    args = parser.parse_args()
    for key in ("kit", "before", "after", "out"):
        if getattr(args, key, None) is not None:
            setattr(args, key, getattr(args, key).resolve())
    pool = regression() if getattr(args, "regression", False) else CASES
    try:
        cases = selected(getattr(args, "only", None), pool)
    except ValueError as error:
        parser.error(str(error))
    if args.command == "kit":
        lengths = write(args.kit)
        print(json.dumps({g: [len(v), sum(v)] for g, v in lengths.items()}))
        return 0
    if args.command == "check":
        return 1 if check(args.kit, cases) else 0
    if args.command == "sweep":
        shard, shards = (int(v) for v in args.shard.split("/"))
        return 1 if sweep(args.kit, args.ops, shard, shards, args.procs) else 0
    if args.command == "measure":
        args.out.mkdir(parents=True, exist_ok=True)
        res = measure(args.kit, args.out, cases, args.samples, args.perf, args.target_ms)
        (args.out / "unicode.json").write_text(json.dumps(res, indent=1))
        print(f"unicode measure: executed {len(cases)} case(s), {len(res['incomplete'])} incomplete or invalid:"
              f" {res['incomplete']}")
        return 1 if res["incomplete"] else 0
    if args.command == "paired":
        names = PAIRED if args.only is None else [n for n in PAIRED if n in args.only]
        if args.only is not None and (not names or len(names) != len(args.only)):
            parser.error(f"--only needs known paired fixtures: {PAIRED}")
        args.out.mkdir(parents=True, exist_ok=True)
        res = paired(args.kit, args.out, names, args.samples, args.perf,
                     lambda n: max(4, min(20000, (32 << 20) // n)))
        (args.out / "paired.json").write_text(json.dumps(res, indent=1))
        print(f"unicode paired: executed {len(names)} fixture(s), {len(res['incomplete'])} incomplete or invalid:"
              f" {res['incomplete']}")
        return 1 if res["incomplete"] else 0
    if args.command == "compare":
        args.out.mkdir(parents=True, exist_ok=True)
        before_op = dict(v.split("=", 1) for v in args.before_op)
        if not set(before_op) <= set(OPS) or not set(before_op.values()) <= set(OPS):
            parser.error(f"--before-op: unknown op in {args.before_op}")
        res = compare(args.before, args.after, args.out, cases, args.samples, args.perf, args.target_ms, before_op)
        (args.out / "compare.json").write_text(json.dumps(res, indent=1))
        return 1 if res["incomplete"] else 0
    if args.command == "negative":
        probes = negative(args.kit)
        for probe, reason in probes:
            print(("refused  " if reason else "ACCEPTED ") + probe + (f": {reason}" if reason else ""))
        accepted = [p for p, r in probes if not r]
        print(f"unicode negative: {len(probes)} probe(s), {len(accepted)} wrongly accepted")
        return 1 if accepted else 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
