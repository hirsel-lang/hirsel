"""ci/main and ci/nightly are green iff the failing labels are a subset of the known reds."""

from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import tiers

BASELINE = {
    "gate:store-s1": {"ticket": "FIG-1", "owner": "S&R", "first_red": "aaaa"},
    "gate:fmt-full-tree": {"ticket": "FIG-2", "owner": "Compiler", "first_red": "bbbb"},
}
AREAS = {"gate:": "Compiler", "gate:store-": "S&R", "job:": "Verification"}
WINDOW = "1111111..2222222"


class StatusRule(unittest.TestCase):
    def test_known_reds_only_is_green_and_counted(self):
        state, description, _ = tiers.evaluate(
            {"gate:store-s1", "gate:fmt-full-tree"}, BASELINE, AREAS, WINDOW)
        self.assertEqual((state, description), ("success", "green, 2 of 2 known failures observed"))

    def test_no_reds_is_green(self):
        self.assertEqual(tiers.evaluate(set(), BASELINE, AREAS, WINDOW)[:2],
                         ("success", "green, 0 of 2 known failures observed"))
        self.assertEqual(tiers.evaluate(set(), {}, AREAS, WINDOW)[:2], ("success", "green"))

    def test_partial_run_separates_passes_from_missing_verdicts(self):
        baseline = {**BASELINE, "gate:skipped": BASELINE["gate:store-s1"]}
        needs = {"core": {"result": "failure", "outputs": {"gates": json.dumps(
            {"fmt-full-tree": "failure", "store-s1": "success", "skipped": "skipped"})}}}
        env = {"NEEDS": json.dumps(needs), "WINDOW": WINDOW}
        with tempfile.TemporaryDirectory() as reports, patch.dict(os.environ, env, clear=True), \
                patch.object(tiers, "load_baseline", return_value=(baseline, AREAS)):
            out = Path(reports) / "status.json"
            with redirect_stdout(io.StringIO()) as summary:
                tiers.status("ci/main", reports, out)
            self.assertEqual(json.loads(out.read_text()),
                             {"state": "success", "description": "green, 1 of 3 known failures observed"})
            self.assertIn("Explicit passes (1)\n\n- `gate:store-s1`", summary.getvalue())
            self.assertIn("No verdict (1)\n\n- `gate:skipped`", summary.getvalue())
            os.environ["STRICT"] = "true"
            with redirect_stdout(io.StringIO()):
                tiers.status("ci/main", reports, out)
            self.assertEqual(json.loads(out.read_text())["state"], "failure")

    def test_a_label_outside_the_baseline_is_red_with_window_and_owner(self):
        state, description, lines = tiers.evaluate(
            {"gate:store-s1", "gate:store-no-sync"}, BASELINE, AREAS, WINDOW)
        self.assertEqual(state, "failure")
        self.assertEqual(description, f"1 new red: gate:store-no-sync (S&R) in {WINDOW}")
        self.assertIn("| `gate:store-no-sync` | S&R |", lines)

    def test_failures_read_gates_and_jobs(self):
        needs = {
            "plan": {"result": "success", "outputs": {}},
            "core": {"result": "failure", "outputs": {"gates": json.dumps(
                {"build": "success", "fmt-full-tree": "failure", "h2spec": "skipped"})}},
            "native": {"result": "failure", "outputs": {}},
            "proofs": {"result": "success", "outputs": {}},
        }
        failing, passed = tiers.outcomes(needs)
        self.assertEqual(failing, {"gate:fmt-full-tree", "job:native"})
        self.assertEqual(passed, {"job:plan", "job:proofs", "gate:build"})

    def test_an_entry_without_an_owner_is_refused(self):
        with tempfile.NamedTemporaryFile("w", suffix=".toml") as baseline:
            baseline.write('[areas]\n[reds."//:x"]\nticket = "FIG-1"\nfirst_red = "aaaa"\n')
            baseline.flush()
            with self.assertRaises(ValueError):
                tiers.load_baseline(baseline.name)


class LawBoard(unittest.TestCase):
    """The law board's parts reach the verdict one label per law; a board missing a part's labels or
    with no completed body anywhere is never green."""
    LAW = "law:runner@1/runner/http_stream_route_round_trip"
    BASELINE = {LAW: {"ticket": "FIG-3", "owner": "Network", "first_red": "cccc"}}
    AREAS = {"law:runner@1": "S&R", "law:board:": "Verification"}
    INFRA = ("failure", f"1 new red: law:board:infra (Verification) in {WINDOW}")

    def verdict(self, result, parts):
        """PARTS: one (labels text or None, bodies text or None) per board part."""
        with tempfile.TemporaryDirectory() as reports:
            for index, (labels, bodies) in enumerate(parts, 1):
                directory = Path(reports) / f"{tiers.LAW_PART}-{index}"
                directory.mkdir()
                if labels is not None:
                    (directory / tiers.LAW_LABELS).write_text(labels)
                if bodies is not None:
                    (directory / tiers.LAW_BODIES).write_text(bodies)
            failing, _ = tiers.outcomes({"law-board": {"result": result, "outputs": {}}},
                                        tiers.read_law_board(reports, len(parts)))
        return tiers.evaluate(failing, self.BASELINE, self.AREAS, WINDOW, "ci/nightly")[:2]

    def test_a_red_law_outside_the_baseline_is_red_under_its_own_label(self):
        other = "law:runner@1/runner/test_wire_session"
        self.assertEqual(self.verdict("failure", [(json.dumps([self.LAW]), "3"), (json.dumps([other]), "1")]),
                         ("failure", f"1 new red: {other} (S&R) in {WINDOW}"))

    def test_a_baselined_red_law_alone_is_green(self):
        self.assertEqual(self.verdict("failure", [(json.dumps([self.LAW]), "2")]),
                         ("success", "green, 1 of 1 known failures observed"))

    def test_a_part_whose_members_declare_no_tests_is_green_beside_parts_that_ran(self):
        self.assertEqual(self.verdict("success", [("[]", "0"), ("[]", "4")]),
                         ("success", "green, 0 of 1 known failures observed"))

    def test_a_board_with_no_labels_is_never_green(self):
        for result, labels in (("failure", None), ("cancelled", None), ("success", None),
                               ("failure", "[]"), ("failure", '{"law": 1}'), ("failure", "[\"//:x\"]")):
            with self.subTest(result=result, labels=labels):
                self.assertEqual(self.verdict(result, [(labels, None)]), self.INFRA)

    def test_a_missing_part_or_no_body_anywhere_is_board_infra_beside_the_named_reds(self):
        for parts in ([(json.dumps([self.LAW]), "5"), (None, None)],
                      [(json.dumps([self.LAW]), "5"), ("[]", None)],
                      [(json.dumps([self.LAW]), "5"), ("[]", "true")],
                      [(json.dumps([self.LAW]), "0"), ("[]", "0")]):
            with self.subTest(parts=parts):
                self.assertEqual(self.verdict("failure", parts), self.INFRA)


class TestedBase(unittest.TestCase):
    def test_the_newest_ci_main_is_found_however_far_back_it_is(self):
        history = [f"{i:040x}" for i in range(400)]
        real_run, real_completed = tiers.run, tiers.completed
        tiers.run = lambda *command: "\n".join(history)
        tiers.completed = lambda repo, shas, contexts: {history[130]} & set(shas)
        try:
            self.assertEqual(tiers.tested("o/r", history[0]), history[130])
        finally:
            tiers.run, tiers.completed = real_run, real_completed


    def test_a_green_ci_sentinel_counts_as_tested_only_in_the_watchdog_set(self):
        # The GraphQL answer for: ci/main failed on c2; ci/sentinel failed on c0 and passed on c1.
        shas = ["0" * 40, "1" * 40, "2" * 40]
        statuses = [{"s1": {"state": "FAILURE"}}, {"s0": None, "s1": {"state": "SUCCESS"}},
                    {"s0": {"state": "FAILURE"}, "s1": None}]
        answer = {"data": {"repository": {f"c{i}": {"oid": sha, "status": status}
                                          for i, (sha, status) in enumerate(zip(shas, statuses))}}}
        real_run = tiers.run
        tiers.run = lambda *command: json.dumps(answer)
        try:
            self.assertEqual(tiers.completed("o/r", shas, tiers.COVERED), {shas[1], shas[2]})
            self.assertEqual(tiers.completed("o/r", shas, tiers.TIER_M), {shas[2]})
        finally:
            tiers.run = real_run


if __name__ == "__main__":
    unittest.main()
