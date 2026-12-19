"""Focused native CLI laws for Domino 4 Cut 1 wired arms in `tools/hirsel`."""

import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
HIRSEL = ROOT / "tools/hirsel"


def _put_bytes(b: bytes) -> bytes:
    return struct.pack("<I", len(b)) + b


def _put_str(s: str) -> bytes:
    return _put_bytes(s.encode("utf-8"))


def _make_manifest(grants=("Clock", "Dir=."), version=13, trailing=b"") -> bytes:
    digest = bytes([0x11] * 32)
    release = bytes([0x22] * 32)
    recipe = bytes([0x33] * 32)
    entry_rev = bytes([0x44] * 32)
    hook_rev = bytes([0x55] * 32)
    out = bytearray()
    out += struct.pack("<II", 0xFFFFFFFF, version)
    out += _put_bytes(digest)
    out += _put_str("x86_64-unknown-linux-gnu")
    out += struct.pack("<Q", 4096)
    out += _put_bytes(b"")
    out += struct.pack("<I", 2)
    # entry 0: compute
    out += struct.pack("<I", 0)
    out += _put_bytes(b"\x03local/app@1/main/ping")
    out += _put_bytes(b"") + _put_bytes(b"")
    out += struct.pack("<I", 0)
    out += struct.pack("<Q", 1024)
    out += struct.pack("<I", 0)
    out += struct.pack("<QQ", 0xDEAD, 0xBEEF)
    out += _put_bytes(entry_rev)
    # entry 1: transact
    out += struct.pack("<I", 1)
    out += _put_bytes(b"\x03local/app@1/main/write")
    out += _put_bytes(b"") + _put_bytes(b"")
    out += struct.pack("<II", 1, 0)
    out += struct.pack("<Q", 2048)
    out += struct.pack("<I", 0)
    out += struct.pack("<QQ", 0x1234, 0x5678)
    out += _put_bytes(b"")
    # 0 tables, 0 bindings
    out += struct.pack("<II", 0, 0)
    # 1 hook: connect
    out += struct.pack("<I", 1)
    out += struct.pack("<I", 0)
    out += _put_bytes(b"\x03local/app@1/main/on_connect")
    out += _put_bytes(hook_rev)
    out += struct.pack("<QQ", 65536, 100000)
    # 0 host_entries, sizing=None
    out += struct.pack("<II", 0, 0)
    # suffix
    out += _put_bytes(release)
    out += struct.pack("<I", len(grants))
    for g in grants:
        out += _put_str(g)
    out += struct.pack("<Q", 16777216)
    out += _put_bytes(recipe)
    out += trailing
    return bytes(out)


def check_settings_describe() -> None:
    op = (ROOT / "docs/operator-settings.md").read_bytes()
    launch = (ROOT / "docs/launch-settings.md").read_bytes()
    r = subprocess.run([str(HIRSEL), "settings", "describe"], capture_output=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (0, op + b"\n" + launch, b""), (r.returncode, len(r.stdout), r.stderr)
    r = subprocess.run([str(HIRSEL), "settings", "describe", "launch"], capture_output=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (0, launch, b""), (r.returncode, len(r.stdout), r.stderr)
    r = subprocess.run([str(HIRSEL), "settings", "describe", "bogus"], capture_output=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (2, b"", b"hirsel: unknown settings owner: bogus\n"), r


def check_simple_namespaces() -> None:
    for cmd in (
        ["settings"], ["config"], ["data"], ["docs"], ["manifest"], ["cache"], ["cache", "verdict"],
        ["assets"], ["registry"], ["registry", "ci"], ["fleet"], ["host"], ["host", "quota"],
        ["store"], ["sdk"], ["tape"], ["dev", "link"], ["toolchain"], ["toolchain", "setup"],
        ["toolchain", "override"], ["op"], ["secret"], ["front"],
    ):
        r = subprocess.run([str(HIRSEL), *cmd], capture_output=True, timeout=30)
        assert r.returncode == 0 and r.stderr == b"" and b"Usage:" in r.stdout, (cmd, r.returncode, r.stderr)
        rj = subprocess.run([str(HIRSEL), *cmd, "--help", "--json"], capture_output=True, timeout=30)
        assert rj.returncode == 0 and rj.stderr == b"", (cmd, rj.returncode, rj.stderr)
        env = json.loads(rj.stdout)
        assert env["exit"] == 0, (cmd, env)


def check_manifest_show() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        r = subprocess.run([str(HIRSEL), "manifest", "show"], cwd=cwd, capture_output=True, timeout=30)
        assert (r.returncode, r.stderr) == (2, b"hirsel: manifest show requires a path\n"), r
        r = subprocess.run([str(HIRSEL), "manifest", "show", "missing.bin"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"No such file or directory" in r.stderr, r
        for name, magic, label in (
            ("elf", b"\x7fELF" + b"\x00" * 16, b"ELF executable"),
            ("macho64", b"\xcf\xfa\xed\xfe" + b"\x00" * 16, b"Mach-O executable"),
            ("machofat", b"\xca\xfe\xba\xbe" + b"\x00" * 16, b"Mach-O executable"),
        ):
            (cwd / name).write_bytes(magic)
            r = subprocess.run([str(HIRSEL), "manifest", "show", name], cwd=cwd, capture_output=True, timeout=30)
            assert r.returncode == 2 and label in r.stderr and b"build --manifest" in r.stderr, (name, r)

        (cwd / "good.manifest").write_bytes(_make_manifest())
        r = subprocess.run([str(HIRSEL), "manifest", "show", "good.manifest"], cwd=cwd, capture_output=True, timeout=30)
        want = (
            f"recipe {'33' * 32}\n"
            f"release {'22' * 32}\n"
            f"digest {'11' * 32}\n"
            "target x86_64-unknown-linux-gnu\n"
            "n_place 4096\n"
            "root_limit 16777216\n"
            "grant Clock\n"
            "grant Dir=.\n"
            f"entry compute local/app@1/main/ping dead beef {'44' * 32}\n"
            "entry transact local/app@1/main/write 1234 5678 unavailable\n"
            f"hook connect local/app@1/main/on_connect {'55' * 32} 65536 100000\n"
        ).encode()
        assert (r.returncode, r.stdout, r.stderr) == (0, want, b""), (r.returncode, r.stdout, r.stderr)

        (cwd / "unsorted.manifest").write_bytes(_make_manifest(grants=("Dir=.", "Clock")))
        r = subprocess.run([str(HIRSEL), "manifest", "show", "unsorted.manifest"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"out of order" in r.stderr, r

        (cwd / "badver.manifest").write_bytes(_make_manifest(version=9))
        r = subprocess.run([str(HIRSEL), "manifest", "show", "badver.manifest"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"unsupported describe layout version 9" in r.stderr, r

        (cwd / "trailing.manifest").write_bytes(_make_manifest(trailing=b"\x00"))
        r = subprocess.run([str(HIRSEL), "manifest", "show", "trailing.manifest"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"trailing bytes" in r.stderr, r


def main() -> None:
    check_settings_describe()
    check_simple_namespaces()
    check_manifest_show()
    print("cli_cut1_laws: SettingsDescribe, Simple namespaces, and manifest show passed")


if __name__ == "__main__":
    main()
