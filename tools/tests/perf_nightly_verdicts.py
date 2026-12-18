"""Nightly verdict, drift, exit-status and display tests.

Fixtures are built by hand with the helpers in perf_nightly; expected verdicts follow from the gate rules.
"""

from contextlib import redirect_stdout
from datetime import datetime, timedelta, timezone
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
import io
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest import mock
from uuid import uuid4

from perf_nightly import (
    BASE, C1, C2, COUNTED, E1, HEAD, HOST, KITS, NIGHT, OTHER, RATIO, RECOVERED, RESERVATION, ROOT, ROW, WRITE_ARM,
    Clock, Kiln, Night, ShutBox, anchor_night, digest_file, planned, produce, receipt, sample, suspected,
    without_release, write_plan)
from perf_board import flows, nightly, planner, render, vopr_status, wire
import perf_pair


class NightlyProbeTest(unittest.TestCase):
    """The comparator probes, recorded by summarize and shown on the page. A suspect needs all five pairs over
    the bound; four of five is partial agreement, which is diagnostic evidence and never a suspect."""

    def night(self, row, base, heads, spreads=0):
        night = Night(self, {row: (C1, E1, dict.fromkeys(base, spreads), 0.03)})
        for index, head in enumerate(heads):
            night.window(index, {row: sample(C1, base)}, {row: sample(C1, base | head)})
        return night, night.record()

    def test_preflight_rows_omitted_from_both_arms_still_count_before_admission(self):
        night = Night(self, {ROW: (C1, E1, dict.fromkeys(RATIO, 0.01), 0.03)})
        for index in range(5):
            samples = {ROW: sample(C1, RATIO)}
            night.window(index, samples, samples)
        record = nightly.summarize(night.state, NIGHT, BASE, HEAD, "complete", night.files,
                                   expected_rows=[ROW, RECOVERED])
        self.assertEqual((record["outcome"], record["missing"]), ("producer-failed", [RECOVERED]))
        self.assertEqual(record["coverage"]["cross-place"]["failed"], 1)
        self.assertEqual((record["admitted"], record["measured"]), (1, 1))
        page = render.nightly(night.state)
        self.assertIn("Measured this run", page)
        self.assertNotIn("the tables below reuse", page)

    def test_incomparable_parent_leaves_other_readings_and_no_strike(self):
        night = Night(self, {ROW: (C1, E1, dict.fromkeys(RATIO, 0.01), 0.03),
                             COUNTED: (C2, E1, {"over": 0, "missed_arrivals": 0}, 0)})
        reason = "frames: incompatible timing method"
        for index in range(5):
            samples = {ROW: sample(C1, RATIO), COUNTED: {"contract": C2, "outcome": "incomparable", "reason": reason}}
            night.window(index, samples, samples)
        record = night.record()
        self.assertEqual((record["outcome"], record["stale"], record["failures"]), ("complete", [COUNTED], {}))
        self.assertEqual(record["readings"], {ROW: dict.fromkeys(RATIO, 0.0)})
        self.assertEqual(record["incomparable"], {COUNTED: reason})
        self.assertIn(reason, render.nightly(night.state))

    def test_identical_controls_of_every_family_are_clean(self):
        rows = {ROW: RATIO, COUNTED: {"over": 0, "missed_arrivals": 0},
                "cross-place/read-only": {f"{arm}_{name}": 2000 for arm in nightly.CROSS_PLACE_ARMS
                                          for name in ("p50_ns", "p99_ns")},
                "core-std/zstd-decode": {"wall": 1.0, "hirsel_ns": 2_000_000, "sota_ns": 2_000_000}}
        night = Night(self, {row: (C1, E1, dict.fromkeys(metrics, 0), 0.03) for row, metrics in rows.items()})
        samples = {row: sample(C1, metrics) for row, metrics in rows.items()}
        for index in range(nightly.PAIR_COUNT):
            night.window(index, samples, samples)
        record = night.record()
        self.assertEqual((record["measured"], record["suspects"], record["partial"], record["drift"]),
                         (4, [], [], []))
        self.assertIn("4/4 admitted rows measured · no suspect in 4 measured rows", render.nightly(night.state))

    def test_one_outlier_is_neither_a_suspect_nor_partial_agreement(self):
        _, record = self.night(ROW, RATIO, [{"wall": 1.6}] + [{}] * 4)
        self.assertEqual((record["suspects"], record["partial"]), ([], []))

    def test_four_of_five_at_sixty_percent_is_partial_agreement_and_five_of_five_a_suspect(self):
        for support in (4, 5):
            with self.subTest(support=support):
                night, record = self.night(ROW, RATIO, [{"wall": 1.6}] * support + [{}] * (5 - support))
                evidence = {f"{ROW}/wall": math.log(1.6)}
                self.assertEqual(suspected(record), evidence if support == 5 else {})
                self.assertEqual(suspected(record, "partial"), evidence if support == 4 else {})
                entry = (record["suspects"] + record["partial"])[0]
                self.assertEqual((entry["support"], entry["pairs"], entry["bound"], entry["spread"]),
                                 (support, 5, math.log1p(0.03), 0))
                page = render.nightly(night.state)
                line = f"- `{ROW}/wall` +60.00% median, {support}/5 pairs over the bound +3.00%, A/A spread 0.00%"
                title = "Suspects: over" if support == 5 else "Partial agreement, diagnostic only (not a gate):"
                self.assertIn(f"{title}", page.split(line)[0].rsplit("\n\n", 1)[-1])
                self.assertIn("1 suspect" if support == 5 else "no suspect in 1 measured row", page)

    def test_count_rows_have_partial_agreement_too(self):
        _, record = self.night(COUNTED, {"over": 0, "missed_arrivals": 0}, [{"over": 2}] * 4 + [{}])
        self.assertEqual((suspected(record), suspected(record, "partial")), ({}, {f"{COUNTED}/over": 2}))

    def test_every_simultaneous_suspect_is_kept_and_the_page_marks_its_cut(self):
        base = {f"{arm}_{name}": value for arm in nightly.CROSS_PLACE_ARMS for name, value in WRITE_ARM.items()}
        night, record = self.night(RECOVERED, base, [{name: value * 6 // 5 for name, value in base.items()}] * 5)
        self.assertEqual({item["metric"] for item in record["suspects"]}, {f"{RECOVERED}/{name}" for name in base})
        readings = [item["reading"] for item in record["suspects"]]
        self.assertEqual(readings, sorted(readings, reverse=True))
        stored = json.loads((night.root / "latest.json").read_text())
        self.assertEqual(len(stored["suspects"]), 21)
        page = render.nightly(night.state)
        listed = page.split("Suspects: over the bound in all five pairs, ranked:\n")[1].split("\n\n")[0].splitlines()
        self.assertEqual(len(listed), render.SHOWN + 1)
        self.assertEqual(listed[-1], f"- 11 more not shown; all 21 are in `nightly/nights/{NIGHT}.json`")
        self.assertIn("· 21 suspects ·", page)


class DriftTest(unittest.TestCase):
    """Nights recorded one after another. The base advances every night, so a slow drift never fails one
    night; it shows only as a sum over comparable nights, which any break in comparability restarts."""

    def setUp(self):
        self.ledger = Night(self, {ROW: (C1, E1, dict.fromkeys(RATIO, 0), 0.03)})
        self.anchor, self.made = BASE, 0

    def admit(self, **changes):
        admission = self.ledger.admitted()
        admission[ROW] |= changes
        (self.ledger.root / "admission.json").write_text(json.dumps(admission))

    def night(self, day, ratio=1.0, outcome="complete"):
        night = f"2026-12-{day:02d}"
        self.made += 1
        head = f"{self.made:040x}"
        files = []
        if outcome == "complete":
            directory = self.ledger.state / night
            directory.mkdir()
            base, after = {ROW: sample(C1, RATIO | {"instructions": 100_000})}, {
                ROW: sample(C1, RATIO | {"instructions": round(100_000 * ratio)})}
            for index in range(nightly.PAIR_COUNT):
                path = directory / f"pair-{index}.json"
                path.write_text(json.dumps(receipt(index, base, after, night=night, base=self.anchor, head=head)))
                files.append(path)
        record = nightly.summarize(self.ledger.state, night, self.anchor, head, outcome, files)
        if outcome in nightly.ANCHORS:
            self.anchor = head
        return record

    def drifted(self, record):
        return {item["metric"]: (item["nights"], item["rising"], item["since"]) for item in record["drift"]}

    def test_one_percent_each_night_drifts_from_the_second_night_and_recovers(self):
        first = self.night(8, 1.01)
        self.assertEqual((first["suspects"], first["drift"]), ([], []))
        second = self.night(9, 1.01)
        self.assertEqual(second["suspects"], [])
        self.assertEqual(self.drifted(second), {f"{ROW}/instructions": (2, 2, "2026-12-08")})
        self.assertAlmostEqual(second["drift"][0]["reading"], 2 * math.log(1.01))
        page = render.nightly(self.ledger.state)
        self.assertIn(f"- `{ROW}/instructions` +2.01% over 2 comparable nights since 2026-12-08 (2 rising), above"
                      " the larger of the bound +2.00% and the 2-night A/A noise +0.00%", page)
        self.assertIn("no suspect in 1 measured row", page)
        recovered = self.night(10, 0.98)
        self.assertEqual((recovered["suspects"], recovered["drift"]), ([], []))

    def test_an_exact_two_percent_sum_is_not_drift(self):
        self.night(8, 1.01)
        self.assertEqual(self.night(9, 1.0099)["drift"], [])

    def test_a_break_in_comparability_restarts_the_sum(self):
        for name, between in (("rebase", lambda: self.night(9, outcome="rebased")),
                              ("failed night", lambda: self.night(9, outcome="producer-failed")),
                              ("missing day", lambda: None),
                              ("requalified row", lambda: self.admit(generation="2026-12-08T23:00:00Z"))):
            with self.subTest(name=name):
                self.setUp()
                self.night(8, 1.01)
                between()
                self.assertEqual(self.night(10, 1.01)["drift"], [])
                self.assertEqual(self.drifted(self.night(11, 1.01)),
                                 {f"{ROW}/instructions": (2, 2, "2026-12-10")})

    def test_a_noisy_row_needs_more_nights_to_drift(self):
        # One night's A/A instruction spread of 1% gives n nights a noise of sqrt(n) * log(1.02).
        self.admit(spreads=dict.fromkeys(RATIO, 0) | {"instructions": 0.01})
        drift = [bool(self.night(day, 1.01)["drift"]) for day in range(8, 13)]
        self.assertEqual(drift, [False, False, False, True, True])


class NightlyCommandTest(unittest.TestCase):
    """`tools/perf-nightly run` as the timer starts it: a controller copy whose origin is local, a box whose ssh
    succeeds silently, and a nightly checkout that has no build tools, so the producer fails for real."""

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        bin_directory = self.root / "bin"
        bin_directory.mkdir()
        (bin_directory / "ssh").write_text("#!/bin/sh\nexit 0\n")
        (bin_directory / "ssh").chmod(0o755)
        path, pinned = [str(bin_directory)], {}
        if git := os.environ.get("HIRSEL_PERF_TEST_GIT"):
            path.append(str(Path(git).resolve() / "bin"))
            # The pinned git was built for /usr/lib/git-core; clone and fetch need its own upload-pack.
            pinned = {"GIT_EXEC_PATH": str(Path(git).resolve() / "libexec/git-core")}
        # As the installed unit runs it: no bytecode, so the controller checkout stays clean for its fast-forward.
        self.env = os.environ | pinned | {"PATH": os.pathsep.join([*path, os.environ.get("PATH", os.defpath)]),
                                          "HIRSEL_I9_HOST": HOST, "PYTHONDONTWRITEBYTECODE": "1"}
        remote = self.root / "upstream"
        self.git(self.root, "init", "-q", "--template=", "-b", "main", remote)
        for name in ("perf-nightly", "perf_board/planner.py", "perf_board/nightly.py", "perf_board/controller.py",
                     "perf_board/output.py", "perf_board/wire.py", "perf_board/flows.py", "perf_board/render.py",
                     "perf_board/kyber.py", "perf_board/speedtest.py", "perf_board/vopr_status.py",
                     "lib/__init__.py", "lib/atomic.py"):
            target = remote / "tools" / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / "tools" / name, target)
        self.git(remote, "add", ".")
        tree = self.git(remote, "write-tree")
        actor = "Fixture <fixture@example.invalid> 1700000000 +0000"
        self.head = self.git(remote, "hash-object", "-t", "commit", "-w", "--stdin",
                             input=f"tree {tree}\nauthor {actor}\ncommitter {actor}\n\nNightly fixture\n")
        self.git(remote, "update-ref", "HEAD", self.head)
        self.controller = self.root / "controller"
        self.git(self.root, "clone", "-q", "--template=", remote, self.controller)

    def git(self, root, *args, **kwargs):
        result = subprocess.run(["git", "-C", root, *args], capture_output=True, text=True, env=self.env, **kwargs)
        self.assertEqual(result.returncode, 0, f"git {args[0]}: {result.stderr}")
        return result.stdout.strip()

    def state(self, anchor, admission):
        state = self.root / f"state-{uuid4()}"
        (state / "nightly/nights").mkdir(parents=True)
        (state / "nightly/nights/2026-12-07.json").write_text(json.dumps(anchor_night(anchor)))
        (state / "nightly/admission.json").write_text(json.dumps({
            row: {"contract": C1, "environment": E1, "spreads": dict.fromkeys(RATIO, 0), "bound": 0.03,
                  "controls": ["6" * 64] * 3, "generation": "2026-12-01T20:00:00Z"} for row in admission}))
        return state

    def run_night(self, state):
        return subprocess.run([sys.executable, self.controller / "tools/perf-nightly", "run", state],
                              capture_output=True, text=True, env=self.env, timeout=120)

    def test_a_failed_producer_exits_nonzero_and_records_zero_measured_rows(self):
        state = self.state(BASE, [ROW])
        result = self.run_night(state)
        self.assertEqual(result.returncode, 1, result.stderr)
        latest = json.loads((state / "nightly/latest.json").read_text())
        self.assertEqual(json.loads(result.stdout), latest)
        self.assertEqual((latest["outcome"], latest["head"], latest["admitted"], latest["measured"]),
                         ("producer-failed", self.head, 1, 0))
        self.assertIn("tools/buck2/project_config.py failed", latest["reason"])
        self.assertEqual(latest["coverage"], {"awfy": {"admitted": 1, "measured": 0, "stale": 0, "failed": 0,
                                                       "retired": 0, "uncovered": None}})
        self.assertIn(f"Nightly · producer-failed at {self.head[:12]} (failed run) · 0/1 admitted rows measured"
                      " · no comparison, so no regression verdict", render.nightly(state))
        again = self.run_night(state)
        self.assertEqual((again.returncode, json.loads((state / "nightly/latest.json").read_text())), (0, latest))
        self.assertIn("is recorded or another run holds the runner lock", again.stdout)

    def test_nights_without_work_exit_zero(self):
        for name, state, outcome in (("unchanged", self.state(self.head, [ROW]), "unchanged"),
                                     ("nothing admitted", self.state(BASE, []), "stale-admission")):
            with self.subTest(name=name):
                result = self.run_night(state)
                self.assertEqual((result.returncode, json.loads(result.stdout)["outcome"]), (0, outcome),
                                 result.stderr)

    def test_a_controller_behind_origin_fast_forwards_and_restarts_before_planning(self):
        # 2026-12-09 and -10: HEAD's kits carried a field this controller's validators predated, and the controller
        # was only fast-forwarded at dispatch, which a refused self-check never reaches.
        (self.root / "upstream/tools/marker").write_text("newer validators\n")
        self.git(self.root / "upstream", "add", ".")
        tree = self.git(self.root / "upstream", "write-tree")
        actor = "Fixture <fixture@example.invalid> 1700000001 +0000"
        newer = self.git(self.root / "upstream", "hash-object", "-t", "commit", "-w", "--stdin",
                         input=f"tree {tree}\nparent {self.head}\nauthor {actor}\ncommitter {actor}\n\nNewer\n")
        self.git(self.root / "upstream", "update-ref", "HEAD", newer)
        state = self.state(BASE, [ROW])
        result = self.run_night(state)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("controller fast-forwarded; restarting from the refreshed tools", result.stdout)
        self.assertEqual(self.git(self.controller, "rev-parse", "HEAD"), newer)
        latest = json.loads((state / "nightly/latest.json").read_text())
        self.assertEqual((latest["outcome"], latest["head"]), ("producer-failed", newer))
        self.assertEqual(json.loads(result.stdout.splitlines()[-1]), latest)

    def test_an_invalid_head_exits_nonzero(self):
        night = Night(self, {ROW: (C1, E1, dict.fromkeys(RATIO, 0.01), 0.03)})
        (night.state / "deployment.json").write_text(json.dumps({"placements": {"kiln-language": {
            "reservation": RESERVATION}}}))
        loader = SourceFileLoader("perf_nightly_command", str(ROOT / "tools/perf-nightly"))
        command = module_from_spec(spec_from_loader(loader.name, loader))
        loader.exec_module(command)
        kiln = Kiln(self, HEAD, alter=without_release)
        # In process, this checkout is the controller: the run must not fast-forward it.
        with (mock.patch.dict(os.environ, {command.REFRESHED: "1"}),
              mock.patch.object(command, "Kiln", lambda state, scratch: kiln),
              mock.patch.object(command, "Box", ShutBox),
              mock.patch.object(sys, "argv", ["perf-nightly", "run", str(night.state)]),
              redirect_stdout(io.StringIO()) as printed):
            self.assertEqual(command.main(), 1)
        self.assertEqual(json.loads(printed.getvalue())["outcome"], "invalid-input")


class RefreshTest(unittest.TestCase):
    """The incremental refresh and its board: a night after a complete night BASE->HEAD (2026-12-08, last pair
    restored 20:44Z). Expected outcomes and labels follow from the rules: content decides whether a night has work,
    and a night that measured nothing shows the newest complete night's values as labelled reuse."""

    NEXT = "d" * 40
    MEASURED_AT = "2026-12-08 20:44Z"

    def complete(self, head_samples=None):
        night = Night(self, {ROW: (C1, E1, dict.fromkeys(RATIO, 0.01), 0.03),
                             OTHER: (C1, E1, dict.fromkeys(RATIO, 0.01), 0.03)})
        for index in range(nightly.PAIR_COUNT):
            heads = (head_samples or {}).get(index, {ROW: sample(C1, RATIO), OTHER: sample(C1, RATIO)})
            night.window(index, {ROW: sample(C1, RATIO), OTHER: sample(C1, RATIO)}, heads)
        night.record()
        (night.state / "deployment.json").write_text(json.dumps({"placements": {"kiln-language": {
            "reservation": RESERVATION}}}))
        return night

    def planner(self, night, kiln, box=None):
        clock = Clock(datetime(2026, 12, 9, 18, 30, tzinfo=timezone.utc))
        return planner.Planner(night.state, kiln=kiln, box=box or ShutBox(), clock=clock,
                               closure=lambda kit, scratch: None)

    def test_no_op_a_head_with_identical_kit_content_reuses_the_last_comparison_and_counts_no_run(self):
        night = self.complete()
        self.planner(night, Kiln(self, HEAD)).produce(HEAD, night.root / "evidence/head-build")
        record = self.planner(night, Kiln(self, self.NEXT, content=HEAD)).run()
        self.assertEqual((record["outcome"], record["base"], record["head"], record["measured"], record["pairs"]),
                         ("unchanged", HEAD, self.NEXT, 0, []))
        self.assertEqual(nightly.anchor(night.root)["head"], HEAD)
        page = render.nightly(night.state, datetime(2026, 12, 9, 20, 44, tzinfo=timezone.utc))
        self.assertIn(f"Nightly · unchanged at {self.NEXT[:12]} · 0/2 admitted rows measured", page)
        self.assertIn(f"Last valid · current · measured at {HEAD[:12]} on {self.MEASURED_AT}, age 1d 0h"
                      " · 2/2 admitted rows measured · 0 suspects", page)
        self.assertIn("reuse is not a run", page)

    def test_relevant_change_a_head_whose_kits_differ_proceeds_to_measure_on_the_box(self):
        night = self.complete()
        self.planner(night, Kiln(self, HEAD)).produce(HEAD, night.root / "evidence/head-build")
        with (mock.patch.object(planner.controller, "require_clean"),
              mock.patch.object(planner.controller, "revision", return_value="f" * 40),
              self.assertRaisesRegex(AssertionError, "the night reached the box: stage")):
            self.planner(night, Kiln(self, self.NEXT)).run()

    def test_expiry_old_values_and_a_silent_producer_are_marked_stale(self):
        night = self.complete()
        self.planner(night, Kiln(self, self.NEXT, failure="build 1: board-frames")).run()
        measured = datetime(2026, 12, 8, 20, 44, tzinfo=timezone.utc)
        self.assertIn("Last valid · current · measured at", render.nightly(night.state, measured + render.VALID_FOR))
        later = render.nightly(night.state, measured + render.VALID_FOR + timedelta(hours=1))
        self.assertIn(f"Last valid · stale, older than 72h · measured at {HEAD[:12]} on {self.MEASURED_AT},"
                      " age 3d 1h · 2/2 admitted rows measured", later)
        self.assertNotIn("Nightly stale", render.nightly(night.state, datetime(2026, 12, 11, tzinfo=timezone.utc)))
        self.assertIn("Nightly stale · no night recorded since 2026-12-09, 2d 0h ago",
                      render.nightly(night.state, datetime(2026, 12, 11, 0, 1, tzinfo=timezone.utc)))

    def test_partial_failure_keeps_the_failed_row_unmeasured_and_shows_last_valid_values_after_a_failed_night(self):
        failed = {ROW: sample(C1, RATIO), OTHER: sample(C1, outcome="timeout")}
        night = self.complete({2: failed})
        complete = nightly.read_json(night.root / "nights" / f"{NIGHT}.json", {})
        # The four good windows of OTHER are never spliced into a reading.
        self.assertEqual((sorted(complete["readings"]), complete["coverage"]["awfy"]["failed"]), ([ROW], 1))
        record = self.planner(night, Kiln(self, self.NEXT, failure="build 1: board-frames")).run()
        self.assertEqual((record["outcome"], record["measured"]), ("producer-failed", 0))
        page = render.nightly(night.state, datetime(2026, 12, 9, 20, 44, tzinfo=timezone.utc))
        self.assertIn(f"Nightly · producer-failed at {self.NEXT[:12]} (failed run) · 0/2 admitted rows measured",
                      page)
        self.assertIn(f"Last valid · current · measured at {HEAD[:12]} on {self.MEASURED_AT}, age 1d 0h"
                      " · 1/2 admitted rows measured", page)
        self.assertIn("| Native compute and stdlib | arena, awfy, core-std, pool | 2 | 1 | 0 | nightly i9 pairs |", page)


class KitAgreementTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.plans = Path(temporary.name)
        self.base = produce(self.plans, BASE)
        self.head = produce(self.plans, HEAD)

    def refused(self, pattern):
        with self.assertRaisesRegex(ValueError, pattern):
            perf_pair.acquire(write_plan(self.plans, self.base, self.head), None, preflight=True)

    def change_manifest(self, asset, change):
        kit = self.plans / asset["path"]
        manifest = kit / "kit.json"
        locked = json.loads(manifest.read_text())
        change(locked)
        manifest.write_bytes(wire.canonical(locked))
        asset.update(tree=perf_pair.tree_digest(kit), manifest=digest_file(manifest))
        return kit

    def test_parent_method_mismatch_keeps_all_other_families_paired(self):
        accepted = perf_pair.acquire(write_plan(self.plans, self.base, self.head), None, preflight=True)
        self.change_manifest(self.base["cross-place"], lambda m: m["files"].pop("source/place.hirsel"))
        self.change_manifest(self.base["core-std"], lambda m: m.update(identities="different method"))
        plan = write_plan(self.plans, self.base, self.head)
        result = planner.preflight(plan, self.plans)
        self.assertEqual(result["rows"], accepted["rows"])
        self.assertEqual(result["missing_base"], {
            **dict.fromkeys(perf_pair.cross_place_bench.ROWS, "recipes or their sources are not locked"),
            **dict.fromkeys(perf_pair.core_std_bench.ROWS, "foreign core-std method")})
        self.assertNotEqual(result["kits"]["base"], accepted["kits"]["base"])

    def test_foreign_methods_are_incomparable_only_on_the_parent(self):
        def change_method(manifest):
            manifest["identities"]["version"] = 0

        # The parent's kit predates the hosted callee: it locks an earlier method and two recipes.
        recipes = self.plans / self.base["cross-place"]["path"] / "recipes.json"
        recipes.write_text(json.dumps({"caller": "4" * 64, "callee": "5" * 64}))
        self.change_manifest(self.base["cross-place"],
                             lambda m: (change_method(m), m["files"].update({"recipes.json": digest_file(recipes)})))
        self.change_manifest(self.base["frames"], lambda m: m["identities"]["frames"].update(timing="different"))
        plan = write_plan(self.plans, self.base, self.head)
        result = perf_pair.acquire(plan, None, preflight=True)
        self.assertEqual(result["missing_base"], {
            **dict.fromkeys(perf_pair.cross_place_bench.ROWS, "foreign cross-Place method"),
            **dict.fromkeys(perf_pair.pair_frames.ROWS, "frames: incompatible timing method")})
        self.change_manifest(self.head["cross-place"], change_method)
        self.refused("foreign cross-Place method")

    def test_incompatible_parent_still_requires_authenticated_complete_inputs(self):
        asset = self.base["cross-place"]
        kit = self.change_manifest(asset, lambda m: m["files"].pop("source/place.hirsel"))
        with mock.patch.dict(asset, manifest="0" * 64):
            self.refused("kit manifest differs")
        (kit / "probe").write_text("different image")
        self.refused("cross-place kit tree differs")
        asset["tree"] = perf_pair.tree_digest(kit)
        self.refused("prepared probe differs")
        self.change_manifest(asset, lambda m: m["files"].pop("probe"))
        self.refused("missing probe")

    def test_head_requires_source_locks(self):
        self.change_manifest(self.head["cross-place"], lambda m: m["files"].pop("source/place.hirsel"))
        self.refused("recipes or their sources are not locked")

    def test_planner_producer_fixture_and_readme_name_the_same_five_kits(self):
        self.assertEqual(planner.KITS, perf_pair.KITS)
        self.assertEqual(tuple(KITS), planner.KITS)
        section = (ROOT / "tools/perf_board/README.md").read_text().split("## Nightly i9 pairs", 1)[1]
        self.assertEqual(sorted(re.findall(r"`board-([a-z-]+)`", section)), sorted(planner.KITS))


class VoprStatusTest(unittest.TestCase):
    def test_a_receipt_older_than_one_night_is_shown_as_stale_history(self):
        catalog = SimpleNamespace(suites={"vopr": {"shards": {"nightly": {"kind": "check", "subjects": ["nightly"]}}}})
        receipt = {"scope": "full", "night": "2026-12-07T011505Z-Gu88hL", "finished_utc": "2026-12-07T02:15:00Z",
                   "seeds_executed": 0, "phase": "build", "status": 1, "full_sweep": False, "commit": "e" * 40}
        record = vopr_status.status_record(receipt, "vopr/nightly") | {"job": "vopr"}
        finished = datetime(2026, 12, 7, 2, 15, tzinfo=timezone.utc)
        current = render.correctness(catalog, [record], finished + vopr_status.STALE_AFTER)
        self.assertIn("VOPR startup-failed, 0 seeds ·", current)
        stale = render.correctness(catalog, [record], finished + vopr_status.STALE_AFTER + timedelta(seconds=1))
        self.assertIn("VOPR stale, no receipt since 2026-12-07 (last startup-failed, 0 seeds at eeeeeeee) ·", stale)


class FlowIntakeTest(unittest.TestCase):
    """Producer flow reports on the board: a flow the newest report blocked keeps its last valid values, labelled
    as reuse with that report's kit and age, a blocked flow never shows as measured, and a report outside the
    contract is refused on the page."""

    def flow(self, metrics, samples):
        if samples is None:
            return {"status": "blocked", "unit": "ms", "runs": 0, "input_digest": "3" * 64, "reused_producer": "x",
                    "blocked_reason": "no hook for live reply", "upstream_hook_needed": None,
                    "metrics": {name: {"samples_ms": [], "median_ms": None, "p95_ms": None} for name in metrics}}
        return {"status": "measured", "unit": "ms", "runs": len(samples), "input_digest": "3" * 64,
                "reused_producer": "x", "blocked_reason": None, "upstream_hook_needed": None,
                "metrics": {name: {"samples_ms": samples, "median_ms": sorted(samples)[len(samples) // 2],
                                   "p95_ms": max(samples)} for name in metrics}}

    def report(self, kit, flows):
        return {"schema": render.FLOW_SCHEMA, "contract_version": 1, "harness_sha256": "1" * 64, "kit_sha256": kit,
                "env_fingerprint": {"hostname": "h", "arch": "x86_64", "kernel": "k", "cpu_model": "c", "cpus": 2},
                "flows": flows}

    def test_a_blocked_newest_report_shows_the_last_valid_values_as_reuse_and_a_foreign_report_is_refused(self):
        state = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, state)
        (state / "flows").mkdir()
        wasm, edit = ("fresh_ms", "reused_ms"), ("edit_diag_ms", "live_reply_ms", "total_ms")
        (state / "flows/2026-12-08T200000Z.json").write_text(json.dumps(self.report("a" * 64, {
            "wasm_fresh_vs_reused": self.flow(wasm, [4.0, 2.0, 3.0])})))
        (state / "flows/2026-12-09T200000Z.json").write_text(json.dumps(self.report("b" * 64, {
            "wasm_fresh_vs_reused": self.flow(wasm, None), "edit_diagnostic_live_reply": self.flow(edit, None)})))
        uneven = self.flow(wasm, [1.0, 2.0])
        uneven["runs"] = 3
        (state / "flows/2026-12-09T210000Z.json").write_text(json.dumps(self.report("c" * 64, {
            "wasm_fresh_vs_reused": uneven})))
        (state / "flows/latest.json").write_text("{}")
        page = render.flow_results(state, datetime(2026, 12, 9, 20, 0, tzinfo=timezone.utc))
        self.assertIn(f"| `wasm_fresh_vs_reused/fresh_ms` | 3 ms | 3 | kit {'a' * 12} on 2026-12-08 20:00Z |"
                      " newest run blocked: no hook for live reply; last valid, reused; current, age 1d 0h |", page)
        self.assertIn("| Edit to diagnostic to live response | not measured | – | – | newest run blocked: no hook"
                      " for live reply; never counted as a bench |", page)
        self.assertIn("`flows/2026-12-09T210000Z.json` refused: wasm_fresh_vs_reused samples do not match its runs",
                      page)
        self.assertIn("`flows/latest.json` refused: a report is named by its UTC finish time", page)


    def producer(self, report=None, sleep=0):
        """A stand-in run_flows.py: writes `report` to --out, or first starts a grandchild and sleeps."""
        spec = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, spec)
        (spec / "spec.json").write_text(json.dumps({"report": report, "sleep": sleep, "pid": str(spec / "pid")}))
        (spec / "fake.py").write_text(
            "import json, subprocess, sys, time\n"
            "spec = json.load(open(sys.argv[1]))\n"
            "args = sys.argv[2:]\n"
            "open(spec['pid'] + '.args', 'w').write(json.dumps(args))\n"
            "if spec['sleep']:\n"
            "    child = subprocess.Popen(['sleep', '120'])\n"
            "    open(spec['pid'], 'w').write(str(child.pid))\n"
            "    time.sleep(spec['sleep'])\n"
            "open(args[args.index('--out') + 1], 'w').write(json.dumps(spec['report']))\n")
        return [sys.executable, str(spec / "fake.py"), str(spec / "spec.json")], spec / "pid"

    def tonight(self):
        wasm, edit = ("fresh_ms", "reused_ms"), ("edit_diag_ms", "live_reply_ms", "total_ms")
        cache = self.flow(("cold_ms", "warm_after_noop_ms", "warm_after_edit_ms"), [9.0, 8.0, 10.0])
        cache["cache_speedup_ratio"] = {"samples": [3.0, 2.0, 4.0], "median": 3.0}
        blocked = self.flow(edit, None)
        blocked["blocked_reason"] = "stage refused: the candidate has no authorized supplier for this generation"
        return self.report("d" * 64, {
            "cold_install_first_runnable": self.flow(("install_ms", "first_run_ms", "total_ms"), [5.0, 6.0, 7.0]),
            "edit_diagnostic_live_reply": blocked, "compile_test_cache_hits": cache,
            "wasm_fresh_vs_reused": self.flow(wasm, [2.0, 1.0, 3.0])})

    def kit(self, root):
        (root / "kit").mkdir(parents=True)
        (root / "kit/hirsel").write_text("compiler")
        return root / "kit"

    def test_a_night_publishes_one_report_by_utc_finish_and_keeps_every_flows_last_valid_report(self):
        state = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, state)
        (state / "flows").mkdir()
        wasm = ("fresh_ms", "reused_ms")
        # The oldest of 16 reports is the only one that measured Wasm; every newer one blocked it.
        (state / "flows/2026-11-20T200000Z.json").write_text(json.dumps(self.report("a" * 64, {
            "wasm_fresh_vs_reused": self.flow(wasm, [4.0, 2.0, 3.0])})))
        for day in range(21, 36):
            stamp = (datetime(2026, 11, 1, 20, tzinfo=timezone.utc) + timedelta(days=day - 1))
            (state / f"flows/{stamp:%Y-%m-%dT%H%M%SZ}.json").write_text(json.dumps(self.report("b" * 64, {
                "wasm_fresh_vs_reused": self.flow(wasm, None)})))
        (state / "flows/notes.json").write_text("{}")
        tonight = self.tonight()
        tonight["flows"]["wasm_fresh_vs_reused"] = self.flow(wasm, None)
        command, _ = self.producer(tonight)
        clock = Clock(datetime(2026, 12, 6, 18, 31, 5, tzinfo=timezone.utc))
        receipt = flows.refresh(state, self.kit(state), clock, night="2026-12-06", head=HEAD, seconds=600,
                                command=command)
        self.assertEqual((receipt["outcome"], receipt["report"]), ("failed", "flows/2026-12-06T183105Z.json"))
        kept = sorted(path.name for path in (state / "flows").iterdir())
        self.assertEqual(len(kept), flows.KEPT + 2)
        self.assertIn("2026-11-20T200000Z.json", kept)
        self.assertIn("notes.json", kept)
        self.assertNotIn("2026-11-21T200000Z.json", kept)
        page = render.flow_results(state, datetime(2026, 12, 6, 19, 0, tzinfo=timezone.utc))
        self.assertIn(f"| `wasm_fresh_vs_reused/fresh_ms` | 3 ms | 3 | kit {'a' * 12} on 2026-11-20 20:00Z |"
                      " newest run blocked: no hook for live reply; last valid, reused; stale, age 15d 23h |", page)
        self.assertIn(f"| `compile_test_cache_hits/cache_speedup_ratio` | 3x | 3 | kit {'d' * 12} on 2026-12-06 "
                      "18:31Z | current, age 0d 0h |", page)
        self.assertIn("| Edit to diagnostic to live response | not measured | – | – | newest run blocked: stage "
                      "refused: the candidate has no authorized supplier for this generation; never counted as a "
                      "bench |", page)
        self.assertIn(f"Flow producer: night 2026-12-06 at HEAD {HEAD[:12]} failed at 2026-12-06T18:31:05Z", page)
        self.assertIn("wasm_fresh_vs_reused: no hook for live reply", receipt["reason"])
        self.assertIn("See `flows/2026-12-06T183105Z.json`.", page)

    def test_a_timed_out_or_failed_producer_publishes_nothing_and_says_so(self):
        state = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, state)
        clock = Clock(datetime(2026, 12, 6, 18, 31, tzinfo=timezone.utc))
        kit = self.kit(state)
        command, pid = self.producer(self.tonight(), sleep=60)
        with mock.patch.object(flows, "MIN_SECONDS", 1):
            receipt = flows.refresh(state, kit, clock, night="2026-12-06", head=HEAD, seconds=2, command=command)
        self.assertEqual((receipt["outcome"], receipt["report"]), ("timeout", None))
        self.assertEqual(list((state / "flows").glob("*")) if (state / "flows").exists() else [], [])
        # The producer's whole process group died with it: no dev server or compiler outlives the run.
        stat = Path(f"/proc/{pid.read_text()}/stat")
        for _ in range(50):
            if not stat.exists() or stat.read_text().split(") ")[1][0] == "Z":
                break
            time.sleep(0.1)
        else:
            self.fail("the producer's child outlived the timeout")
        page = render.flow_results(state, datetime(2026, 12, 6, 19, 0, tzinfo=timezone.utc))
        self.assertIn("timeout at 2026-12-06T18:31:00Z: no report within 2 s; no new report, never counted as a run.",
                      page)
        self.assertIn("| Wasm fresh start and reuse | not measured |", page)

        broken = self.tonight()
        broken["flows"]["wasm_fresh_vs_reused"]["runs"] = 2
        for report, outcome in ((broken, "refused"), (None, "failed")):
            command, _ = self.producer(report)
            if report is None:
                command = [sys.executable, "-c", "import sys; sys.exit('no compiler')"]
            receipt = flows.refresh(state, kit, clock, night="2026-12-06", head=HEAD, seconds=600, command=command)
            self.assertEqual(receipt["outcome"], outcome)
            self.assertFalse(list((state / "flows").glob("*.json")) if (state / "flows").exists() else [])

    def test_a_held_flow_lock_or_a_missing_kit_never_starts_the_producer(self):
        state = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, state)
        clock = Clock(datetime(2026, 12, 6, 18, 31, tzinfo=timezone.utc))
        command, pid = self.producer(self.tonight())
        with flows.single_flight(state / "nightly") as held:
            self.assertTrue(held)
            receipt = flows.refresh(state, self.kit(state), clock, night="n", head=HEAD, seconds=600,
                                    command=command)
        self.assertEqual(receipt["outcome"], "busy")
        receipt = flows.refresh(state, state / "absent", clock, night="n", head=HEAD, seconds=600, command=command)
        self.assertEqual(receipt["outcome"], "failed")
        self.assertIn("no installed kit", receipt["reason"])
        self.assertFalse(Path(str(pid) + ".args").exists())

    def test_a_night_without_work_measures_flows_once_on_heads_installed_toolchain(self):
        night = Night(self, {ROW: (C1, E1, dict.fromkeys(RATIO, 0.01), 0.03)})
        night.test = self
        planned(night, BASE).produce(BASE, night.root / "evidence/base-build")
        command, pid = self.producer(self.tonight())
        plan = planned(night, BASE)
        plan.producer = command
        self.assertEqual(plan.run()["outcome"], "unchanged")
        args = json.loads(Path(str(pid) + ".args").read_text())
        self.assertEqual(args[args.index("--kit") + 1], str(night.root / f"kits/{BASE}/cross-place/kit/toolchain"))
        self.assertEqual([path.name for path in (night.state / "flows").iterdir()], ["2026-12-08T183000Z.json"])

if __name__ == "__main__":
    unittest.main()
