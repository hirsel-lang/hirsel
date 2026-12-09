#!/usr/bin/env python3
"""Unit tests for tools/rust_mutants.py."""

import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import rust_mutants  # noqa: E402


class RustMutantsTests(unittest.TestCase):
    def test_allowlist_has_five_existing_files(self):
        self.assertEqual(len(rust_mutants.ALLOWLIST), 5)
        self.assertEqual(rust_mutants.validate_allowlist(ROOT), [])
        files = {target.file for target in rust_mutants.ALLOWLIST}
        self.assertEqual(
            files,
            {
                "crates/hirsel-rt-host/src/os_tls/cache.rs",
                "crates/hirsel-guard/src/admission/budget.rs",
                "crates/hirsel-code/src/slot.rs",
                "crates/hirsel-client-tap/src/lib.rs",
                "crates/hirsel-core-ir/src/ir/residue/domain.rs",
            },
        )

    def test_build_command_and_client_tap_cfg(self):
        tap = rust_mutants.TARGETS_BY_NAME["client_tap"]
        cmd, env = rust_mutants.build_command(tap, Path("/tmp/out"), jobs=4, timeout_multiplier=3)
        self.assertEqual(cmd[:4], ["cargo", "mutants", "--file", "crates/hirsel-client-tap/src/lib.rs"])
        self.assertIn("-p", cmd)
        self.assertIn("hirsel-client-tap", cmd)
        self.assertEqual(env.get("RUSTFLAGS"), "--cfg hirsel_tap")
        self.assertEqual(cmd[-2:], ["--", "--lib"])

    def test_dry_run_prints_all_allowlisted_commands(self):
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = rust_mutants.main(["--dry-run", "-j", "2"])
        self.assertEqual(rc, 0)
        lines = [line for line in buf.getvalue().splitlines() if line.strip()]
        self.assertEqual(len(lines), 5)
        for target in rust_mutants.ALLOWLIST:
            self.assertTrue(any(target.file in line for line in lines), target.file)

    def test_summarize_outcomes_counts_and_markdown(self):
        target = rust_mutants.TARGETS_BY_NAME["guard_budget"]
        payload = {
            "outcomes": [
                {"scenario": "Baseline", "summary": "Success"},
                {"scenario": {"Mutant": {"span": {"start": {"line": 68}}, "replacement": "<="}}, "summary": "CaughtMutant"},
                {"scenario": {"Mutant": {"span": {"start": {"line": 97}}, "replacement": "<"}}, "summary": "MissedMutant"},
                {"scenario": {"Mutant": {"span": {"start": {"line": 85}}, "replacement": "true"}}, "summary": "Timeout"},
                {"scenario": {"Mutant": {"span": {"start": {"line": 12}}, "replacement": "()"}}, "summary": "Unviable"},
            ]
        }
        with tempfile.TemporaryDirectory() as tmp:
            outcomes = Path(tmp) / "outcomes.json"
            outcomes.write_text(json.dumps(payload), encoding="utf-8")
            summary = rust_mutants.summarize_outcomes(target, outcomes)
        self.assertEqual((summary.caught, summary.missed, summary.timeout, summary.unviable), (1, 1, 1, 1))
        self.assertAlmostEqual(summary.kill_rate, 200.0 / 3.0, places=3)
        md = rust_mutants.format_markdown([summary])
        self.assertIn("guard_budget", md)
        self.assertIn("crates/hirsel-guard/src/admission/budget.rs:97: <", md)


if __name__ == "__main__":
    unittest.main()
