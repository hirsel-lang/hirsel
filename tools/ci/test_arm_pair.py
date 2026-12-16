"""Laws of the targeted AArch64 pair entry: published sources only, and no unobserved claims."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import itertools
import json
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import arm_pair

ONE_PASS = ("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; "
            "120 filtered out; finished in 0.10s\n")
# What libtest prints for an --exact name the harness at this ref does not have.
ABSENT = ("test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; "
          "121 filtered out; finished in 0.00s\n")
ENV = {"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t",
       "GIT_COMMITTER_EMAIL": "t@t", "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1",
       "PATH": "/usr/bin:/bin"}


class Repo:
    def __init__(self, path):
        self.path = path
        path.mkdir(parents=True, exist_ok=True)
        self.git("init", "-q", "-b", "main")

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.path, env=ENV, check=True, text=True,
                              stdout=subprocess.PIPE).stdout.strip()

    def commit(self, files):
        for name, text in files.items():
            (self.path / name).parent.mkdir(parents=True, exist_ok=True)
            (self.path / name).write_text(text)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "c")
        return self.git("rev-parse", "HEAD")

    def publish(self):
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")


class GuardTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo = Repo(Path(scratch.name))
        self.published = self.repo.commit({"README": "x\n", "core/core/protected.components": ""})
        self.repo.publish()

    def refusal(self, ref="HEAD"):
        with self.assertRaises(arm_pair.Refused) as caught:
            arm_pair.guard(ref, cwd=self.repo.path)
        return str(caught.exception)

    def test_published_code_with_empty_grant_feeds_is_accepted(self):
        self.assertEqual(arm_pair.guard("HEAD", cwd=self.repo.path), self.published)

    def test_an_unpushed_pin_is_refused(self):
        self.repo.git("checkout", "-q", "-b", "pin/private")
        self.repo.commit({"fixture": "private\n"})
        self.assertIn("not on origin/main", self.refusal())
        self.assertIn("not on origin/main", self.refusal("pin/private"))

    def test_a_non_empty_grant_feed_is_refused_even_when_published(self):
        for feed in arm_pair.GRANT_FEEDS:
            with self.subTest(feed=feed):
                self.repo.commit({f"core/core/{feed}": "sign(sr25519)\n"})
                self.repo.publish()
                self.assertIn(feed, self.refusal())
                self.repo.git("rm", "-q", f"core/core/{feed}")
                self.repo.git("commit", "-q", "-m", "drop")
                self.repo.publish()

    def test_a_dirty_checkout_is_refused(self):
        (self.repo.path / "README").write_text("edited\n")
        self.assertIn("uncommitted", self.refusal())

    def test_no_fetched_origin_main_is_refused(self):
        self.repo.git("update-ref", "-d", "refs/remotes/origin/main")
        self.assertIn("origin/main", self.refusal())


class HostTest(unittest.TestCase):
    def test_macos_floor_is_exactly_26_on_arm64(self):
        cases = {
            ("Darwin", "arm64", "26.0"): True,
            ("Darwin", "arm64", "26.4.1"): True,
            ("Darwin", "arm64", "15.7"): False,
            ("Darwin", "arm64", "27.0"): False,
            ("Darwin", "x86_64", "26.0"): False,
            ("Linux", "aarch64", "26.0"): False,
        }
        for (system, machine, version), ok in cases.items():
            with self.subTest(system=system, machine=machine, version=version):
                problem = arm_pair.host_problem(arm_pair.MACOS, system, machine, version)
                self.assertEqual(problem is None, ok, problem)

    def test_ubuntu_arm_requires_aarch64_linux(self):
        self.assertIsNone(arm_pair.host_problem(arm_pair.UBUNTU_ARM, "Linux", "aarch64"))
        self.assertIsNotNone(arm_pair.host_problem(arm_pair.UBUNTU_ARM, "Linux", "x86_64"))
        self.assertIsNotNone(arm_pair.host_problem(arm_pair.UBUNTU_ARM, "Darwin", "arm64"))


# Stand-ins for Runtime's public-safe cases: one runs natively on both runners, one only inspects on macOS.
DIRECT = "synthetic::direct_native_call_returns"
IMAGES = "synthetic::macho_and_elf_images_bind"
CASES = {
    DIRECT: {arm_pair.UBUNTU_ARM: arm_pair.EXECUTE, arm_pair.MACOS: arm_pair.EXECUTE},
    IMAGES: {arm_pair.UBUNTU_ARM: arm_pair.EXECUTE, arm_pair.MACOS: arm_pair.INSPECT},
}


def executed(runner):
    # libtest prints `test <name> ... ` before a --nocapture body, so the case prints its marker on a new line.
    return f"test {DIRECT} ... \nhirsel-native-executed: {arm_pair.TRIPLES[runner]}\nok\n" + ONE_PASS


class SubstanceTest(unittest.TestCase):
    def test_the_wired_cases_execute_natively_on_each_runner(self):
        self.assertIsNone(arm_pair.substance_problem(arm_pair.CASES, {}))
        for runner in arm_pair.RUNNERS:
            self.assertIn(arm_pair.EXECUTE, [modes[runner] for modes in arm_pair.CASES.values()], runner)

    def test_an_empty_or_malformed_case_set_is_refused(self):
        self.assertIn("no public-safe cases", arm_pair.substance_problem({}, {}))
        half = {DIRECT: {arm_pair.UBUNTU_ARM: arm_pair.EXECUTE}}
        self.assertIn(arm_pair.MACOS, arm_pair.substance_problem(half, {}))
        skipped = {DIRECT: dict.fromkeys(arm_pair.RUNNERS, "skip")}
        self.assertIsNotNone(arm_pair.substance_problem(skipped, {}))
        self.assertIsNone(arm_pair.substance_problem(CASES, {}))

    def test_emulated_execution_is_refused(self):
        for name in arm_pair.EMULATION_ENV:
            with self.subTest(name=name):
                self.assertIn(name, arm_pair.substance_problem(CASES, {name: "/usr/bin/qemu-aarch64"}))


class PlanTest(unittest.TestCase):
    def test_each_runner_runs_every_case_alone(self):
        for runner in arm_pair.RUNNERS:
            with self.subTest(runner=runner):
                runs = [argv for _, argv, _ in arm_pair.plan(runner, CASES) if argv[0] == "<harness>"]
                self.assertEqual(runs, [["<harness>", "--exact", "--nocapture", "--test-threads=1", case]
                                        for case in CASES])

    def test_ubuntu_arm_builds_the_buck_harness_and_macos_the_cargo_one(self):
        builds = {runner: next(argv for name, argv, _ in arm_pair.plan(runner, CASES) if name == "build")
                  for runner in arm_pair.RUNNERS}
        self.assertIn(arm_pair.HARNESS_TARGET, builds[arm_pair.UBUNTU_ARM])
        self.assertEqual(builds[arm_pair.MACOS][:7],
                         ["cargo", "test", "--locked", "--no-run", "-p", "hirsel-native-link", "--lib"])

    def test_harness_is_found_in_each_build_output(self):
        buck = "root//:hirsel-native-link-unittest-harness /work/buck-out/harness\n"
        self.assertEqual(arm_pair.harness_path(arm_pair.UBUNTU_ARM, buck), "/work/buck-out/harness")
        cargo = "\n".join(json.dumps(event) for event in (
            {"reason": "compiler-artifact", "profile": {"test": False}, "executable": None},
            {"reason": "compiler-artifact", "profile": {"test": True}, "executable": "/t/harness"},
            {"reason": "build-finished", "success": True},
        ))
        self.assertEqual(arm_pair.harness_path(arm_pair.MACOS, cargo), "/t/harness")

    def test_a_case_the_harness_lacks_is_named(self):
        listing = f"{IMAGES}: test\nother: test\n\n2 tests, 0 benchmarks\n"
        self.assertEqual(arm_pair.missing_cases(listing, CASES), [DIRECT])


class ReportTest(unittest.TestCase):
    OUTPUTS = (ONE_PASS, ABSENT, None, ONE_PASS + ONE_PASS, executed(arm_pair.UBUNTU_ARM),
               executed(arm_pair.MACOS))

    def test_no_report_claims_an_observation_a_synthetic_run_cannot_make(self):
        for runner, outputs in itertools.product(arm_pair.RUNNERS,
                                                 itertools.product(self.OUTPUTS, repeat=len(CASES))):
            result = arm_pair.report(runner, "c", CASES, dict(zip(CASES, outputs)))
            self.assertFalse(result["qualifies_private_code"])
            self.assertFalse(result["qualifies_physical_host"])
            self.assertIn("cannot qualify", result["scope"])
            for name, status in result["observations"].items():
                self.assertIn(status, (arm_pair.UNSUPPORTED, arm_pair.NOT_OBSERVED), name)
            for name in ("dudect_timing", "pmu_counters", "live_rx_pages", "hardware_breakpoints",
                         "physical_machine_provenance"):
                self.assertEqual(result["observations"][name], arm_pair.NOT_OBSERVED)

    def test_an_execute_case_passes_only_on_its_runners_execution(self):
        for runner in arm_pair.RUNNERS:
            other = next(item for item in arm_pair.RUNNERS if item != runner)
            for output, status in ((executed(runner), arm_pair.PASSED), (ONE_PASS, arm_pair.FAILED),
                                   (executed(other), arm_pair.FAILED), (ABSENT, arm_pair.FAILED),
                                   (None, arm_pair.FAILED),
                                   (executed(runner) + executed(runner), arm_pair.FAILED)):
                with self.subTest(runner=runner, output=output):
                    row = arm_pair.report(runner, "c", CASES, {DIRECT: output})["cases"][DIRECT]
                    self.assertEqual(row["status"], status, row)

    def test_an_inspect_case_fails_if_it_executes(self):
        rows = {output: arm_pair.report(arm_pair.MACOS, "c", CASES, {IMAGES: output})["cases"][IMAGES]
                for output in (ONE_PASS, executed(arm_pair.MACOS))}
        self.assertEqual(rows[ONE_PASS]["status"], arm_pair.PASSED)
        self.assertEqual(rows[executed(arm_pair.MACOS)]["status"], arm_pair.FAILED)

    def test_the_verdict_fails_when_any_case_fails(self):
        good = {DIRECT: executed(arm_pair.MACOS), IMAGES: ONE_PASS}
        self.assertEqual(arm_pair.report(arm_pair.MACOS, "c", CASES, good)["verdict"], "passed_synthetic_only")
        self.assertEqual(arm_pair.report(arm_pair.MACOS, "c", CASES, {**good, IMAGES: None})["verdict"],
                         arm_pair.FAILED)


class DryRunTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.dir = Path(scratch.name)
        self.repo = Repo(self.dir / "repo")
        self.repo.commit({"README": "x\n"})
        self.repo.publish()

    def dry_run(self, runner, cases=CASES):
        report = self.dir / f"{runner}.json"
        out, err = StringIO(), StringIO()
        with (patch.object(arm_pair, "ROOT", self.repo.path), patch.object(arm_pair, "CASES", cases),
              patch.dict(arm_pair.os.environ, {name: "" for name in arm_pair.EMULATION_ENV}),
              redirect_stdout(out), redirect_stderr(err)):
            status = arm_pair.main(["run", "--runner", runner, "--report", str(report), "--dry-run"])
        return status, report, out.getvalue(), err.getvalue()

    def test_a_dry_run_on_any_host_plans_without_claims(self):
        for runner in arm_pair.RUNNERS:
            with self.subTest(runner=runner):
                status, report, out, _ = self.dry_run(runner)
                self.assertEqual(status, 0)
                result = json.loads(report.read_text())
                self.assertEqual((result["verdict"], result["cases"]), ("planned", {}))
                self.assertEqual(result["planned_cases"], {case: modes[runner] for case, modes in CASES.items()})
                for case in CASES:
                    self.assertRegex(out, rf"(?m)^{re.escape(case)}: .*--exact .*{re.escape(case)}$")

    def test_a_dry_run_of_an_unpushed_commit_is_refused_and_writes_no_report(self):
        self.repo.commit({"fixture": "private\n"})
        status, report, _, err = self.dry_run(arm_pair.MACOS)
        self.assertEqual(status, 2)
        self.assertIn("not on origin/main", err)
        self.assertFalse(report.exists())

    def test_a_dry_run_without_cases_is_refused(self):
        status, report, _, err = self.dry_run(arm_pair.UBUNTU_ARM, cases={})
        self.assertEqual(status, 2)
        self.assertIn("no public-safe cases", err)
        self.assertFalse(report.exists())


class WorkflowTest(unittest.TestCase):
    def test_the_workflow_only_runs_on_dispatch_from_main(self):
        text = (Path(__file__).resolve().parents[2] / ".github/workflows/arm-pair.yml").read_text()
        block = re.search(r"(?ms)^on:\n(.*?)^\S", text)[1]
        self.assertEqual(re.findall(r"(?m)^  (\w+):", block), ["workflow_dispatch"])
        self.assertIn("github.ref == 'refs/heads/main'", text)


if __name__ == "__main__":
    unittest.main()
