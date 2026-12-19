"""Private trust laws for Darwin pinned static_lld reuse and execution via native `hirsel`."""

from __future__ import annotations

import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from tools.compiler_cycle.cache import (
    ROOT,
    _parse_llvm_lock,
    cache_root,
    ensure_pinned_asset,
    ensure_staged_hirsel,
)
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_bytes, sha256_file


def _staged_hirsel() -> Path:
    override = os.environ.get("HIRSEL_STAGED_BIN")
    return Path(override) if override else ensure_staged_hirsel(root=ROOT)


def _darwin_assets() -> dict[str, dict]:
    records = _parse_llvm_lock(ROOT)
    pool = records["asset_pool"][0]
    digest, size, name = records["static_lld"]
    tbd_row = json.loads((ROOT / "tools/native-toolchain/native.lock.json").read_text(encoding="utf-8"))["link_kit"]["libSystem-tbd"]
    return {
        "static_lld": {"name": name, "url": f"{pool}/{name}", "sha256": digest, "size": int(size)},
        "libSystem_tbd": {
            "name": tbd_row["url"].rsplit("/", 1)[-1],
            "url": tbd_row["url"],
            "sha256": tbd_row["sha256"],
            "size": int(tbd_row["size"]),
        },
    }


def _read_verified_lld(path: Path, expected_sha256: str, expected_size: int) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except OSError as exc:
        raise Refused(f"pinned static_lld unavailable at {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if path.is_symlink() or (st.st_mode & 0o170000) != 0o100000:
            raise Refused(f"pinned static_lld at {path} is not a regular file")
        if st.st_size != expected_size:
            raise Refused(f"pinned static_lld size mismatch at {path}")
        with os.fdopen(fd, "rb") as stream:
            fd = -1
            data = stream.read()
    finally:
        if fd >= 0:
            os.close(fd)
    if sha256_bytes(data) != expected_sha256:
        raise Refused(f"pinned static_lld digest mismatch at {path}")
    return data


def _ensure_darwin_kit(*, downloads_dir: Path, hirsel: Path) -> dict:
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise Refused("Darwin helper builder requires Linux x86-64")
    assets = _darwin_assets()
    downloads_cache = cache_root() / "native-kit" / "downloads"
    lld_raw = ensure_pinned_asset(assets["static_lld"], downloads_cache, downloads_dir)
    zig_tbd = ensure_pinned_asset(assets["libSystem_tbd"], downloads_cache, downloads_dir)
    proc = subprocess.run(
        [str(hirsel), "self-host", "darwin-tbd", "--zig-tbd", str(zig_tbd), "--repo", str(ROOT), "--json"],
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise Refused(proc.stderr.strip() or f"hirsel self-host darwin-tbd failed ({proc.returncode})")
    info = json.loads(proc.stdout)
    lld_sha, lld_size = info["lld_sha256"], int(info["lld_size"])
    lld_exec = cache_root() / "native-kit" / "lld" / lld_sha / "ld.lld"
    if lld_exec.exists() or lld_exec.is_symlink():
        _read_verified_lld(lld_exec, lld_sha, lld_size)
    else:
        lld_bytes = _read_verified_lld(lld_raw, lld_sha, lld_size)
        lld_exec.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        fd, tmp = tempfile.mkstemp(prefix=".ld.lld.", dir=lld_exec.parent)
        os.close(fd)
        tmp_path = Path(tmp)
        try:
            tmp_path.write_bytes(lld_bytes)
            if sha256_file(tmp_path) != lld_sha:
                raise Refused("static_lld changed during materialization")
            tmp_path.chmod(0o555)
            os.replace(tmp_path, lld_exec)
        finally:
            tmp_path.unlink(missing_ok=True)
    return {
        "lld": lld_exec,
        "lld_sha256": lld_sha,
        "tbd_bytes": info["tbd"].encode("utf-8"),
        "tbd_sha256": info["tbd_sha256"],
    }


def _darwin_link_macho(obj_bytes: bytes, tbd_bytes: bytes, lld: Path, *, lld_sha256: str | None = None, hirsel: Path) -> bytes:
    with tempfile.TemporaryDirectory(prefix="hirsel-darwin-link-") as tmp:
        work = Path(tmp)
        os.chmod(work, 0o700)
        obj_path, tbd_path, out_path = work / "direct.o", work / "libSystem.tbd", work / "dev-control"
        obj_path.write_bytes(obj_bytes)
        tbd_path.write_bytes(tbd_bytes)
        cmd = [str(hirsel), "self-host", "darwin-link", "--obj", str(obj_path), "--tbd", str(tbd_path),
               "--lld", str(lld), "--out", str(out_path), "--repo", str(ROOT)]
        if lld_sha256 is not None:
            cmd.extend(["--lld-sha256", lld_sha256])
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise Refused(proc.stderr.strip() or f"hirsel self-host darwin-link failed ({proc.returncode})")
        return out_path.read_bytes()


class DarwinLinkTrustTest(unittest.TestCase):
    def test_lld_reuse_refuses_tampered_same_size_and_symlink(self) -> None:
        assets = _darwin_assets()
        lld_asset = assets["static_lld"]
        tbd_asset = assets["libSystem_tbd"]
        real_downloads = cache_root() / "native-kit" / "downloads"
        real_lld = real_downloads / lld_asset["sha256"]
        real_tbd = real_downloads / tbd_asset["sha256"]
        if not (real_lld.is_file() and real_tbd.is_file()):
            self.skipTest("pinned Darwin downloads not cached locally")

        hirsel = _staged_hirsel()

        with tempfile.TemporaryDirectory(prefix="hirsel-darwin-lld-trust-") as tmp:
            root = Path(tmp)
            downloads = root / "downloads"
            downloads.mkdir()
            shutil.copyfile(real_lld, downloads / lld_asset["name"])
            shutil.copyfile(real_tbd, downloads / tbd_asset["name"])
            with patch.dict(os.environ, {"HIRSEL_CACHE_DIR": str(root / "cache")}):
                first = _ensure_darwin_kit(downloads_dir=downloads, hirsel=hirsel)
                second = _ensure_darwin_kit(downloads_dir=downloads, hirsel=hirsel)
                self.assertEqual(first["lld"], second["lld"])
                self.assertEqual(first["tbd_sha256"], second["tbd_sha256"])
                lld_path: Path = first["lld"]

                lld_path.chmod(0o600)
                raw = bytearray(lld_path.read_bytes())
                raw[-1] ^= 0xFF
                lld_path.write_bytes(raw)
                lld_path.chmod(0o555)
                self.assertEqual(lld_path.stat().st_size, lld_asset["size"])
                with self.assertRaises(Refused):
                    _ensure_darwin_kit(downloads_dir=downloads, hirsel=hirsel)
                with self.assertRaises(Refused):
                    _darwin_link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        lld_path,
                        lld_sha256=first["lld_sha256"],
                        hirsel=hirsel,
                    )

                lld_path.unlink()
                lld_path.symlink_to(real_lld)
                with self.assertRaises(Refused):
                    _ensure_darwin_kit(downloads_dir=downloads, hirsel=hirsel)
                with self.assertRaises(Refused):
                    _darwin_link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        lld_path,
                        lld_sha256=first["lld_sha256"],
                        hirsel=hirsel,
                    )

                lld_path.unlink()
                with self.assertRaises(Refused):
                    _darwin_link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        lld_path,
                        lld_sha256=first["lld_sha256"],
                        hirsel=hirsel,
                    )

                with self.assertRaises(Refused):
                    _darwin_link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        real_lld,
                        lld_sha256="0" * 64,
                        hirsel=hirsel,
                    )

    def test_missing_pinned_lld_refuses(self) -> None:
        hirsel = _staged_hirsel()
        with tempfile.TemporaryDirectory(prefix="hirsel-darwin-lld-missing-") as tmp:
            missing = Path(tmp) / "missing-lld"
            with self.assertRaises(Refused):
                _darwin_link_macho(
                    b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                    b"--- !tapi-tbd\n",
                    missing,
                    hirsel=hirsel,
                )


if __name__ == "__main__":
    unittest.main()
