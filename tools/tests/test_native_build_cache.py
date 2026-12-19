"""Build-boundary laws for the single Hirsel native build cache (no Buck or Cargo)."""

from __future__ import annotations

import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from tools.compiler_cycle import producer
from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.development import open_development
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import fresh_layout
from tools.compiler_cycle.session import isolated_command


class NativeBuildCacheLaws(unittest.TestCase):
    def test_driver_reopens_the_fixed_point_and_rejects_changed_inputs(self) -> None:
        compiler = Path(__file__).resolve().parents[2] / "compiler"
        with tempfile.TemporaryDirectory(prefix="hirsel-driver-law-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            with patch.object(producer, "fresh_layout", wraps=fresh_layout) as layout:
                with NativeBuildCache.open(root) as cache:
                    cold = producer.cached_driver(cache, compiler, base / "cold")
                self.assertFalse(cold.hit)
                self.assertEqual(layout.call_count, 3)
                with NativeBuildCache.open(root, create=False) as cache:
                    warm = producer.cached_driver(cache, compiler, base / "warm")
                self.assertTrue(warm.hit)
                self.assertEqual(layout.call_count, 3)
            self.assertEqual((base / "warm").read_bytes(), (base / "cold").read_bytes())
            source = b"fn answer() -> u8 { 42 }\n"
            run = subprocess.run([*isolated_command(base / "warm"), "check", f"main:{len(source)}"],
                                 input=source, capture_output=True, env={})
            self.assertEqual((run.returncode, run.stdout, run.stderr), (0, b"accepted: 1 functions\n", b""))

            with NativeBuildCache.open(root, create=False) as cache:
                edited = base / "compiler"
                manifest, _ = producer.read_sources(compiler)
                for entry in manifest["entries"]:
                    dest = edited / entry["logical_path"]
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes((compiler / entry["logical_path"]).read_bytes())
                lock = edited / "hirsel.lock"
                lookup = cache.lookup

                def change_lock(scope, key):
                    hit = lookup(scope, key)
                    self.assertIsNotNone(hit)
                    lock.write_bytes(lock.read_bytes() + b"\n")
                    return hit

                with patch.object(cache, "lookup", side_effect=change_lock):
                    with self.assertRaisesRegex(Refused, "compiler inputs changed"):
                        producer.cached_driver(cache, edited, base / "changed")
                self.assertFalse((base / "changed").exists())
                lock.unlink()
                with self.assertRaisesRegex(Refused, "hirsel.lock"):
                    producer.cached_driver(cache, edited, base / "missing")
                self.assertFalse((base / "missing").exists())

    def test_cold_warm_affected_only_invalidation_and_revert(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-nbc-law-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            src = base / "src"
            src.mkdir()
            a_file = src / "a.hirsel"
            b_file = src / "b.hirsel"
            c_file = src / "c.hirsel"
            a_file.write_text("pub fn val() -> i64 { 41 }\nfn main() -> i64 { val() }\n")
            b_file.write_text("fn main() -> i64 { a.val() + 1 }\n")
            c_file.write_text("fn main() -> i64 { 9 }\n")

            def specs():
                return [
                    ComponentSpec(name="a", units=(("main", a_file),)),
                    ComponentSpec(name="b", units=(("a", a_file), ("main", b_file)), deps=(("a", ""),)),
                    ComponentSpec(name="c", units=(("main", c_file),)),
                ]

            calls: list[str] = []

            def run_once(cache_inst: NativeBuildCache):
                with tempfile.TemporaryDirectory(dir=base) as work:
                    prod = open_development(Path(work))

                    def build(p, units, w):
                        calls.append(units[-1][0] + ":" + str(len(units)))
                        dest = w / "bin"
                        res = fresh_layout(
                            p["path"], p["kit"], units, dest,
                            expected_sha256=p["record"]["producer_sha256"],
                        )
                        assert res["rc"] == 0, res["stderr"]
                        return dest.read_bytes()

                    return cache_inst.build_graph(specs(), producer=prod, builder=build)

            # 1. Cold build: all 3 compile and run with exact exit codes.
            cache1 = NativeBuildCache.open(root)
            cold = run_once(cache1)
            self.assertEqual([cold["a"].hit, cold["b"].hit, cold["c"].hit], [False, False, False])
            self.assertEqual(len(calls), 3)
            for name, want_rc in (("a", 41), ("b", 42), ("c", 9)):
                exe = base / f"run-{name}"
                exe.write_bytes(cold[name].data)
                exe.chmod(0o555)
                rc = subprocess.run(isolated_command(exe), capture_output=True, env={}).returncode
                self.assertEqual(rc, want_rc)

            # 2. Warm reuse from a fresh cache instance (empty memory): 0 compiles.
            calls.clear()
            cache2 = NativeBuildCache.open(root)
            warm = run_once(cache2)
            self.assertEqual([warm["a"].hit, warm["b"].hit, warm["c"].hit], [True, True, True])
            self.assertEqual(len(calls), 0)
            for name in ("a", "b", "c"):
                self.assertEqual(warm[name].digest, cold[name].digest)
                self.assertEqual(warm[name].data, cold[name].data)

            # 3. Edit A -> only A and dependent B rebuild; independent C hits warm.
            calls.clear()
            a_file.write_text("pub fn val() -> i64 { 50 }\nfn main() -> i64 { val() }\n")
            edited = run_once(cache2)
            self.assertEqual([edited["a"].hit, edited["b"].hit, edited["c"].hit], [False, False, True])
            self.assertEqual(len(calls), 2)
            self.assertNotEqual(edited["a"].digest, cold["a"].digest)
            self.assertNotEqual(edited["b"].digest, cold["b"].digest)
            self.assertEqual(edited["c"].digest, cold["c"].digest)
            exe_b = base / "run-b-edited"
            exe_b.write_bytes(edited["b"].data)
            exe_b.chmod(0o555)
            self.assertEqual(subprocess.run(isolated_command(exe_b), capture_output=True, env={}).returncode, 51)

            # 4. Revert A -> A, B and C all hit warm with 0 compiles.
            calls.clear()
            a_file.write_text("pub fn val() -> i64 { 41 }\nfn main() -> i64 { val() }\n")
            reverted = run_once(cache2)
            self.assertEqual([reverted["a"].hit, reverted["b"].hit, reverted["c"].hit], [True, True, True])
            self.assertEqual(len(calls), 0)
            self.assertEqual(reverted["b"].digest, cold["b"].digest)

    def test_refuses_missing_changed_wrong_format_and_tampered_inputs(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-nbc-refuse-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            cache = NativeBuildCache.open(root)
            gen = root / "packs" / "g0"

            # Missing source file refuses with zero cache writes.
            with self.assertRaises(Refused):
                cache.build_component(ComponentSpec(name="missing", units=(("main", base / "nope.hirsel"),)))
            self.assertEqual(list(gen.iterdir()), [])

            # Source modified during build refuses with zero cache writes.
            mut_file = base / "mut.hirsel"
            mut_file.write_text("fn main() -> i64 { 1 }\n")

            def mutating_builder(producer, units, work):
                mut_file.write_text("fn main() -> i64 { 2 }\n")
                return b"synthetic-artifact"

            with self.assertRaises(Refused):
                cache.build_component(ComponentSpec(name="mut", units=(("main", mut_file),)), builder=mutating_builder)
            self.assertEqual(list(gen.iterdir()), [])

            # Populate one valid entry using synthetic builder.
            good_file = base / "good.hirsel"
            good_file.write_text("fn main() -> i64 { 7 }\n")
            spec = ComponentSpec(name="good", units=(("main", good_file),))
            built = cache.build_component(spec, builder=lambda p, u, w: b"valid-bytes")
            self.assertFalse(built.hit)
            pack_path = built.pack_path
            orig = pack_path.read_bytes()

            # Wrong secret key refuses.
            wrong_key_cache = NativeBuildCache.open(root, secret=os.urandom(32), create=False)
            with self.assertRaises(Refused):
                wrong_key_cache.build_component(spec, builder=lambda p, u, w: b"should-not-run")

            # Tampered MAC tag refuses.
            bad_tag = bytearray(orig)
            bad_tag[-80] ^= 1
            pack_path.chmod(0o600)
            pack_path.write_bytes(bytes(bad_tag))
            with self.assertRaises(Refused):
                cache.build_component(spec, builder=lambda p, u, w: b"should-not-run")

            # Tampered payload byte refuses.
            bad_pay = bytearray(orig)
            bad_pay[24] ^= 1
            pack_path.write_bytes(bytes(bad_pay))
            with self.assertRaises(Refused):
                cache.build_component(spec, builder=lambda p, u, w: b"should-not-run")

            # Truncated pack refuses.
            pack_path.write_bytes(orig[:-1])
            with self.assertRaises(Refused):
                cache.build_component(spec, builder=lambda p, u, w: b"should-not-run")

            # Symlinked pack refuses.
            pack_path.unlink()
            outside = base / "outside.hpack"
            outside.write_bytes(orig)
            pack_path.symlink_to(outside)
            with self.assertRaises(Refused):
                cache.build_component(spec, builder=lambda p, u, w: b"should-not-run")
            pack_path.unlink()

            # Wrong FORMAT version (format 2) refuses.
            bad_root = base / "old-cache"
            bad_root.mkdir(mode=0o700)
            (bad_root / "FORMAT").write_bytes(b"hirsel store 2\ncapacity 100\n")
            with self.assertRaises(Refused):
                NativeBuildCache.open(bad_root, create=True)

            # Non-0700 root refuses.
            loose_root = base / "loose-cache"
            loose_root.mkdir(mode=0o755)
            os.chmod(loose_root, 0o755)
            with self.assertRaises(Refused):
                NativeBuildCache.open(loose_root, create=True)

    def test_lookup_miss_does_not_scan_unrelated_packs(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-nbc-miss-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            src = base / "main.hirsel"
            src.write_text("fn main() -> i64 { 11 }\n")
            spec = ComponentSpec(name="miss-check", units=(("main", src),))
            with NativeBuildCache.open(root) as cache:
                built = cache.build_component(spec, builder=lambda p, u, w: b"cached-bytes")
                self.assertFalse(built.hit)
                scope = bytes.fromhex(built.scope)
                with patch.object(cache, "_run_tool", side_effect=AssertionError("miss scanned packs")):
                    self.assertIsNone(cache.lookup(scope, b"\x00" * 32))


if __name__ == "__main__":
    unittest.main()
