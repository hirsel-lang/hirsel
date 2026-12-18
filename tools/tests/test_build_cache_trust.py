"""Trust and TOCTOU laws for NativeBuildCache's private cache_tool and hit path."""

from __future__ import annotations

import os
from pathlib import Path
import stat
import tempfile
import unittest

from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache, ensure_cache_tool
from tools.compiler_cycle.errors import Refused


class BuildCacheTrustLaws(unittest.TestCase):
    def test_private_cache_tool_is_rebuilt_per_instance_and_rejects_tamper(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-nbc-tool-") as tmp:
            base = Path(tmp)
            loose = base / "loose"
            loose.mkdir(mode=0o755)
            os.chmod(loose, 0o755)
            with self.assertRaises(Refused):
                ensure_cache_tool(loose)

            root = base / "cache"
            src = base / "main.hirsel"
            src.write_text("fn main() -> i64 { 3 }\n")
            spec = ComponentSpec(name="tool-check", units=(("main", src),))

            with NativeBuildCache.open(root) as c1:
                c1.build_component(spec, builder=lambda p, u, w: b"payload")
                assert c1._tool is not None
                tool_path, _ = c1._tool
                self.assertEqual(stat.S_IMODE(tool_path.parent.stat().st_mode), 0o700)
                self.assertFalse(tool_path.with_suffix(".sha256").exists())

                # Tampering with the private tool binary before reuse refuses.
                tool_path.chmod(0o600)
                tool_path.write_bytes(b"corrupt")
                with self.assertRaises(Refused):
                    c1.build_component(spec, builder=lambda p, u, w: b"should-not-run")
            self.assertFalse(tool_path.parent.exists())

            # A fresh instance rebuilds its own clean private tool and hits warm.
            with NativeBuildCache.open(root) as c2:
                res = c2.build_component(spec, builder=lambda p, u, w: b"should-not-run")
                self.assertTrue(res.hit)
                self.assertEqual(res.data, b"payload")

    def test_hit_rechecks_inputs_before_materialization_and_refuses_symlink(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-nbc-toctou-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            src = base / "main.hirsel"
            src.write_text("fn main() -> i64 { 5 }\n")
            spec = ComponentSpec(name="hit-check", units=(("main", src),))
            out = base / "out.bin"

            with NativeBuildCache.open(root) as cache:
                cold = cache.build_component(spec, builder=lambda p, u, w: b"artifact-v1")
                self.assertFalse(cold.hit)

                # Mutate source while lookup runs: must refuse without creating `out`.
                orig_lookup = cache.lookup

                def mutating_lookup(scope: bytes, key: bytes):
                    found = orig_lookup(scope, key)
                    src.write_text("fn main() -> i64 { 6 }\n")
                    return found

                cache.lookup = mutating_lookup  # type: ignore[method-assign]
                with self.assertRaises(Refused):
                    cache.build_component(spec, materialize=out, builder=lambda p, u, w: b"nope")
                self.assertFalse(out.exists())

                # Restore original source and verify symlinked materialize target refuses.
                src.write_text("fn main() -> i64 { 5 }\n")
                cache.lookup = orig_lookup  # type: ignore[method-assign]
                victim = base / "victim"
                victim.write_bytes(b"keep-me")
                out.symlink_to(victim)
                with self.assertRaises(Refused):
                    cache.build_component(spec, materialize=out, builder=lambda p, u, w: b"nope")
                self.assertEqual(victim.read_bytes(), b"keep-me")


if __name__ == "__main__":
    unittest.main()
