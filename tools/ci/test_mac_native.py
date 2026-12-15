"""Drive the Mac unittest runner with libtest-shaped subprocess output."""

from contextlib import contextmanager, redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import mac_native


HARNESS = """\
import os
import sys

args = sys.argv[1:]
binary = os.path.basename(sys.argv[0])
if args == ["--list"] and binary == "fault-cli":
    for case in FAULT_CASES:
        print(f"{case}: test")
    print()
    print(f"{len(FAULT_CASES)} tests, 0 benchmarks")
elif args == ["--list"] and binary == "fault-resolver":
    print(f"{RESOLVER_CASE}: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and binary in ("launcher", "operator", "package"):
    print(f"{binary}_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list", "--ignored"] and binary in ("launcher", "operator", "package"):
    print("0 tests, 0 benchmarks")
elif args == ["--list"] and os.getcwd().endswith("hirsel-check-tests"):
    print(f"{os.path.basename(sys.argv[0])}_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and os.path.basename(sys.argv[0]) == "native":
    print("native_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and os.path.basename(sys.argv[0]) == "record":
    print("record_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and os.getcwd().endswith("hirsel-driver-tests"):
    print("command_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and os.getcwd().endswith("hirsel-test-runner"):
    print("runner_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and os.getcwd().endswith("hirsel-cli-args"):
    print("grammar_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"] and os.getcwd().endswith("hirsel-cli"):
    print("cli_case: test\\n\\n1 test, 0 benchmarks")
elif args == ["--list"]:
    print("first: test\\nsecond: test\\nopt_in: test\\n\\n3 tests, 0 benchmarks")
elif args == ["--list", "--ignored"] and os.getcwd().endswith(("hirsel-driver-tests", "hirsel-cli", "hirsel-cli-args", "hirsel-check-tests", "hirsel-test-runner")):
    print("0 tests, 0 benchmarks")
elif args == ["--list", "--ignored"]:
    print("opt_in: test\\n\\n1 test, 0 benchmarks")
else:
    flag, case, threads = args
    assert flag == "--exact" and threads == "--test-threads=1"
    if binary == "fault-cli":
        assert case in FAULT_CASES
        assert os.path.isfile(os.environ["HIRSEL_DEV_FAULT_RUNTIME"])
        assert os.path.isdir(os.environ["HIRSEL_DEV_FAULT_CACHE"])
        assert os.path.isdir(os.environ["HIRSEL_PLACE_FAULT_INSTALL"])
    elif binary == "fault-resolver":
        assert case == RESOLVER_CASE
        assert os.path.isfile(os.environ["HIRSEL_RESOLVER_FAULT_COMPILER"])
    else:
        assert case in ("first", "second", "cli_case", "grammar_case", "runner_case", "command_case", "record_case", "native_case", "check_case", "link_case", "launcher_case", "operator_case", "package_case", "a_link_id_is_not_the_compiler")
    assert os.environ["HIRSEL_JOBS"] == "1"
    assert os.path.isfile(os.environ["HIRSEL_CORE_RT_SCRIPTED_ARCHIVE"])
    assert os.path.isfile(os.environ["HIRSEL_CORE_RT_SCRIPTED_RECORD_ARCHIVE"])
    if case == os.environ.get("CLI_SUMMARY_CASE"):
        print("test result: 1 passed, 0 failed, 0 timed out, 0 cached, 0 not run")
    passed = int(case != os.environ.get("SKIP_CASE"))
    print(f"test result: ok. {passed} passed; 0 failed; {1 - passed} ignored; "
          "0 measured; 2 filtered out; finished in 0.00s")
"""


class NativeDriverTest(unittest.TestCase):
    def setUp(self):
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.harness = work / "libtest"
        self.harness.write_text(f"#!{sys.executable}\n"
                                f"FAULT_CASES = {sorted(mac_native.FAULT_DEV_CASES)!r}\n"
                                f"RESOLVER_CASE = {mac_native.FAULT_RESOLVER_CASE!r}\n{HARNESS}")
        self.harness.chmod(0o755)
        self.binaries = work / "binaries"
        self.binaries.mkdir()
        for name in ("harness", "cli", "launcher", "operator", "package", "grammar", "runner", "command",
                     "record", "native", "check", "link", "compiler_identity", "fault-cli", "fault-resolver"):
            (self.binaries / name).symlink_to(self.harness)
        for name in ("scripted_record", "store-retain", "fault-runtime.a", "fault-compiler"):
            (self.binaries / name).touch()
        for helper in ("platform-host", "supervisor"):
            (self.binaries / helper).mkdir()
        for helper in ("supervisor", "store_desk", "local_bucket", "fleet_control", "fleet_janitor"):
            path = self.binaries / helper
            path.mkdir(exist_ok=True)
            (path / helper).touch()
        self.inputs = work / "inputs"
        self.inputs.mkdir()
        (self.inputs / "kit").mkdir()
        (self.inputs / "kit/manifest.json").touch()
        (self.inputs / "place-packages").mkdir()
        for archive in mac_native.DRIVER_RUNTIMES.values():
            (self.inputs / f"{archive}.a").touch()
        self.output = self.enterContext(redirect_stdout(StringIO()))
        self.enterContext(patch.object(mac_native, "seed_dev_cache"))
        self.enterContext(patch.object(mac_native, "place_test_install", side_effect=self.install))
        self.enterContext(patch.object(mac_native.shutil, "which", return_value=sys.executable))

    @staticmethod
    def install(_compiler, _inputs, install, _env, _pack_host):
        (install / "libexec/hirsel").mkdir(parents=True)

    def test_runs_all_default_cases_with_explicit_exclusions(self):
        self.assertFalse(mac_native.run_driver(self.binaries, self.inputs))
        summary = self.output.getvalue()
        self.assertIn("PASS first\n", summary)
        self.assertIn("PASS second\n", summary)
        self.assertIn("PASS a_link_id_is_not_the_compiler\n", summary)
        self.assertIn(f"PASS {mac_native.FAULT_RESOLVER_CASE}\n", summary)
        self.assertIn("18/18 default driver tests passed (shard 1/1, inventory 18).", summary)
        self.assertIn("1 explicitly ignored driver tests\nopt_in\n", summary)
        self.assertIn("launcher::laws::cgroup_lifecycle (Linux cgroups)", summary)

    def test_zero_passes_with_exit_zero_fails_the_job(self):
        with patch.dict(os.environ, SKIP_CASE="first"):
            self.assertTrue(mac_native.run_driver(self.binaries, self.inputs))
        self.assertIn("FAIL first (exit 0)", self.output.getvalue())
        self.assertIn("17/18 default driver tests passed (shard 1/1, inventory 18).", self.output.getvalue())

    def test_cli_summary_does_not_count_as_a_libtest_summary(self):
        with patch.dict(os.environ, CLI_SUMMARY_CASE="first"):
            self.assertFalse(mac_native.run_driver(self.binaries, self.inputs))
        self.assertIn("PASS first\n", self.output.getvalue())

    def test_case_timeout_stops_its_compiler_process_group(self):
        for case, timeout in (
            ("first", 300),
            ("native::tests::dev_laws::package_dev_s1_recovers_before_store_install", 720),
            ("native::tests::dev_laws::place_starter::generated_place_serves_authenticated_rows", 960),
            ("native::tests::dev_laws::place_starter::workspace_serves_edits_and_restarts", 360),
            ("native::tests::dev_laws::place_starter::nested_exec_dies_with_its_caller", 360),
        ):
            with (self.subTest(case=case),
                  patch.object(mac_native.subprocess, "Popen") as popen,
                  patch.object(mac_native.os, "killpg") as kill):
                process = popen.return_value.__enter__.return_value
                process.pid = 1234
                process.wait.side_effect = [subprocess.TimeoutExpired([], timeout), 0]
                failure = mac_native.run_driver_case(self.harness, {}, case)
                self.assertIn(f"{case} (exit timeout)", failure)
                self.assertTrue(popen.call_args.kwargs["start_new_session"])
                kill.assert_called_once_with(1234, signal.SIGKILL)
                self.assertEqual(process.wait.call_count, 2)
                self.assertEqual(process.wait.call_args_list[0].kwargs, {"timeout": timeout})

    def test_shards_run_each_selector_once(self):
        for shard in range(2):
            self.assertFalse(mac_native.run_driver(self.binaries, self.inputs, shard=shard, shards=2))
        summary = self.output.getvalue()
        for case in ("first", "second", "cli_case", "grammar_case", "runner_case", "command_case", "record_case",
                     "native_case", "check_case", "link_case", "launcher_case", "operator_case", "package_case",
                     "a_link_id_is_not_the_compiler", mac_native.FAULT_RESOLVER_CASE, *mac_native.FAULT_DEV_CASES):
            self.assertEqual(summary.count(f"PASS {case}\n"), 1)

    def test_absent_scripted_record_runtime_fails_before_running_tests(self):
        (self.binaries / "scripted_record").unlink()
        with self.assertRaises(FileNotFoundError):
            mac_native.run_driver(self.binaries, self.inputs)
        self.assertEqual(self.output.getvalue(), "")

    def test_list_count_must_match_the_parsed_cases(self):
        with patch.object(mac_native.subprocess, "check_output",
                          return_value="first: test\n2 tests, 0 benchmarks\n"):
            with self.assertRaisesRegex(SystemExit, "Invalid hirsel-core-driver inventory"):
                mac_native.driver_cases(self.harness, {})

    def test_wrong_platform_and_empty_default_partition_are_rejected(self):
        for all_cases, ignored in (
            ({"first", "launcher::laws::cgroup_lifecycle"}, set()),
            ({"opt_in"}, {"opt_in"}),
            ({"first"}, {"unknown_ignore"}),
        ):
            with (self.subTest(all_cases=all_cases, ignored=ignored),
                  patch.object(mac_native, "driver_inventory", side_effect=[all_cases, ignored])):
                with self.assertRaisesRegex(SystemExit, "Unexpected Mac driver inventory"):
                    mac_native.driver_cases(self.harness, {})


class DriverBuildTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.parts = self.root / "parts"
        self.bundle = self.root / "bundle"
        self.enterContext(patch.dict(os.environ, GITHUB_RUN_ATTEMPT="3", LLVM_SYS_231_PREFIX=str(self.root)))
        self.commands = []

    def cargo(self, command, env, *, test=False, check=True):
        self.assertTrue(check)
        self.assertEqual(env["CARGO_HOME"], "patched")
        self.assertEqual(env["RUSTFLAGS"], "rpath" + (" --cfg hirsel_fault_laws" if self.part == "fault" else ""))
        self.assertEqual(command[2:6], ["--locked", "--profile", "checked", "-p"])
        self.assertEqual(test, command[1] == "test")
        if test:
            self.assertIn("--no-run", command)
        package = command[6]
        if command[1] == "rustc":
            self.assertEqual(package, "hirsel-core-rt")
            features = ("contained,standalone" if self.part == "fault" else
                        "contained,testing,memcheck,charge-observation,record")
            self.assertEqual(command[-4:], ["--features", features, "--crate-type", "staticlib"])
            target = "libhirsel_core_rt.a"
        elif package == "hirsel-store-retain":
            target = "libhirsel_store_retain.a"
        elif "--lib" in command:
            target = package
        else:
            target = command[8]
        self.commands.append((self.part, target))
        path = self.root / self.part / target
        path.write_text(f"{self.part} {target}")
        return str(path)

    def test_cold_parts_supply_the_exact_driver_and_native_assembly_inputs(self):
        @contextmanager
        def patched(_env):
            yield {"CARGO_HOME": "patched", "RUSTFLAGS": "rpath", "LLVM_SYS_231_PREFIX": str(self.root)}

        run = subprocess.run

        def execute(command, **kwargs):
            if command[0] == "cargo":
                return self.cargo(command, **kwargs)
            return run(command, **kwargs)

        # What the compiler reads beside the engine it loads: installation_linker's
        # ../bin/ld.lld and archive_tools' llvm-ar and llvm-objcopy.
        llvm = ("lib/libLLVM.23.1.dylib", "bin/ld.lld", "bin/llvm-ar", "bin/llvm-objcopy")
        for name in llvm:
            (self.root / name).parent.mkdir(exist_ok=True)
            (self.root / name).write_text(f"pinned {name}")
        with (patch.object(mac_native, "patched_cargo_home", patched),
              patch.object(mac_native, "cargo_executable", self.cargo),
              patch.object(subprocess, "run", execute)):
            for part in ("unit", "integration", "tools", "fault"):
                self.part = part
                (self.root / part).mkdir()
                path = self.parts / f"mac-driver-part-3-{part}"
                with patch.object(sys, "argv", ["mac_native", "build-driver-part", str(path), "--part", part]):
                    self.assertEqual(mac_native.main(), 0)
        expected = {
            "unit": {"harness": "hirsel-core-driver", "cli": "hirsel-cli", "launcher": "hirsel-cli-launcher",
                     "operator": "hirsel-cli-operator", "runner": "hirsel-test-runner", "grammar": "hirsel-cli-args"},
            "integration": {name: name for name in ("command", "record", "native", "check", "link")},
            "tools": {"compiler_identity": "compiler_identity", "compiler": "hirsel", "pack_host": "hirsel-pack-host",
                      "scripted_record": "libhirsel_core_rt.a", "libhirsel_store_retain.a": "libhirsel_store_retain.a"},
            "fault": {"package": "hirsel-cli-package", "fault-cli": "hirsel-cli", "fault-compiler": "hirsel",
                      "fault-resolver": "native_laws", "fault-runtime.a": "libhirsel_core_rt.a"},
        }
        self.assertCountEqual(self.commands, [(part, target) for part, files in expected.items()
                                              for target in files.values()])
        inputs = self.root / "inputs"
        (inputs / "kit").mkdir(parents=True)
        (inputs / "kit/ld.lld").touch()
        links = []
        helpers = []

        def assemble(command, **kwargs):
            if command[0] == "git":
                return run(command, **kwargs)
            if command[2] == "link":
                self.assertEqual(command[3], self.bundle / "compiler")
                self.assertEqual(command[6].read_text(), "tools libhirsel_store_retain.a")
                links.append(command[-1])
            elif command[2] == "helper":
                helpers.append((command[-2], command[-1].name))
            else:
                self.fail(command)

        for name in llvm:
            (self.root / name).write_text("assembly host file")
        staged = []

        def install(compiler, *_args):
            # The compiler outside its Cargo profile resolves the engine and its tools beside it.
            staged.append({name: (compiler.parent / name).read_text() for name in llvm})

        argv = ["mac_native", "build-driver", str(self.bundle), str(inputs), "--parts", str(self.parts)]
        with (patch.object(sys, "argv", argv), patch.object(subprocess, "run", assemble),
              patch.object(mac_native, "place_test_install", side_effect=install) as install):
            self.assertEqual(mac_native.main(), 0)
        self.assertEqual(staged, [{name: f"pinned {name}" for name in llvm}])
        self.assertEqual(links, [self.bundle / "store-retain"])
        self.assertEqual(install.call_args.args[0], self.bundle / "compiler")
        self.assertEqual(install.call_args.args[-1], self.bundle / "pack_host")
        self.assertCountEqual(helpers, [("platform_main", "platform-host"), ("supervisor", "supervisor"),
                                        ("store_desk", "store_desk"), ("local_bucket", "local_bucket"),
                                        ("fleet_control", "fleet_control"), ("fleet_janitor", "fleet_janitor")])
        files = {name: f"{part} {target}" for part, outputs in expected.items() for name, target in outputs.items()
                 if name != "libhirsel_store_retain.a"}
        files.update({name: f"pinned {name}" for name in llvm})
        self.assertEqual({str(p.relative_to(self.bundle)): p.read_text()
                          for p in self.bundle.rglob("*") if p.is_file()}, files)
        for name in files:
            self.assertEqual(os.access(self.bundle / name, os.X_OK),
                             name not in ("fault-runtime.a", "scripted_record", "lib/libLLVM.23.1.dylib"))

    def test_stale_mixed_or_damaged_parts_fail_before_assembly(self):
        for part, files in mac_native.DRIVER_PARTS.items():
            directory = self.parts / f"mac-driver-part-3-{part}"
            directory.mkdir(parents=True)
            for name in files:
                (directory / name).write_text(name)
            (directory / "manifest.json").write_text(json.dumps(mac_native.driver_manifest(directory, part)))
        tools = self.parts / "mac-driver-part-3-tools"
        manifest = tools / "manifest.json"
        original = json.loads(manifest.read_text())

        def refused(message):
            with self.assertRaisesRegex(SystemExit, message):
                mac_native.build_driver(self.bundle, self.root / "inputs", self.parts)
            self.assertFalse(self.bundle.exists())

        for field, value in (("source", "0" * 40), ("part", "fault")):
            manifest.write_text(json.dumps(original | {field: value}))
            refused("Invalid Mac driver manifest: tools")
        manifest.write_text(json.dumps(original))
        (tools / "compiler").write_text("wrong bytes")
        refused("Invalid Mac driver manifest: tools")
        (tools / "compiler").unlink()
        refused("Unexpected Mac driver inventory: tools")
        tools.rename(self.parts / "mac-driver-part-2-tools")
        refused("Unexpected Mac driver build parts")


class FastMacTest(unittest.TestCase):
    def test_build_uses_only_cli_and_asan_runtime_harnesses(self):
        @contextmanager
        def fake_cargo_home(env=None):
            yield dict(os.environ if env is None else env, CARGO_HOME="/tmp/patched-cargo")

        with tempfile.TemporaryDirectory() as scratch, patch.object(
            mac_native, "patched_cargo_home", side_effect=fake_cargo_home,
        ), patch.object(
            mac_native, "cargo_executable", side_effect=["cli", "runtime"],
        ) as cargo:
            manifest = Path(scratch) / "native-tests.json"
            mac_native.build(manifest, mac_native.FAST_SUITES)
            self.assertEqual(json.loads(manifest.read_text()), {"hirsel-cli": "cli", "hirsel-core-rt": "runtime"})
            cli, runtime = cargo.call_args_list
            self.assertEqual(cli.args[0], ["cargo", "test", "--locked", "--no-run", "-p", "hirsel-cli", "--lib"])
            self.assertEqual(cli.args[1]["CARGO_HOME"], "/tmp/patched-cargo")
            self.assertEqual(runtime.args[0], ["cargo", "test", "--locked", "--no-run", "-p",
                                               "hirsel-core-rt", "--lib", "--target=aarch64-apple-darwin"])
            self.assertEqual(runtime.args[1]["CARGO_HOME"], "/tmp/patched-cargo")
            self.assertIn("-Zsanitizer=address", runtime.args[1]["RUSTFLAGS"])

    def test_patched_cargo_home_extracts_and_patches_wasmtime_without_touching_base(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            base_home = root / "base-cargo"
            index_name = "index.crates.io-test"
            cache_dir = base_home / "registry/cache" / index_name
            cache_dir.mkdir(parents=True)
            (base_home / "registry/index").mkdir(parents=True)
            (base_home / "config.toml").write_text("[build]\njobs = 2\n")

            staging = root / "staging" / mac_native.WASMTIME_CRATE
            staging.mkdir(parents=True)
            (staging / "marker.txt").write_text("unpatched\n")
            archive = cache_dir / f"{mac_native.WASMTIME_CRATE}.crate"
            with tarfile.open(archive, "w:gz") as crate:
                crate.add(staging, arcname=mac_native.WASMTIME_CRATE)

            fake_patch = root / "patch.py"
            fake_patch.write_text(
                "from pathlib import Path\n"
                "import sys\n"
                "(Path(sys.argv[1]) / 'marker.txt').write_text('patched\\n')\n"
            )

            with patch.object(mac_native, "WASMTIME_PATCH", fake_patch):
                with mac_native.patched_cargo_home({"CARGO_HOME": str(base_home)}) as patched_env:
                    iso_home = Path(patched_env["CARGO_HOME"])
                    self.assertNotEqual(iso_home, base_home)
                    self.assertTrue((iso_home / "registry/cache").is_symlink())
                    self.assertTrue((iso_home / "registry/index").is_symlink())
                    self.assertTrue((iso_home / "config.toml").is_symlink())
                    unpacked = iso_home / "registry/src" / index_name / mac_native.WASMTIME_CRATE
                    self.assertEqual((unpacked / "marker.txt").read_text(), "patched\n")
                    self.assertEqual((unpacked / ".cargo-ok").read_text(), '{"v":1}')
                    self.assertFalse((base_home / "registry/src").exists())
                self.assertFalse(iso_home.exists())

    def test_patched_cargo_home_refuses_missing_wasmtime_archive(self):
        with tempfile.TemporaryDirectory() as scratch:
            with self.assertRaisesRegex(SystemExit, f"missing {mac_native.WASMTIME_CRATE}.crate"):
                with mac_native.patched_cargo_home({"CARGO_HOME": scratch}):
                    pass

    def test_runs_every_fast_selector_and_refuses_a_zero_body(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            harness = root / "harness"
            harness.write_text(f"#!{sys.executable}\n" + '''\
import os, sys
flag, case, capture = sys.argv[1:]
assert flag == "--exact" and capture == "--nocapture"
with open(os.environ["FAST_TEST_TRACE"], "a") as trace:
    print(case, file=trace)
count = int(case != os.environ["ZERO_BODY"])
print(f"test result: ok. {count} passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0s")
''')
            harness.chmod(0o755)
            manifest = root / "native-tests.json"
            manifest.write_text(json.dumps({"hirsel-cli": str(harness), "hirsel-core-rt": str(harness)}))
            trace = root / "trace"
            output = root / "output"
            absent = "launcher::supervision_laws::slow_exec_does_not_block_unrelated_start"
            with patch.dict(os.environ, GITHUB_OUTPUT=str(output), FAST_TEST_TRACE=str(trace), ZERO_BODY=absent):
                with redirect_stdout(StringIO()):
                    self.assertTrue(mac_native.run(manifest, mac_native.FAST_SUITES))
            self.assertCountEqual(trace.read_text().splitlines(), (
                "launcher::supervision_laws::old_readiness_batch_cannot_fire_a_replacement_watch",
                absent,
                "host::tls::tests::platform::system_trust_laws",
                "provider_tests::exec_group_identity_and_early_exit_schedules",
                "provider_tests::exec_release_and_signal_under_transport_backpressure",
                "provider_tests::exec_helper_releases_groups_on_caller_death",
                "provider_tests::exec_provider_tests::exec_provider_runs_in_place_and_uses_directional_pipes",
                "provider_tests::paths_cannot_escape_grants_and_tree_drop_never_follows_links",
                "host::entry::startup_host_tests::sealed_grant_enters_only_with_its_pipe_right",
            ))
            self.assertEqual(json.loads(output.read_text().removeprefix("failures=")),
                             ["slow_exec_does_not_block_unrelated_start"])


if __name__ == "__main__":
    unittest.main()
