import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import producers as p
import run_flows as r


class FlowTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.kit = self.root / "kit"
        self.kit.mkdir()
        self.binary = self.kit / "hirsel"
        self.binary.write_bytes(b"test compiler")
        (self.kit / "hirsel-core-toolchain.json").write_text("{}")
        self.opts = SimpleNamespace(kit=self.kit, hirsel=self.binary, archive=None, runs=2,
                                    kit_sha256=p.kit_hash(self.binary))

    def test_cli_rejects_empty_or_duplicate_selections_and_unbounded_runs(self):
        for flag, arg in [("--flows", ""), ("--flows", "unknown"), ("--flows", f"{r.WASM},{r.WASM}"),
                          ("--runs", "0"), ("--runs", "101")]:
            with patch("sys.stderr"), self.assertRaises(SystemExit) as failure:
                r.main(["--kit", str(self.kit), flag, arg])
            self.assertEqual(failure.exception.code, 2)

    def test_wasm_without_node_writes_the_cause_and_fails_the_command(self):
        out = self.root / "failed.json"
        with patch.dict(os.environ, {"HIRSEL_NODE": str(self.root / "missing-node")}), patch("sys.stderr"):
            status = r.main(["--kit", str(self.kit), "--flows", r.WASM, "--out", str(out)])
        self.assertEqual(status, 3)
        row = json.loads(out.read_text())["flows"][r.WASM]
        self.assert_blocked(row)
        self.assertIn("missing-node", row["blocked_reason"])

    def test_summary_nearest_rank_and_invalid_durations(self):
        self.assertEqual(r.summary([9, 1]), dict(samples_ms=[9, 1], median_ms=5, p95_ms=9))
        self.assertEqual(r.summary(list(range(20, 0, -1)))["p95_ms"], 19)
        for invalid in [True, float("nan"), float("inf"), 0, -1, "1"]:
            with self.assertRaises(ValueError):
                r.summary([invalid])

    def test_schema_and_selection(self):
        out = self.root / "flows.json"
        wasm = [{"fresh_ms": 8, "reused_ms": 4}, {"fresh_ms": 4, "reused_ms": 1}]
        with patch.object(p, "command", side_effect=["v25", "", json.dumps(wasm),
                                                     subprocess.TimeoutExpired("new", 1)]):
            r.main(["--hirsel", str(self.binary), "--flows", f"{r.WASM},{r.LIVE}",
                    "--runs", "2", "--out", str(out)])
        report = json.loads(out.read_text())
        schema = json.loads((r.HERE / "flows.schema.json").read_text())
        self.assertEqual(set(report), set(schema["required"]))
        self.assertEqual(report["schema"], "hirsel-perf-flows/1")
        self.assertEqual(report["contract_version"], 1)
        self.assertEqual(set(report["flows"]), {r.WASM, r.LIVE})
        self.assertEqual(set(report["env_fingerprint"]), {"hostname", "arch", "kernel", "cpu_model", "cpus"})
        for key in ["harness_sha256", "kit_sha256"]:
            self.assertRegex(report[key], "^[0-9a-f]{64}$")
        for name, row in report["flows"].items():
            self.assertEqual(set(row), set(schema["$defs"]["flow"]["required"]))
            required = schema["properties"]["flows"]["properties"][name]["properties"]["metrics"]["required"]
            self.assertEqual(set(row["metrics"]), set(required))
            self.assertRegex(row["input_digest"], "^[0-9a-f]{64}$")
            self.assertEqual(row["unit"], "ms")
        measured = report["flows"][r.WASM]
        self.assertEqual(measured["status"], "measured")
        self.assertEqual(measured["runs"], 2)
        self.assertIsNone(measured["blocked_reason"])
        self.assertEqual(measured["metrics"]["fresh_ms"], r.summary([8, 4]))
        blocked = report["flows"][r.LIVE]
        self.assertIn("TimeoutExpired", blocked["blocked_reason"])
        self.assert_blocked(blocked)

    def test_an_interrupted_write_keeps_the_previous_report_and_leaves_no_temporary(self):
        out = self.root / "flows.json"
        out.write_text("previous\n")
        with (patch.object(p, "command", side_effect=["v25", "", json.dumps([{"fresh_ms": 2, "reused_ms": 1}])]),
              patch("os.fsync", side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt)):
            r.main(["--hirsel", str(self.binary), "--flows", r.WASM, "--runs", "1", "--out", str(out)])
        self.assertEqual(out.read_text(), "previous\n")
        self.assertEqual(list(self.root.glob(".flows.json*")), [])

    def assert_blocked(self, row):
        self.assertEqual(row["status"], "blocked")
        self.assertEqual(row["runs"], 0)
        self.assertTrue(row["blocked_reason"])
        self.assertNotIn("cache_speedup_ratio", row)
        for metric in row["metrics"].values():
            self.assertEqual(metric, dict(samples_ms=[], median_ms=None, p95_ms=None))

    def test_partial_or_malformed_wasm_discards_every_sample(self):
        pair = dict(fresh_ms=2, reused_ms=1)
        for rows in [[pair], [pair, pair, pair], [pair, {}], [pair, dict(pair, reused_ms=0)]]:
            with patch.object(p, "command", side_effect=["v25", "", json.dumps(rows)]):
                self.assert_blocked(r.measure(r.WASM, self.opts))

    def test_digest_inputs(self):
        original = r.harness_hash()
        self.assertEqual(original, r.harness_hash())
        with patch.object(p, "file_hash", return_value="a"*64):
            self.assertNotEqual(original, r.harness_hash())
        for version in [1, 2]:
            (self.kit / "hirsel-build.json").write_text(str(version))
            current = p.kit_hash(self.binary)
            self.assertNotEqual(self.opts.kit_sha256, current)
            self.opts.kit_sha256 = current
        clone = shutil.copytree(self.kit, self.root / "clone")
        self.assertEqual(p.kit_hash(clone / "hirsel"), current)
        self.binary.write_bytes(b"different")
        self.assertNotEqual(p.kit_hash(self.binary), current)

        with patch.object(p, "command", return_value="v25"):
            first = r.measure(r.WASM, self.opts)["input_digest"]
            self.assertEqual(first, r.measure(r.WASM, self.opts)["input_digest"])
            self.opts.runs += 1
            self.assertNotEqual(first, r.measure(r.WASM, self.opts)["input_digest"])

    def test_fixture_hash_normalizes_place_keys_only(self):
        auth = self.root / "auth.hirsel"
        auth.write_text(r'\"x\":\"' + "a"*43 + r'\"')
        first = r.fixture_hash(self.root)
        (self.root / ".dev-issuer.jwk").write_text("random")
        auth.write_text(r'\"x\":\"' + "b"*43 + r'\"')
        self.assertEqual(r.fixture_hash(self.root), first)
        auth.write_text(auth.read_text() + "changed")
        self.assertNotEqual(r.fixture_hash(self.root), first)

    def test_install_checks_archive_identity_and_guest(self):
        fixture = self.root / "demo"
        fixture.mkdir()
        self.opts.archive = self.root / "kit.tar.gz"
        with tarfile.open(self.opts.archive, "w:gz") as archive:
            archive.add(self.kit, arcname=".")
        with patch.object(p, "command", return_value="Hello, Hirsel!\n") as call:
            self.assertEqual(len(list(p.install(self.opts, fixture))), 2)
            self.assertNotEqual(call.call_args.args[2], self.binary)
            self.opts.kit_sha256 = "0"*64
            with self.assertRaisesRegex(ValueError, "archive does not match"):
                list(p.install(self.opts, fixture))
            self.assertEqual(call.call_count, 2)
        self.opts.archive = None
        with patch.object(p, "command", return_value=""):
            with self.assertRaisesRegex(ValueError, "starter output"):
                list(p.install(self.opts, fixture))

    def test_live_requires_diagnostic_activation_and_current_reply(self):
        def new(root, *_args):
            app = root / "demo"
            app.mkdir()
            (app / "main.hirsel").write_text(
                "    let id = runner.with_rows(\n        put_note(mut rows, tables, caller, edit)\n")

        self.opts.runs = 1
        for cause, state, value in [("Failure", "Activated", 1), ("CompilerDiagnostic", "Failed", 1),
                                    ("CompilerDiagnostic", "Activated", 0), ("CompilerDiagnostic", "Activated", 1)]:
            responses = iter([
                "local-token",
                json.dumps(dict(result=dict(state="Failed", cause=dict(kind=cause)))),
                json.dumps(dict(result=dict(state=state))),
                json.dumps(dict(tag="Returned", value=dict(tag="Ok", value=value))),
            ])

            def command(root, env, hirsel, subcommand, *args, **kwargs):
                if subcommand == "new":
                    return new(root)
                return next(responses)

            with (patch.object(p, "command", command), patch.object(p.subprocess, "Popen") as start,
                  patch.object(p, "wait_dev_listening", return_value="127.0.0.1:1234"),
                  patch.object(p, "wait_ready"), patch.object(p, "stop_process") as stop):
                row = r.measure(r.LIVE, self.opts)
                stop.assert_called_once_with(start.return_value)
            if cause == "CompilerDiagnostic" and state == "Activated" and value == 1:
                self.assertEqual(row["status"], "measured")
            else:
                self.assert_blocked(row)

    def test_missing_supplier_hook_only_for_specific_stage_refusal(self):
        def new(root, *_args, **kwargs):
            app = root / "demo"
            app.mkdir()
            (app / "main.hirsel").write_text(
                "    let id = runner.with_rows(\n        put_note(mut rows, tables, caller, edit)\n")

        def refused(process, log):
            log.write_text("sign-in URL omitted\n" + reason + "\n")
            raise ValueError("dev failed")

        for reason, hook in [
            ("hirsel dev: stage refused; generation 1 still serving: "
             "the candidate has no authorized supplier for this generation", p.MissingSupplier.hook),
            ("hirsel dev: stage refused; generation 1 still serving: another error", None),
        ]:
            with (patch.object(p, "command", new), patch.object(p.subprocess, "Popen"),
                  patch.object(p, "wait_dev_listening", refused), patch.object(p, "stop_process")):
                row = r.measure(r.LIVE, self.opts)
            self.assert_blocked(row)
            self.assertIn(reason, row["blocked_reason"])
            self.assertNotIn("sign-in", row["blocked_reason"])
            self.assertEqual(row["upstream_hook_needed"], hook)
            if hook is not None:
                self.assertEqual(set(hook), {"owner", "crate", "path", "detail"})
                self.assertEqual(hook["owner"], "compiler")
                self.assertIn("generation authorization", hook["detail"])
                self.assertIn("admitted startup supplier", hook["detail"])
                self.assertIn("resident issuer lifetime bridge", hook["detail"])
                self.assertNotIn("candidate::Open", hook["detail"])

    def test_build_and_test_require_both_hit_receipts(self):
        for compiled, source, passed in [(0, "executed", True), (1, "cached", True), (0, "cached", False)]:
            build = dict(native=dict(compiled=compiled, linked=bool(compiled)))
            test = dict(tests=[dict(definition="local/app@1/tests/test_twice", passed=passed, source=source)])
            with patch.object(p, "command", side_effect=[json.dumps(dict(result=x)) for x in [build, test]]):
                with self.assertRaises(ValueError):
                    p.build_test(self.binary, self.root, {}, True)

    def test_cache_pairs_and_ratio(self):
        def new(root, *_args):
            app = root / "demo"
            app.mkdir()
            (app / "main.hirsel").write_text("Hello, Hirsel! n + n")
            (app / "tests.hirsel").write_text("== 42")

        with patch.object(p, "command", new), patch.object(p, "build_test", side_effect=[8, 2, 5, 6, 3, 4]) as run:
            row = r.measure(r.CACHE, self.opts)
            self.assertEqual(row["cache_speedup_ratio"], dict(samples=[4, 2], median=3))
            self.assertEqual([call.args[-1] for call in run.call_args_list], [False, True, False]*2)
            self.assertNotEqual(run.call_args_list[0].args[1], run.call_args_list[3].args[1])

    def test_wasm_uses_hirsel_node_for_version_and_invocation_with_private_env(self):
        custom = self.root / "custom-node"
        custom.write_text("#!/bin/sh\nexit 0\n")
        custom.chmod(0o755)
        wasm = [{"fresh_ms": 8, "reused_ms": 4}, {"fresh_ms": 4, "reused_ms": 1}]
        seen = []

        def fake_command(cwd, env, *args, **kwargs):
            seen.append((cwd, dict(env), args))
            if args[1:] == ("--version",):
                return "v25.2.1\n"
            if args[1] == "build":
                return ""
            return json.dumps(wasm)

        minimal_path = "/usr/bin:/bin"
        with (patch.dict(os.environ, {"HIRSEL_NODE": str(custom), "PATH": minimal_path, "HOME": "/nonexistent"},
                         clear=True),
              patch.object(p, "command", side_effect=fake_command)):
            row = r.measure(r.WASM, self.opts)

        self.assertEqual(row["status"], "measured")
        self.assertEqual(row["runs"], 2)
        self.assertEqual(len(seen), 3)
        version_cwd, version_env, version_args = seen[0]
        _, _, build_args = seen[1]
        wasm_cwd, wasm_env, wasm_args = seen[2]
        self.assertEqual(version_args, (str(custom), "--version"))
        self.assertEqual(build_args[0], self.binary)
        self.assertEqual(wasm_args[0], str(custom))
        self.assertEqual(wasm_args[1], p.HERE / "wasm.mjs")
        for cwd, env in [(version_cwd, version_env), (wasm_cwd, wasm_env)]:
            self.assertEqual(env["PATH"], minimal_path)
            self.assertEqual(env["HOME"], str(cwd))
            self.assertNotEqual(env["HOME"], "/nonexistent")
            self.assertNotIn("HIRSEL_NODE", env)

    def test_wasm_blocks_when_hirsel_node_is_missing_empty_or_broken_without_fallback(self):
        path_dir = self.root / "path-bin"
        path_dir.mkdir()
        fallback = path_dir / "node"
        fallback.write_text("#!/bin/sh\necho v99.0.0\n")
        fallback.chmod(0o755)
        broken = self.root / "broken-node"
        broken.write_text("#!/bin/sh\necho broken >&2\nexit 1\n")
        broken.chmod(0o755)
        non_exec = self.root / "non-exec-node"
        non_exec.write_text("#!/bin/sh\necho v99.0.0\n")
        non_exec.chmod(0o644)

        cases = [
            ("empty", ""),
            ("whitespace", "   "),
            ("missing", str(self.root / "does-not-exist")),
            ("non_executable", str(non_exec)),
            ("broken", str(broken)),
        ]
        for label, value in cases:
            with self.subTest(case=label):
                with patch.dict(os.environ, {"HIRSEL_NODE": value, "PATH": str(path_dir)}, clear=True):
                    row = r.measure(r.WASM, self.opts)
                self.assert_blocked(row)

    def test_node_from_a_mise_shim_or_mise_alone_is_the_installed_binary(self):
        # A shim needs the user's HOME, which flows replace; systemd units have only mise on PATH.
        installed = self.root / "installs/node/9.9.9/bin/node"
        mise = self.root / "bin/mise"
        mise.parent.mkdir()
        mise.write_text(f'#!/bin/sh\n[ "$1 $2" = "which node" ] && echo {installed}\n')
        mise.chmod(0o755)
        shims = self.root / "shims"
        shims.mkdir()
        (shims / "node").symlink_to(mise)
        for label, path in [("shim", shims), ("mise", mise.parent)]:
            with self.subTest(path=label), patch.dict(os.environ, {"PATH": str(path)}, clear=True):
                self.assertEqual(p.node_executable(), str(installed))

    def test_wasm_blocks_when_no_hirsel_node_and_node_absent_from_path(self):
        empty_path = self.root / "empty-bin"
        empty_path.mkdir()
        with patch.dict(os.environ, {"PATH": str(empty_path), "HOME": str(self.root)}, clear=True):
            row = r.measure(r.WASM, self.opts)
        self.assert_blocked(row)
        self.assertIn("FileNotFoundError", row["blocked_reason"])


if __name__ == "__main__":
    unittest.main()
