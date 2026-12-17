"""Verify Mac CI workflow Darwin input wiring and driver input staging."""

from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import yaml

import mac_native


def _simulate_upload_artifact(src_dir: Path, dst_dir: Path, *, include_hidden_files: bool = False):
    """Mirror actions/upload-artifact@v4 default hidden-file filtering."""
    dst_dir.mkdir(parents=True, exist_ok=True)
    for path in sorted(src_dir.rglob("*")):
        rel = path.relative_to(src_dir)
        if not include_hidden_files and any(part.startswith(".") for part in rel.parts):
            continue
        target = dst_dir / rel
        if path.is_dir():
            target.mkdir(parents=True, exist_ok=True)
        else:
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)


def _find_upload_step(job: dict, artifact_name: str) -> dict:
    for step in job.get("steps", []):
        uses = step.get("uses", "")
        if uses.startswith("actions/upload-artifact@") and step.get("with", {}).get("name") == artifact_name:
            return step
    raise AssertionError(f"Missing actions/upload-artifact step for {artifact_name!r}")


def _find_named_step(job: dict, step_name: str) -> dict:
    for step in job.get("steps", []):
        if step.get("name") == step_name:
            return step
    raise AssertionError(f"Missing step {step_name!r}")


def _include_hidden_enabled(upload_step: dict) -> bool:
    raw = upload_step.get("with", {}).get("include-hidden-files", False)
    if isinstance(raw, bool):
        return raw
    return str(raw).strip().lower() == "true"


def _extract_tar_and_cleanup_lines(run_script: str, tar_name: str) -> str:
    """Extract the exact tar/mkdir/rm lines touching mapped-srcs or HIRSEL_MAC_MAPPED_SRCS."""
    lines = []
    for line in run_script.splitlines():
        stripped = line.strip()
        if any(tok in stripped for tok in (tar_name, "mapped-srcs", "$HIRSEL_MAC_MAPPED_SRCS")):
            if stripped.startswith(("if ", "fi", "options+=", "python3 ", "--mapped-srcs")):
                continue
            lines.append(stripped)
    return "\n".join(lines)


def _assert_mapped_srcs_transport(
    workflow_data: dict,
    *,
    producer_job: str,
    producer_step: str,
    artifact_name: str,
    consumer_job: str,
    consumer_step: str,
    artifact_subdir: str,
    stage_subdir: str,
):
    """Verify a mapped_srcs upload/download pair preserves .buck2/config-projections.json."""
    jobs = workflow_data["jobs"]
    prod_step = _find_named_step(jobs[producer_job], producer_step)
    upload_step = _find_upload_step(jobs[producer_job], artifact_name)
    cons_step = _find_named_step(jobs[consumer_job], consumer_step)

    include_hidden = _include_hidden_enabled(upload_step)
    prod_run = prod_step["run"]
    cons_run = cons_step["run"]
    uses_tar = "mapped-srcs.tar" in prod_run and "mapped-srcs.tar" in cons_run

    if not uses_tar and not include_hidden:
        raise AssertionError(
            f"{producer_job}/{artifact_name} uploads raw mapped-srcs via actions/upload-artifact@v4 "
            "without include-hidden-files: true or mapped-srcs.tar wrapping; "
            ".buck2/config-projections.json would be silently dropped"
        )

    with tempfile.TemporaryDirectory() as scratch:
        linux_temp = Path(scratch) / "linux-temp"
        mac_temp = Path(scratch) / "mac-temp"
        linux_artifact = linux_temp / artifact_subdir
        linux_stage = linux_temp / stage_subdir
        mac_artifact = mac_temp / artifact_subdir
        mac_mapped = mac_artifact / "mapped-srcs"

        linux_artifact.mkdir(parents=True, exist_ok=True)
        (linux_stage / "crates/hirsel-a").mkdir(parents=True, exist_ok=True)
        (linux_stage / "crates/hirsel-a/a.ir").write_text("ir-payload\n", encoding="utf-8")
        (linux_stage / ".buck2").mkdir(parents=True, exist_ok=True)
        (linux_stage / ".buck2/config-projections.json").write_text('{"ok":true}\n', encoding="utf-8")
        # Unrelated hidden file in the broader artifact dir must not leak when using default upload-artifact@v4.
        (linux_artifact / ".unrelated-hidden").write_text("do-not-leak\n", encoding="utf-8")

        if uses_tar:
            pack_cmd = _extract_tar_and_cleanup_lines(prod_run, "mapped-srcs.tar")
            if "tar -cf" not in pack_cmd:
                raise AssertionError(f"{producer_job}/{producer_step} does not create mapped-srcs.tar")
            subprocess.run(
                ["bash", "-euo", "pipefail", "-c", pack_cmd],
                check=True,
                env={"PATH": "/usr/bin:/bin", "RUNNER_TEMP": str(linux_temp)},
            )
            if (linux_artifact / "mapped-srcs").exists():
                raise AssertionError(f"{producer_job} left raw mapped-srcs directory in {artifact_subdir}")

        _simulate_upload_artifact(linux_artifact, mac_artifact, include_hidden_files=include_hidden)

        if uses_tar:
            unpack_cmd = _extract_tar_and_cleanup_lines(cons_run, "mapped-srcs.tar")
            if "tar -xf" not in unpack_cmd:
                raise AssertionError(f"{consumer_job}/{consumer_step} does not unpack mapped-srcs.tar")
            subprocess.run(
                ["bash", "-euo", "pipefail", "-c", unpack_cmd],
                check=True,
                env={
                    "PATH": "/usr/bin:/bin",
                    "RUNNER_TEMP": str(mac_temp),
                    "HIRSEL_MAC_MAPPED_SRCS": str(mac_mapped),
                },
            )

        regular = mac_mapped / "crates/hirsel-a/a.ir"
        projections = mac_mapped / ".buck2/config-projections.json"
        if not regular.is_file() or regular.read_text(encoding="utf-8") != "ir-payload\n":
            raise AssertionError(f"Regular mapped_srcs file missing after {artifact_name} transfer")
        if not projections.is_file() or projections.read_text(encoding="utf-8") != '{"ok":true}\n':
            raise AssertionError(f".buck2/config-projections.json missing after {artifact_name} transfer")
        if not include_hidden and (mac_artifact / ".unrelated-hidden").exists():
            raise AssertionError(f"Unrelated hidden file leaked through {artifact_name}")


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
            (root / "buck-out/libhirsel_release_zstd.a").write_text("codec-darwin")
            runtime_outputs = {
                mac_native.RELEASE_ZSTD_TARGET: "buck-out/libhirsel_release_zstd.a",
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
                  patch("mac_cargo_fixtures.source_commit", return_value="a" * 40),
                  patch.object(mac_native, "buck_outputs", return_value=runtime_outputs) as buck_rt):
                mac_native.export_driver_inputs(rt_dest, "runtimes")
                codec = mac_native.checked_release_archive(root, rt_dest / mac_native.RELEASE_ZSTD)
                self.assertEqual(codec.read_text(), "codec-darwin")
            self.assertIn(mac_native.RELEASE_ZSTD_TARGET, buck_rt.call_args.args)
            self.assertIn(mac_native.DECODE_COMPONENT, buck_rt.call_args.args)
            self.assertEqual((rt_dest / "libhirsel_data_decode_component.a").read_text(), "decode-darwin")
            self.assertTrue((rt_dest / "kit/manifest.json").is_file())
            for name in mac_native.DRIVER_RUNTIMES.values():
                self.assertEqual((rt_dest / f"{name}.a").read_text(), name)


class MacCiWorkflowTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.workflow = (mac_native.ROOT / ".github/workflows/mac-ci.yml").read_text(encoding="utf-8")
        cls.workflow_data = yaml.safe_load(cls.workflow)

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
        self.assertIn('mac_native.py export-mapped-srcs "$RUNNER_TEMP/mac-native-mapped-srcs"', stage_step)
        self.assertIn(
            'tar -cf "$RUNNER_TEMP/mac-native-inputs/mapped-srcs.tar" -C "$RUNNER_TEMP/mac-native-mapped-srcs" .',
            stage_step,
        )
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
            'tar -xf "$RUNNER_TEMP/mac-native-inputs/mapped-srcs.tar" -C "$HIRSEL_MAC_MAPPED_SRCS"',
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
        self.assertIn(
            'tar -cf "$RUNNER_TEMP/driver-inputs/mapped-srcs.tar" -C "$RUNNER_TEMP/driver-inputs/mapped-srcs" .',
            inputs_job,
        )
        self.assertIn('rm -rf "$RUNNER_TEMP/driver-inputs/mapped-srcs"', inputs_job)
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
            'tar -xf "$RUNNER_TEMP/driver-inputs/mapped-srcs.tar" -C "$HIRSEL_MAC_MAPPED_SRCS"',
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
            "python3 tools/ci/test_mac_cargo_fixtures.py",
            "python3 tools/ci/test_mac_workflow.py",
        ):
            self.assertIn(expected, self.workflow)

    def test_hidden_config_projections_survive_artifact_transport_for_both_callers(self):
        # Caller 1: fast/release via linux-mac-native-inputs (cross -> mac)
        cross_upload = _find_upload_step(self.workflow_data["jobs"]["cross"], "linux-mac-native-inputs")
        self.assertFalse(_include_hidden_enabled(cross_upload))
        _assert_mapped_srcs_transport(
            self.workflow_data,
            producer_job="cross",
            producer_step="Stage native Mac Cargo fixtures, decode component, and supervisor",
            artifact_name="linux-mac-native-inputs",
            consumer_job="mac",
            consumer_step="Build the host test binaries and independent C compiler fixture",
            artifact_subdir="mac-native-inputs",
            stage_subdir="mac-native-mapped-srcs",
        )

        # Caller 2: driver/release via mac-driver-inputs-* (mac_driver_inputs -> mac_driver_parts)
        driver_upload = _find_upload_step(
            self.workflow_data["jobs"]["mac_driver_inputs"], "mac-driver-inputs-${{ matrix.part }}"
        )
        self.assertFalse(_include_hidden_enabled(driver_upload))
        _assert_mapped_srcs_transport(
            self.workflow_data,
            producer_job="mac_driver_inputs",
            producer_step="Export the Darwin link kit and driver runtime archives",
            artifact_name="mac-driver-inputs-${{ matrix.part }}",
            consumer_job="mac_driver_parts",
            consumer_step="Build one checked driver part",
            artifact_subdir="driver-inputs",
            stage_subdir="driver-inputs/mapped-srcs",
        )

    def test_raw_mapped_srcs_upload_without_hidden_or_tar_is_rejected(self):
        # Confirm actions/upload-artifact@v4 default drops .buck2/config-projections.json on a raw directory.
        with tempfile.TemporaryDirectory() as scratch:
            src = Path(scratch) / "src"
            dst = Path(scratch) / "dst"
            (src / "mapped-srcs/crates/hirsel-a").mkdir(parents=True)
            (src / "mapped-srcs/crates/hirsel-a/a.ir").write_text("ir\n", encoding="utf-8")
            (src / "mapped-srcs/.buck2").mkdir(parents=True)
            (src / "mapped-srcs/.buck2/config-projections.json").write_text('{"ok":true}\n', encoding="utf-8")
            _simulate_upload_artifact(src, dst, include_hidden_files=False)
            self.assertTrue((dst / "mapped-srcs/crates/hirsel-a/a.ir").is_file())
            self.assertFalse((dst / "mapped-srcs/.buck2/config-projections.json").exists())

        broken_workflow = {
            "jobs": {
                "cross": {
                    "steps": [
                        {
                            "name": "Stage native Mac Cargo fixtures, decode component, and supervisor",
                            "run": 'python3 tools/ci/mac_native.py export-mapped-srcs "$RUNNER_TEMP/mac-native-inputs/mapped-srcs"\n',
                        },
                        {
                            "uses": "actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02",
                            "with": {
                                "name": "linux-mac-native-inputs",
                                "path": "${{ runner.temp }}/mac-native-inputs",
                            },
                        },
                    ]
                },
                "mac": {
                    "steps": [
                        {
                            "name": "Build the host test binaries and independent C compiler fixture",
                            "run": 'python3 tools/ci/mac_native.py build "$RUNNER_TEMP/native-tests.json" --mapped-srcs "$HIRSEL_MAC_MAPPED_SRCS"\n',
                        }
                    ]
                },
            }
        }
        with self.assertRaisesRegex(AssertionError, r"without include-hidden-files: true or mapped-srcs\.tar"):
            _assert_mapped_srcs_transport(
                broken_workflow,
                producer_job="cross",
                producer_step="Stage native Mac Cargo fixtures, decode component, and supervisor",
                artifact_name="linux-mac-native-inputs",
                consumer_job="mac",
                consumer_step="Build the host test binaries and independent C compiler fixture",
                artifact_subdir="mac-native-inputs",
                stage_subdir="mac-native-inputs/mapped-srcs",
            )


class DarwinAntiRotWorkflowTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.workflow_path = mac_native.ROOT / ".github/workflows/darwin-antirot.yml"
        cls.workflow_data = yaml.safe_load(cls.workflow_path.read_text(encoding="utf-8"))

    def test_corpus_extracts_runtime_from_v2_env_json_envelope(self):
        step = _find_named_step(self.workflow_data["jobs"]["corpus"], "Cross-link and check Mach-O structure")
        runtime_lines = [line.strip() for line in step["run"].splitlines() if line.strip().startswith("runtime=$(")]
        self.assertEqual(len(runtime_lines), 1, f"Expected one runtime=$(...) line, got {runtime_lines!r}")
        expected_runtime = "/tmp/darwin-corpus/runtime/aarch64-apple-darwin/libhirsel_core_rt.a"
        with tempfile.TemporaryDirectory() as scratch:
            prefix = Path(scratch) / "darwin-corpus"
            prefix.mkdir()
            fake_hirsel = prefix / "hirsel"
            fake_hirsel.write_text(
                "#!/usr/bin/env bash\n"
                "set -euo pipefail\n"
                'if [[ "$*" != "env --target aarch64-apple-darwin --json" ]]; then exit 2; fi\n'
                f'printf \'{{"v":2,"command":"env","result":{{"runtime":"{expected_runtime}"}}}}\\n\'\n',
                encoding="utf-8",
            )
            fake_hirsel.chmod(0o755)
            probe = subprocess.run(
                ["bash", "-euo", "pipefail", "-c", f'{runtime_lines[0]}\nprintf "%s" "$runtime"'],
                check=True,
                capture_output=True,
                text=True,
                env={"PATH": "/usr/bin:/bin", "prefix": str(prefix)},
            )
        self.assertEqual(probe.stdout, expected_runtime)


if __name__ == "__main__":
    unittest.main()
