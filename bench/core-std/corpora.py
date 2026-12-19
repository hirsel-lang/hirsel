"""Deterministic corpora both arms read from the kit directory.

Every file is a pure function of this module and fixtures/crypto.json, so a kit built
anywhere carries the same bytes. text.zst is written by the Rust arm (libzstd level 3)
after it is built; see board_kits.core_std_kit."""
import gzip
import json
from pathlib import Path
import unicodedata

HERE = Path(__file__).resolve().parent
SIZE = 65536
NEEDLE = b" quixotic zephyr"
# RFC 7748 section 6.1: Bob's public key.
X25519_PEER = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"
WORDS = ("the of and to in is was for on that with as by at from his her an were are which "
         "this be or has had not but their its new after who they have first two one been also "
         "time more other year into over only most such some may when about could than used "
         "between during under many these would while where those through each against both "
         "known since three later then however world well because before called including "
         "state city work major part number even being made long another until people second "
         "puzzle jazz quartz fizz").split()


class Mix:
    """splitmix64, the same sequence as support.mix64 over a counter."""

    def __init__(self, seed):
        self.i = seed

    def next(self):
        self.i += 1
        return mix64(self.i)

    def below(self, n):
        return self.next() % n


def mix64(seed):
    m = (1 << 64) - 1
    x = (seed + 0x9E3779B97F4A7C15) & m
    x = ((x ^ (x >> 30)) * 0xBF58476D1CE4E5B9) & m
    x = ((x ^ (x >> 27)) * 0x94D049BB133111EB) & m
    return x ^ (x >> 31)


def text(size=SIZE):
    r = Mix(1)
    out = bytearray()
    while len(out) < size:
        if len(out) % 8191 < 8:
            out += NEEDLE
        out += WORDS[r.below(len(WORDS))].encode()
        out += b"\n" if r.below(13) == 0 else b" "
    return bytes(out[:size])


def random_bytes():
    r = Mix(2)
    return b"".join(r.next().to_bytes(8, "little") for _ in range(SIZE // 8))


def mixed():
    """Valid UTF-8 of ASCII, Latin, CJK and emoji runs, starting with an ASCII letter."""
    r = Mix(3)
    pools = [(0x61, 26), (0xC0, 0x17F - 0xC0), (0x4E00, 0x9FFF - 0x4E00), (0x1F600, 0x4F)]
    out = bytearray(b"a")
    while True:
        lo, span = pools[r.below(4)]
        run = "".join(chr(lo + r.below(span)) for _ in range(1 + r.below(24))).encode()
        if len(out) + len(run) > SIZE:
            return bytes(out + b" " * (SIZE - len(out)))
        out += run


def doc():
    r = Mix(4)
    rows = []
    for i in range(600):
        rows.append({
            "id": r.next() >> 12,
            "name": f"user \"{i}\" café ☃\n\\{r.below(1000)}",
            "score": round((r.next() % 2_000_000) / 997.0 - 1000.0, 6),
            "tags": [WORDS[r.below(len(WORDS))] for _ in range(r.below(5))],
            "active": r.below(2) == 1,
            "nested": {"x": (r.next() >> 20) - (1 << 43), "y": None if r.below(3) == 0 else r.below(1 << 40)},
        })
    return json.dumps(rows, ensure_ascii=False, indent=1).encode()


REQUEST = (
    "GET /wp-content/uploads/2010/03/hello-kitty-darth-vader-pink.jpg HTTP/1.1\r\n"
    "Host: www.kittyhell.com\r\n"
    "User-Agent: Mozilla/5.0 (Macintosh; U; Intel Mac OS X 10.6; ja-JP-mac; rv:1.9.2.3) "
    "Gecko/20100401 Firefox/3.6.3 Pathtraq/0.9\r\n"
    "Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8\r\n"
    "Accept-Language: ja,en-us;q=0.7,en;q=0.3\r\n"
    "Accept-Encoding: gzip,deflate\r\n"
    "Accept-Charset: Shift_JIS,utf-8;q=0.7,*;q=0.7\r\n"
    "Keep-Alive: 115\r\n"
    "Connection: keep-alive\r\n"
    "Cookie: wp_ozh_wsa_visits=2; wp_ozh_wsa_visit_lasttime=xxxxxxxxxx; "
    "__utma=xxxxxxxxx.xxxxxxxxxx.xxxxxxxxxx.xxxxxxxxxx.xxxxxxxxxx.x; "
    "__utmz=xxxxxxxxx.xxxxxxxxxx.x.x.utmccn=(referral)|utmcsr=reader.livedoor.com|utmcct=/reader/|utmcmd=referral\r\n"
    "Cache-Control: max-age=0\r\n"
    "Referer: http://www.example.com/\r\n"
    "DNT: 1\r\n"
    "\r\n"
)

RESPONSE = (
    "HTTP/1.1 200 OK\r\n"
    "Date: Wed, 09 Dec 2026 10:00:00 GMT\r\n"
    "Server: Apache/2.4.58 (Unix)\r\n"
    "Last-Modified: Mon, 07 Dec 2026 08:30:00 GMT\r\n"
    "ETag: \"34aa387-d-1568eb00\"\r\n"
    "Accept-Ranges: bytes\r\n"
    "Content-Length: 51\r\n"
    "Vary: Accept-Encoding\r\n"
    "Content-Type: text/plain; charset=utf-8\r\n"
    "Cache-Control: public, max-age=3600\r\n"
    "Strict-Transport-Security: max-age=31536000; includeSubDomains\r\n"
    "X-Content-Type-Options: nosniff\r\n"
    "\r\n"
)

HEADER_NAMES = ("content-type content-length transfer-encoding connection host user-agent accept "
                "accept-encoding cache-control cookie set-cookie authorization upgrade "
                "sec-websocket-key sec-websocket-version x-forwarded-for etag vary").split()


def headers():
    r = Mix(5)
    rows = []
    for i in range(512):
        a = HEADER_NAMES[r.below(len(HEADER_NAMES))]
        if i % 2 == 0:
            b = "".join(c.upper() if r.below(2) else c for c in a)
        else:
            b = HEADER_NAMES[r.below(len(HEADER_NAMES))]
            b = b[:-1] + ("x" if b[-1] != "x" else "y") if b == a else b
        rows.append(f"{a}\t{b}")
    return ("\n".join(rows) + "\n").encode()


def uris():
    r = Mix(6)
    rows = []
    for i in range(1000):
        scheme = ("http", "https")[r.below(2)]
        host = f"api{r.below(100)}.{WORDS[r.below(len(WORDS))]}.example.com"
        port = f":{1024 + r.below(60000)}" if r.below(3) == 0 else ""
        path = "/" + "/".join(WORDS[r.below(len(WORDS))] for _ in range(1 + r.below(4)))
        path += f"/{r.next() >> 40}" if r.below(2) else "%20x"
        query = "" if r.below(4) == 0 else "?" + "&".join(
            f"{WORDS[r.below(len(WORDS))]}={r.below(100000)}" for _ in range(1 + r.below(4)))
        rows.append(f"{scheme}://{host}{port}{path}{query}")
    return ("\n".join(rows) + "\n").encode()


def nfc():
    r = Mix(7)
    base = "Ångström café naïve façade résumé Éire Ŝi ṩ ǖ Ḝ ềệ Thành phố Hồ Chí Minh 한국어 "
    out = ""
    while len(out.encode()) < 4096:
        out += base[r.below(len(base)):] + " "
    return unicodedata.normalize("NFD", out).encode()


def fold():
    """Capitals whose full case fold equals their lowercase mapping."""
    r = Mix(8)
    pool = ([chr(c) for c in range(0x41, 0x5B)] + [chr(c) for c in range(0xC0, 0xDF) if c != 0xD7]
            + [chr(c) for c in range(0x391, 0x3AA) if c != 0x3A2] + [chr(c) for c in range(0x410, 0x430)])
    out = []
    size = 0
    while size < 8192:
        word = "".join(pool[r.below(len(pool))] for _ in range(1 + r.below(10))) + " "
        out.append(word)
        size += len(word.encode())
    return "".join(out).encode()


def ints():
    r = Mix(9)
    rows = []
    for i in range(1000):
        digits = (1, 4, 10, 19)[i % 4]
        v = r.next() % (10 ** digits if digits < 19 else (1 << 63))
        rows.append(str(-v if r.below(2) else v))
    return ("\n".join(rows) + "\n").encode()


def floats():
    import struct
    r = Mix(10)
    rows = []
    for i in range(1000):
        kind = i % 4
        if kind == 0:
            v = (r.next() >> 11) / (1 << 53)
        elif kind == 1:
            v = (r.below(2_000_000) - 1_000_000) / 10 ** r.below(7)
        elif kind == 2:
            v = struct.unpack("<d", ((r.next() & 0x7FEF_FFFF_FFFF_FFFF) | 0x0010_0000_0000_0000).to_bytes(8, "little"))[0]
        else:
            v = round(((r.next() >> 11) / (1 << 53)) * 360 - 180, 6)
        rows.append(repr(v))
    return ("\n".join(rows) + "\n").encode()


def gz(body):
    return gzip.compress(body, 6, mtime=0)


def head(start, fields):
    return (start + "".join(f"{k}: {v}\r\n" for k, v in fields) + "\r\n").encode()


def many_fields(seed, n):
    r = Mix(seed)
    return [(f"X-{WORDS[r.below(len(WORDS))].capitalize()}-{i}",
             " ".join(WORDS[r.below(len(WORDS))] for _ in range(1 + r.below(12)))) for i in range(n)]


# Regime fixtures: each directory holds the one file its case reads, under the case's own name,
# so a cases.json row with `case` and `fixture` runs that case unchanged on another size,
# entropy or shape. Both arms must agree on the checksum, so only checksum-parity cases qualify.
REGIMES = {
    "regimes/gzip-1k": {"text.gz": lambda: gz(text(1024))},
    "regimes/gzip-1m": {"text.gz": lambda: gz(text(1_000_000))},
    "regimes/gzip-random-64k": {"text.gz": lambda: gz(random_bytes())},
    "regimes/http1-min": {"request.http": lambda: head("GET / HTTP/1.1\r\n", [("Host", "a")]),
                          "response.http": lambda: head("HTTP/1.1 204 No Content\r\n", [])},
    "regimes/http1-48": {"request.http": lambda: head("POST /api/v2/items?limit=100&cursor=abc HTTP/1.1\r\n",
                                                      [("Host", "api.example.com")] + many_fields(11, 47)),
                         "response.http": lambda: head("HTTP/1.1 200 OK\r\n",
                                                       [("Content-Length", "0")] + many_fields(12, 47))},
}


def write_regimes(kit, fill):
    """Write every regime directory with its gate fill; return the relative paths written."""
    written = []
    for d, files in REGIMES.items():
        (kit / d).mkdir(parents=True, exist_ok=True)
        (kit / d / fill).write_bytes(bytes(4096))
        for name, make in files.items():
            (kit / d / name).write_bytes(make())
            written.append(f"{d}/{name}")
    return written


def write(kit):
    """Write every corpus file except text.zst into kit, and the regime directories."""
    kit.mkdir(parents=True, exist_ok=True)
    body = text()
    files = {
        "text.bin": body, "random.bin": random_bytes(), "mixed.txt": mixed(),
        "text.gz": gz(body), "doc.json": doc(),
        "request.http": REQUEST.encode(), "response.http": RESPONSE.encode(),
        "headers.txt": headers(), "uris.txt": uris(), "nfc.txt": nfc(), "fold.txt": fold(),
        "ints.txt": ints(), "floats.txt": floats(), "x25519.peer": bytes.fromhex(X25519_PEER),
    }
    crypto = json.loads((HERE / "fixtures/crypto.json").read_text())
    files["msg.bin"] = bytes.fromhex(crypto["msg"])
    for alg, prefix in (("ed25519", "ed25519"), ("p256", "p256"), ("rsa2048", "rsa"), ("mldsa65", "mldsa")):
        for field, value in crypto[alg].items():
            # A public key lands in `<alg>.key`, the name both arms read.
            files[f"{prefix}.{'key' if field == 'public' else field}"] = bytes.fromhex(value)
    for name, data in files.items():
        (kit / name).write_bytes(data)
    return sorted(files) + write_regimes(kit, "fill")
