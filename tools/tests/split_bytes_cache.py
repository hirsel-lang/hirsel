"""Run with the installed development binding via python3 -B -m tools.tests.split_bytes_cache."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools.compiler_cycle import split_bytes as split
from tools.compiler_cycle.build_cache import NativeBuildCache
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_bytes

# Independently linked and checked split archives, in the four-member ABI order.
ARCHIVES = {
    "x86_64-unknown-linux-gnu": "8d55ffd750d163261440580005542a94db4e862199e8d8cd334dd47139a39003",
    "aarch64-unknown-linux-gnu": "6b26b79fba661714a8a759d6a496498838a91a08af62daf79d0bd475fade5160",
    "aarch64-apple-darwin": "bc44798578cdd20d1e721e384398bd9dee54f749e3462702d2b1373c39c8dd36",
    "aarch64-apple-ios": "4cda0aa3a2a7724ebde52295c7160ae889685a48cce7e21578512c06b2549711",
    "aarch64-apple-ios-sim": "c2074f6a5e2cd260cad94b2b5df85c48c12adf4a2d2370c037dfada0fa5f4dd0",
}


class SplitCacheTest(unittest.TestCase):
    def test_native_archives(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            entry = root / "kernel_split.hirsel"
            original = (split.SOURCES / entry.name).read_bytes()
            entry.write_bytes(original)

            def build():
                with NativeBuildCache.open(root / "cache") as cache, tempfile.TemporaryDirectory() as work:
                    with patch.object(split, "SOURCES", root):
                        writer, results = split.build(cache, Path(work))
                self.assertEqual({k: sha256_bytes(v.data) for k, v in results.items()}, ARCHIVES)
                print("writer", writer.key, writer.digest, writer.hit,
                      "archive hits", [r.hit for r in results.values()], flush=True)
                return writer, results

            cold, first = build()
            self.assertFalse(cold.hit)
            self.assertFalse(any(row.hit for row in first.values()))
            self.assertEqual(len({row.key for row in first.values()}), len(ARCHIVES))
            with patch.object(split, "cache_root", return_value=root):
                paths = split.materialize(first)
            inodes = [path.stat().st_ino for path in paths]

            with patch.object(split, "archive", side_effect=AssertionError("unexpected archive rebuild")):
                warm, reused = build()
                self.assertTrue(warm.hit)
                self.assertEqual(warm.data, cold.data)
                self.assertTrue(all(row.hit for row in reused.values()))
                with patch.object(split, "cache_root", return_value=root):
                    self.assertEqual(split.materialize(reused), paths)
                    self.assertEqual([path.stat().st_ino for path in paths], inodes)
                    paths[0].unlink()
                    paths[-1].unlink()
                    paths[-1].write_bytes(first["x86_64-unknown-linux-gnu"].data)
                    paths[-1].chmod(0o444)
                    with self.assertRaisesRegex(Refused, "invalid materialized split archive"):
                        split.materialize(reused)
                    self.assertFalse(paths[0].exists())

                entry.write_bytes(original + b"\n// Unchanged object semantics.\n")
                changed, unaffected = build()
                self.assertFalse(changed.hit)
                self.assertNotEqual(changed.key, cold.key)
                self.assertEqual(changed.data, cold.data)
                for target, result in unaffected.items():
                    self.assertTrue(result.hit)
                    self.assertEqual(result.key, first[target].key)

                entry.unlink()
                with self.assertRaises(FileNotFoundError):
                    build()
                entry.write_bytes(original)
                restored, previous = build()
                self.assertTrue(restored.hit)
                self.assertEqual(restored.key, cold.key)
                self.assertTrue(all(row.hit for row in previous.values()))

                pack = first["aarch64-apple-darwin"].pack_path
                data = bytearray(pack.read_bytes())
                data[32] ^= 1
                pack.chmod(0o600)
                pack.write_bytes(data)
                with self.assertRaises(Refused):
                    build()


if __name__ == "__main__":
    unittest.main()
