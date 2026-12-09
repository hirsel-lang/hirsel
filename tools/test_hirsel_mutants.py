#!/usr/bin/env python3
"""Unit tests for tools/hirsel_mutants.py."""

import contextlib
import io
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import hirsel_mutants  # noqa: E402


SAMPLE = """\
const LIMIT: u64 = 10

pub fn step(mut cache: Cache, x: u64) -> bool {
    // comment: x < 1 && y > 0
    let label = "a >= b || c != 0"
    if cache.frequency != 0 && x < cache.limit {
        cache.frequency = 0
        cache.warm_on = false
        let next = x + 1
        return next >= 2
    }
    false
}
"""


class HirselMutantsTests(unittest.TestCase):
    def test_four_operator_classes_and_ignores_comments_strings_arrows(self):
        mutants = hirsel_mutants.generate_mutants(SAMPLE)
        kinds = {m.kind for m in mutants}
        self.assertEqual(kinds, {"cmp", "threshold", "reset", "bool"})

        # Never mutates comments, strings, const declarations, or `->` arrows.
        self.assertFalse(any(m.line in (1, 3, 4, 5) for m in mutants), mutants)

        # Motivating S3-FIFO mutations: `!= 0` -> `> 1` and `cache.frequency = 0` omission.
        self.assertTrue(
            any(m.kind == "threshold" and "frequency > 1" in m.after for m in mutants),
            mutants,
        )
        self.assertTrue(
            any(m.kind == "reset" and "cache.frequency = 0" in m.before and "// mutant:" in m.after for m in mutants),
            mutants,
        )
        self.assertTrue(
            any(m.kind == "reset" and "cache.warm_on = false" in m.before for m in mutants),
            mutants,
        )
        self.assertTrue(
            any(m.kind == "bool" and "||" in m.after for m in mutants),
            mutants,
        )
        self.assertTrue(
            any(m.kind == "cmp" and "<=" in m.after for m in mutants),
            mutants,
        )

    def test_apply_mutant_replaces_single_line_preserving_length(self):
        mutants = hirsel_mutants.generate_mutants(SAMPLE)
        patched = hirsel_mutants.apply_mutant(SAMPLE, mutants[0])
        self.assertEqual(len(patched.splitlines()), len(SAMPLE.splitlines()))
        self.assertNotEqual(patched, SAMPLE)

    def test_function_filter(self):
        src = "fn a(x: u64) -> bool { x < 1 }\nfn b(x: u64) -> bool { x > 2 }\n"
        only_b = hirsel_mutants.generate_mutants(src, functions=("b",))
        self.assertTrue(only_b)
        self.assertTrue(all(m.line == 2 for m in only_b))

    def test_classify_run_distinguishes_killed_survived_unviable(self):
        self.assertEqual(hirsel_mutants.classify_run(0, "", "")[0], "survived")
        killed_json = json.dumps({"result": {"tests": [{"definition": "store@1/store/t1", "passed": False}]}})
        status, detail = hirsel_mutants.classify_run(1, killed_json, "")
        self.assertEqual((status, detail), ("killed", "store@1/store/t1"))
        status, detail = hirsel_mutants.classify_run(1, "", "error: type mismatch")
        self.assertEqual((status, detail), ("unviable", "error: type mismatch"))

    def test_list_cli_on_store_tiered_cache(self):
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = hirsel_mutants.main(["--target", "store-tiered-cache", "--list"])
        self.assertEqual(rc, 0)
        out = buf.getvalue()
        self.assertIn("[cmp]", out)
        self.assertIn("[threshold]", out)
        self.assertIn("[reset]", out)
        self.assertIn("[bool]", out)


if __name__ == "__main__":
    unittest.main()
