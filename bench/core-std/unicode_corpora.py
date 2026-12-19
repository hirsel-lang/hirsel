"""Deterministic Unicode fixtures for bench/core-std/unicode_bench.py.

Every group is a directory `unicode/<group>/` with `list.txt` (one file name per line, in call
order) and the files themselves. The Hirsel arm loads a group into one buffer and calls the
operation once per file, so per-call setup and tails count and slices start at varied alignments.

Workload shapes follow the rogue-unit UTF-8 benchmark input classes
(github.com/anonrig/rogue-unit @ 6fb1d584, MIT OR Apache-2.0) and simdutf's multilingual plain
text and markup dataset approach (github.com/simdutf/simdutf @ 63c67795, MIT OR Apache-2.0). No
code or corpus is copied from either; text here is generated from code point pools, and the real
material is this checkout's own compiler sources. Invalid cases are derived from Unicode 16.0
chapter 3, table 3-7 and the U+FFFD substitution practice in section 3.9.

Only code points assigned by Unicode 15.0 appear, so Python's unicodedata (the independent oracle
in unicode_bench.py) and Hirsel's tables agree on normalization and folding.
"""
import functools
import json
from pathlib import Path

from corpora import Mix

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SIZES = (32, 1024, 65536, 1 << 20)
# Samples per size: short inputs vary offset and content; large inputs are one cut each.
SAMPLES = {32: 64, 1024: 16, 65536: 2, 1 << 20: 1}


def _pool(*ranges):
    return [chr(c) for lo, hi in ranges for c in range(lo, hi + 1)]


ASCII_WORDS = ("the of and to in is was for on that with as by at from fn let match pub type "
               "return while loop break value result option string list bytes").split()
LATIN = _pool((0xC0, 0xD6), (0xD8, 0xF6), (0xF8, 0x17F))
CYRILLIC = _pool((0x410, 0x44F))
GREEK = _pool((0x391, 0x3A1), (0x3A3, 0x3A9), (0x3B1, 0x3C9))
ARABIC = _pool((0x621, 0x63A), (0x641, 0x64A))
CJK = _pool((0x4E00, 0x9FA5))
HIRAGANA = _pool((0x3041, 0x3096))
EMOJI = _pool((0x1F600, 0x1F64F), (0x1F300, 0x1F3FA))
COMBINING = _pool((0x300, 0x36F))
# Emoji with VS16 and ZWJ sequences (family, technologist, rainbow flag, heart on fire).
ZWJ = ["\U0001F468\u200D\U0001F469\u200D\U0001F467", "\U0001F9D1\u200D\U0001F4BB",
       "\U0001F3F3\uFE0F\u200D\U0001F308", "\u2764\uFE0F\u200D\U0001F525", "\u2615\uFE0F",
       "\u263A\uFE0F", "\U0001F44B\U0001F3FD"]


def _words(r, pool, lo=2, hi=9):
    return "".join(pool[r.below(len(pool))] for _ in range(lo + r.below(hi - lo)))


def _stream(kind, seed, size):
    """At least `size` bytes of valid text of class `kind`, starting with an ASCII letter."""
    r = Mix(seed)
    parts, n = ["a"], 1
    scripts = (LATIN, CYRILLIC, GREEK, ARABIC, CJK, HIRAGANA, EMOJI)
    while n < size:
        if kind == "ascii":
            s = ASCII_WORDS[r.below(len(ASCII_WORDS))] + (" " if r.below(12) else "\n")
        elif kind == "latin":
            s = _words(r, [chr(c) for c in range(0x61, 0x7B)] * 3 + LATIN) + " "
        elif kind == "cyrillic":
            s = _words(r, CYRILLIC) + " "
        elif kind == "cjk":
            s = _words(r, CJK + HIRAGANA, 4, 20) + ("\u3002" if r.below(6) == 0 else "")
        elif kind == "emoji":
            s = _words(r, EMOJI, 1, 6) + " "
        elif kind == "arabic":
            s = _words(r, ARABIC) + " "
        elif kind == "combining":
            s = "".join(chr(0x61 + r.below(26)) + COMBINING[r.below(len(COMBINING))] * (1 + r.below(2))
                        for _ in range(1 + r.below(6))) + " "
        elif kind == "zwj":
            s = ZWJ[r.below(len(ZWJ))] + ("" if r.below(3) else " ")
        elif kind == "alternating":
            # Switch script on every scalar: worst case for run-based fast paths.
            s = "".join((pool := scripts[(n + i) % len(scripts)])[r.below(len(pool))] for i in range(8)) + "a"
        elif kind == "markup":
            body = _words(r, scripts[r.below(len(scripts))] + LATIN[:20])
            tag = ("p", "span", "li", "a", "td")[r.below(5)]
            s = f'<{tag} class="t{r.below(99)}" lang="x">{body}</{tag}>\n'
        else:
            raise ValueError(kind)
        parts.append(s)
        n += len(s.encode())
    return "".join(parts)


def cut(text, size, start=0):
    """UTF-8 bytes of `text` from scalar `start`, cut to at most `size` bytes at a scalar boundary."""
    b = text[start:].encode()[:size]
    while b:
        try:
            b.decode()
            return b
        except UnicodeDecodeError:
            b = b[:-1]
    return b


CLASSES = ("ascii", "latin", "cyrillic", "cjk", "emoji", "markup", "arabic", "combining", "zwj", "alternating")


@functools.cache
def valid_groups():
    """{group: [bytes]}: every class at every size, valid, cut at scalar boundaries."""
    groups = {}
    for ci, kind in enumerate(CLASSES):
        text = _stream(kind, 100 + ci, (1 << 20) + 4096)
        r = Mix(200 + ci)
        for size in SIZES:
            files = []
            for s in range(SAMPLES[size]):
                start = 0 if s == 0 else r.below(max(1, len(text) // 4))
                b = cut(text, size, start)
                if b[:1] < b"\x80":
                    files.append(b)
                else:  # keep an ASCII sentinel in slot zero
                    files.append(b"a" + cut(text, size - 1, start))
            groups[f"v-{kind}-{_size_name(size)}"] = files
    r = Mix(300)
    ident_pool = [chr(c) for c in range(0x61, 0x7B)] + ["_"] * 3 + [chr(c) for c in range(0x30, 0x3A)]
    idents = []
    for i in range(256):
        n = r.below(128)
        s = "x" + "".join(ident_pool[r.below(len(ident_pool))] for _ in range(n))
        if i % 5 == 0:
            s = s[: len(s) // 2] + LATIN[r.below(len(LATIN))] + s[len(s) // 2:]
        if i % 17 == 0:
            s = s[:4] + CJK[r.below(len(CJK))]
        idents.append(cut(s, 127))
    groups["v-ident"] = idents
    return groups


def _size_name(size):
    return {32: "32", 1024: "1k", 65536: "64k", 1 << 20: "1m"}[size]


@functools.cache
def source_files(root=ROOT):
    """Each compiler .hirsel module as its own input, in path order: [(relative path, bytes)]."""
    files = sorted((root / "compiler").rglob("*.hirsel"))
    if not files:
        raise RuntimeError(f"no compiler sources under {root}")
    return [(str(f.relative_to(root)), f.read_bytes()) for f in files]


def json_docs():
    """JSON documents (an array of strings each) and whether the JSON contract accepts them."""
    r = Mix(400)
    docs = []
    for i in range(64):
        items = []
        for _ in range(8 + r.below(24)):
            s = _stream(("latin", "cjk", "emoji", "zwj", "ascii")[r.below(5)], 500 + r.below(1 << 20), 40)[:20]
            items.append(s)
        # ensure_ascii=True writes every non-ASCII scalar as \\u escapes, supplementary ones as pairs.
        docs.append(json.dumps(items, ensure_ascii=bool(i % 2)).encode())
    docs.append(b'["\\ud83d\\ude00 pair", "\\u00e9", "\\uD834\\uDD1E"]')
    docs.append(b'["lone high \\ud83d end"]')
    docs.append(b'["lone low \\ude00 end"]')
    docs.append(b'["reversed \\ude00\\ud83d"]')
    docs.append(b'["raw bad \xff byte"]')
    docs.append(b'["raw truncated \xf0\x9f\x98"]')
    docs.append(b'["raw surrogate \xed\xa0\x80"]')
    return docs


def events(seed=600, count=400):
    """Line-oriented JSON events with multilingual messages."""
    r = Mix(seed)
    rows = []
    for i in range(count):
        kind = CLASSES[r.below(len(CLASSES))]
        msg = _stream(kind, 700 + i, 60)[:30]
        rows.append(json.dumps(dict(seq=i, level=("info", "warn", "error")[r.below(3)], msg=msg),
                               ensure_ascii=False))
    return ("\n".join(rows) + "\n").encode()


def _with_errors(base, every, bad):
    out = bytearray()
    for i in range(0, len(base), every):
        chunk = base[i:i + every]
        out += chunk[:-len(bad)] + bad if len(chunk) == every else chunk
    return bytes(out)


def invalid_groups(source):
    """{group: [bytes]}: strict-failure and repair inputs, slot zero always ASCII."""
    mixed = cut(_stream("markup", 800, 70000), 65536)
    src = source[:65536]
    groups = {
        "e-first": [b"a\xff" + mixed[2:], b"a\xc0\x80" + src[3:], b"a\x80" + src[2:]],
        "e-middle": [mixed[:32768] + b"\xff" + mixed[32769:], src[:32768] + b"\xed\xa0\x80" + src[32771:]],
        "e-last": [mixed[:-1] + b"\xff", src[:-2] + b"\xe2\x82"],
        "e-trunc": [mixed + b"\xf0\x9f\x98", src + b"\xe2\x82", b"a\xf0\x9f\x98"],
        "e-every4096": [_with_errors(mixed, 4096, b"\xff"), _with_errors(src, 4096, b"\x80")],
        "e-every64": [_with_errors(mixed, 64, b"\xff"), _with_errors(src, 64, b"\xc0")],
        "e-dense": [b"a" + b"\xff" * 1023, b"a" + b"\xff" * 2047,
                    b"a" + (b"\xe2\x82\x41\xed\xa0\x80\xf0\x9f\x98\xc3\xa9\x80") * 340],
    }
    # Block-transition errors: each kind placed so it starts or straddles a 16/32/64-lane edge,
    # inside longer ASCII so the vector path reaches it, at varied buffer offsets.
    lanes = []
    r = Mix(900)
    kinds = (b"\xff", b"\xc2\x41", b"\xe2\x82\x41", b"\xed\xa0\x80", b"\xf0\x9f\x98", b"\xf4\x90\x80\x80",
             b"\xe0\x80\x80", b"\xc1\xbf", b"\x80", b"\xf5\x80\x80\x80", b"\xc3\xa9\xc3")
    for edge in (8, 16, 31, 32, 63, 64, 128, 256, 4096):
        for delta in (-1, 0, 1):
            for k in kinds:
                pad = 1 + r.below(3)
                at = max(1, edge + delta)
                lanes.append(b"a" * at + k + b"b" * (pad + 200) if k != b"\xc3\xa9\xc3" else
                             b"a" * at + k)
    # The section 5 counterexample: 63 ASCII then C2 41 in a reached block, plus valid C2 A9.
    lanes += [b"a" * 63 + b"\xc2\x41" + b"z" * 200, b"a" * 63 + b"\xc2\xa9" + b"z" * 200,
              b"a" * 31 + b"\xc2\xa9" + b"z" * 200, b"a" * 31 + b"\xc2" + b"z" * 200]
    groups["e-lanes"] = lanes
    groups.update(_repair_shapes(mixed, src))
    return groups


BAD = (b"\xff", b"\x80", b"\xc0\x80", b"\xc2\x41", b"\xe2\x82", b"\xe2\x82\x41", b"\xed\xa0\x80",
       b"\xf0\x9f\x98", b"\xf4\x90\x80\x80", b"\xf5\x80\x80\x80", b"\xe0\x80\x80", b"\xc1\xbf")


def _repair_shapes(mixed, src):
    """Repair shapes a fast valid-run path and a slow error path must both get right and fast:
    density that switches back and forth, short inputs where setup dominates, and errors at every
    offset of a 64-byte block after both ASCII and multibyte runs."""
    r = Mix(950)
    # e-mixed: clean 4 KiB runs, sparse errors, a dense burst, clean multibyte, repeated. Each
    # transition re-enters the valid-run path after an error and the error path after a long run.
    out = bytearray(b"a")
    for i in range(16):
        out += cut(_stream("markup", 951 + i, 5000), 4096)
        out += _with_errors(src[i * 2048:i * 2048 + 2048], 256, BAD[i % len(BAD)])
        out += b"".join(BAD[r.below(len(BAD))] for _ in range(64))
        out += cut(_stream("cjk", 960 + i, 2000), 1024)
    mixed_density = [bytes(out)]
    # e-short: 1 to 32 valid bytes of script-switching text with zero to three faults inserted
    # after slot zero, one in eight ending mid-scalar. About a fifth stay valid.
    short = []
    for _ in range(512):
        body = bytearray(b"a" + cut(_stream("alternating", 970 + len(short), 64), r.below(32)))
        for _ in range(r.below(4)):
            at = 1 + r.below(len(body))
            body[at:at] = BAD[r.below(len(BAD))]
        if r.below(8) == 0:
            body += b"\xf0\x9f\x98"
        short.append(bytes(body))
    # e-unaligned: one fault at each offset 0..63 of a 64-byte block, after ASCII or after
    # multibyte text, with valid text after it so the valid-run path must resume mid-block.
    unaligned = []
    cjk = _stream("cjk", 990, 4000)
    for off in range(64):
        k = BAD[off % len(BAD)]
        unaligned.append(b"a" * (128 + off) + k + cut(_stream("markup", 991, 400), 192))
        head = cut(cjk, 128 + off)
        head += b"a" * (128 + off - len(head))
        unaligned.append(head + k + cut(cjk, 192, 300))
    return {"e-mixed": mixed_density, "e-short": short, "e-unaligned": unaligned}


def nfc_groups():
    import unicodedata
    base = ("Ångström café naïve façade résumé Éire Ŝi ṩ ǖ Ḝ ềệ Thành phố Hồ Chí Minh 한국어 "
            "Ελληνικά ἄλφα ᾅ Ǻ ḯ ṏ ẫ ǭ Ӂ й ё ﬁ ㎒ ① Å K ")
    r = Mix(1000)
    text = ""
    while len(text.encode()) < 16384:
        text += base[r.below(len(base)):] + " "
    return {"n-decomposed": [unicodedata.normalize("NFD", text).encode()],
            "n-composed": [unicodedata.normalize("NFC", text).encode()],
            "n-ascii": [cut(_stream("ascii", 1001, 20000), 16384)]}


# Full case folding with expansions and the contextual-looking cases folding must not treat
# contextually: ß, ẞ, İ, ŉ, ﬁ, ᾼ, final and medial sigma, Cherokee, Deseret and Adlam.
FOLD_WORDS = ["Straße", "STRASSE", "ẞ", "İstanbul", "ŉ", "ﬁle", "ᾼ", "ΣΑΣ", "σας", "ὈΔΥΣΣΕΎΣ",
              "Ꭰ", "ꭰ", "\U00010400\U00010401", "\U0001E900", "ǅ", "ı", "K", "Å", "ﬆ", "ΐ"]


def fold_groups():
    r = Mix(1100)
    words = FOLD_WORDS + [_words(r, GREEK + CYRILLIC + LATIN) for _ in range(40)]
    text, n = [], 0
    while n < 16384:
        w = words[r.below(len(words))] + " "
        text.append(w)
        n += len(w.encode())
    return {"f-full": [("a" + "".join(text)).encode()], "f-words": [w.encode() for w in FOLD_WORDS]}


def sse_streams():
    """Event streams: multilingual data, sparse and dense invalid bytes, BOM, CRLF."""
    out = []
    r = Mix(1200)
    for i in range(8):
        body = bytearray(("\ufeff" if i == 0 else "").encode())
        for e in range(64):
            data = cut(_stream(CLASSES[(i + e) % len(CLASSES)], 1300 + 64 * i + e, 80), 80)
            if i >= 4 and e % 8 == 3:
                data = data[:10] + b"\xff\xe2\x82" + data[10:]
            if i == 7:
                data = b"\xff\x80" * 20 + data
            body += b"id: " + str(e).encode() + b"\r\n" + b"data: " + data + (b"\r\n" if e % 2 else b"\n")
            body += b"data: second " + str(r.below(1000)).encode() + b"\n\n"
        out.append(bytes(body))
    return out


def ws_streams():
    """Masked client-to-server streams: each text message split into fragments at arbitrary
    bytes (including inside a scalar), with Ping frames between fragments. The last stream
    holds an invalid text message, which the decoder must reject with 1007."""
    r = Mix(1400)
    streams, expect = [], []
    for s in range(6):
        wire, messages = bytearray(), []
        for m in range(24):
            text = cut(_stream(CLASSES[(s + m) % len(CLASSES)], 1500 + 24 * s + m, 3000), 2000 + r.below(2000))
            if s == 5 and m == 20:
                text = text[:100] + b"\xed\xa0\x80" + text[100:]
            messages.append(text)
            cuts = sorted({r.below(len(text)) for _ in range(1 + r.below(5))} | {0, len(text)})
            pieces = [text[a:b] for a, b in zip(cuts, cuts[1:])] or [b""]
            for k, piece in enumerate(pieces):
                opcode = 1 if k == 0 else 0
                wire += _frame(r, opcode, k == len(pieces) - 1, piece)
                if k % 2 == 0:
                    wire += _frame(r, 9, True, b"ping")
        streams.append(bytes(wire))
        expect.append(messages)
    return streams, expect


def _frame(r, opcode, fin, payload):
    head = bytearray([(0x80 if fin else 0) | opcode])
    n = len(payload)
    if n < 126:
        head.append(0x80 | n)
    elif n < 65536:
        head += bytes([0x80 | 126]) + n.to_bytes(2, "big")
    else:
        head += bytes([0x80 | 127]) + n.to_bytes(8, "big")
    mask = r.next().to_bytes(8, "little")[:4]
    return bytes(head) + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))


def groups(root=ROOT):
    """{group: [bytes]} for every group the cases read."""
    src = source_files(root)
    out = dict(valid_groups())
    out["source"] = [b if b[:1] < b"\x80" else b"a" + b[1:] for _, b in src]
    out.update(_invalid(root))
    out["json"] = json_docs()
    out["events"] = [events()]
    out.update(nfc_groups())
    out.update(fold_groups())
    out["sse"] = sse_streams()
    out["ws"] = ws_streams()[0]
    return out


@functools.cache
def _invalid(root):
    return invalid_groups(b"".join(b for _, b in source_files(root)))


def paired_fixture(name, root=ROOT):
    """One 64 KiB (or smaller) input for the frozen control's utf8-validate case, slot zero ASCII.
    Only these names are compatible with the control: it overwrites byte 0 and folds a Boolean."""
    if name == "source":
        b = b"".join(b for _, b in source_files(root))[:65536]
        return cut(b.decode("utf-8"), 65536)
    if name == "events":
        return cut(events().decode(), 65536)
    if name.startswith("e-"):
        return _invalid(root)[name][0]
    kind, _, size = name.rpartition("-")
    files = valid_groups()[f"v-{kind}-{size}"]
    return files[0]


def write(kit, root=ROOT):
    """Write every group under kit/unicode; return {group: [actual lengths]}."""
    base = Path(kit) / "unicode"
    lengths = {}
    for group, files in groups(root).items():
        d = base / group
        d.mkdir(parents=True, exist_ok=True)
        names = []
        for i, data in enumerate(files):
            name = f"{i:04}.bin"
            (d / name).write_bytes(data)
            names.append(name)
        (d / "list.txt").write_text("\n".join(names) + "\n")
        lengths[group] = [len(f) for f in files]
    return lengths
