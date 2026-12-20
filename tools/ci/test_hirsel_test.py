#!/usr/bin/env python3
"""Unit tests for the Buck-free direct `hirsel test` CI entry (tools/ci/hirsel_test.py)."""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import stat
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "core/tools"))
sys.path.insert(0, str(ROOT / "tools/ci"))

import hirsel_test
import runner_rest
import store_tests


def _write_fake_elf(path: Path, body: bytes) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x7fELF" + body)
    path.chmod(0o755)
    return hashlib.sha256(b"\x7fELF" + body).hexdigest()


def _version_result(producer_kind: str | None = None, compiler: str = "abcd" * 16):
    payload = {
        "v": 2,
        "command": "version",
        "exit": 0,
        "result": {
            "version": "0.0.0-dev",
            "compiler": compiler,
            "commit": "1234567890abcdef" * 2,
            "target": "x86_64-unknown-linux-gnu",
            "toolchain_sha256": None,
        },
    }
    if producer_kind is not None:
        payload["result"]["producer_kind"] = producer_kind
    return unittest.mock.Mock(returncode=0, stdout=json.dumps(payload), stderr="")


def _report_envelope(tests: list[dict], *, passed: bool = True) -> str:
    row = {
        "v": 2,
        "command": "test",
        "exit": 0 if passed else 1,
        "result": {"passed": passed, "tests": tests},
    }
    return json.dumps(row) + "\n"


class ProducerIdentityTest(unittest.TestCase):
    def test_distinguishes_rust_built_and_rust_free_producers(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            rust_bin = root / "rust/hirsel"
            rust_sha = _write_fake_elf(rust_bin, b"\x00rustc version 1.88.0\x00")
            harness = root / "rust/libexec/hirsel/places_harness"
            harness_sha = _write_fake_elf(harness, b"\x00harness\x00")

            free_bin = root / "free/hirsel"
            free_sha = _write_fake_elf(free_bin, b"\x00/libhirsel_core_rt.a\x00")

            with patch.object(hirsel_test.subprocess, "run", return_value=_version_result()):
                rust_info = hirsel_test.inspect_producer(
                    rust_bin,
                    expected_sha256=rust_sha,
                    expect_producer="rust-built",
                    require_places_harness=True,
                )
                free_info = hirsel_test.inspect_producer(
                    free_bin,
                    expected_sha256=free_sha,
                    expect_producer="rust-free",
                    require_places_harness=False,
                )

            self.assertEqual(rust_info["kind"], "rust-built")
            self.assertEqual(rust_info["sha256"], rust_sha)
            self.assertEqual(rust_info["places_harness_sha256"], harness_sha)
            self.assertIn("rustc version", rust_info["rust_markers_found"])

            self.assertEqual(free_info["kind"], "rust-free")
            self.assertEqual(free_info["sha256"], free_sha)
            self.assertIsNone(free_info["places_harness_sha256"])
            self.assertEqual(free_info["rust_markers_found"], [])

    def test_archive_path_does_not_hide_rust_linkage(self):
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "hirsel"
            for marker in (b"__rust_alloc", b"rust_eh_personality", b"hirsel_core_rt"):
                with self.subTest(marker=marker):
                    _write_fake_elf(binary, b"/libhirsel_core_rt.a\0" + marker)
                    self.assertTrue(hirsel_test._detect_rust_markers(binary))

    def test_version_must_identify_a_successful_producer_without_conflicting_claims(self):
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "hirsel"
            _write_fake_elf(binary, b"native")
            for envelope in ({"v": 2, "command": "version", "exit": 1, "result": {}},
                             {"v": 2, "command": "version", "exit": 0, "result": {
                                 "version": "dev", "producer_kind": "rust-free", "producer": "rust-built"}}):
                proc = unittest.mock.Mock(returncode=0, stdout=json.dumps(envelope))
                with patch.object(hirsel_test.subprocess, "run", return_value=proc):
                    with self.assertRaises(hirsel_test.Refused):
                        hirsel_test.inspect_producer(binary, expect_producer="rust-free")

    def test_refuses_sha_mismatch_expect_mismatch_conflict_symlink_and_missing_harness(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / "hirsel"
            _write_fake_elf(binary, b"\x00hirsel_core_rt\x00")
            link = root / "hirsel-link"
            link.symlink_to(binary)

            with self.assertRaisesRegex(hirsel_test.Refused, "symlinked"):
                hirsel_test.inspect_producer(link)

            with self.assertRaisesRegex(hirsel_test.Refused, "sha256 mismatch"):
                hirsel_test.inspect_producer(binary, expected_sha256="0" * 64)

            with self.assertRaisesRegex(hirsel_test.Refused, "places_harness missing"):
                hirsel_test.inspect_producer(binary, require_places_harness=True)

            with patch.object(hirsel_test.subprocess, "run", return_value=_version_result(producer_kind="rust-free")):
                with self.assertRaisesRegex(hirsel_test.Refused, "producer identity conflict"):
                    hirsel_test.inspect_producer(binary)

            with patch.object(hirsel_test.subprocess, "run", return_value=_version_result()):
                with self.assertRaisesRegex(hirsel_test.Refused, "producer kind mismatch"):
                    hirsel_test.inspect_producer(binary, expect_producer="rust-free")


class SuiteResolutionTest(unittest.TestCase):
    def test_store_s1_suites_cover_all_backends_shards_and_smoke(self):
        for backend in ("direct", "direct-release"):
            group = hirsel_test.resolve_suite_group(f"store-s1-{backend}")
            self.assertEqual(len(group), store_tests.S1_NATIVE_SHARDS)
            for idx, name in enumerate(group, 1):
                spec = hirsel_test.resolve_suite(ROOT, name)
                self.assertEqual(spec.package, "core/programs/store")
                self.assertEqual(spec.backend, backend)
                self.assertEqual(spec.shard, (idx, store_tests.S1_NATIVE_SHARDS))

        smoke = hirsel_test.resolve_suite(ROOT, "store-s1-direct-release-smoke")
        self.assertEqual(smoke.backend, "direct-release")
        self.assertEqual(smoke.exact, tuple(store_tests.RELEASE_SMOKE))

        crash = hirsel_test.resolve_suite(ROOT, "store-crash-direct")
        self.assertEqual(crash.package, "core/programs/store-crash")
        self.assertTrue(crash.require_places_harness)

        sim = hirsel_test.resolve_suite(ROOT, "store-crash-sim")
        self.assertEqual(sim.package, "core/programs/store")
        self.assertEqual(sim.backend, "direct")
        self.assertEqual(sim.exact, (hirsel_test.STORE_CRASH_SIM_DEF,))
        self.assertEqual(sim.seed, 0)
        self.assertEqual(sim.repeat, 2)
        self.assertTrue(sim.check_crash_sim_trace)
        self.assertTrue(sim.force_rerun)

    def test_runner_direct_suites_cover_generation_app_http_watch_budgets_and_package(self):
        gen = hirsel_test.resolve_suite(ROOT, "runner-generation-direct")
        self.assertEqual(gen.package, "core/programs/runner")
        self.assertEqual(gen.backend, "direct")
        self.assertTrue(gen.require_places_harness)
        self.assertEqual(len(gen.exact), 22)
        self.assertIn("runner@1/runner/resident_head_switches_generation", gen.exact)
        self.assertIn("runner@1/runner/switched_http_route_answers_from_successor", gen.exact)

        app_http = hirsel_test.resolve_suite(ROOT, "runner-app-http-direct")
        self.assertEqual(app_http.package, "core/programs/runner")
        self.assertEqual(app_http.backend, "direct")
        self.assertEqual(app_http.filters, (hirsel_test.RUNNER_APP_HTTP_FILTER,))
        self.assertTrue(app_http.require_places_harness)

        watch = hirsel_test.resolve_suite(ROOT, "runner-front-watch-direct")
        self.assertEqual(watch.exact, (hirsel_test.RUNNER_FRONT_WATCH_DEF,))
        self.assertTrue(watch.require_places_harness)
        front_row = hirsel_test.resolve_suite(ROOT, "runner-front-row-direct")
        self.assertIn(hirsel_test.RUNNER_FRONT_WATCH_DEF, front_row.exact)

        sse_rel = hirsel_test.resolve_suite(ROOT, "runner-app-http-sse-direct-release")
        self.assertEqual(sse_rel.backend, "direct-release")
        self.assertEqual(sse_rel.exact, (hirsel_test.RUNNER_APP_HTTP_SSE_DEF,))
        self.assertTrue(sse_rel.require_places_harness)

        budget_rel = hirsel_test.resolve_suite(ROOT, "runner-operate-budgets-direct-release")
        self.assertEqual(budget_rel.backend, "direct-release")
        self.assertEqual(budget_rel.exact, (hirsel_test.RUNNER_OPERATE_BUDGETS_DEF,))
        self.assertTrue(budget_rel.require_places_harness)

        full_runner = hirsel_test.resolve_suite(ROOT, "runner-direct")
        self.assertEqual(full_runner.package, "core/programs/runner")
        self.assertEqual(full_runner.backend, "direct")
        self.assertEqual(full_runner.exact, ())
        self.assertEqual(full_runner.filters, ())
        self.assertTrue(full_runner.require_places_harness)

    def test_runner_front_suites_partition_every_front_law_once_on_direct(self):
        all_names = hirsel_test.resolve_suite_group("runner-front-all")
        self.assertEqual(len(all_names), 9)
        pr_names = hirsel_test.resolve_suite_group("runner-front-pr")
        self.assertEqual(len(pr_names), 8)
        self.assertEqual(set(pr_names), set(all_names) - {"runner-front-link-direct"})
        with self.assertRaises(hirsel_test.Refused):
            hirsel_test.resolve_suite(ROOT, "runner-front-h2-eval")

        covered = []
        for name in all_names:
            spec = hirsel_test.resolve_suite(ROOT, name)
            self.assertEqual(spec.package, "core/programs/runner")
            self.assertTrue(spec.exact, name)
            if name == "runner-front-route-direct":
                self.assertTrue(spec.require_places_harness)
            self.assertEqual(spec.backend, "direct")
            for definition in spec.exact:
                self.assertTrue(definition.startswith("runner@1/runner/"), definition)
                covered.append(definition.removeprefix("runner@1/runner/"))

        self.assertEqual(len(covered), len(set(covered)), "duplicate Front law across direct suites")
        expected = {
            law
            for file_name in runner_rest.FRONT_FILES
            for law in runner_rest.front_laws(ROOT, file_name)
        }
        self.assertEqual(set(covered), expected)

    def test_nightly_group_partitions_all_48_store_and_runner_suites(self):
        nightly = hirsel_test.resolve_suite_group("store-runner-nightly")
        self.assertEqual(len(nightly), 48)
        self.assertEqual(len(set(nightly)), 48)
        self.assertTrue(set(hirsel_test.resolve_suite_group("runner-front-all")) <= set(nightly))
        for required in (
            "store-crash-direct",
            "store-crash-sim",
            "runner-generation-direct",
            "runner-app-http-direct",
            "runner-app-http-sse-direct-release",
            "runner-operate-budgets-direct-release",
        ):
            self.assertIn(required, nightly)
        partitioned = [
            name
            for part in range(1, 17)
            for name in hirsel_test.slice_part(nightly, (part, 16))
        ]
        self.assertCountEqual(partitioned, nightly)
        with self.assertRaisesRegex(hirsel_test.Refused, "zero-selection refused"):
            hirsel_test.slice_part(nightly, (49, 49))


class SelectionAndVerdictTest(unittest.TestCase):
    def test_direct_reads_native_stdout_and_uses_the_package_workspace(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hirsel, producer = self._setup_pkg(root)
            (root / "core/vendor").mkdir()
            (root / "core/programs/hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["store"])\n')
            law = "store@1/store/selected"

            def native(cmd, *, cwd, stdout, **kwargs):
                self.assertEqual(cwd, root / "core/programs")
                self.assertEqual(cmd, [str(hirsel), "test", "store", "--all", "--backend", "direct",
                                       "--frozen", "--package-store", "../vendor", "--json",
                                       "--test-timeout", "300", "--rerun", "--exact", law])
                stdout.write(_report_envelope([
                    {"definition": law, "passed": True, "source": "executed", "wall_ms": 1.2},
                ]))
                return unittest.mock.Mock(returncode=0)

            with patch.object(hirsel_test.subprocess, "run", side_effect=native):
                rc, receipt = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer, package="core/programs/store",
                    backend="direct", exact=(law,), rerun=True,
                )
            self.assertEqual(rc, 0, receipt)
            self.assertEqual(receipt["executed_definitions"], [law])

    def _setup_pkg(self, root: Path) -> tuple[Path, dict]:
        pkg = root / "core/programs/store"
        pkg.mkdir(parents=True)
        (pkg / "hirsel.hcfg").write_text('name = "store"\n')
        hirsel = root / "hirsel"
        sha = _write_fake_elf(hirsel, b"\x00pure\x00")
        producer = {"kind": "rust-free", "binary": str(hirsel), "sha256": sha, "compiler_id": "comp1234"}
        return hirsel, producer

    def test_zero_selection_refused_in_list_shard_exact_file_and_empty_report(self):
        empty_list = unittest.mock.Mock(returncode=0, stdout=json.dumps({"v": 2, "result": {"tests": []}}), stderr="")
        with patch.object(hirsel_test.subprocess, "run", return_value=empty_list):
            with self.assertRaisesRegex(hirsel_test.Refused, "zero-selection refused"):
                hirsel_test.list_definitions(["hirsel", "test", "--all"], ROOT, {})
            with self.assertRaisesRegex(hirsel_test.Refused, "zero-selection refused"):
                hirsel_test.select_definitions(["hirsel", "test", "--all"], ROOT, {}, shard=None,
                                               exact=("unknown",), filters=(), list_only=True)

        three_list = unittest.mock.Mock(
            returncode=0,
            stdout=json.dumps({"v": 2, "result": {"tests": [{"definition": f"store@1/s/t{i}"} for i in range(3)]}}),
            stderr="",
        )
        with patch.object(hirsel_test.subprocess, "run", return_value=three_list):
            with self.assertRaisesRegex(hirsel_test.Refused, "zero-selection refused"):
                hirsel_test.select_definitions(["hirsel", "test", "--all"], ROOT, {}, shard=(4, 4), exact=(), filters=())

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hirsel, _ = self._setup_pkg(root)
            exact_file = root / "empty.txt"
            exact_file.write_text("# comment only\n\n")
            rc = hirsel_test.main(["--root", str(root), "--hirsel", str(hirsel),
                                   "--package", "core/programs/store", "--exact-file", str(exact_file)])
            self.assertEqual(rc, 2)

    def test_verdict_counts_refusals_known_reds_rerun_and_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hirsel, producer = self._setup_pkg(root)
            known = root / "known-reds.toml"
            known.write_text(
                '[areas]\n"law:store@1" = "S&R"\n\n'
                '[reds."law:store@1/store/bad_known"]\n'
                'ticket = "m1b2/31031/BRIEF.md"\nowner = "S&R"\nfirst_red = "deadbeef"\n'
            )

            def fake_run(report_body: str, returncode: int = 0):
                def _runner(cmd, cwd=None, env=None, stdout=None, stderr=None, check=False):
                    stdout.write(report_body)
                    return unittest.mock.Mock(returncode=returncode)
                return _runner

            pass_report = _report_envelope([
                {"definition": "store@1/store/ok_exec", "passed": True, "source": "executed", "wall_ms": 1.2},
                {"definition": "store@1/store/ok_cached", "passed": True, "source": "cached"},
                {"definition": "refusals/bad_type.hirsel", "passed": True, "refusal": True, "source": "checked"},
            ])
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run(pass_report, 0)):
                rc, receipt = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=("store@1/store/ok_exec", "store@1/store/ok_cached"),
                    known_reds_path=known,
                )
            self.assertEqual(rc, 0)
            self.assertEqual(receipt["counts"], {
                "selected": 2, "reported_bodies": 2, "executed": 1, "cached": 1,
                "passed": 2, "failed": 0, "refusal_passed": 1, "refusal_failed": 0,
            })

            # --rerun refuses cached verdicts
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run(pass_report, 0)):
                rc, receipt = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=("store@1/store/ok_exec", "store@1/store/ok_cached"),
                    rerun=True, known_reds_path=known,
                )
            self.assertEqual(rc, 1)
            self.assertTrue(any("--rerun returned cached" in p for p in receipt["problems"]))

            # Known red: fails without --allow-known-reds, passes with --allow-known-reds
            known_red_report = _report_envelope([
                {"definition": "store@1/store/bad_known", "passed": False, "source": "executed", "wall_ms": 3.0},
            ], passed=False)
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run(known_red_report, 1)):
                rc_strict, receipt_strict = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=("store@1/store/bad_known",),
                    known_reds_path=known, allow_known_reds=False,
                )
                rc_allow, receipt_allow = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=("store@1/store/bad_known",),
                    known_reds_path=known, allow_known_reds=True,
                )
            self.assertEqual(rc_strict, 1)
            self.assertEqual(rc_allow, 0)
            self.assertEqual(receipt_allow["known_red_labels"], ["law:store@1/store/bad_known"])
            self.assertEqual(receipt_allow["new_red_labels"], [])

            # New red fails even with --allow-known-reds
            new_red_report = _report_envelope([
                {"definition": "store@1/store/bad_new", "passed": False, "source": "executed", "wall_ms": 2.5},
                {"definition": "refusals/broken.hirsel", "passed": False, "refusal": True, "source": "checked"},
            ], passed=False)
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run(new_red_report, 1)):
                rc_new, receipt_new = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=("store@1/store/bad_new",),
                    known_reds_path=known, allow_known_reds=True,
                )
            self.assertEqual(rc_new, 1)
            self.assertEqual(
                receipt_new["new_red_labels"],
                ["law:store@1/refusals/broken.hirsel", "law:store@1/store/bad_new"],
            )

            # Selection mismatch fails closed
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run(pass_report, 0)):
                rc_mis, receipt_mis = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=("store@1/store/ok_exec",),
                    known_reds_path=known,
                )
            self.assertEqual(rc_mis, 1)
            self.assertTrue(any("selection mismatch" in p for p in receipt_mis["problems"]))

    def test_incomplete_or_contradictory_evidence_fails_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hirsel, producer = self._setup_pkg(root)
            name = "store@1/store/test"
            executed = {"definition": name, "source": "executed", "passed": True, "wall_ms": 1}
            for row, passed in [
                (executed, False), (dict(executed, source="checked"), True),
                (dict(executed, incomplete=True), False), (dict(executed, refusal=True), True),
            ]:
                def native(cmd, **kwargs):
                    kwargs["stdout"].write(_report_envelope([row], passed=passed))
                    return unittest.mock.Mock(returncode=0)

                with self.subTest(row=row), patch.object(hirsel_test.subprocess, "run", side_effect=native):
                    rc, receipt = hirsel_test.run_selection(
                        root=root, hirsel=hirsel, producer=producer, package="core/programs/store",
                        backend="direct", exact=(name,), allow_known_reds=True,
                    )
                    self.assertEqual(rc, 1)
                    self.assertTrue(receipt["problems"])

    def test_native_refusals_survive_list_and_execution_in_a_batch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hirsel, producer = self._setup_pkg(root)
            (root / "core/programs/runner").mkdir()
            (root / "core/programs/runner/hirsel.hcfg").touch()
            error = {"code": "check_refused", "message": "missing --grant Tasks"}
            diagnostic = {"kind": "compiler", "severity": "error", **error}
            refused = json.dumps({
                "v": 2, "command": "test", "exit": 1, "result": None,
                "diagnostics": [diagnostic], "error": error,
            }) + "\n"

            def native(cmd, **kwargs):
                if cmd[1] == "version":
                    return _version_result()
                if cmd[1] == "config":
                    self.assertEqual(cmd, [str(hirsel), "config", "export", "./hirsel.hcfg", "--json"])
                    policy = {"case": "Some", "fields": [{
                        "grants": [{"case": "Clock"}, {"case": "Net"}],
                        "runs": [["other", {"grant_change": {"case": "Some", "fields": [
                            {"case": "ReplaceNonDir", "fields": [[{"case": "Stderr"}, {"case": "Telemetry"}]]}
                        ]}}]],
                    }]}
                    result = {"value": {"name": "runner", "version": "1.0.0", "tests": policy}}
                    return unittest.mock.Mock(returncode=0, stdout=json.dumps({"v": 2, "result": result}))
                if "--list" in cmd:
                    return unittest.mock.Mock(returncode=1, stdout=refused, stderr="")
                self.assertEqual([cmd[i + 1] for i, arg in enumerate(cmd) if arg == "--grant"],
                                 ["Stdout", "Clock", "Stderr"])
                self.assertEqual(cmd[cmd.index("--test-cache") + 1], "target/test-cache")
                self.assertEqual(kwargs["cwd"], root)
                self.assertIn(hirsel_test.RUNNER_FRONT_WATCH_DEF, cmd)
                kwargs["stdout"].write(refused)
                return unittest.mock.Mock(returncode=1)

            report = root / "report.json"
            with patch.object(hirsel_test.subprocess, "run", side_effect=native):
                rc = hirsel_test.main([
                    "--root", str(root), "--hirsel", str(hirsel), "--hirsel-sha256", producer["sha256"],
                    "--expect-producer", "rust-free", "--suite", "runner-direct", "--suite",
                    "runner-front-watch-direct", "--grant", "Stdout", "--report", str(report), "--allow-known-reds",
                    "--test-cache", str(root / "target/test-cache"),
                ])
            self.assertEqual(rc, 1)
            first, second = json.loads(report.read_text())["runs"]
            self.assertEqual(first["selection_mode"], "discovery")
            self.assertEqual(second["selected_definitions"], [hirsel_test.RUNNER_FRONT_WATCH_DEF])
            for receipt in (first, second):
                self.assertEqual(receipt["error"], error)
                self.assertEqual(receipt["diagnostics"], [diagnostic])
                self.assertEqual(receipt["new_red_labels"], ["law:runner@1:infra"])
                self.assertEqual(receipt["counts"]["executed"], 0)
                self.assertEqual(receipt["counts"]["refusal_failed"], 0)
                self.assertIn("missing --grant Tasks", receipt["problems"][0])

    def test_store_crash_sim_repeats_and_checks_native_traces(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hirsel, producer = self._setup_pkg(root)
            (root / "core/vendor").mkdir()

            (root / "core/programs/hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["store"])\n')

            def make_report(trace: str, fault: str, *, seed: int = 0) -> str:
                return _report_envelope([
                    {
                        "definition": hirsel_test.STORE_CRASH_SIM_DEF,
                        "passed": True,
                        "source": "executed",
                        "wall_ms": 12.5,
                        "seed": seed,
                        "laws": [{
                            "callee": "sometimes",
                            "witnessed": {trace: 1, f"crash sim reached fault {fault}": 1},
                        }],
                    },
                    {"definition": "refusals/bad.hirsel", "passed": True, "refusal": True, "source": "checked"},
                ])

            seen_cmds: list[list[str]] = []
            responses = [
                make_report("crash sim trace world=a", "sync-cut-1"),
                make_report("crash sim trace world=a", "sync-cut-1"),
            ]

            def fake_run(cmd, cwd=None, env=None, stdout=None, stderr=None, check=False):
                self.assertEqual(cwd, root / "core/programs")
                seen_cmds.append(list(cmd))
                stdout.write(responses.pop(0))
                return unittest.mock.Mock(returncode=0)

            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run):
                rc, receipt = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=(hirsel_test.STORE_CRASH_SIM_DEF,),
                    rerun=True,
                    seed=0, repeat=2, check_crash_sim_trace=True,
                )
            self.assertEqual(rc, 0)
            self.assertEqual(len(seen_cmds), 2)
            for cmd in seen_cmds:
                self.assertEqual(cmd[1:6], ["test", "store", "--all", "--backend", "direct"])
                self.assertEqual(cmd[cmd.index("--package-store") + 1], "../vendor")
                self.assertNotIn("--runtime", cmd)
                self.assertIn("--seed", cmd)
                self.assertIn("--rerun", cmd)
            self.assertEqual(receipt["counts"]["selected"], 2)
            self.assertEqual(receipt["counts"]["executed"], 2)
            self.assertEqual(receipt["counts"]["passed"], 2)
            self.assertEqual(receipt["counts"]["refusal_passed"], 2)
            self.assertEqual(receipt["crash_sim_trace"], "crash sim trace world=a")
            self.assertEqual(receipt["crash_sim_reached_fault"], "sync-cut-1")

            # Nondeterministic trace between run 1 and run 2 fails closed.
            responses = [
                make_report("crash sim trace world=a", "sync-cut-1"),
                make_report("crash sim trace world=b", "sync-cut-1"),
            ]
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run):
                rc_diff, receipt_diff = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=(hirsel_test.STORE_CRASH_SIM_DEF,),
                    rerun=True,
                    seed=0, repeat=2, check_crash_sim_trace=True,
                )
            self.assertEqual(rc_diff, 1)
            self.assertTrue(any("nondeterministic crash sim trace" in p for p in receipt_diff["problems"]))

            # Seed mismatch fails closed.
            responses = [
                make_report("crash sim trace world=a", "sync-cut-1", seed=99),
                make_report("crash sim trace world=a", "sync-cut-1", seed=99),
            ]
            with patch.object(hirsel_test.subprocess, "run", side_effect=fake_run):
                rc_seed, receipt_seed = hirsel_test.run_selection(
                    root=root, hirsel=hirsel, producer=producer,
                    package="core/programs/store", backend="direct",
                    exact=(hirsel_test.STORE_CRASH_SIM_DEF,),
                    rerun=True,
                    seed=0, repeat=2, check_crash_sim_trace=True,
                )
            self.assertEqual(rc_seed, 1)
            self.assertTrue(any("seed mismatch" in p for p in receipt_seed["problems"]))


if __name__ == "__main__":
    unittest.main()
