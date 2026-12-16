"""Verify Mac CI workflow Darwin input wiring and driver input staging."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import mac_native


class DriverInputsExportTest(unittest.TestCase):
    def test_export_driver_inputs_stages_mapped_srcs_and_darwin_decode_component(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "buck-out/place-packages").mkdir(parents=True)
            (root / "buck-out/place-packages/core.hpkg").write_text("pkg")
            (root / "buck-out/mapped.ir").write_text("ir")
            (root / ".buck2").mkdir(parents=True)
            (root / ".buck2/config-projections.json").write_text('{"ok":true}\n')
            (root / "buck-out/kit").mkdir(parents=True)
            (root / "buck-out/kit/manifest.json").write_text("{}\n")
            (root / "buck-out/libhirsel_data_decode_component.a").write_text("decode-darwin")
            runtime_outputs = {
                mac_native.LINK_KIT: "buck-out/kit",
                mac_native.DECODE_COMPONENT: "buck-out/libhirsel_data_decode_component.a",
            }
            for name in mac_native.DRIVER_RUNTIMES.values():
                out = f"buck-out/{name}.a"
                (root / out).write_text(name)
                runtime_outputs[f"root//:{name}[aarch64-apple-darwin]"] = out

            pkg_dest = root / "out-packages"
            rt_dest = root / "out-runtimes"
            with (patch.object(mac_native, "ROOT", root),
                  patch.object(mac_native, "discover_mapped_srcs",
                               return_value={"crates/hirsel-a/a.ir": "root//:a-package"}),
                  patch.object(mac_native, "buck_outputs", return_value={
                      "root//:place-starter-packages": "buck-out/place-packages",
                      "root//:a-package": "buck-out/mapped.ir",
                  }) as buck_pkg):
                mac_native.export_driver_inputs(pkg_dest, "packages")
            buck_pkg.assert_called_once_with("root//:place-starter-packages", "root//:a-package")
            self.assertEqual((pkg_dest / "place-packages/core.hpkg").read_text(), "pkg")
            self.assertEqual((pkg_dest / "mapped-srcs/crates/hirsel-a/a.ir").read_text(), "ir")
            self.assertEqual((pkg_dest / "mapped-srcs/.buck2/config-projections.json").read_text(), '{"ok":true}\n')

            with (patch.object(mac_native, "ROOT", root),
                  patch.object(mac_native, "buck_outputs", return_value=runtime_outputs) as buck_rt):
                mac_native.export_driver_inputs(rt_dest, "runtimes")
            self.assertIn(mac_native.DECODE_COMPONENT, buck_rt.call_args.args)
            self.assertEqual((rt_dest / "libhirsel_data_decode_component.a").read_text(), "decode-darwin")
            self.assertTrue((rt_dest / "kit/manifest.json").is_file())
            for name in mac_native.DRIVER_RUNTIMES.values():
                self.assertEqual((rt_dest / f"{name}.a").read_text(), name)


class MacCiWorkflowTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.workflow = (mac_native.ROOT / ".github/workflows/mac-ci.yml").read_text(encoding="utf-8")

    def _job_block(self, job):
        marker = f"\n  {job}:\n"
        self.assertIn(marker, self.workflow)
        return self.workflow.split(marker, 1)[1].split("\n\n  ", 1)[0]

    def _step_block(self, job_block, step_name):
        marker = f"      - name: {step_name}\n"
        self.assertIn(marker, job_block)
        return job_block.split(marker, 1)[1].split("\n      - ", 1)[0]

    def test_cross_and_mac_fast_wire_all_four_darwin_inputs_at_build_and_run(self):
        cross = self._job_block("cross")
        images_step = self._step_block(cross, "Cross-build the Mach-O law images")
        self.assertIn("NATIVE: ${{ needs.plan.outputs.native }}", images_step)
        self.assertIn('if [[ "$NATIVE" != true ]]; then options+=(--images-only); fi', images_step)
        stage_step = self._step_block(cross, "Stage native Mac Cargo fixtures, decode component, and supervisor")
        self.assertIn("needs.plan.outputs.native == 'true' && matrix.part == 'contained'", stage_step)
        self.assertIn('mac_native.py export-mapped-srcs "$RUNNER_TEMP/mac-native-inputs/mapped-srcs"', stage_step)
        self.assertIn("root//:hirsel-data-decode-component[aarch64-apple-darwin]", stage_step)
        self.assertIn("libhirsel_data_decode_component.a", stage_step)
        self.assertIn('mac_native.py export-supervisor "$RUNNER_TEMP/mac-native-inputs/supervisor"', stage_step)
        self.assertIn("name: linux-mac-native-inputs", cross)

        mac = self._job_block("mac")
        self.assertIn("name: linux-mac-native-inputs", mac)
        self.assertIn("path: ${{ runner.temp }}/mac-native-inputs", mac)
        digests = self._step_block(mac, "Verify Linux-image digests")
        self.assertIn("NATIVE: ${{ needs.plan.outputs.native }}", digests)
        self.assertIn('if [[ "$NATIVE" != true ]]; then options+=(--images-only); fi', digests)

        build = self._step_block(mac, "Build the host test binaries and independent C compiler fixture")
        for expected in (
            "LLVM_SYS_231_PREFIX: ${{ github.workspace }}/tools/buck2/toolchains/llvm-files",
            "HIRSEL_CORE_RT_ARCHIVE: ${{ runner.temp }}/mac-artifacts/libcore_cranelift_fixture.a",
            "HIRSEL_DATA_DECODE_COMPONENT: ${{ runner.temp }}/mac-native-inputs/libhirsel_data_decode_component.a",
            "HIRSEL_MAC_MAPPED_SRCS: ${{ runner.temp }}/mac-native-inputs/mapped-srcs",
            "HIRSEL_TEST_SUPERVISOR: ${{ runner.temp }}/mac-native-inputs/supervisor",
            'chmod 755 "$HIRSEL_TEST_SUPERVISOR/supervisor"',
            '--mapped-srcs "$HIRSEL_MAC_MAPPED_SRCS"',
            'mac_native.py build "$RUNNER_TEMP/native-tests.json"',
        ):
            self.assertIn(expected, build)

        laws = self._step_block(mac, "Run the native Darwin backend laws")
        for expected in (
            "HIRSEL_CORE_RT_ARCHIVE: ${{ runner.temp }}/mac-artifacts/libcore_cranelift_fixture.a",
            "HIRSEL_DATA_DECODE_COMPONENT: ${{ runner.temp }}/mac-native-inputs/libhirsel_data_decode_component.a",
            "HIRSEL_TEST_SUPERVISOR: ${{ runner.temp }}/mac-native-inputs/supervisor",
            '--supervisor "$HIRSEL_TEST_SUPERVISOR"',
            'tools/ci/mac_scrub.sh python3 tools/ci/mac_native.py run "$RUNNER_TEMP/native-tests.json"',
        ):
            self.assertIn(expected, laws)

        for guard in ("tools/ci/mac_assert.sh", "tools/ci/mac_keychain.sh", "tools/ci/mac_scrub.sh",
                      "git diff --exit-code"):
            self.assertIn(guard, mac)

    def test_driver_jobs_wire_all_four_darwin_inputs_and_preserve_guards(self):
        inputs_job = self._job_block("mac_driver_inputs")
        self.assertIn("part: [packages, runtimes]", inputs_job)
        self.assertIn('mac_native.py export-driver-inputs "$RUNNER_TEMP/driver-inputs"', inputs_job)
        self.assertIn("name: mac-driver-inputs-${{ matrix.part }}", inputs_job)
        self.assertIn("name: macos-release-runtimes", inputs_job)

        parts = self._job_block("mac_driver_parts")
        self.assertIn("needs: [plan, mac_driver_inputs]", parts)
        self.assertIn("pattern: mac-driver-inputs-*", parts)
        self.assertIn("path: ${{ runner.temp }}/driver-inputs", parts)
        build_part = self._step_block(parts, "Build one checked driver part")
        for expected in (
            "HIRSEL_CORE_RT_ARCHIVE: ${{ runner.temp }}/driver-inputs/hirsel-core-rt-archives.a",
            "HIRSEL_DATA_DECODE_COMPONENT: ${{ runner.temp }}/driver-inputs/libhirsel_data_decode_component.a",
            "HIRSEL_MAC_MAPPED_SRCS: ${{ runner.temp }}/driver-inputs/mapped-srcs",
            '--mapped-srcs "$HIRSEL_MAC_MAPPED_SRCS"',
            'mac_native.py build-driver-part "$RUNNER_TEMP/driver-part"',
        ):
            self.assertIn(expected, build_part)
        self.assertIn("tools/ci/mac_assert.sh", parts)

        build = self._job_block("mac_driver_build")
        bundle = self._step_block(build, "Verify the checked binaries and build the native helpers")
        self.assertIn("HIRSEL_CORE_RT_ARCHIVE: ${{ runner.temp }}/driver-inputs/hirsel-core-rt-archives.a", bundle)
        self.assertIn("HIRSEL_DATA_DECODE_COMPONENT: ${{ runner.temp }}/driver-inputs/libhirsel_data_decode_component.a", bundle)
        self.assertIn("tools/ci/mac_assert.sh", build)

        driver = self._job_block("mac_driver")
        run_step = self._step_block(driver, "Run each default driver case with the SDK environment scrubbed")
        for expected in (
            "HIRSEL_CORE_RT_ARCHIVE: ${{ runner.temp }}/driver-inputs/hirsel-core-rt-archives.a",
            "HIRSEL_DATA_DECODE_COMPONENT: ${{ runner.temp }}/driver-inputs/libhirsel_data_decode_component.a",
            "HIRSEL_TEST_SUPERVISOR: ${{ runner.temp }}/driver-binaries/supervisor",
            "tools/ci/mac_scrub.sh python3 tools/ci/mac_native.py run-driver",
        ):
            self.assertIn(expected, run_step)
        for guard in ("tools/ci/mac_assert.sh", "tools/ci/mac_keychain.sh", "git diff --exit-code"):
            self.assertIn(guard, driver)

    def test_workflow_preserves_dispatch_and_release_guards(self):
        for expected in (
            "workflow_dispatch:",
            "workflow_call:",
            "release_cut:",
            "source_commit:",
            "permissions:\n  contents: read",
            "python3 tools/ci/test_mac_aggregate.py",
            "python3 tools/ci/test_mac_native.py",
        ):
            self.assertIn(expected, self.workflow)


if __name__ == "__main__":
    unittest.main()
