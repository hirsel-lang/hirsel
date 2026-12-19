"""Focused native CLI laws for `registry keygen` (FIPS 204 ML-DSA-65) and `sdk *`."""

import base64
import hashlib
import json
from pathlib import Path
import stat
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
from tools.compiler_cycle.cache import staged_hirsel

RUST_PROTOCOL_FILE = ("protocol.rs", "crates/hirsel-client/src/protocol.rs")
TS_PROTOCOL_FILES = (
    ("codec.d.ts", "crates/hirsel-sdk/client/protocol/codec.d.ts"),
    ("codec.js", "crates/hirsel-sdk/client/protocol/codec.js"),
    ("frame.d.ts", "crates/hirsel-sdk/client/protocol/frame.d.ts"),
    ("frame.js", "crates/hirsel-sdk/client/protocol/frame.js"),
    ("package.json", "crates/hirsel-sdk/client/protocol/package.json"),
    ("step-schema.json", "crates/hirsel-sdk/client/protocol/step-schema.json"),
    ("step.d.ts", "crates/hirsel-sdk/client/protocol/step.d.ts"),
    ("step.js", "crates/hirsel-sdk/client/protocol/step.js"),
)

SEED_PREFIX = bytes([
    0x30, 0x34, 0x02, 0x01, 0x00, 0x30, 0x0B, 0x06, 0x09, 0x60, 0x86,
    0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12, 0x04, 0x22, 0x80, 0x20,
])


def _run(args: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
    hirsel = staged_hirsel()
    return subprocess.run(
        [str(hirsel), *args],
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=30,
    )


def _json_out(res: subprocess.CompletedProcess[str], ctx: str) -> dict:
    assert res.stderr == "", f"{ctx}: unexpected stderr: {res.stderr!r}"
    try:
        return json.loads(res.stdout)
    except Exception as exc:
        raise AssertionError(f"{ctx}: invalid JSON: {res.stdout!r}") from exc


# Independent FIPS 204 ML-DSA-65 KeyGen_internal(seed) reference for cryptographic verification.
_Q = 8380417
_ZETA = 1753


def _bitrev8(x: int) -> int:
    r = 0
    for _ in range(8):
        r = (r << 1) | (x & 1)
        x >>= 1
    return r


_ZETAS = [pow(_ZETA, _bitrev8(k), _Q) for k in range(256)]
_ZETAS[0] = 0


def _ntt(w: list[int]) -> list[int]:
    w = list(w)
    m = 0
    length = 128
    while length >= 1:
        start = 0
        while start < 256:
            m += 1
            zeta = _ZETAS[m]
            for j in range(start, start + length):
                t = (zeta * w[j + length]) % _Q
                w[j + length] = (w[j] - t) % _Q
                w[j] = (w[j] + t) % _Q
            start += 2 * length
        length >>= 1
    return w


def _intt(w: list[int]) -> list[int]:
    w = list(w)
    m = 256
    length = 1
    while length < 256:
        start = 0
        while start < 256:
            m -= 1
            zeta = (_Q - _ZETAS[m]) % _Q
            for j in range(start, start + length):
                t = w[j]
                w[j] = (t + w[j + length]) % _Q
                w[j + length] = (zeta * (t - w[j + length])) % _Q
            start += 2 * length
        length <<= 1
    return [(x * 8347681) % _Q for x in w]


def _rej_ntt_poly(rho: bytes, s: int, r: int) -> list[int]:
    buf = hashlib.shake_128(rho + bytes([s, r])).digest(1024)
    out: list[int] = []
    pos = 0
    while len(out) < 256:
        b0, b1, b2 = buf[pos], buf[pos + 1], buf[pos + 2]
        pos += 3
        v = b0 | (b1 << 8) | ((b2 & 0x7F) << 16)
        if v < _Q:
            out.append(v)
    return out


def _rej_bounded_poly(rhop: bytes, nonce: int) -> list[int]:
    buf = hashlib.shake_256(rhop + nonce.to_bytes(2, "little")).digest(512)
    out: list[int] = []
    pos = 0
    while len(out) < 256:
        z = buf[pos]
        pos += 1
        z0 = z & 0x0F
        z1 = z >> 4
        if z0 < 9:
            out.append((4 - z0) % _Q)
        if z1 < 9 and len(out) < 256:
            out.append((4 - z1) % _Q)
    return out


def _mldsa65_pk_of_seed(seed: bytes) -> bytes:
    h = hashlib.shake_256(seed + bytes([6, 5])).digest(128)
    rho, rhop = h[:32], h[32:96]
    s1 = [_rej_bounded_poly(rhop, j) for j in range(5)]
    s2 = [_rej_bounded_poly(rhop, 5 + i) for i in range(6)]
    s1_hat = [_ntt(p) for p in s1]
    pk = bytearray(rho)
    for i in range(6):
        acc = [0] * 256
        for j in range(5):
            a = _rej_ntt_poly(rho, j, i)
            for c in range(256):
                acc[c] = (acc[c] + a[c] * s1_hat[j][c]) % _Q
        t = _intt(acc)
        t1 = [0] * 256
        for c in range(256):
            r = (t[c] + s2[i][c]) % _Q
            r0 = r % 8192
            if r0 > 4096:
                r0 -= 8192
            t1[c] = (r - r0) >> 13
        for g in range(0, 256, 4):
            a0, a1, a2, a3 = t1[g], t1[g + 1], t1[g + 2], t1[g + 3]
            pk.append(a0 & 0xFF)
            pk.append(((a0 >> 8) | (a1 << 2)) & 0xFF)
            pk.append(((a1 >> 6) | (a2 << 4)) & 0xFF)
            pk.append(((a2 >> 4) | (a3 << 6)) & 0xFF)
            pk.append((a3 >> 2) & 0xFF)
    return bytes(pk)


def _decode_pkcs8_seed_pem(pem_text: str) -> bytes:
    lines = pem_text.splitlines()
    assert lines[0] == "-----" + "BEGIN PRIVATE KEY-----", lines
    assert lines[-1] == "-----" + "END PRIVATE KEY-----", lines
    assert pem_text.endswith("\n")
    for body_line in lines[1:-1]:
        assert len(body_line) <= 64
    der = base64.b64decode("".join(lines[1:-1]))
    assert len(der) == 54 and der[:22] == SEED_PREFIX, len(der)
    return der[22:]


def test_registry_keygen(tmp: Path) -> None:
    # Missing PATH -> exit 2 invalid_input
    r = _run(["registry", "keygen", "--json"], cwd=tmp)
    assert r.returncode == 2
    env = _json_out(r, "keygen missing path")
    assert env["command"] == "registry keygen"
    assert env["contract"] == "execute"
    assert env["error"]["code"] == "invalid_input"
    assert "requires PATH" in env["error"]["message"]

    # Escaping Dir=. -> exit 1 internal
    r = _run(["registry", "keygen", "../escape.pem", "--json"], cwd=tmp)
    assert r.returncode == 1
    env = _json_out(r, "keygen escape")
    assert env["error"]["code"] == "internal" and "Dir=." in env["error"]["message"]

    # Real ML-DSA-65 keygen (JSON + nested parent dir + mode 0600 + cryptographic FIPS 204 verification)
    r = _run(["registry", "keygen", "keys/owner.pem", "--json"], cwd=tmp)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "keygen json ok")
    assert env["v"] == 2 and env["command"] == "registry keygen" and env["contract"] == "execute"
    assert env["exit"] == 0 and env["exit_class"] == "ok"
    assert env["outcome"] == {"kind": "Committed", "effect": "committed"}
    res = env["result"]
    assert res["path"] == "keys/owner.pem"
    assert res["algorithm"] == "ml-dsa-65"
    assert res["subject"] == ["ml-dsa-65", res["public_key"]]

    key_file = tmp / "keys/owner.pem"
    assert key_file.is_file()
    assert stat.S_IMODE(key_file.stat().st_mode) == 0o600
    seed = _decode_pkcs8_seed_pem(key_file.read_text(encoding="ascii"))
    want_pk = _mldsa65_pk_of_seed(seed)
    got_pk = base64.b64decode(res["public_key"])
    assert len(got_pk) == 1952 and got_pk == want_pk
    want_fp = "MLDSA65 SHA256:" + base64.b64encode(hashlib.sha256(want_pk).digest()).decode("ascii").rstrip("=")
    assert res["fingerprint"] == want_fp

    # Refuses overwriting existing key file -> exit 2 invalid_input, file untouched
    orig_pem = key_file.read_bytes()
    r = _run(["registry", "keygen", "keys/owner.pem", "--json"], cwd=tmp)
    assert r.returncode == 2
    env = _json_out(r, "keygen exists")
    assert env["error"]["code"] == "invalid_input" and "File exists" in env["error"]["message"]
    assert key_file.read_bytes() == orig_pem

    # Human text mode produces a distinct fresh key
    r = _run(["registry", "keygen", "keys/second.pem"], cwd=tmp)
    assert r.returncode == 0 and r.stderr == "", (r.returncode, r.stdout, r.stderr)
    lines = r.stdout.splitlines()
    assert len(lines) == 4
    assert lines[0] == "path: keys/second.pem"
    assert lines[1] == "algorithm: ml-dsa-65"
    assert lines[2].startswith("fingerprint: MLDSA65 SHA256:")
    assert lines[3].startswith('subject: ["ml-dsa-65","')
    seed2 = _decode_pkcs8_seed_pem((tmp / "keys/second.pem").read_text(encoding="ascii"))
    assert seed2 != seed
    want_pk2 = _mldsa65_pk_of_seed(seed2)
    want_fp2 = "MLDSA65 SHA256:" + base64.b64encode(hashlib.sha256(want_pk2).digest()).decode("ascii").rstrip("=")
    assert lines[2] == f"fingerprint: {want_fp2}"
    assert stat.S_IMODE((tmp / "keys/second.pem").stat().st_mode) == 0o600


def test_sdk_commands(tmp: Path) -> None:
    # sdk rust-protocol requires -o DIR
    r = _run(["sdk", "rust-protocol"], cwd=tmp)
    assert r.returncode == 1 and "requires --output DIR" in r.stderr

    # sdk rust-protocol writes byte-exact protocol.rs
    r = _run(["sdk", "rust-protocol", "-o", "out/rust-proto"], cwd=tmp)
    assert r.returncode == 0 and r.stdout == "" and r.stderr == "", (r.returncode, r.stdout, r.stderr)
    got_rs = (tmp / "out/rust-proto/protocol.rs").read_bytes()
    want_rs = (ROOT / RUST_PROTOCOL_FILE[1]).read_bytes()
    assert got_rs == want_rs

    # sdk ts-protocol writes byte-exact 8 files
    r = _run(["sdk", "ts-protocol", "-o", "out/ts-proto"], cwd=tmp)
    assert r.returncode == 0 and r.stdout == "" and r.stderr == "", (r.returncode, r.stdout, r.stderr)
    for name, rel in TS_PROTOCOL_FILES:
        assert (tmp / "out/ts-proto" / name).read_bytes() == (ROOT / rel).read_bytes(), name

    # sdk ts-protocol --browser-only refuses existing package.json
    r = _run(["sdk", "ts-protocol", "-o", "out/ts-proto", "--browser-only"], cwd=tmp)
    assert r.returncode == 1 and "use a fresh output tree for --browser-only" in r.stderr

    # sdk ts-protocol --browser-only into fresh dir omits package.json and writes the other 7 files byte-exact
    r = _run(["sdk", "ts-protocol", "-o", "out/ts-browser", "--browser-only"], cwd=tmp)
    assert r.returncode == 0 and r.stdout == "" and r.stderr == "", (r.returncode, r.stdout, r.stderr)
    assert not (tmp / "out/ts-browser/package.json").exists()
    for name, rel in TS_PROTOCOL_FILES:
        if name == "package.json":
            continue
        assert (tmp / "out/ts-browser" / name).read_bytes() == (ROOT / rel).read_bytes(), name

    # Program-describing SDK validation parity
    r = _run(["sdk", "ts"], cwd=tmp)
    assert r.returncode == 1 and "requires a program directory or built executable" in r.stderr

    r = _run(["sdk", "ts", "server", "--opt-goal", "size"], cwd=tmp)
    assert r.returncode == 1 and "requires a Wasm compute target" in r.stderr

    r = _run(["sdk", "ts", "server", "--package", "foo"], cwd=tmp)
    assert r.returncode == 1 and "applies only to Wasm exports" in r.stderr

    r = _run(["sdk", "ts", "server", "--set", "build.place_timeout_ms=0"], cwd=tmp)
    assert r.returncode == 1 and "build.place_timeout_ms" in r.stderr

    r = _run(["sdk", "ts", "server", "--set", "place.n_place=65536", "--set", "place.n_place=65536"], cwd=tmp)
    assert r.returncode == 1 and "duplicate --set key" in r.stderr

    r = _run(["sdk", "ts", "server", "--set", "host.idle_ms=1000"], cwd=tmp)
    assert r.returncode == 1 and "unknown launch setting" in r.stderr

    r = _run(["sdk", "hirsel", "server"], cwd=tmp)
    assert r.returncode == 1 and "sdk hirsel requires --output DIR" in r.stderr

    r = _run(["sdk", "swift", "server", "-o", "out/sw", "--target", "x86_64-unknown-linux-gnu"], cwd=tmp)
    assert r.returncode == 1 and "refuses --target" in r.stderr

    r = _run(["sdk", "swift", "server", "-o", "out/sw", "--runtime", "foo"], cwd=tmp)
    assert r.returncode == 1 and "refuses --runtime" in r.stderr

    r = _run(["sdk", "swift", "server", "-o", "out/sw", "--inputs", "corpus.json"], cwd=tmp)
    assert r.returncode == 1 and "requires --entry" in r.stderr

    # sdk json v2 JSON envelope on invalid setting & on Place describe boundary
    r = _run(["sdk", "json"], cwd=tmp)
    assert r.returncode == 2
    env = _json_out(r, "sdk json missing prog")
    assert env["command"] == "sdk json" and env["contract"] == "read" and env["error"]["code"] == "invalid_input"

    r = _run(["sdk", "json", "server"], cwd=tmp)
    assert r.returncode == 75
    env = _json_out(r, "sdk json boundary")
    assert env["command"] == "sdk json" and env["contract"] == "read" and env["exit_class"] == "blocked"
    assert env["error"]["code"] == "unavailable" and "--build-sdk-describe" in env["error"]["message"]

    # sdk hirsel/ts/swift/swift-remote/rust-remote fail closed cleanly naming missing Describe boundary
    for args in (
        ["sdk", "ts", "server", "-o", "out/ts_app"],
        ["sdk", "hirsel", "server", "-o", "out/hirsel_app"],
        ["sdk", "swift", "server", "-o", "out/swift_app"],
        ["sdk", "swift-remote", "server", "-o", "out/swift_rem"],
        ["sdk", "rust-remote", "server", "-o", "out/rust_rem"],
    ):
        r = _run(args, cwd=tmp)
        assert r.returncode == 1 and "--build-sdk-describe" in r.stderr, (args, r.returncode, r.stderr)


def test_docs_startup_separation(tmp: Path) -> None:
    """Verify Docs() cannot return StartupVersion output, while --version and version still work."""
    r = _run(["--version"], cwd=tmp)
    assert r.returncode == 0 and "hirsel " in r.stdout and "compiler " in r.stdout, r
    r = _run(["version"], cwd=tmp)
    assert r.returncode == 0 and "hirsel " in r.stdout and "compiler " in r.stdout, r
    r = _run(["docs", "search", "foo"], cwd=tmp)
    assert "compiler " not in r.stdout, (r.returncode, r.stdout, r.stderr)
    assert r.returncode == 66 and "offline docs sidecar" in r.stderr, (r.returncode, r.stdout, r.stderr)


def main() -> None:
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        test_registry_keygen(tmp)
        test_sdk_commands(tmp)
        test_docs_startup_separation(tmp)
    print("sdk_keygen_cli_laws: ok")


if __name__ == "__main__":
    main()
