"""Private trust laws for Darwin pinned static_lld reuse and execution."""

from __future__ import annotations

import os
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch

from tools.compiler_cycle import darwin_link
from tools.compiler_cycle.errors import Refused


class DarwinLinkTrustTest(unittest.TestCase):
    def test_lld_reuse_refuses_tampered_same_size_and_symlink(self) -> None:
        assets = darwin_link._darwin_assets()
        lld_asset = assets["static_lld"]
        tbd_asset = assets["libSystem_tbd"]
        real_downloads = darwin_link.cache_root() / "native-kit" / "downloads"
        real_lld = real_downloads / lld_asset["sha256"]
        real_tbd = real_downloads / tbd_asset["sha256"]
        if not (real_lld.is_file() and real_tbd.is_file()):
            self.skipTest("pinned Darwin downloads not cached locally")

        with tempfile.TemporaryDirectory(prefix="hirsel-darwin-lld-trust-") as tmp:
            root = Path(tmp)
            downloads = root / "downloads"
            downloads.mkdir()
            shutil.copyfile(real_lld, downloads / lld_asset["name"])
            shutil.copyfile(real_tbd, downloads / tbd_asset["name"])
            with patch.dict(os.environ, {"HIRSEL_CACHE_DIR": str(root / "cache")}):
                # Cold materialization and warm verified reuse succeed.
                first = darwin_link.ensure_darwin_kit(downloads_dir=downloads)
                second = darwin_link.ensure_darwin_kit(downloads_dir=downloads)
                self.assertEqual(first["lld"], second["lld"])
                lld_path: Path = first["lld"]

                # Flip one byte in the cached executable copy while preserving exact size.
                lld_path.chmod(0o600)
                raw = bytearray(lld_path.read_bytes())
                raw[-1] ^= 0xFF
                lld_path.write_bytes(raw)
                lld_path.chmod(0o555)
                self.assertEqual(lld_path.stat().st_size, lld_asset["size"])
                with self.assertRaises(Refused):
                    darwin_link.ensure_darwin_kit(downloads_dir=downloads)
                with self.assertRaises(Refused):
                    darwin_link.link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        lld_path,
                        lld_sha256=first["lld_sha256"],
                    )

                # Symlinked cached executable copy must also be refused.
                lld_path.unlink()
                lld_path.symlink_to(real_lld)
                with self.assertRaises(Refused):
                    darwin_link.ensure_darwin_kit(downloads_dir=downloads)
                with self.assertRaises(Refused):
                    darwin_link.link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        lld_path,
                        lld_sha256=first["lld_sha256"],
                    )

                # Missing executable copy passed to link_macho must be refused.
                lld_path.unlink()
                with self.assertRaises(Refused):
                    darwin_link.link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        lld_path,
                        lld_sha256=first["lld_sha256"],
                    )

                # Wrong digest override must be refused against llvm-23.lock.
                with self.assertRaises(Refused):
                    darwin_link.link_macho(
                        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                        first["tbd_bytes"],
                        real_lld,
                        lld_sha256="0" * 64,
                    )

    def test_missing_pinned_lld_refuses(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-darwin-lld-missing-") as tmp:
            root = Path(tmp)
            missing = root / "missing-lld"
            with self.assertRaises(Refused):
                darwin_link.link_macho(
                    b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + b"\x00" * 24,
                    b"--- !tapi-tbd\n",
                    missing,
                )


if __name__ == "__main__":
    unittest.main()
