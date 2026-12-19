"""Focused native CLI laws for `hirsel secret *` and `hirsel host test-runner`."""

import base64
import hashlib
import hmac
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
from tools.compiler_cycle.cache import ensure_staged_hirsel, staged_hirsel

HIRSEL = staged_hirsel()

# RFC 7748 section 6.1 test vectors
ALICE_PRIV = bytes.fromhex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
ALICE_PUB = "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
BOB_PRIV = bytes.fromhex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
BOB_PUB = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"


def _run(args, *, cwd, stdin_bytes=b"", binary=None):
    return subprocess.run(
        [str(binary or HIRSEL), *args],
        cwd=cwd,
        input=stdin_bytes,
        env={},
        capture_output=True,
    )


# Independent pure-Python RFC 7748 X25519 + RFC 8439 ChaCha20-Poly1305 verifier
_P = (1 << 255) - 19


def _x25519(scalar: bytes, u_bytes: bytes) -> bytes:
    k_b = bytearray(scalar)
    k_b[0] &= 248
    k_b[31] &= 127
    k_b[31] |= 64
    k = int.from_bytes(k_b, "little")
    u_b = bytearray(u_bytes)
    u_b[31] &= 127
    u = int.from_bytes(u_b, "little") % _P
    x1 = u
    x2, z2, x3, z3 = 1, 0, u, 1
    swap = 0
    for t in range(254, -1, -1):
        kt = (k >> t) & 1
        swap ^= kt
        if swap:
            x2, x3 = x3, x2
            z2, z3 = z3, z2
        swap = kt
        a = (x2 + z2) % _P
        aa = (a * a) % _P
        b = (x2 - z2) % _P
        bb = (b * b) % _P
        e = (aa - bb) % _P
        c = (x3 + z3) % _P
        d = (x3 - z3) % _P
        da = (d * a) % _P
        cb = (c * b) % _P
        x3 = pow(da + cb, 2, _P)
        z3 = (x1 * pow(da - cb, 2, _P)) % _P
        x2 = (aa * bb) % _P
        z2 = (e * (aa + 121665 * e)) % _P
    if swap:
        x2, x3 = x3, x2
        z2, z3 = z3, z2
    return ((x2 * pow(z2, _P - 2, _P)) % _P).to_bytes(32, "little")


def _rotl32(v: int, c: int) -> int:
    return ((v << c) | (v >> (32 - c))) & 0xFFFFFFFF


def _qround(st: list[int], a: int, b: int, c: int, d: int) -> None:
    st[a] = (st[a] + st[b]) & 0xFFFFFFFF; st[d] = _rotl32(st[d] ^ st[a], 16)
    st[c] = (st[c] + st[d]) & 0xFFFFFFFF; st[b] = _rotl32(st[b] ^ st[c], 12)
    st[a] = (st[a] + st[b]) & 0xFFFFFFFF; st[d] = _rotl32(st[d] ^ st[a], 8)
    st[c] = (st[c] + st[d]) & 0xFFFFFFFF; st[b] = _rotl32(st[b] ^ st[c], 7)


def _chacha20_block(key: bytes, counter: int, nonce: bytes) -> bytes:
    init = list(struct.unpack("<4I8II3I", b"expand 32-byte k" + key + struct.pack("<I", counter) + nonce))
    st = list(init)
    for _ in range(10):
        _qround(st, 0, 4, 8, 12); _qround(st, 1, 5, 9, 13)
        _qround(st, 2, 6, 10, 14); _qround(st, 3, 7, 11, 15)
        _qround(st, 0, 5, 10, 15); _qround(st, 1, 6, 11, 12)
        _qround(st, 2, 7, 8, 13); _qround(st, 3, 4, 9, 14)
    return struct.pack("<16I", *((st[i] + init[i]) & 0xFFFFFFFF for i in range(16)))


def _chacha20_xor(key: bytes, counter: int, nonce: bytes, data: bytes) -> bytes:
    out = bytearray()
    for off in range(0, len(data), 64):
        blk = _chacha20_block(key, counter + off // 64, nonce)
        chunk = data[off : off + 64]
        out.extend(a ^ b for a, b in zip(chunk, blk))
    return bytes(out)


def _poly1305(key: bytes, msg: bytes) -> bytes:
    r = int.from_bytes(key[:16], "little") & 0x0FFFFFFC0FFFFFFC0FFFFFFC0FFFFFFF
    s = int.from_bytes(key[16:32], "little")
    p = (1 << 130) - 5
    acc = 0
    for off in range(0, len(msg), 16):
        blk = msg[off : off + 16]
        n = int.from_bytes(blk + b"\x01", "little")
        acc = ((acc + n) * r) % p
    return ((acc + s) % (1 << 128)).to_bytes(16, "little")


def _pad16(data: bytes) -> bytes:
    rem = len(data) % 16
    return b"" if rem == 0 else b"\x00" * (16 - rem)


def _decrypt_host_envelope(priv: bytes, recipient_pub_hex: str, purpose: str, envelope: bytes) -> tuple[bytes, bytes, bytes]:
    assert len(envelope) >= 32 + 5 + 32 + 16, f"envelope too short: {len(envelope)}"
    sender_pub = envelope[:32]
    wrapped = envelope[32:]
    assert wrapped[0] == 2, f"expected KNOWN_PAYLOAD=2, got {wrapped[0]}"
    policy_len = int.from_bytes(wrapped[1:5], "little")
    policy = wrapped[5 : 5 + policy_len].decode("utf-8")
    expected_policy = f"hirsel recipient v1 {sender_pub.hex()} {recipient_pub_hex} {purpose}"
    assert policy == expected_policy, f"policy mismatch:\n got: {policy!r}\nwant: {expected_policy!r}"
    salt = wrapped[5 + policy_len : 5 + policy_len + 32]
    header_end = 5 + policy_len + 32
    header = wrapped[:header_end]
    ct = wrapped[header_end:-16]
    tag = wrapped[-16:]

    kek = _x25519(priv, sender_pub)
    assert kek != b"\x00" * 32
    prk = hmac.new(salt, kek, hashlib.sha512).digest()
    aead_key = hmac.new(prk, b"hirsel secret.wrap 2 chacha20-poly1305\x01", hashlib.sha512).digest()[:32]
    nonce = b"\x00" * 12
    otk = _chacha20_block(aead_key, 0, nonce)[:32]
    aad = b"hirsel secret.wrap 2\x00" + header
    mac_data = aad + _pad16(aad) + ct + _pad16(ct) + struct.pack("<QQ", len(aad), len(ct))
    expected_tag = _poly1305(otk, mac_data)
    assert hmac.compare_digest(tag, expected_tag), "Poly1305 authentication tag mismatch"
    plain = _chacha20_xor(aead_key, 1, nonce, ct)
    return sender_pub, salt, plain


def test_recovery_public(tmp: Path) -> None:
    r1 = _run(["secret", "recovery-public"], cwd=tmp, stdin_bytes=ALICE_PRIV)
    assert r1.returncode == 0, f"alice recovery-public failed: {r1.stderr!r}"
    assert r1.stdout.decode() == f"{ALICE_PUB}\n", f"alice pub mismatch: {r1.stdout!r}"

    r2 = _run(["secret", "recovery-public"], cwd=tmp, stdin_bytes=BOB_PRIV)
    assert r2.returncode == 0, f"bob recovery-public failed: {r2.stderr!r}"
    assert r2.stdout.decode() == f"{BOB_PUB}\n", f"bob pub mismatch: {r2.stdout!r}"

    empty = _run(["secret", "recovery-public"], cwd=tmp, stdin_bytes=b"")
    assert empty.returncode == 1
    assert "sealed input is empty or too large" in empty.stderr.decode()

    short = _run(["secret", "recovery-public"], cwd=tmp, stdin_bytes=b"x" * 16)
    assert short.returncode == 1
    assert "expected a raw 32-byte recovery key" in short.stderr.decode()

    oversize = _run(["secret", "recovery-public"], cwd=tmp, stdin_bytes=b"x" * 33)
    assert oversize.returncode == 1
    assert "sealed input is empty or too large" in oversize.stderr.decode()


def test_secret_encrypt(tmp: Path) -> None:
    plaintext = b"super-secret-value-42\x00\xfe\xff\nline2"
    r1 = _run(
        ["secret", "encrypt", "api_token", "--generation", "3", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=plaintext,
    )
    assert r1.returncode == 0, f"secret encrypt failed: {r1.returncode} {r1.stderr!r}"
    assert not r1.stderr, f"unexpected stderr: {r1.stderr!r}"
    payload1 = json.loads(r1.stdout.decode("utf-8"))
    assert set(payload1.keys()) == {"generation", "blob"}
    assert payload1["generation"] == 3
    env1 = base64.b64decode(payload1["blob"], validate=True)
    sender1, salt1, dec1 = _decrypt_host_envelope(BOB_PRIV, BOB_PUB, "secret api_token generation 3", env1)
    assert dec1 == plaintext, f"decrypted mismatch: {dec1!r} != {plaintext!r}"

    # Second run must use fresh ephemeral key and salt (true Random grant)
    r2 = _run(
        ["secret", "encrypt", "api_token", "--generation", "3", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=plaintext,
    )
    assert r2.returncode == 0
    payload2 = json.loads(r2.stdout.decode("utf-8"))
    env2 = base64.b64decode(payload2["blob"], validate=True)
    sender2, salt2, dec2 = _decrypt_host_envelope(BOB_PRIV, BOB_PUB, "secret api_token generation 3", env2)
    assert dec2 == plaintext
    assert sender1 != sender2, "ephemeral X25519 keys must differ across runs"
    assert salt1 != salt2, "key_wrap salts must differ across runs"

    # Validation & refusal cases
    edge = _run(
        ["secret", "encrypt", "edge.1", "--generation", "1", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=b"abc",
    )
    assert edge.returncode == 1
    assert "use secret edge-key to derive an edge generation" in edge.stderr.decode()

    bad_name = _run(
        ["secret", "encrypt", "bad/name", "--generation", "1", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=b"abc",
    )
    assert bad_name.returncode == 1
    assert "invalid sealed name" in bad_name.stderr.decode()

    zero_gen = _run(
        ["secret", "encrypt", "api_token", "--generation", "0", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=b"abc",
    )
    assert zero_gen.returncode == 1

    bad_rec = _run(
        ["secret", "encrypt", "api_token", "--generation", "1", "--recipient", "zzzz"],
        cwd=tmp,
        stdin_bytes=b"abc",
    )
    assert bad_rec.returncode == 1
    assert "expected a 32-byte public key in hex" in bad_rec.stderr.decode()

    # Low-order all-zero public key must be rejected as non-contributory
    low_order = _run(
        ["secret", "encrypt", "api_token", "--generation", "1", "--recipient", "00" * 32],
        cwd=tmp,
        stdin_bytes=b"abc",
    )
    assert low_order.returncode == 1
    assert "HostSealRefused" in low_order.stderr.decode()

    empty = _run(
        ["secret", "encrypt", "api_token", "--generation", "1", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=b"",
    )
    assert empty.returncode == 1
    assert "sealed input is empty or too large" in empty.stderr.decode()

    too_big = _run(
        ["secret", "encrypt", "api_token", "--generation", "1", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=b"A" * 16369,
    )
    assert too_big.returncode == 1
    assert "sealed input is empty or too large" in too_big.stderr.decode()

    # Tampered libexec/hirsel/secret-tool must be refused by SHA-256 pin check
    reloc = tmp / "reloc-tamper"
    shutil.copytree(HIRSEL.parent, reloc)
    tampered = reloc / "toolchain/libexec/hirsel/secret-tool"
    os.chmod(tampered, 0o700)
    data = bytearray(tampered.read_bytes())
    data[-1] ^= 0xFF
    tampered.write_bytes(bytes(data))
    os.chmod(tampered, 0o500)
    refused = _run(
        ["secret", "encrypt", "api_token", "--generation", "1", "--recipient", BOB_PUB],
        cwd=tmp,
        stdin_bytes=b"abc",
        binary=reloc / "hirsel",
    )
    assert refused.returncode == 69, f"expected pin refusal 69, got {refused.returncode} {refused.stderr!r}"
    assert "the staged secret-tool image is invalid" in refused.stderr.decode()


def test_secret_vault_validation_and_boundary(tmp: Path) -> None:
    r = _run(["secret", "init"], cwd=tmp)
    assert r.returncode == 1
    assert "--recovery-recipient HEX is required" in r.stderr.decode()

    r = _run(["secret", "status", "--package-store", "store"], cwd=tmp)
    assert r.returncode == 1
    assert "--package-store requires --manifest" in r.stderr.decode()

    r = _run(["secret", "status", "--settings", "host.hcfg"], cwd=tmp)
    assert r.returncode == 1
    assert "--settings requires --manifest" in r.stderr.decode()

    r = _run(["secret", "status", "--app", "a", "--state", "s"], cwd=tmp)
    assert r.returncode == 1
    assert "choose --app, --state or --context" in r.stderr.decode()

    r = _run(["secret", "status", "--state", "s", "--context", "prod"], cwd=tmp)
    assert r.returncode == 1
    assert "choose --state or --context" in r.stderr.decode()

    r = _run(["secret", "set", "store_backup_checkpoint"], cwd=tmp)
    assert r.returncode == 1
    assert "host-reserved store backup key" in r.stderr.decode()

    r = _run(["secret", "set", "edge.1"], cwd=tmp)
    assert r.returncode == 1
    assert "install an edge-key envelope with --encrypted" in r.stderr.decode()

    r = _run(["secret", "edge-key", "1"], cwd=tmp)
    assert r.returncode == 1
    assert "--recipient HEX is required" in r.stderr.decode()

    # Valid vault-backed commands fail closed naming the exact host-sealing boundary
    r = _run(["secret", "init", "--recovery-recipient", ALICE_PUB], cwd=tmp)
    assert r.returncode == 1
    assert "host machine-sealing vault" in r.stderr.decode()

    r = _run(["secret", "status", "--json"], cwd=tmp)
    assert r.returncode == 1, f"expected 1, got {r.returncode} {r.stdout!r} {r.stderr!r}"
    env = json.loads(r.stdout.decode("utf-8"))
    assert env["v"] == 2
    assert env["command"] == "secret status"
    assert env["error"]["code"] == "host_sealing_unavailable"

    r = _run(["secret", "set", "api_token"], cwd=tmp)
    assert r.returncode == 1
    assert "host machine-sealing vault" in r.stderr.decode()

    r = _run(["secret", "rotate", "api_token"], cwd=tmp)
    assert r.returncode == 1
    assert "host machine-sealing vault" in r.stderr.decode()

    r = _run(["secret", "recover"], cwd=tmp)
    assert r.returncode == 1
    assert "host machine-sealing vault" in r.stderr.decode()

    r = _run(["secret", "edge-key", "1", "--recipient", BOB_PUB], cwd=tmp)
    assert r.returncode == 1
    assert "host machine-sealing vault" in r.stderr.decode()


def test_host_test_runner(tmp: Path) -> None:
    missing_arg = _run(["host", "test-runner"], cwd=tmp)
    assert missing_arg.returncode == 2
    assert "runner profile required" in missing_arg.stderr.decode()

    missing_file = _run(["host", "test-runner", "missing.hcfg"], cwd=tmp)
    assert missing_file.returncode == 1
    assert "No such file or directory" in missing_file.stderr.decode()

    escape = _run(["host", "test-runner", "../outside.hcfg"], cwd=tmp)
    assert escape.returncode == 1
    assert "path must be relative" in escape.stderr.decode()

    wrong_root = tmp / "wrong.hcfg"
    wrong_root.write_text("pkg_v1.Lock(packages: [])\n")
    r_wrong = _run(["host", "test-runner", "wrong.hcfg"], cwd=tmp)
    assert r_wrong.returncode == 1
    assert "wrong nominal root" in r_wrong.stderr.decode()

    valid = tmp / "runner.hcfg"
    valid.write_text("runner_profile_v1.RunnerProfileV1(memory_bytes: 1073741824, tasks: 64)\n")
    r_valid = _run(["host", "test-runner", "runner.hcfg"], cwd=tmp)
    assert r_valid.returncode == 1
    err = r_valid.stderr.decode()
    assert "CREDENTIALS_DIRECTORY" in err and "NOTIFY_SOCKET" in err, f"unexpected boundary error: {err!r}"


def main() -> None:
    ensure_staged_hirsel()
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        test_recovery_public(tmp)
        test_secret_encrypt(tmp)
        test_secret_vault_validation_and_boundary(tmp)
        test_host_test_runner(tmp)
    print("secret_runner_cli_laws: ok")


if __name__ == "__main__":
    main()
