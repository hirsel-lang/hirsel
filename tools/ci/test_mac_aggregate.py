"""Exercise the strict result for each Mac CI route."""

from pathlib import Path
import tempfile
import unittest

import mac_aggregate
from mac_aggregate import aggregate, plan


RELEASE_JOBS = {
    "plan", "cross", "mac", "mac_driver_inputs", "mac_driver_parts", "mac_driver_build", "mac_driver",
    "mac_compute", "nightly_cross", "nightly_native", "ios_inputs", "ios_simulator",
}
ROUTES = {
    "fast": {"plan", "cross", "mac"},
    "images": {"plan", "cross", "mac"},
    "host-laws": {"plan", "mac"},
    "apfs-cycle": {"plan", "cross", "mac"},
    "packed-places": {"plan", "mac_driver_inputs", "mac_driver_parts", "mac_driver_build", "packed_places"},
    "driver": {"plan", "mac_driver_inputs", "mac_driver_parts", "mac_driver_build", "mac_driver"},
}
COMMON = {"platform", "hygiene"}
IMAGES = {"download", "digests", "images"}
HOST_LAWS = {"keychain", "build", "laws"}
APFS = {"apfs_download", "apfs", "apfs_evidence", "apfs_upload"}
ROUTE_STEPS = {
    "fast": COMMON | IMAGES | HOST_LAWS | APFS,
    "images": COMMON | IMAGES,
    "host-laws": COMMON | HOST_LAWS,
    "apfs-cycle": COMMON | APFS,
    "packed-places": set(),
    "driver": set(),
    "release": COMMON | IMAGES | HOST_LAWS,
}
SOURCE = "a" * 40
SHARDS = {f"{index}.sha": SOURCE for index in range(8)}


def run_state(scope="fast", *, release_cut=False, control="none", public=True):
    job_names, _ = mac_aggregate.parse_workflow()
    required = RELEASE_JOBS if release_cut else ROUTES[scope]
    step_names = ROUTE_STEPS["release" if release_cut else scope]
    if not public:
        step_names = step_names - APFS
    jobs = {job: {"result": "success" if job in required else "skipped"} for job in job_names}
    jobs["plan"]["outputs"] = plan(scope, release_cut, control, public)
    if "mac" in required:
        jobs["mac"]["outputs"] = dict.fromkeys(step_names, "success")
    if "mac_driver_build" in required:
        jobs["mac_driver_build"]["outputs"] = {"swift": "success", "sha256": "c" * 64}
    if "packed_places" in required:
        jobs["packed_places"]["outputs"] = {"tests": "success"}
    return jobs


class AggregateTest(unittest.TestCase):
    def test_planned_jobs_for_each_route(self):
        jobs, _ = mac_aggregate.workflow_jobs(mac_aggregate.WORKFLOW)
        for scope, required in {**ROUTES, "release": RELEASE_JOBS}.items():
            with self.subTest(scope=scope):
                release = scope == "release"
                outputs = plan("fast" if release else scope, release, "none", True)
                self.assertEqual(outputs["scope"], scope)
                self.assertEqual({job for job in jobs if not outputs.get(f"{job}_reason")},
                                 required | {"aggregate"})
                self.assertEqual(outputs["apfs"], "true" if scope in ("fast", "apfs-cycle") else "false")

    def test_timer_and_each_diagnostic_route(self):
        for scope in ROUTES:
            with self.subTest(scope=scope):
                receipts = SHARDS if scope == "driver" else {}
                failures, _ = aggregate(run_state(scope), scope=scope, driver_receipts=receipts,
                                        source_commit=SOURCE)
                self.assertEqual(failures, {})
        private = run_state(public=False)
        failures, rows = aggregate(private, public=False)
        self.assertEqual(failures, {})
        self.assertIn("- APFS cycle: skipped · Fast APFS requires a public repository.", rows)
        with self.assertRaisesRegex(ValueError, "public repository"):
            plan("apfs-cycle", False, "none", False)
        with self.assertRaisesRegex(ValueError, "unknown Mac CI scope"):
            plan("full", False, "none", True)

    def test_each_route_requires_its_mac_steps_even_on_job_success(self):
        for scope in (*ROUTES, "release"):
            release = scope == "release"
            lane = "fast" if release else scope
            for step in ROUTE_STEPS[scope]:
                for result in (None, "skipped"):
                    with self.subTest(scope=scope, step=step, result=result):
                        jobs = run_state(lane, release_cut=release)
                        jobs["mac"]["outputs"][step] = result
                        failures, _ = aggregate(jobs, scope=lane, release_cut=release,
                                                driver_receipts=SHARDS, source_commit=SOURCE)
                        self.assertEqual(set(failures), {f"mac-{step}"})

    def test_release_requires_all_jobs(self):
        jobs = run_state(release_cut=True)
        kwargs = {"release_cut": True, "source_commit": SOURCE}
        self.assertEqual(aggregate(jobs, driver_receipts=SHARDS, **kwargs)[0], {})
        for job in RELEASE_JOBS - {"plan"}:
            for result in ("cancelled", "skipped", "missing"):
                with self.subTest(job=job, result=result):
                    changed = jobs | {job: {"result": result}}
                    self.assertIn(f"mac-{job}", aggregate(changed, driver_receipts=SHARDS, **kwargs)[0])

    def test_driver_build_and_release_require_public_mac_swift_and_digest(self):
        for scope, release in (("driver", False), ("fast", True)):
            with self.assertRaisesRegex(ValueError, "public repository"):
                plan(scope, release, "none", False)
            for name, value, failure in (("swift", "skipped", "mac-swift"), ("sha256", "", "mac-driver-bundle")):
                jobs = run_state(scope, release_cut=release)
                jobs["mac_driver_build"]["outputs"][name] = value
                failures, _ = aggregate(jobs, scope=scope, release_cut=release,
                                        driver_receipts=SHARDS, source_commit=SOURCE)
                self.assertEqual(set(failures), {failure})

    def test_driver_workflow_keeps_the_cold_build_and_shard_limits(self):
        workflow = mac_aggregate.WORKFLOW.read_text()
        for job, limit in (("mac_driver_parts", 90), ("mac_driver_build", 90), ("mac_driver", 60),
                           ("mac_compute", 90)):
            block = workflow.split(f"\n  {job}:\n")[1].split("\n\n  ", 1)[0]
            self.assertIn("    runs-on: macos-26\n", block)
            self.assertIn("tools/ci/mac_assert.sh", block)
            self.assertIn(f"    timeout-minutes: {limit}\n", block)
            if job in ("mac_driver", "mac_compute"):
                self.assertIn("DRIVER_SHA256: ${{ needs.mac_driver_build.outputs.sha256 }}", block)
                self.assertLess(block.index('test "${digest%% *}" = "$DRIVER_SHA256"'), block.index("tar -xf"))
        self.assertIn("part: [unit, tools, fault]", workflow)
        self.assertIn("shard: [0, 1, 2, 3, 4, 5, 6, 7]", workflow)
        self.assertIn('core/tools/client_corpus.py --compiler "$RUNNER_TEMP/driver-binaries/compiler"', workflow)

    def test_driver_and_release_require_exact_shard_receipts(self):
        for scope, release in (("driver", False), ("fast", True)):
            jobs = run_state(scope, release_cut=release)
            for shard in SHARDS:
                absent = {name: digest for name, digest in SHARDS.items() if name != shard}
                wrong_source = SHARDS | {shard: "b" * 40}
                for receipts in (absent, wrong_source):
                    with self.subTest(scope=scope, shard=shard, missing=shard not in receipts):
                        failures, _ = aggregate(jobs, scope=scope, release_cut=release,
                                                driver_receipts=receipts, source_commit=SOURCE)
                        self.assertEqual(set(failures), {"mac-mac_driver"})

    def test_planner_cannot_excuse_required_release_job(self):
        jobs = run_state(release_cut=True)
        jobs["plan"]["outputs"]["ios_simulator_reason"] = "unexpected exclusion"
        jobs["ios_simulator"] = {"result": "skipped"}
        failures, _ = aggregate(jobs, release_cut=True, driver_receipts=SHARDS, source_commit=SOURCE)
        self.assertEqual(set(failures), {"mac-plan", "mac-ios_simulator"})

    def test_planned_exclusions_refuse_unexpected_execution(self):
        jobs = run_state()
        jobs["mac_driver"]["result"] = "success"
        failures, _ = aggregate(jobs)
        self.assertEqual(set(failures), {"mac-mac_driver"})

    def test_packed_places_requires_measurement_step(self):
        jobs = run_state("packed-places")
        jobs["packed_places"]["outputs"]["tests"] = "skipped"
        self.assertEqual(set(aggregate(jobs, scope="packed-places")[0]), {"mac-packed_places"})

    def test_mac_step_failures_report_named_cases(self):
        jobs = run_state()
        jobs["mac"] = {"result": "failure", "outputs": {
            "images": "failure", "images_failures": '["patch_macho_image"]',
            "laws": "failure", "laws_failures": '["darwin_abi_law"]',
        }}
        failures, _ = aggregate(jobs)
        self.assertEqual(set(failures), {"mac-patch_macho_image", "mac-darwin_abi_law"})

    def test_workflow_job_omitted_from_aggregate_needs_fails(self):
        workflow_text = mac_aggregate.WORKFLOW.read_text(encoding="utf-8") + """
  unwired_gate:
    name: Unwired gate
    runs-on: ubuntu-24.04
    steps: []
"""
        with tempfile.TemporaryDirectory() as tmp:
            workflow = Path(tmp) / "mac-ci.yml"
            workflow.write_text(workflow_text, encoding="utf-8")
            failures, _ = aggregate(run_state(), workflow=workflow)
            self.assertIn("unwired_gate", failures["mac-workflow-needs"])
            self.assertIn("mac-unwired_gate", failures)

    def test_controls_carry_the_expected_failures(self):
        jobs = run_state(control="linux-platform")
        jobs["cross"] = {"result": "skipped"}
        jobs["mac"] = {"result": "failure", "outputs": {"platform": "failure"}}
        failures, _ = aggregate(jobs, control="linux-platform")
        self.assertEqual(set(failures), {"mac-platform"})
        jobs = run_state(control="unexplained-skip")
        jobs["cross"] = {"result": "skipped"}
        jobs["mac"] = {"result": "skipped"}
        failures, _ = aggregate(jobs, control="unexplained-skip")
        self.assertEqual(set(failures), {"mac-cross"})


if __name__ == "__main__":
    unittest.main()
