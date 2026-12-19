"""Law receipts classify each test row once and never turn missing evidence green."""
from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
sys.path.insert(0, str(TOOLS.parent / "core/tools"))


class LawReceiptTest(unittest.TestCase):
    def test_durable_counts_distinguish_supplemental_refusals_from_exact_bodies(self):
        import law_board
        from contextlib import nullcontext
        from subprocess import CompletedProcess

        check = dict(definition="refusals/a.hirsel", source="checked", passed=True, refusal=True)
        body = dict(definition="runner@1/runner/test_release_after_durable", source="executed",
                    passed=True, wall_ms=1)

        def produce(command, *, stdout, **kwargs):
            rows = runner if "runner" in stdout.name else [
                dict(body, definition="store@1/store/journal_test_streams"),
                dict(body, definition="store@1/store/stream_quota_reopen_lost_response"), check]
            json.dump({"result": {"tests": rows}}, stdout)
            return CompletedProcess(command, 0)

        with tempfile.TemporaryDirectory() as directory, patch.object(
                law_board, "package_environment", return_value=nullcontext({})), patch.object(
                law_board.subprocess, "run", side_effect=produce):
            path = Path(directory)
            for runner, valid in (([check, body], True), ([check], False), ([body, body], False),
                                  ([body, dict(check, passed=False)], False),
                                  ([body, dict(check, refusal=False)], False),
                                  ([body, dict(check, definition=body["definition"])], False),
                                  ([check, dict(body, source="cached")], False)):
                with self.subTest(rows=runner):
                    row = law_board.run_durable_counts("hirsel", path, path)
                    self.assertEqual(row["status"], "ok" if valid else "incomplete")
                    self.assertEqual(row["counts"]["executed_cases"], 3 if valid else 2)

    def test_nightly_driver_refuses_a_package_without_executed_bodies(self):
        import law_board
        from law_report import verdict

        checked = verdict(dict(definition="pkg/check", source="checked", passed=True, refusal=True))
        for status, rows in ((2, []), (0, []), (0, [checked])):
            with self.subTest(status=status, rows=rows), patch.object(
                    law_board, "run_test_report", return_value=(status, rows)), redirect_stdout(io.StringIO()) as log:
                self.assertNotEqual(law_board.run_tests("pkg", [], {}, Path(".")), 0)
                self.assertIn("pkg: zero executed law bodies", log.getvalue())

    def test_nightly_laws_use_the_vendored_pins_in_a_cold_store(self):
        import law_board
        from types import SimpleNamespace

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            vendor = root / "core/vendor/ab"
            vendor.mkdir(parents=True)
            (vendor / "cd").write_bytes(b"pinned content")
            args = SimpleNamespace(compiler="hirsel", mode="nightly", logs=root / "logs", test_cache=root / "cache")
            def check_inputs(label, command, env, logs):
                self.assertIn("--locked", command)
                self.assertIn("--package-store", command)
                store = Path(command[command.index("--package-store") + 1])
                self.assertEqual((store / "ab/cd").read_bytes(), b"pinned content")
                self.assertTrue(store.is_relative_to(root / "scratch"))
                return 0
            with patch.object(law_board, "ROOT", root), patch.object(law_board.hcfg, "read",
                    return_value={"tests": {"case": "None"}}), patch.object(law_board, "run_tests", check_inputs):
                self.assertEqual(law_board.run_package(args, "checkbox", {}, root / "scratch"), 0)

    def test_interrupted_law_reports_keep_only_complete_evidence(self):
        from perf_board.check_jobs import law_receipt
        from law_report import read_test_report

        startup = dict(pid=11, phase="worker_startup", start_ns=1, end_ns=2)
        entered = dict(pid=11, begin="body", start_ns=2)
        closed = [startup, entered, dict(pid=11, phase="body", start_ns=2, end_ns=3)]
        other = dict(entered, pid=12)
        final = dict(v=2, result=dict(tests=[dict(definition="pkg/a", source="executed", passed=True, wall_ms=1),
                                             dict(definition="pkg/b", source="cached", passed=True)]))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "tests.jsonl"
            for name, rows, open_rows, tail in [
                ("empty", [], [], b""),
                ("startup", [startup], [], b""),
                ("entered", [startup, entered], [entered], b""),
                ("closed", closed, [], b""),
                ("overlap", closed + [other], [other], b""),
                ("torn", closed + [other], [other], b'{"phase":"body"'),
                ("final", closed + [final], [], b""),
                ("unterminated final", closed, [], json.dumps(final).encode()),
                ("torn after final", closed + [final], [], b"{"),
            ]:
                with self.subTest(name=name):
                    path.write_bytes(b"".join(json.dumps(row).encode() + b"\n" for row in rows) + tail)
                    evidence = read_test_report(path)
                    self.assertEqual(evidence.report, final["result"] if name == "final" else {})
                    self.assertEqual(evidence.phases, [r for r in rows if "phase" in r])
                    self.assertEqual(evidence.open_phases, open_rows)
                    self.assertEqual(evidence.torn, bool(tail))
                    if name != "final":
                        receipt = law_receipt(path.parent, 124, root=path.parent)
                        self.assertEqual((receipt.outcome, receipt.checked, receipt.expected, receipt.complete),
                                         ("timed-out", 0, None, False))
                        self.assertIn("scheduled=unknown", receipt.reason)
                        self.assertEqual("torn tail" in receipt.reason, bool(tail))
                        self.assertEqual("open body" in receipt.reason, bool(open_rows))
                        self.assertIn(f"worker_startup={int(bool(rows))}", receipt.reason)
            path.write_text('{"tests":[]}\n')
            with self.assertRaises(ValueError):
                read_test_report(path)

    def test_law_report_refuses_impossible_rows_and_quiets_complete_runs(self):
        from perf_board.check_jobs import law_receipt
        from law_report import read_test_report, render_timing

        launch = dict(pid=1, start_ns=1, begin="worker_process", task=1, span=10)
        plan = dict(first=1, scheduled=[dict(definition="pkg/test")])
        final = dict(v=2, result=dict(tests=[]))
        with tempfile.TemporaryDirectory() as directory:
            logs = Path(directory)
            path = logs / "tests.jsonl"
            for name, rows in [
                ("reversed phase", [dict(pid=1, phase="body", start_ns=5, end_ns=4)]),
                ("unstarted worker", [plan, launch, dict(pid=2, start_ns=2, begin="body", worker=99)]),
                ("closed worker", [plan, launch, dict(pid=1, start_ns=1, phase="worker_process", task=1, span=10, end_ns=3),
                                   dict(pid=2, start_ns=2, phase="body", end_ns=3, worker=10)]),
            ]:
                with self.subTest(name=name):
                    path.write_text("".join(json.dumps(row) + "\n" for row in rows))
                    with self.assertRaises(ValueError):
                        read_test_report(path)
                    self.assertEqual(law_receipt(logs, 0).outcome, "partial")
            # A complete run prints no progress line; an incomplete one, or a verdict that left a
            # phase open, still does.
            closed = [plan, launch, dict(pid=2, start_ns=2, phase="body", end_ns=3, worker=10),
                      dict(pid=1, start_ns=1, phase="worker_process", task=1, span=10, end_ns=4), dict(pid=1, start_ns=4, phase="reporting", end_ns=5)]
            for rows, quiet in [(closed + [final], True), (closed, False), ([plan, launch, final], False)]:
                with self.subTest(quiet=quiet, rows=len(rows)):
                    path.write_text("".join(json.dumps(row) + "\n" for row in rows))
                    stdout = io.StringIO()
                    with redirect_stdout(stdout):
                        render_timing(read_test_report(path), 10)
                    self.assertEqual("progress:" in stdout.getvalue(), not quiet)

    def test_parallel_law_progress_survives_before_verdict_and_during_repeat(self):
        from perf_board.check_jobs import _law_failure_lines, law_receipt
        from law_report import read_test_report

        with tempfile.TemporaryDirectory() as directory:
            logs = Path(directory)
            path = logs / "tests.jsonl"

            def write(rows, target=path):
                target.write_text("".join(json.dumps(row) + "\n" for row in rows))

            missing = law_receipt(logs, 2)
            self.assertEqual((missing.outcome, missing.expected), ("startup-failed", None))
            empty = dict(first=1, scheduled=[])
            write([empty])
            self.assertIn("scheduled=0", law_receipt(logs, 1).reason)
            write([empty, dict(v=2, result=dict(tests=[]))])
            no_tests = law_receipt(logs, 2)
            self.assertEqual((no_tests.outcome, no_tests.expected), ("partial", 0))
            selectors = [dict(definition="pkg/test", seed=i, engine="native") for i in range(3)]
            plan = dict(first=1, scheduled=selectors)
            write([plan, dict(task=1, event="started")])
            receipt = law_receipt(logs, 1)
            self.assertEqual(receipt.outcome, "partial")
            self.assertIn("scheduled=3", receipt.reason)
            self.assertIn("started=1", receipt.reason)
            self.assertIn("body_started=0", receipt.reason)
            # Parent pid and start times tie. The second launch finishes first.
            rows = [plan, dict(task=1, event="started"), dict(task=2, event="started"),
                    dict(pid=1, start_ns=1, begin="worker_process", task=1, span=10),
                    dict(pid=1, start_ns=1, begin="worker_process", task=2, span=11),
                    dict(pid=2, start_ns=2, begin="body", worker=10),
                    dict(pid=3, start_ns=2, begin="body", worker=11),
                    dict(pid=3, start_ns=2, phase="body", end_ns=3, worker=11),
                    dict(pid=1, start_ns=1, phase="worker_process", end_ns=4, task=2, span=11),
                    dict(task=2, event="executed"), dict(task=3, event="started"), dict(task=3, event="cached")]
            write(rows)
            evidence = read_test_report(path)
            self.assertEqual([r["task"] for r in evidence.open_phases], [1, 1])
            self.assertEqual([r["task"] for r in evidence.phases], [2, 2])
            self.assertEqual([r["event"] for r in evidence.records if "event" in r],
                             ["started", "started", "executed", "started", "cached"])
            receipt = law_receipt(logs, 124, root=logs)
            self.assertEqual((receipt.checked, receipt.evidence), (0, "tests.jsonl"))
            self.assertIn("open body (#1 pkg/test seed=0 engine=native)", receipt.reason)
            self.assertIn("cached=1", receipt.reason)
            self.assertIn("executed=1", receipt.reason)
            details = "\n".join(_law_failure_lines(logs, logs))
            self.assertLess(details.index("executed #2"), details.index("cached #3"))

            test = dict(definition="pkg/test", source="cached", passed=True, wall_ms=None, laws=[])
            reach = dict(package="pkg", tripwires={}, definitions=[], reached_outside=[])
            refusal = dict(definition="refusal.hirsel", source="checked", passed=True, refusal=True)
            write([dict(v=2, result=dict(tests=[refusal, test], summary={}, reach=reach))])
            self.assertFalse(law_receipt(logs, 0).complete)
            repeat = logs / "repeat.jsonl"
            write(rows[:6], repeat)
            receipt = law_receipt(logs, 124, root=logs)
            self.assertEqual((receipt.outcome, receipt.evidence), ("timed-out", "repeat.jsonl"))
            self.assertIn("open body", receipt.reason)
            stopped = dict(test, source="executed", passed=False)
            write([dict(v=2, result=dict(tests=[stopped]))], repeat)
            self.assertFalse(law_receipt(logs, 1).complete)
            rerun = dict(test, source="executed", wall_ms=2)
            write([dict(v=2, result=dict(tests=[rerun]))], repeat)
            receipt = law_receipt(logs, 0)
            self.assertEqual((receipt.outcome, receipt.checked, receipt.expected, receipt.complete),
                             ("ok", 2, 2, True))

    def test_law_terminals_follow_summary_and_name_only_genuine_failures(self):
        from perf_board.check_jobs import _law_failure_lines, law_receipt
        from law_report import Terminal, read_test_report, verdict

        def row(name, **fields):
            return dict(definition=f"pkg/{name}", **fields)

        # Expected terminals are hand-derived from Summary::from_rows precedence
        # (not_run, timed_out, incomplete, failed, cached, passed); a stop before
        # launch is `failed` there and has no wall time.
        rows = {
            "skipped": (row("skipped", passed=False, not_run=True), Terminal.NOT_RUN, False),
            "slow": (row("slow", source="executed", passed=False, timed_out=True, wall_ms=300000,
                         failure=dict(kind="timed_out")), Terminal.TIMED_OUT, False),
            "sim": (row("sim", source="executed", passed=False, timed_out=False, incomplete=True, wall_ms=4,
                        failure=dict(kind="incomplete", detail="outside wait")), Terminal.INCOMPLETE, False),
            "stopped": (row("stopped", source="executed", passed=False, wall_ms=None,
                            failure=dict(kind="stopped", detail="foreign recording")), Terminal.STOPPED, False),
            "capacity": (row("capacity", source="executed", passed=False, timed_out=False, wall_ms=1, status=101,
                             failure=dict(kind="Capacity", detail="requested: 8", site="std@1/codec.hirsel:3:2"),
                             repro="hirsel test --all --exact pkg/capacity", laws=[]), Terminal.FAILED, True),
            "refused": (row("refused", source="checked", passed=False, refusal=True,
                            failures=["missing refusal E0001"]), Terminal.FAILED, False),
            "cached": (row("cached", source="cached", passed=True, wall_ms=None, laws=[]), Terminal.CACHED, False),
            "checked": (row("checked", source="checked", passed=True, refusal=True), Terminal.PASSED, False),
            "ran": (row("ran", source="executed", passed=True, timed_out=False, wall_ms=2, laws=[]),
                    Terminal.PASSED, True),
        }
        for name, (fields, terminal, ran_body) in rows.items():
            with self.subTest(name=name):
                classified = verdict(fields)
                self.assertEqual((classified.terminal, classified.ran_body), (terminal, ran_body))
        summary = {}
        for fields, _, _ in rows.values():
            bucket = verdict(fields).terminal.summary
            summary[bucket] = summary.get(bucket, 0) + 1
        self.assertEqual(summary, dict(not_run=1, timed_out=1, incomplete=1, failed=3, cached=1, passed=2))
        self.assertEqual({name for name, (fields, _, _) in rows.items() if verdict(fields).terminal.fails_run},
                         {"slow", "sim", "stopped", "capacity", "refused"})
        for name, bad in [
            ("executed pass without wall time", row("x", source="executed", passed=True, wall_ms=None)),
            ("unknown source", row("x", source="remote", passed=True)),
            ("missing source", row("x", passed=True)),
            ("missing passed", row("x", source="executed", wall_ms=1)),
            ("not_run with a verdict", row("x", source="executed", passed=False, not_run=True)),
            ("not_run marked passed", row("x", passed=True, not_run=True)),
            ("infinite wall time", row("x", source="executed", passed=True, wall_ms=float("inf"))),
            ("no definition", dict(source="executed", passed=True, wall_ms=1)),
        ]:
            with self.subTest(negative=name), self.assertRaises(ValueError):
                verdict(bad)

        reach = dict(package="pkg@1", tripwires={}, definitions=[], reached_outside=[])
        with tempfile.TemporaryDirectory() as directory:
            logs = Path(directory)
            path = logs / "tests.jsonl"

            def write(*names, **result):
                tests = [rows[name][0] for name in names]
                path.write_text(json.dumps(dict(v=2, result=dict(tests=tests, reach=reach, **result))) + "\n")

            path.write_text(json.dumps(dict(v=2, result=dict(tests=[row("x", source="remote", passed=True)])))
                            + "\n")
            with self.assertRaisesRegex(ValueError, r"source 'remote' at .*tests.jsonl:1"):
                read_test_report(path)
            self.assertTrue(law_receipt(logs, 1).reason.startswith("invalid tests.jsonl"))

            # Every terminal in one package, non-execution first: only genuine
            # failures are named failures, and the first of them leads the reason.
            write("skipped", "slow", "sim", "stopped", "refused", "capacity", "ran")
            details = _law_failure_lines(logs, logs)
            self.assertEqual([line.split(":")[0] for line in details if not line.startswith("repro")],
                             ["not_run", "timed_out", "incomplete", "stopped", "failure", "failure"])
            self.assertIn("failure: pkg/refused (missing refusal E0001) (see tests.jsonl)", details)
            self.assertIn("failure: pkg/capacity (Capacity: requested: 8 at std@1/codec.hirsel:3:2)"
                          " [status 101] (see tests.jsonl)", details)
            self.assertIn("repro: hirsel test --all --exact pkg/capacity", details)
            receipt = law_receipt(logs, 1, root=logs)
            self.assertEqual((receipt.outcome, receipt.checked, receipt.expected, receipt.complete),
                             ("timed-out", 3, None, False))
            self.assertTrue(receipt.reason.startswith("pkg/refused (missing refusal E0001); not_run: pkg/skipped"),
                            receipt.reason)
            self.assertEqual(receipt.evidence, "tests.jsonl")

            # Non-execution alone is incomplete, never a named failure and never green.
            for name in ("skipped", "sim", "stopped"):
                with self.subTest(unfinished=name):
                    write(name, "ran")
                    receipt = law_receipt(logs, 1)
                    self.assertEqual((receipt.outcome, receipt.complete), ("partial", False))
                    self.assertTrue(receipt.reason.startswith(f"{rows[name][1].value}: pkg/{name}"),
                                    receipt.reason)
                    self.assertNotIn("failure:", "\n".join(_law_failure_lines(logs, logs)))
            write("slow", "ran")
            self.assertEqual(law_receipt(logs, 1).outcome, "timed-out")

            # A refusal case and a cached verdict are not executed bodies.
            write("checked", "refused")
            self.assertEqual(law_receipt(logs, 1).reason, "pkg/refused (missing refusal E0001)")
            self.assertEqual(law_receipt(logs, 1).outcome, "partial")
            write("ran", "capacity")
            receipt = law_receipt(logs, 1)
            self.assertEqual((receipt.outcome, receipt.checked, receipt.expected, receipt.complete),
                             ("failed", 2, 2, True))
            self.assertEqual(receipt.reason, "pkg/capacity (Capacity: requested: 8 at std@1/codec.hirsel:3:2)")

            # An interrupted sibling must not hide the executed failure, in
            # either directory order. The missing envelope leaves totals unknown.
            failed = logs / "middle"
            failed.mkdir()
            path.rename(failed / "tests.jsonl")
            for sibling, code, outcome in (("first", 1, "partial"), ("last", 124, "timed-out")):
                with self.subTest(sibling=sibling):
                    other = logs / sibling
                    other.mkdir()
                    incomplete = other / "tests.jsonl"
                    incomplete.write_text('{"begin":"compile_check","pid":11,"start_ns":1}\n')
                    mixed = law_receipt(logs, code, root=logs)
                    self.assertEqual((mixed.outcome, mixed.checked, mixed.expected, mixed.complete),
                                     (outcome, 2, None, False))
                    self.assertEqual(mixed.evidence, "middle/tests.jsonl")
                    self.assertTrue(mixed.reason.startswith(receipt.reason + "; incomplete tests.jsonl:"))
                    self.assertIn("open compile_check", mixed.reason)
                    incomplete.unlink()

    def test_law_failure_reason_from_tests_jsonl_is_written_to_run_log_and_linked(self):
        from perf_board import wire
        from perf_board.catalog import Catalog
        from perf_board.check_jobs import Worker, laws
        from perf_board.store import Store

        commit = "c" * 40
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            store = Store(base)
            catalog = Catalog({"hosts": {"boat-law": {}}, "suites": {
                "laws": {"owner": "verification", "shards": {
                    "batch-1": {"kind": "check", "hosts": ["boat-law"], "subjects": ["package/store"]},
                }},
            }})
            ticket = store.schedule(catalog, "laws", "batch-1", commit, "boat-law", 1, "1")
            ticket = store.claim(catalog, "verification", "laws", "batch-1", commit, attempt_id=ticket["attempt_id"])
            w = Worker(dict(
                ticket=ticket, sha=commit, subject="package/store", expected_subjects=["package/store"],
                evidence_output=base / "out", evidence_dir=f"dispatch/{ticket['attempt_id']}/returned/perf-evidence",
                state=base, artifacts={"//:hirsel-toolchain": {"paths": [str(base)]}},
            ))

            def fake_cmd(*_args, **_kw):
                pkg_dir = w.out / "laws/store"
                pkg_dir.mkdir(parents=True, exist_ok=True)
                report = {
                    "summary": {"not_run": 0},
                    "reach": {"package": "store@1", "tripwires": {"reached": 0, "total": 0},
                              "definitions": [], "reached_outside": []},
                    "tests": [{
                        "definition": "store@1/tests/capacity_case",
                        "passed": False,
                        "timed_out": False,
                        "source": "executed",
                        "wall_ms": 1,
                        "status": 101,
                        "failure": {"kind": "Capacity", "detail": "requested: 8, available: 0",
                                    "site": "@toolchain/std@1/codec.hirsel:366:26"},
                        "repro": "hirsel test --all core/programs/store --exact store@1/tests/capacity_case --laws",
                        "laws": [],
                    }],
                }
                (pkg_dir / "tests.jsonl").write_bytes(wire.canonical({"v": 2, "result": report}) + b"\n")
                return 1

            with patch.dict(os.environ, {"HIRSEL_PERF_EMIT": ""}), patch.object(w, "command", side_effect=fake_cmd):
                self.assertEqual(w.run(laws), 1)
            run_log = (w.out / "run.log").read_text()
            self.assertIn("Capacity: requested: 8, available: 0 at @toolchain/std@1/codec.hirsel:366:26", run_log)
            self.assertIn("repro: hirsel test --all core/programs/store --exact store@1/tests/capacity_case --laws", run_log)
            self.assertIn("laws/store/tests.jsonl", run_log)
            status, = store.check_status(job="laws")
            self.assertEqual(status["outcome"], "failed")
            self.assertIn("Capacity: requested: 8, available: 0", status["first_error"])
            self.assertTrue(status["evidence"].endswith("/laws/store/tests.jsonl"))

    def test_law_report_accepts_llvm_release_assembly_phases(self):
        from law_report import phase_wall, read_test_report

        rows = [
            dict(first=1, scheduled=[dict(definition="runner@1/runner/example", engine="llvm")]),
            dict(pid=1, start_ns=10, begin="test_preparation", task=1, span=20),
            dict(pid=1, start_ns=12, begin="std_side", task=1, span=21),
            dict(pid=1, start_ns=12, end_ns=20, phase="std_side", task=1, span=21),
            dict(pid=1, start_ns=20, begin="unit_objects", task=1, span=22),
            dict(pid=1, start_ns=20, end_ns=45, phase="unit_objects", task=1, span=22),
            dict(pid=1, start_ns=10, end_ns=50, phase="test_preparation", task=1, span=20),
            dict(v=2, result=dict(tests=[
                dict(definition="runner@1/runner/example", source="executed", passed=True, wall_ms=1),
            ])),
        ]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "report.jsonl"
            path.write_text("".join(json.dumps(row) + "\n" for row in rows))
            evidence = read_test_report(path)
        self.assertEqual(evidence.open_phases, [])
        self.assertEqual(len(evidence.tests), 1)
        wall = phase_wall(evidence.phases)
        self.assertEqual(wall["std_side"], 8)
        self.assertEqual(wall["unit_objects"], 25)
        self.assertEqual(wall["test_preparation"], 7)


if __name__ == "__main__":
    unittest.main()
