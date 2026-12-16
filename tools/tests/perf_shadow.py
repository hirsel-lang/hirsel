"""Offline change masks and planner isolation. No physical acquisition."""

from copy import deepcopy
from datetime import datetime, timedelta, timezone
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import perf_nightly as fixture
from lib.atomic import atomic_write_json
from perf_board import incremental as keys, nightly, planner, render, shadow, shadow_evidence as evidence, wire
from perf_producer import digest as producer_digest

BASE, HEAD, NIGHT = fixture.BASE, fixture.HEAD, fixture.NIGHT
PREVIOUS = "2026-12-07"
NOW = datetime(2026, 12, 8, 21, tzinfo=timezone.utc)
ARENA = "arena/Hash"
CROSS = "cross-place/read-only"
ROWS = {ARENA: fixture.RATIO, fixture.ROW: fixture.RATIO, "pool/A": fixture.RATIO,
        "core-std/sha256": {"wall": 1.0, "hirsel_ns": 200, "sota_ns": 200},
        fixture.COUNTED: {"over": 0, "missed_arrivals": 0}, CROSS: dict.fromkeys(nightly.row_metrics(CROSS), 100)}
SAMPLES = {row: fixture.sample(fixture.C1, dict(metrics)) for row, metrics in ROWS.items()}
BUNDLES = {"base": "7" * 64, "head": "8" * 64}
EXTERNAL = {"tools": "1" * 64, "libraries": "2" * 64, "generated": "3" * 64}
FILES = [("tools/perf-i9-lease", "100755", "0" * 64), ("crates/runtime/src/lib.rs", "100644", "1" * 64)]
FAMILIES = ["arena", "awfy", "core-std", "frames", "cross-place"]


def windows(root, night, base, head, change=None):
    files = []
    for index in range(3 if base == head else 5):
        pair = fixture.receipt(index, deepcopy(SAMPLES), deepcopy(SAMPLES), night=night, base=base, head=head)
        if base == head:
            pair["mode"] = "aa"
            pair["arms"]["base"]["kit_sha256"] = BUNDLES["head"]
        if change:
            change(index, pair)
        file = root / night / str(index) / "pair.json"
        atomic_write_json(file, pair)
        files.append(file)
    return files


class Masks(unittest.TestCase):
    def setUp(self):
        self.state = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.root = self.state / "nightly"
        atomic_write_json(self.state / "deployment.json", {"placements": {"kiln-language": {
            "reservation": fixture.RESERVATION}}})
        initial = "a" * 40
        nightly.summarize(self.state, "2026-12-05", None, initial, "rebased", [])
        self.controls = windows(self.state, "2026-12-06", initial, initial)
        for row in ROWS:
            nightly.admit(self.state, row, planner.bounds(row), self.controls)
        files = windows(self.state, PREVIOUS, initial, BASE)
        previous = nightly.summarize(self.state, PREVIOUS, initial, BASE, "complete", files)
        self.snapshot = evidence.ledger(self.state, NIGHT)
        self.origin = {"head": BASE, "policy": self.snapshot["policy"], "pairs": previous["pairs"],
                       "measured_at": "2026-12-07T20:44:00Z", "anchor_digest": fixture.digest_file(self.root / "latest.json"),
                       "history_digest": keys.digest("history", self.snapshot["slots"])}
        self.prior = self.inputs()

    def inputs(self, mask=(), **changes):
        pins = {kit: {"tree": ("a" if name in mask else "b") * 64, "manifest": "c" * 64}
                for name, kit in keys.KITS.items()}
        kwargs = dict(pins=pins, build=keys.partition(FILES), staged=keys.partition(FILES),
                      contracts=dict.fromkeys(ROWS, fixture.C1), policy=self.origin["policy"], failures={},
                      host=fixture.E1, external=EXTERNAL, ladders={row: planner.bounds(row) for row in ROWS})
        return keys.inputs(**(kwargs | changes))

    def freeze(self, mask=(), now=NOW, **changes):
        current = self.inputs(mask, **changes)
        return keys.select(BASE, HEAD, BUNDLES, self.prior, current, self.origin, now) | {
            "snapshot": self.snapshot, "origin": self.origin}

    def record(self, change=None):
        files = windows(self.root / "evidence" / NIGHT / "box", NIGHT, BASE, HEAD, change)
        actual = nightly.summarize(self.state, NIGHT, BASE, HEAD, "complete", files)
        return actual, nightly.windows(files, 5, "ab")

    def compare(self, frozen, actual, pairs, now=NOW):
        with tempfile.TemporaryDirectory() as tmp:
            return shadow.compare(self.state, Path(tmp), frozen, actual, pairs, now)

    def test_all_32_masks_freeze_before_outcomes_and_replay_only_selected_observations(self):
        choices = [[name for bit, name in enumerate(FAMILIES) if bits & 1 << bit] for bits in range(32)]
        frozen = [self.freeze(mask, now=NOW - timedelta(hours=2)) for mask in choices]
        self.assertEqual(len({f["selection"] for f in frozen}), 32)
        actual, pairs = self.record()
        for mask, decision in zip(choices, frozen):
            with self.subTest(mask=mask):
                self.assertEqual(decision["proposed_mask"], mask)
                selected = {row for row in ROWS if ("awfy" if row.startswith("pool/") else row.split("/")[0]) in mask}
                with (mock.patch.object(nightly, "summarize", wraps=nightly.summarize) as scorer,
                      mock.patch.object(shadow, "project", wraps=shadow.project) as project):
                    result = self.compare(decision, actual, pairs)
                self.assertEqual(len(scorer.call_args_list), 2 if mask == FAMILIES else 1)
                for call in scorer.call_args_list:
                    self.assertNotEqual(call.args[0], self.state)
                    self.assertEqual([fixture.digest_file(p) for p in call.args[5]], actual["pairs"])
                self.assertEqual(result["reference_diffs"], [])
                self.assertEqual(result["selected_diffs"], [])
                self.assertEqual(result["projected_savings"]["rows"], len(ROWS) - len(selected))
                if mask == FAMILIES:
                    self.assertFalse(project.called)
                    self.assertEqual(result["field_diffs"], [])
                    self.assertIn("FULL only", result["inconclusive_cases"])
                    continue
                self.assertEqual(project.call_args.args[2].keys(), selected)
                self.assertEqual(result["historical"]["rows"], sorted(ROWS.keys() - selected))
                self.assertEqual(result["historical"]["head"], BASE)
                self.assertEqual(result["historical"]["pairs"], self.origin["pairs"])
                self.assertEqual(result["historical"]["measured_at"], "2026-12-07T20:44:00Z")
                self.assertEqual(result["historical"]["age_seconds"], 86400 + 16 * 60)
                diff = {tuple(d["path"]): d for d in result["field_diffs"]}
                self.assertEqual(diff["record", "measured"]["candidate"], len(selected))
                self.assertEqual(diff["next_base",]["candidate"], BASE)
                self.assertIn(("render",), diff)
                self.assertFalse({"policy", "eligible"} & {path[0] for path in diff})
                self.assertEqual(result["inconclusive_cases"], [] if mask else ["empty selection"])

    def test_hidden_five_pair_regression_and_four_pair_partial(self):
        frozen = self.freeze(["frames"])
        token = keys.digest("snapshot", frozen)

        def regress(index, pair):
            pair["arms"]["head"]["samples"][ARENA]["metrics"]["instructions"] = 1021
            if index < 4:
                pair["arms"]["head"]["samples"][fixture.ROW]["metrics"]["cycles"] = 1500

        actual, pairs = self.record(regress)
        result = self.compare(frozen, actual, pairs)
        self.assertEqual(keys.digest("snapshot", frozen), token)
        self.assertEqual(result["hidden_regression_flags"], [ARENA + "/instructions", fixture.ROW + "/cycles"])
        self.assertIn({"path": ["record", "suspects", 0], "full": actual["suspects"][0]}, result["field_diffs"])
        self.assertEqual(result["recommendation"], "FULL")
        self.assertEqual(result["selected_diffs"], [])

    def test_timeout_strike_and_retirement_never_enter_skipped_history(self):
        frozen = self.freeze(["core-std"])

        def fail(index, pair):
            for arm in pair["arms"].values():
                del arm["samples"][fixture.ROW]
            if index == 0:
                pair["arms"]["head"]["samples"][ARENA] = fixture.sample(fixture.C1, outcome="timeout")

        actual, pairs = self.record(fail)
        result = self.compare(frozen, actual, pairs)
        self.assertEqual(result["timeout_control_flags"], [
            {"lease": pairs[0]["lease"], "arm": "head", "row": ARENA, "skipped": True}])
        diff = {tuple(d["path"]): d for d in result["field_diffs"]}
        self.assertNotIn("candidate", diff["record", "failures", ARENA])
        self.assertEqual(diff["record", "retired", 0]["full"], fixture.ROW)
        self.assertEqual(diff["policy", fixture.ROW]["candidate"], self.origin["policy"][fixture.ROW])
        self.assertEqual(result["historical"]["head"], BASE)
        self.assertEqual(result["reference_diffs"], [])
        timeout = self.compare(frozen, {"outcome": "timeout"}, [])
        self.assertEqual(timeout["timeout_control_flags"], [{"outcome": "timeout"}])
        self.assertTrue(timeout["inconclusive_cases"])

    def test_expiry_at_freeze_and_completion_and_renderer_silence(self):
        instant = datetime.fromisoformat(self.origin["measured_at"])
        expiry = instant + timedelta(hours=72)
        later = expiry + timedelta(microseconds=1)
        frozen = self.freeze(["awfy"], now=expiry)
        self.assertEqual(frozen["mode"], "SUBSET")
        for now in (later, instant - timedelta(seconds=1)):
            self.assertEqual(self.freeze(now=now)["mode"], "FULL")
        actual, pairs = self.record()
        self.assertIn("expired at completion", self.compare(frozen, actual, pairs, later)["inconclusive_cases"])
        boundary = datetime(2026, 12, 10, tzinfo=timezone.utc)
        self.assertNotIn("Nightly stale", render.nightly(self.state, boundary))
        self.assertIn("Nightly stale", render.nightly(self.state, boundary + timedelta(microseconds=1)))

    def test_harness_without_method_change_shared_runtime_policy_and_missing_proof(self):
        def changed(path):
            return keys.partition([*FILES, (path, "100644", sha256(b"apart 2 GiB").hexdigest())])
        self.assertEqual(self.freeze(staged=changed("bench/cross-place/cross_place_bench.py"))["proposed_mask"],
                         ["cross-place"])
        self.assertEqual(self.freeze(build=changed("core/langarena/app.hirsel"))["proposed_mask"], ["arena"])
        for change in (dict(staged=changed("bench/awfy/perf_pair.py")), dict(build=changed("crates/runtime/new.rs")),
                       dict(host=fixture.E2), dict(external=None), dict(external=EXTERNAL | {"libraries": fixture.E2}),
                       dict(contracts=dict.fromkeys(ROWS, fixture.C2)), dict(failures={ARENA: {"count": 1}}),
                       dict(ladders={}), dict(policy=self.origin["policy"] | {ARENA: {}})):
            with self.subTest(component=list(change)):
                self.assertEqual(self.freeze(**change)["mode"], "FULL")
        for key in self.origin:
            decision = keys.select(BASE, HEAD, BUNDLES, self.prior, self.prior,
                                   {k: v for k, v in self.origin.items() if k != key}, NOW)
            self.assertEqual(decision["mode"], "FULL", key)
        for reason in ("rebase", "policy changed", "partial receipt", "active drift", "stale", "invalid pins"):
            decision = keys.select(BASE, HEAD, BUNDLES, self.prior, self.prior, self.origin, NOW, [reason])
            self.assertEqual((decision["mode"], decision["guards"]), ("FULL", []))

    def test_uncovered_rows_force_the_whole_kit_and_do_not_gain_admission(self):
        del self.origin["policy"]["pool/A"]
        self.prior = self.inputs()
        decision = self.freeze()
        self.assertEqual(decision["proposed_mask"], ["awfy"])
        self.assertEqual(decision["rows"], [fixture.ROW, "pool/A"])

    def test_validated_inputs_freeze_before_a_changed_policy_and_dispatch(self):
        manifest = keys.partition(FILES)
        staged = "f" * 40
        request = {"base": BASE, "head": HEAD, "staged": staged, "night": NIGHT, "expected": [{"kits": BUNDLES}]}
        pins = {kit: {"tree": "b" * 64, "manifest": "c" * 64} for kit in keys.KITS.values()}
        archived = {"pins": {"head": pins}}
        current = {"pins": {"base": pins, "head": pins | {"frames": pins["frames"] | {"tree": "a" * 64}}},
                   "contracts": [[row, fixture.C1] for row in ROWS]}
        prior = {"snapshot": self.snapshot, "current": self.prior, "inputs": archived, "staged": staged}
        previous = {"night": PREVIOUS, "schema": keys.SCHEMA, "frozen": prior, "pairs": self.origin["pairs"],
                    "snapshot_digest": keys.digest("snapshot", prior), "host": fixture.E1, "dispatch": staged}
        with (mock.patch.object(evidence, "plans", return_value=current),
              mock.patch.object(evidence, "verify_build"),
              mock.patch.object(evidence, "sources", return_value=(manifest, manifest)),
              mock.patch.object(shadow, "origin_inputs", return_value=(fixture.E1, self.origin, archived))):
            frozen = shadow.freeze(self.state, request, NOW, previous, self.state / "aa", closure=EXTERNAL)
            refused = shadow.freeze(self.state, request, NOW, previous, self.state / "aa-2")
        self.assertEqual(refused["mode"], "FULL")
        self.assertFalse(refused["guards"])
        self.assertEqual(frozen["proposed_mask"], ["frames"])
        token = keys.digest("snapshot", frozen)
        bundle = {"schema": keys.SCHEMA, "night": NIGHT, "snapshot_digest": token, "frozen": frozen}
        policy = deepcopy(self.origin["policy"])
        policy[ARENA]["bound"] = 0.05
        atomic_write_json(self.root / "admission.json", policy)
        self.record()
        with mock.patch.object(evidence, "epoch", return_value=fixture.E2):
            result = shadow.finish(self.state, {"night": NIGHT, "token": token, "dispatch": HEAD}, NOW,
                                   bundle, self.state / "replay")
        self.assertEqual(result["frozen"]["proposed_mask"], ["frames"])
        self.assertEqual(result["recommendation"], "FULL")
        self.assertIn("pre-night policy or history changed", result["inconclusive_cases"])
        self.assertIn("host epoch unconfirmed or changed", result["inconclusive_cases"])
        self.assertIn("changed or unconfirmed dispatch revision", result["inconclusive_cases"])
        self.assertEqual((result["projected_savings"]["rows"], result["actual_work"]["measured_rows"]), (5, 6))

    def test_controls_third_strike_requalification_and_history_guard(self):
        with self.assertRaisesRegex(ValueError, "independent pair"):
            nightly.admit(self.state, ARENA, [0.03], self.controls[:1])
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(evidence.controls(self.root, self.snapshot["policy"], Path(tmp))[ARENA], [0.03])
        base = BASE
        for day in range(8, 11):
            night, head = f"2026-12-{day:02}", str(day - 7) * 40
            files = windows(self.state, night, base, head, lambda i, p: p["arms"]["head"]["samples"].pop(ARENA))
            record = nightly.summarize(self.state, night, base, head, "complete", files)
            base = head
        self.assertEqual(record["evicted"], [ARENA])
        self.assertNotIn(ARENA, nightly.eligibility(self.root, record)[0])
        with self.assertRaisesRegex(ValueError, "three new"):
            nightly.admit(self.state, ARENA, [0.03], self.controls)
        nightly.admit(self.state, ARENA, [0.03], windows(self.state, "2026-12-11", head, head))
        self.assertNotIn(ARENA, nightly.eligibility(self.root, record)[1])
        self.assertIn(ARENA, nightly.eligibility(self.root, record)[0])

    def test_day_fifteen_keeps_only_fourteen_and_skipped_drift_breaks(self):
        base = BASE
        for day in range(8, 23):
            night, head = f"2026-12-{day:02}", f"{day:040x}"
            def rise(index, pair):
                pair["arms"]["head"]["samples"][ARENA]["metrics"]["instructions"] = 1010
            files = windows(self.state, night, base, head, rise)
            record = nightly.summarize(self.state, night, base, head, "complete", files)
            base = head
        self.assertEqual((record["drift"][0]["nights"], record["drift"][0]["since"]), (14, "2026-12-09"))
        self.assertEqual(shadow.project(self.snapshot, [], {})["drift"], [])


class PlannerShadow(unittest.TestCase):
    def run_planner(self, enabled, crash=None):
        night = fixture.Night(self, {fixture.ROW: (fixture.C1, fixture.E1, dict.fromkeys(fixture.RATIO, 0), 0.03)})
        night.test = self
        atomic_write_json(night.root / "latest.json", fixture.anchor_night(BASE))
        run = fixture.planned(night, HEAD)
        run.produce(BASE, night.root / "evidence/base/build")
        artifact = night.state / "nightly-shadow/observation.json"
        builds = run.kiln.build
        calls = []
        frozen = []
        def build(commit, directory):
            calls.append("build")
            (directory / "outputs.json").touch()
            return builds(commit, directory)

        def dispatch(lock, **request):
            calls.append("dispatch")
            if enabled and crash != "freeze":
                before = evidence.read(artifact)
                self.assertEqual(before["phase"], "frozen")
                self.assertEqual(before["frozen"]["mode"], "FULL")
                self.assertEqual(before["frozen"]["proposed_mask"], FAMILIES)
                self.assertEqual(before["frozen"]["inputs"]["preflight"], request["expected"][0])
                frozen.append(before["frozen"])
            return "d" * 40

        def finish(name, directory):
            calls.append("fetch")
            box = directory / "box"
            for index in range(5):
                row = {fixture.ROW: SAMPLES[fixture.ROW]}
                atomic_write_json(box / str(index + 1) / "pair.json", fixture.receipt(index, row, row))
            atomic_write_json(box / "acquired.json", {"outcome": "complete", "reason": None,
                                                      "sealed": [1, 2, 3, 4, 5], "waits": []})
            return box

        original = subprocess.run
        def isolated(command, **kwargs):
            if "perf_board.shadow" in command and wire.decode(kwargs["input"])["phase"] == crash:
                return subprocess.CompletedProcess(command, -11, stdout=b"", stderr=b"")
            return original(command, **kwargs)

        with (mock.patch.dict(os.environ, {"HIRSEL_PERF_NIGHTLY_SHADOW": "1" if enabled else ""}),
              mock.patch.object(run.kiln, "build", side_effect=build),
              mock.patch.object(run, "stage", return_value="e" * 40),
              mock.patch.object(run, "finish", side_effect=finish),
              mock.patch.object(run, "measure_flows") as flows,
              mock.patch.object(planner.controller, "dispatch", side_effect=dispatch),
              mock.patch.object(subprocess, "run", side_effect=isolated),
              mock.patch.object(planner, "summarize", wraps=nightly.summarize) as scorer):
            actual = run.run()
        self.assertEqual(calls, ["build", "dispatch", "fetch"])
        self.assertEqual((flows.call_count, scorer.call_count, len(scorer.call_args.args[5])), (1, 1, 5))
        self.assertEqual((actual["outcome"], actual["measured"], actual["failures"]), ("complete", 1, {}))
        self.assertEqual(evidence.read(night.root / "latest.json"), actual)
        self.assertEqual(nightly.anchor(night.root)["head"], HEAD)
        if not enabled:
            self.assertFalse(artifact.parent.exists())
        elif crash:
            failure = evidence.read(artifact.parent / "failure.json")
            self.assertEqual((failure["phase"], failure["recommendation"]), (crash, "FULL"))
            self.assertIn("-11", failure["error"])
        else:
            report = evidence.read(artifact)
            self.assertEqual(report["phase"], "compared")
            self.assertEqual(report["frozen"], frozen[0])
            self.assertEqual(report["dispatch"], "d" * 40)
            self.assertIn("changed or unconfirmed dispatch revision", report["inconclusive_cases"])
            self.assertEqual(report["actual_work"], {"builds": 1, "leases": 5, "sealed_pairs": 5,
                                                     "measured_rows": 1, "outcome": "complete"})
            self.assertEqual(report["projected_savings"]["rows"], 0)
            self.assertEqual((report["reference_diffs"], report["field_diffs"]), ([], []))

    def test_planner_default_and_opt_in_both_score_one_full_night(self):
        for enabled in (False, True):
            with self.subTest(enabled=enabled):
                self.run_planner(enabled)

    def test_observer_crash_in_either_phase_never_changes_production(self):
        for phase in ("freeze", "finish"):
            with self.subTest(crash=phase):
                self.run_planner(True, phase)

    def test_corruption_under_equal_pins_and_frozen_snapshot_tampering(self):
        night = fixture.Night(self, {})
        night.test = self
        run = fixture.planned(night, HEAD)
        directory = night.root / "evidence" / NIGHT
        for commit in (BASE, HEAD):
            run.produce(commit, directory / commit)
        first = ["base", "head"] if datetime.fromisoformat(NIGHT).toordinal() % 2 == 0 else ["head", "base"]
        planner.write_plans(directory / "plans", run.store, fixture.RESERVATION, BASE, HEAD,
                            [first, first[::-1], first, first[::-1], first])
        inputs = evidence.plans(night.root, NIGHT, BASE, HEAD, fixture.RESERVATION)
        self.assertIn("frames", inputs["pins"]["head"])
        path = directory / "plans/head/frames/kit/frames/notes"
        path.chmod(0o644)
        path.write_text("changed")
        with self.assertRaisesRegex(ValueError, "tree differs"):
            evidence.plans(night.root, NIGHT, BASE, HEAD, fixture.RESERVATION)
        atomic_write_json(night.root / "nights" / (NIGHT + ".json"), {})
        frozen = {"proposed_mask": FAMILIES}
        token = keys.digest("snapshot", frozen)
        bundle = {"schema": keys.SCHEMA, "night": NIGHT, "snapshot_digest": token, "frozen": {"proposed_mask": []}}
        with self.assertRaisesRegex(ValueError, "frozen selection changed"):
            shadow.finish(night.state, {"night": NIGHT, "token": token}, NOW, bundle, night.state)

    def test_host_method_boot_calibration_and_interference(self):
        reservation = fixture.RESERVATION | {"cpu": {"model": 1}, "reserved_cpus": [4, 5, 12], "core_kind": "p"}
        method = {"host": fixture.HOST, "cpu": reservation["cpu"], "reserved_cpus": reservation["reserved_cpus"],
                  "visible_smt_siblings": [12], "microcode": "0xff", "governors": {"4": "performance"}, "kernel": "6"}
        counter = {"value": 1, "running_ns": 10, "active_percent": 100}
        facts = method | {"method": method, "boot": fixture.BOOT, "cpus": reservation["cpus"], "core_kind": "p",
                          "smt_busy_percent": {"12": 0}, "counters": {"4": {"cpu_core/instructions/u": counter,
                                                                            "cpu_core/cycles/u": counter}}}
        pair = {"host": fixture.HOST, "boot": fixture.BOOT, "environment": producer_digest(method)}
        self.assertEqual(len(evidence.host_key(reservation, facts, pair)), 64)
        for changes in ({"boot": "changed"}, {"smt_busy_percent": {"12": 1}}, {"counters": {"4": {}}},
                        {"method": method | {"microcode": "0xaa"}}, {"reserved_cpus": [4, 12]}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                evidence.host_key(reservation, facts | changes, pair)


if __name__ == "__main__":
    unittest.main()
