"""Drive the Mac unittest runner with libtest-shaped subprocess output."""

from contextlib import contextmanager, redirect_stdout
import ctypes
import errno
from io import StringIO
import json
import os
from pathlib import Path
import signal
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import mac_native
from test_mac_workflow import DriverInputsExportTest, MacCiWorkflowTest  # noqa: F401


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
    for variable, staged in (("HIRSEL_PLACE_TEST_INSTALL", "place-install"), ("HIRSEL_DEV_TEST_CACHE", "dev-cache"),
                             ("HIRSEL_PLACE_FAULT_INSTALL", "fault-install"), ("HIRSEL_DEV_FAULT_CACHE", "fault-dev-cache")):
        assert os.environ[variable] == os.path.join(os.environ["BUNDLE"], staged), variable
    assert os.path.isdir(os.environ["HIRSEL_FLEET_TEST_CONTROL"])
    assert os.path.isdir(os.environ["HIRSEL_FLEET_TEST_JANITOR"])
    assert os.path.isfile(os.environ["HIRSEL_CORE_RT_SCRIPTED_ARCHIVE"])
    assert os.path.isfile(os.environ["HIRSEL_CORE_RT_SCRIPTED_RECORD_ARCHIVE"])
    if case == os.environ.get("CLI_SUMMARY_CASE"):
        print("test result: 1 passed, 0 failed, 0 timed out, 0 cached, 0 not run")
    if case == os.environ.get("REFUSED_CASE"):
        print("hirsel pack host --describe: start_serving: Loader(Unsupported)")
        sys.exit(101)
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
        for staged in ("place-install", "dev-cache", "fault-install", "fault-dev-cache"):
            (self.binaries / staged).mkdir()
        self.output = self.enterContext(redirect_stdout(StringIO()))
        self.enterContext(patch.object(mac_native.shutil, "which", return_value=sys.executable))
        self.enterContext(patch.dict(os.environ, BUNDLE=str(self.binaries.resolve())))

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

    def test_shards_run_on_the_bundle_staging_without_building_any(self):
        with (patch.object(mac_native, "seed_dev_cache") as seed,
              patch.object(mac_native, "place_test_install") as install):
            for shard in range(3):
                self.assertFalse(mac_native.run_driver(self.binaries, self.inputs, shard=shard, shards=3))
        seed.assert_not_called()
        install.assert_not_called()

    def test_absent_staged_dev_cache_fails_before_running_tests(self):
        for staged in ("dev-cache", "fault-dev-cache"):
            with self.subTest(staged=staged):
                (self.binaries / staged).rmdir()
                with self.assertRaises(FileNotFoundError):
                    mac_native.run_driver(self.binaries, self.inputs)
                self.assertEqual(self.output.getvalue(), "")
                (self.binaries / staged).mkdir()

    def test_loader_refusal_is_attributed_from_the_jit_probe_and_still_fails(self):
        probe = {"write_protect_supported": 0, "mmap_prot_none": "ok", "mmap_rwx": "skipped",
                 "mprotect": "ok", "ready": False}
        for ready, attribution in ((False, "this runner refuses the Darwin JIT window or MAP_JIT reservation"),
                                   (True, "this runner reserves a Darwin JIT band, so the Unsupported refusal is the product's own")):
            with (self.subTest(ready=ready),
                  patch.object(mac_native, "probe_darwin_jit", return_value=dict(probe, ready=ready)),
                  patch.dict(os.environ, REFUSED_CASE="first")):
                self.output.seek(0)
                self.output.truncate()
                self.assertTrue(mac_native.run_driver(self.binaries, self.inputs))
                summary = self.output.getvalue()
                self.assertIn("FAIL first (exit 101)", summary)
                self.assertIn(f"JIT first: {attribution}", summary)
                self.assertNotIn("JIT second", summary)
                self.assertIn("17/18 default driver tests passed", summary)

    def test_logs_darwin_jit_probe_result_before_running_cases(self):
        probe = {
            "write_protect_supported": 0,
            "mmap_prot_none": "errno=13(Permission denied)",
            "mmap_rwx": "errno=13(Permission denied)",
            "mprotect": "skipped",
            "ready": False,
        }
        with patch.object(mac_native, "probe_darwin_jit", return_value=probe):
            self.assertFalse(mac_native.run_driver(self.binaries, self.inputs))
        self.assertIn(
            "Darwin JIT probe (unsupported): pthread_jit_write_protect_supported_np=0 "
            "mmap_prot_none=errno=13(Permission denied) mmap_rwx=errno=13(Permission denied) mprotect=skipped\n",
            self.output.getvalue(),
        )

    def test_run_timed_reports_elapsed_on_success_and_failure(self):
        with patch.object(mac_native.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)):
            mac_native.run_timed("ok-step", ["true"], check=True)
        with patch.object(mac_native.subprocess, "run", side_effect=subprocess.CalledProcessError(1, ["false"])):
            with self.assertRaises(subprocess.CalledProcessError):
                mac_native.run_timed("fail-step", ["false"], check=True)
        out = self.output.getvalue()
        self.assertRegex(out, r"\[mac-driver\] ok-step: \d+\.\d+s\n")
        self.assertRegex(out, r"\[mac-driver\] fail-step: \d+\.\d+s\n")

    def test_probe_darwin_jit_distinguishes_capability_and_reservation_outcomes(self):
        map_failed = ctypes.c_void_p(-1).value
        base = 0x10000000

        class FakeLibC:
            def __init__(self, supported, prot_none_rc, rwx_rc, mprotect_rc):
                self.supported = supported
                self.prot_none_rc = prot_none_rc
                self.rwx_rc = rwx_rc
                self.mprotect_rc = mprotect_rc
                self.unmapped = []

            def pthread_jit_write_protect_supported_np(self):
                return self.supported

            def mmap(self, _addr, _length, prot, _flags, _fd, _offset):
                rc = self.prot_none_rc if prot == mac_native.DARWIN_PROT_NONE else self.rwx_rc
                if rc != 0:
                    ctypes.set_errno(rc)
                    return map_failed
                return base

            def mprotect(self, _addr, _length, _prot):
                if self.mprotect_rc != 0:
                    ctypes.set_errno(self.mprotect_rc)
                    return -1
                return 0

            def munmap(self, addr, length):
                self.unmapped.append((addr, length))
                return 0

        cases = (
            ("prot_none_ok", FakeLibC(1, 0, 0, 0), True, "ok", "skipped", "ok", 1),
            ("rwx_fallback_ok", FakeLibC(1, errno.EINVAL, 0, 0), True, f"errno={errno.EINVAL}({os.strerror(errno.EINVAL)})", "ok", "ok", 1),
            ("no_write_protect_window", FakeLibC(0, 0, 0, 0), False, "ok", "skipped", "ok", 1),
            ("map_jit_denied", FakeLibC(1, errno.EACCES, errno.EACCES, 0), False, f"errno={errno.EACCES}({os.strerror(errno.EACCES)})", f"errno={errno.EACCES}({os.strerror(errno.EACCES)})", "skipped", 0),
            ("mprotect_denied", FakeLibC(1, 0, 0, errno.EACCES), False, "ok", "skipped", f"errno={errno.EACCES}({os.strerror(errno.EACCES)})", 1),
        )
        for name, libc, ready, prot_none, rwx, mprotect, unmaps in cases:
            with self.subTest(case=name):
                result = mac_native.probe_darwin_jit(libc=libc, page_size=16384)
                self.assertEqual(result, {
                    "write_protect_supported": libc.supported,
                    "mmap_prot_none": prot_none,
                    "mmap_rwx": rwx,
                    "mprotect": mprotect,
                    "ready": ready,
                })
                self.assertEqual(len(libc.unmapped), unmaps)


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
        @contextmanager
        def staged(*_args, **_kwargs):
            yield {}

        with (patch.object(mac_native, "patched_cargo_home", patched),
              patch.object(mac_native, "staged_cargo_fixtures", staged),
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
                command[-1].mkdir(exist_ok=True)
                (command[-1] / command[-1].name).write_text(f"helper {command[-2]}")
            else:
                self.fail(command)

        for name in llvm:
            (self.root / name).write_text("assembly host file")
        staged = []

        def install(compiler, _inputs, destination, _env, _pack_host, **_kwargs):
            # The compiler outside its Cargo profile resolves the engine and its tools beside it.
            staged.append((destination.name, {name: (compiler.parent / name).read_text() for name in llvm}))
            (destination / "libexec/hirsel").mkdir(parents=True)

        seeded = []

        def seed(compiler, cache, env, *, dedicated=False):
            seeded.append((compiler, cache, env["HIRSEL_CORE_RT_ARCHIVE"], dedicated))
            (cache / "compiler").mkdir(parents=True)
            (cache / "compiler/FORMAT").write_text(compiler.name)

        argv = ["mac_native", "build-driver", str(self.bundle), str(inputs), "--parts", str(self.parts)]
        with (patch.object(sys, "argv", argv), patch.object(subprocess, "run", assemble),
              patch.object(mac_native, "place_test_install", side_effect=install) as install,
              patch.object(mac_native, "seed_dev_cache", side_effect=seed),
              redirect_stdout(StringIO())):
            self.assertEqual(mac_native.main(), 0)
        # Every shard reads one dev cache per compiler, each built against its own runtime.
        self.assertCountEqual(seeded, [
            (self.bundle / "compiler", self.bundle / "dev-cache",
             str(inputs / "hirsel-core-rt-archives.a"), False),
            (self.bundle / "fault-compiler", self.bundle / "fault-dev-cache",
             str(self.bundle / "fault-runtime.a"), True),
        ])
        self.assertEqual(staged, [
            ("place-install", {name: f"pinned {name}" for name in llvm}),
            ("fault-install", {name: f"pinned {name}" for name in llvm}),
        ])
        self.assertEqual(links, [self.bundle / "store-retain"])
        self.assertEqual(install.call_args_list[0].args[0], self.bundle / "compiler")
        self.assertEqual(install.call_args_list[0].args[-1], self.bundle / "pack_host")
        self.assertEqual(install.call_args_list[1].args[0], self.bundle / "fault-compiler")
        self.assertEqual(install.call_args_list[1].args[3]["HIRSEL_CORE_RT_ARCHIVE"], str(self.bundle / "fault-runtime.a"))
        self.assertEqual(install.call_args_list[1].args[-1], self.bundle / "pack_host")
        self.assertCountEqual(helpers, [("platform_main", "platform-host"), ("supervisor", "supervisor"),
                                        ("store_desk", "store_desk"), ("local_bucket", "local_bucket"),
                                        ("fleet_control", "fleet_control"), ("fleet_janitor", "fleet_janitor")])
        files = {name: f"{part} {target}" for part, outputs in expected.items() for name, target in outputs.items()
                 if name != "libhirsel_store_retain.a"}
        files.update({name: f"pinned {name}" for name in llvm})
        for name, folder in (("platform_main", "platform-host"), ("supervisor", "supervisor"),
                             ("store_desk", "store_desk"), ("local_bucket", "local_bucket"),
                             ("fleet_control", "fleet_control"), ("fleet_janitor", "fleet_janitor")):
            files[f"{folder}/{folder}"] = f"helper {name}"
        for prefix in ("place-install", "fault-install"):
            for helper in mac_native.INSTALL_HELPERS:
                files[f"{prefix}/libexec/hirsel/{helper}"] = f"helper {helper}"
        files["dev-cache/compiler/FORMAT"] = "compiler"
        files["fault-dev-cache/compiler/FORMAT"] = "fault-compiler"
        self.assertEqual({str(p.relative_to(self.bundle)): p.read_text()
                          for p in self.bundle.rglob("*") if p.is_file()}, files)
        for name in files:
            if name.startswith(("platform-host/", "supervisor/", "store_desk/", "local_bucket/",
                                "fleet_control/", "fleet_janitor/", "place-install/", "fault-install/",
                                "dev-cache/", "fault-dev-cache/")):
                continue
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


def _fake_llvm_sdk(root):
    llvm, sdk = root / "llvm", root / "MacOSX.sdk"
    clang = llvm / "bin/clang"
    clang.parent.mkdir(parents=True)
    clang.touch()
    sdk.mkdir()
    return llvm, clang, sdk


class FastMacTest(unittest.TestCase):
    def test_build_uses_only_cli_and_asan_runtime_harnesses(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            llvm, clang, sdk = _fake_llvm_sdk(root)

            @contextmanager
            def fake_cargo_home(env=None):
                yield dict(os.environ if env is None else env, CARGO_HOME="/tmp/patched-cargo",
                           LLVM_SYS_231_PREFIX=str(llvm), SDKROOT=str(sdk),
                           CC="/usr/bin/clang", CC_aarch64_apple_darwin="/usr/bin/clang")

            @contextmanager
            def fake_fixtures(*_args, **_kwargs):
                yield {}

            with (patch.object(mac_native, "patched_cargo_home", side_effect=fake_cargo_home),
                  patch.object(mac_native, "staged_cargo_fixtures", side_effect=fake_fixtures),
                  patch.object(mac_native, "cargo_executable", side_effect=["launcher", "runtime"]) as cargo):
                manifest = root / "native-tests.json"
                mac_native.build(manifest, mac_native.FAST_SUITES)
            self.assertEqual(json.loads(manifest.read_text()),
                             {"hirsel-cli-launcher": "launcher", "hirsel-core-rt": "runtime"})
            launcher, runtime = cargo.call_args_list
            self.assertEqual(launcher.args[0],
                             ["cargo", "test", "--locked", "--no-run", "-p", "hirsel-cli-launcher", "--lib"])
            self.assertEqual(launcher.args[1]["CARGO_HOME"], "/tmp/patched-cargo")
            self.assertNotIn("-Zsanitizer=address", launcher.args[1].get("RUSTFLAGS", ""))
            self.assertNotIn("-fsanitize=address", launcher.args[1].get("CFLAGS_aarch64_apple_darwin", ""))
            self.assertEqual(runtime.args[0], ["cargo", "test", "--locked", "--no-run", "-p",
                                               "hirsel-core-rt", "--lib", "--features", "record",
                                               "--target=aarch64-apple-darwin"])
            self.assertEqual(runtime.args[1]["CARGO_HOME"], "/tmp/patched-cargo")
            self.assertIn("-Zsanitizer=address", runtime.args[1]["RUSTFLAGS"])
            self.assertEqual(runtime.args[1]["CC"], str(clang.absolute()))
            self.assertEqual(runtime.args[1]["CC_aarch64_apple_darwin"], str(clang.absolute()))
            self.assertEqual(runtime.args[1]["SDKROOT"], str(sdk))
            self.assertIn(f"-isysroot {sdk} -arch arm64 -fsanitize=address",
                          runtime.args[1]["CFLAGS_aarch64_apple_darwin"])

    def test_asan_cc_env_uses_pinned_llvm_clang_and_fails_closed_when_missing(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            pinned, clang, _ = _fake_llvm_sdk(root)
            with (patch.object(mac_native, "PINNED_LLVM_PREFIX", pinned),
                  patch.object(mac_native.subprocess, "check_output", return_value="/SDK/MacOSX.sdk\n") as xcrun):
                cc_env = mac_native.asan_cc_env({"CC": "/usr/bin/clang", "CFLAGS_aarch64_apple_darwin": "-O1"})
            xcrun.assert_called_once_with(["xcrun", "--sdk", "macosx", "--show-sdk-path"], text=True)
            self.assertEqual(cc_env["CC"], str(clang.absolute()))
            self.assertEqual(cc_env["CC_aarch64_apple_darwin"], str(clang.absolute()))
            self.assertEqual(cc_env["SDKROOT"], "/SDK/MacOSX.sdk")
            self.assertEqual(cc_env["CFLAGS_aarch64_apple_darwin"],
                             "-O1 -isysroot /SDK/MacOSX.sdk -arch arm64 -fsanitize=address")
            with self.assertRaisesRegex(SystemExit, "Missing pinned LLVM clang"):
                mac_native.asan_cc_env({"LLVM_SYS_231_PREFIX": str(root / "missing-llvm"), "SDKROOT": "/SDK"})
            with (patch.object(mac_native, "PINNED_LLVM_PREFIX", pinned),
                  patch.object(mac_native.subprocess, "check_output", side_effect=FileNotFoundError("xcrun"))):
                with self.assertRaisesRegex(SystemExit, "Unable to locate macOS SDK"):
                    mac_native.asan_cc_env({})
            with (patch.object(mac_native, "PINNED_LLVM_PREFIX", pinned),
                  patch.object(mac_native.subprocess, "check_output", return_value="   \n")):
                with self.assertRaisesRegex(SystemExit, "empty macOS SDK path"):
                    mac_native.asan_cc_env({})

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
            supervisor = root / "supervisor"
            supervisor.mkdir()
            (supervisor / "supervisor").touch()
            harness = root / "harness"
            harness.write_text(f"#!{sys.executable}\n" + '''\
import os, sys
flag, case, capture = sys.argv[1:]
assert flag == "--exact" and capture == "--nocapture"
if case.startswith("launcher::"):
    assert os.environ["HIRSEL_TEST_SUPERVISOR"] == os.environ["EXPECTED_SUPERVISOR"]
with open(os.environ["FAST_TEST_TRACE"], "a") as trace:
    print(case, file=trace)
count = int(case != os.environ["ZERO_BODY"])
print(f"test result: ok. {count} passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0s")
''')
            harness.chmod(0o755)
            manifest = root / "native-tests.json"
            manifest.write_text(json.dumps({"hirsel-cli-launcher": str(harness), "hirsel-core-rt": str(harness)}))
            trace, output = root / "trace", root / "output"
            absent = "launcher::supervision_laws::slow_exec_does_not_block_unrelated_start"
            clean_env = {k: v for k, v in os.environ.items() if k != "HIRSEL_TEST_SUPERVISOR"}
            clean_env.update(GITHUB_OUTPUT=str(output), FAST_TEST_TRACE=str(trace),
                             ZERO_BODY=absent, EXPECTED_SUPERVISOR=str(supervisor.resolve()))
            with patch.dict(os.environ, clean_env, clear=True), redirect_stdout(StringIO()):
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

    def test_fast_suites_provisions_supervisor_and_fails_closed_when_missing(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            harness = root / "harness"
            harness.write_text(f"#!{sys.executable}\n" + '''\
import os, sys
flag, case, capture = sys.argv[1:]
assert flag == "--exact" and capture == "--nocapture"
with open(os.environ["SUPERVISOR_LOG"], "a") as log:
    print(f"{case}={os.environ.get('HIRSEL_TEST_SUPERVISOR', '')}", file=log)
print("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0s")
''')
            harness.chmod(0o755)
            manifest = root / "native-tests.json"
            manifest.write_text(json.dumps({"hirsel-cli-launcher": str(harness), "hirsel-core-rt": str(harness),
                                            "hirsel-guard": str(harness)}))
            log, output = root / "supervisor.log", root / "output"
            base_env = {k: v for k, v in os.environ.items() if k != "HIRSEL_TEST_SUPERVISOR"}
            base_env.update(GITHUB_OUTPUT=str(output), SUPERVISOR_LOG=str(log))
            empty_sup, not_a_dir = root / "empty-sup", root / "not-a-dir"
            empty_sup.mkdir()
            not_a_dir.touch()
            for env, kwargs, pattern in (
                (base_env, {}, "Missing Darwin supervisor directory"),
                (base_env, {"supervisor_dir": empty_sup}, "Missing Darwin supervisor binary"),
                ({**base_env, "HIRSEL_TEST_SUPERVISOR": str(not_a_dir)}, {}, "Missing Darwin supervisor directory"),
            ):
                with patch.dict(os.environ, env, clear=True):
                    with self.assertRaisesRegex(SystemExit, pattern):
                        mac_native.run(manifest, mac_native.FAST_SUITES, **kwargs)
                self.assertFalse(log.exists())
            custom_sup = root / "custom-supervisor"
            custom_sup.mkdir()
            (custom_sup / "supervisor").touch()
            with (patch.dict(os.environ, base_env, clear=True),
                  patch.object(sys, "argv", ["mac_native", "run", str(manifest), "--fast", "--supervisor", str(custom_sup)]),
                  redirect_stdout(StringIO())):
                self.assertEqual(mac_native.main(), 0)
            recorded = dict(line.split("=", 1) for line in log.read_text().splitlines())
            for case in mac_native.FAST_SUITES["hirsel-cli-launcher"][1]:
                self.assertEqual(recorded[case], str(custom_sup.resolve()))
            self.assertEqual(recorded["host::tls::tests::platform::system_trust_laws"], "")
            log.unlink()
            with patch.dict(os.environ, base_env, clear=True), redirect_stdout(StringIO()):
                self.assertFalse(mac_native.run(manifest, {"hirsel-guard": mac_native.SUITES["hirsel-guard"]}))
            self.assertEqual(log.read_text().splitlines(),
                             ["tests::an_eight_mib_limit_cannot_allow_a_nine_mib_allocation="])

    def test_export_supervisor_cross_builds_darwin_helper_and_verifies_macho(self):
        macho = struct.pack("<IiiI", 0xFEEDFACF, 0x0100000C, 0, 2) + b"\x00" * 16
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "buck-out/kit").mkdir(parents=True)
            (root / "buck-out/place-packages").mkdir(parents=True)
            (root / "buck-out/hirsel").touch()
            (root / "buck-out/libhirsel_core_rt.a").touch()
            (root / "buck-out/place-packages/analytics-1.hpkg").write_text("pkg")
            dest, calls, helper_builds = root / "exported-supervisor", [], []

            def fake_run(cmd, **_kwargs):
                calls.append(cmd)
                if cmd[1] == "core-product":
                    (Path(cmd[3]) / "core-packages").mkdir(parents=True, exist_ok=True)
                return subprocess.CompletedProcess(cmd, 0)

            class FakeHelpers:
                def __init__(self, product, prefix, source, work, target=None):
                    helper_builds.append(("init", target,
                                          sorted(p.name for p in (prefix / "core-packages").glob("*.hpkg"))))

                def build(self, name, image):
                    helper_builds.append(("build", name, image))
                    image.write_bytes(macho)

            buck_map = {
                mac_native.MAC_COMPILER: "buck-out/hirsel", mac_native.MAC_RUNTIME: "buck-out/libhirsel_core_rt.a",
                mac_native.LINK_KIT: "buck-out/kit", mac_native.PLACE_PACKAGES: "buck-out/place-packages",
            }
            with (patch.object(mac_native, "ROOT", root),
                  patch.object(mac_native, "buck_outputs", return_value=buck_map) as buck,
                  patch.object(mac_native.subprocess, "run", side_effect=fake_run),
                  patch.dict(sys.modules, {"toolchain_programs": type("M", (), {"Helpers": FakeHelpers})})):
                image = mac_native.export_supervisor(dest)
            buck.assert_called_once_with(
                mac_native.MAC_COMPILER, mac_native.MAC_RUNTIME, mac_native.LINK_KIT, mac_native.PLACE_PACKAGES)
            self.assertEqual(image, dest / "supervisor")
            self.assertTrue(os.access(image, os.X_OK))
            self.assertEqual(calls[0][1:3], ["core-product", "--install"])
            self.assertIn("aarch64-apple-darwin", calls[0])
            self.assertEqual(calls[1][1:3], ["std-product", "--install"])
            self.assertEqual(helper_builds, [("init", "aarch64-apple-darwin", ["analytics-1.hpkg"]),
                                             ("build", "supervisor", dest / "supervisor")])
            for name, payload, pattern in (("elf", b"\x7fELF" + b"\x00" * 28, "expected an arm64 Mach-O executable"),
                                           ("short", b"\xcf\xfa\xed\xfe", "incomplete Mach-O header")):
                bad = root / name
                bad.write_bytes(payload)
                with self.assertRaisesRegex(SystemExit, pattern):
                    mac_native.verify_darwin_macho(bad)

    def test_every_suite_selector_exists_in_its_target_crate_and_zero_matches_fail_closed(self):
        def missing_selectors(suites):
            missing = []
            for package, (selection, cases) in suites.items():
                crate_dir = mac_native.ROOT / "crates" / package
                if selection == "--lib":
                    sources = list((crate_dir / "src").rglob("*.rs"))
                elif selection.startswith("--test="):
                    target = selection.removeprefix("--test=")
                    sources = [p for p in (crate_dir / "tests" / f"{target}.rs",) if p.is_file()]
                    target_dir = crate_dir / "tests" / target
                    if target_dir.is_dir():
                        sources.extend(target_dir.rglob("*.rs"))
                else:
                    self.fail(f"Unexpected suite selection {selection!r} for {package}")
                corpus = "\n".join(path.read_text(encoding="utf-8", errors="replace") for path in sources)
                for case in cases:
                    fn_name = case.rsplit("::", 1)[-1]
                    if f"fn {fn_name}(" not in corpus and f"fn {fn_name} (" not in corpus:
                        missing.append((package, selection, case))
            return missing

        self.assertEqual(missing_selectors(mac_native.FAST_SUITES), [])
        self.assertEqual(missing_selectors(mac_native.SUITES), [])
        stale = {"hirsel-cli": ("--lib", ("launcher::supervision_laws::slow_exec_does_not_block_unrelated_start",))}
        self.assertEqual(missing_selectors(stale), [
            ("hirsel-cli", "--lib", "launcher::supervision_laws::slow_exec_does_not_block_unrelated_start"),
        ])
        self.assertFalse(mac_native.one_pass(
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 428 filtered out; finished in 0.00s\n"
        ))


class CargoFixturesTest(unittest.TestCase):
    def test_discovers_evaluator_and_all_rust_rules_mapped_srcs(self):
        discovered = mac_native.discover_mapped_srcs()
        all_mapped = mac_native.discover_mapped_srcs(generated_only=False)
        self.assertEqual(discovered["crates/hirsel-core-eval/evaluator.ir"], "root//:eval-package")
        self.assertEqual(discovered["crates/hirsel-core-eval/evaluator.seal"], "root//:eval-package[seal]")
        self.assertEqual(discovered["crates/hirsel-core-eval/evaluator.verifier"], "root//:eval-package[verifier]")
        for rel_path, target in (
            ("crates/hirsel-compute/compute-descriptor.ir", "root//:compute-descriptor-package"),
            ("crates/hirsel-compute/compute-descriptor.digest", "root//:compute-descriptor-package[digest]"),
            ("crates/hirsel-core-driver/module-plan.ir", "root//:module-plan-package"),
            ("crates/hirsel-cli-package/package-report.ir", "root//:package-report-package"),
            ("crates/hirsel-cli-launcher/aws-endpoint.ir", "root//:aws-endpoint-package"),
            ("crates/hirsel-cli/submission.ir", "root//:submission-package"),
            ("crates/hirsel-cli/submission.digest", "root//:submission-package[digest]"),
            ("crates/hirsel-worker/submission.ir", "root//:submission-package"),
            ("crates/hirsel-worker/registry.ir", "root//:registry-package"),
        ):
            self.assertEqual(discovered[rel_path], target)
        self.assertNotIn("tools/toolchain-dist/release-trust/keys.json", discovered)
        self.assertNotIn("tools/decoder-fuzz/host_target.rs", discovered)
        self.assertIn("tools/toolchain-dist/release-trust/keys.json", all_mapped)
        self.assertIn("tools/decoder-fuzz/host_target.rs", all_mapped)
        self.assertEqual(mac_native.CONFIG_PROJECTIONS, Path(".buck2/config-projections.json"))

    def test_stages_mapped_srcs_and_projections_into_checkout_and_cleans_up(self):
        discovered = mac_native.discover_mapped_srcs()
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            checkout = root / "checkout"
            staged_dir = root / "staged"
            checkout.mkdir()
            for rel_path in discovered:
                path = staged_dir / rel_path
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(f"payload:{rel_path}")
            proj = staged_dir / mac_native.CONFIG_PROJECTIONS
            proj.parent.mkdir(parents=True, exist_ok=True)
            proj.write_text('{"ok":true}\n')
            preexisting = checkout / "crates/hirsel-core-eval/evaluator.ir"
            preexisting.parent.mkdir(parents=True, exist_ok=True)
            preexisting.write_text("preexisting")

            with mac_native.staged_cargo_fixtures(
                checkout, mapped_srcs_dir=staged_dir, rules_path=mac_native.RUST_RULES, env={},
            ) as active:
                self.assertEqual(active, discovered)
                for rel_path in discovered:
                    self.assertEqual((checkout / rel_path).read_text(), f"payload:{rel_path}")
                self.assertEqual((checkout / mac_native.CONFIG_PROJECTIONS).read_text(), '{"ok":true}\n')

            self.assertTrue(preexisting.is_file())
            self.assertFalse((checkout / "crates/hirsel-core-eval/evaluator.seal").exists())
            self.assertFalse((checkout / "crates/hirsel-core-eval/evaluator.verifier").exists())
            self.assertFalse((checkout / mac_native.CONFIG_PROJECTIONS).exists())

    def test_staging_fails_closed_when_mapped_src_or_projection_missing(self):
        discovered = mac_native.discover_mapped_srcs()
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            checkout = root / "checkout"
            staged_dir = root / "staged"
            checkout.mkdir()
            proj = staged_dir / mac_native.CONFIG_PROJECTIONS
            proj.parent.mkdir(parents=True, exist_ok=True)
            proj.write_text('{"ok":true}\n')
            omitted = "crates/hirsel-core-eval/evaluator.seal"
            for rel_path in discovered:
                if rel_path == omitted:
                    continue
                path = staged_dir / rel_path
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("data")

            with self.assertRaisesRegex(SystemExit, r"crates/hirsel-core-eval/evaluator\.seal.*eval-package\[seal\]"):
                with mac_native.staged_cargo_fixtures(
                    checkout, mapped_srcs_dir=staged_dir, rules_path=mac_native.RUST_RULES, env={},
                ):
                    pass
            self.assertFalse((checkout / "crates/hirsel-core-eval/evaluator.ir").exists())

            with self.assertRaisesRegex(SystemExit, r"Missing .* Buck2 mapped_srcs"):
                with mac_native.staged_cargo_fixtures(
                    checkout, rules_path=mac_native.RUST_RULES,
                    env={mac_native.PROJECTIONS_ENV: str(proj)},
                ):
                    pass

            with self.assertRaisesRegex(SystemExit, r"config-projections\.json"):
                with mac_native.staged_cargo_fixtures(
                    checkout, mapped_srcs_dir=root / "empty", rules_path=mac_native.RUST_RULES, env={},
                ):
                    pass

    def test_drift_new_mapped_srcs_in_synthetic_rust_rules_discovered_automatically(self):
        synthetic = '''\
def _rust(rule, name, **attrs):
    root = attrs.get("crate_root", "")
    programs = {
        "crates/hirsel-synth/src/lib.rs": ["alpha", "beta"],
    }.get(root)
    if programs:
        directory = root.split("/src/")[0]
        attrs["mapped_srcs"] = {
            "//:" + program + "-package" + suffix: directory + "/" + program + extension
            for program in programs
            for suffix, extension in [("", ".ir"), ("[digest]", ".digest")]
        }
    if attrs.get("crate_root") == "crates/hirsel-gamma/src/lib.rs":
        attrs["mapped_srcs"] = select({
            "root//tools/buck2:gen": {},
            "DEFAULT": {
                "//:gamma-pkg": "crates/hirsel-gamma/gamma.ir",
                "//:gamma-pkg[seal]": "crates/hirsel-gamma/gamma.seal",
            },
        })
    if attrs.get("crate_root") == "crates/hirsel-delta/src/lib.rs":
        attrs["mapped_srcs"] = {"//:delta-blob": "crates/hirsel-delta/delta.bin"}
    native.rust_binary(name = "eps", mapped_srcs = {"//:epsilon-out": "crates/hirsel-eps/eps.dat"})
'''
        with tempfile.TemporaryDirectory() as scratch:
            rules = Path(scratch) / "rust_rules.bzl"
            rules.write_text(synthetic)
            discovered = mac_native.discover_mapped_srcs(rules)
            self.assertEqual(discovered, {
                "crates/hirsel-delta/delta.bin": "root//:delta-blob",
                "crates/hirsel-eps/eps.dat": "root//:epsilon-out",
                "crates/hirsel-gamma/gamma.ir": "root//:gamma-pkg",
                "crates/hirsel-gamma/gamma.seal": "root//:gamma-pkg[seal]",
                "crates/hirsel-synth/alpha.digest": "root//:alpha-package[digest]",
                "crates/hirsel-synth/alpha.ir": "root//:alpha-package",
                "crates/hirsel-synth/beta.digest": "root//:beta-package[digest]",
                "crates/hirsel-synth/beta.ir": "root//:beta-package",
            })

    def test_export_mapped_srcs_builds_unique_targets_and_stages_outputs(self):
        synthetic = '''\
def _rust(rule, name, **attrs):
    root = attrs.get("crate_root", "")
    programs = {
        "crates/hirsel-a/src/lib.rs": ["shared"],
        "crates/hirsel-b/src/main.rs": ["shared"],
    }.get(root)
    if programs:
        directory = root.split("/src/")[0]
        attrs["mapped_srcs"] = {
            "//:" + program + "-package": directory + "/" + program + ".ir"
            for program in programs
        }
'''
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            rules = root / "rust_rules.bzl"
            rules.write_text(synthetic)
            built_file = root / "buck-out/shared.ir"
            built_file.parent.mkdir(parents=True)
            built_file.write_text("shared-ir-bytes")
            dest = root / "exported"
            with (patch.object(mac_native, "ROOT", root),
                  patch.object(mac_native, "buck_outputs",
                               return_value={"root//:shared-package": "buck-out/shared.ir"}) as buck):
                mac_native.export_mapped_srcs(dest, rules_path=rules)
            buck.assert_called_once_with("root//:shared-package")
            self.assertEqual((dest / "crates/hirsel-a/shared.ir").read_text(), "shared-ir-bytes")
            self.assertEqual((dest / "crates/hirsel-b/shared.ir").read_text(), "shared-ir-bytes")

    def test_hirsel_core_rt_asan_build_enables_record_feature_aligned_with_cargo_toml(self):
        cargo_toml = tomllib.loads((mac_native.ROOT / "crates/hirsel-core-rt/Cargo.toml").read_text())
        self.assertIn("record", cargo_toml["features"])

        @contextmanager
        def fake_fixtures(*_args, **_kwargs):
            yield {}

        for suite_name, suites in (("fast", mac_native.FAST_SUITES), ("full", mac_native.SUITES)):
            with self.subTest(suite=suite_name), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                llvm, clang, sdk = _fake_llvm_sdk(root)

                @contextmanager
                def fake_cargo_home(env=None):
                    yield dict(os.environ if env is None else env, CARGO_HOME="/tmp/patched-cargo",
                               LLVM_SYS_231_PREFIX=str(llvm), SDKROOT=str(sdk))

                manifest = root / "native-tests.json"
                with (patch.object(mac_native, "patched_cargo_home", side_effect=fake_cargo_home),
                      patch.object(mac_native, "staged_cargo_fixtures", side_effect=fake_fixtures),
                      patch.object(mac_native, "cargo_executable",
                                   side_effect=[f"bin-{pkg}" for pkg in suites]) as cargo):
                    mac_native.build(manifest, suites)
                rt_calls = [call for call in cargo.call_args_list if "hirsel-core-rt" in call.args[0]]
                self.assertEqual(len(rt_calls), 1)
                command, env = rt_calls[0].args
                self.assertEqual(command, [
                    "cargo", "test", "--locked", "--no-run", "-p", "hirsel-core-rt", "--lib",
                    "--features", "record", "--target=aarch64-apple-darwin",
                ])
                self.assertEqual(env["RUSTC_BOOTSTRAP"], "1")
                self.assertIn("-Zsanitizer=address", env["RUSTFLAGS"])
                self.assertEqual(env["CC"], str(clang.absolute()))
                self.assertEqual(env["CC_aarch64_apple_darwin"], str(clang.absolute()))
                self.assertIn(f"-isysroot {sdk} -arch arm64 -fsanitize=address", env["CFLAGS_aarch64_apple_darwin"])


if __name__ == "__main__":
    unittest.main()
