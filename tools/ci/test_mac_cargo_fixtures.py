"""Unit tests for Mac Cargo mapped_srcs, decode component, and LLVM prefix staging."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import Mock, patch

import mac_native

sys.path.insert(0, str(mac_native.ROOT / "tools/buck2"))
import apple_action


def _fake_llvm_sdk(root):
    llvm, sdk = root / "llvm", root / "MacOSX.sdk"
    clang = llvm / "bin/clang"
    clang.parent.mkdir(parents=True)
    clang.touch()
    sdk.mkdir()
    return llvm, clang, sdk


class CargoFixturesTest(unittest.TestCase):
    def setUp(self):
        git = patch("mac_cargo_fixtures.source_commit", return_value="a" * 40)
        self.git = git.start()
        self.addCleanup(git.stop)

    def stage_codec(self, directory):
        archive = directory / mac_native.RELEASE_ZSTD
        archive.write_bytes(b"!<arch>\nrelease\n")
        archive.with_suffix(".json").write_text(json.dumps(mac_native.release_identity(directory, archive)))
        return archive

    def test_release_archive_checks_source_and_bytes_before_cargo(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            archive = self.stage_codec(root)
            self.assertEqual(mac_native.checked_release_archive(root, archive), archive.resolve())
            self.git.return_value = "b" * 40
            with self.assertRaisesRegex(SystemExit, "Stale"):
                mac_native.checked_release_archive(root, archive)
            self.git.return_value = "a" * 40
            archive.write_bytes(b"other")
            with self.assertRaisesRegex(SystemExit, "mismatched"):
                mac_native.checked_release_archive(root, archive)
            archive.unlink()
            with self.assertRaisesRegex(SystemExit, "Missing"):
                mac_native.checked_release_archive(root, archive)

    def test_discovers_evaluator_and_all_rust_rules_mapped_srcs(self):
        discovered = mac_native.discover_mapped_srcs()
        all_mapped = mac_native.discover_mapped_srcs(generated_only=False)
        self.assertEqual(discovered["crates/hirsel-core-eval/evaluator.ir"], "root//:eval-package")
        self.assertEqual(discovered["crates/hirsel-core-eval/evaluator.seal"], "root//:eval-package[seal]")
        self.assertEqual(discovered["crates/hirsel-core-eval/evaluator.verifier"], "root//:eval-package[verifier]")
        self.assertEqual(discovered["crates/hirsel-compiler-id/checker.digest"], "root//:compiler-identity[checker]")
        self.assertEqual(discovered["crates/hirsel-compiler-id/darwin-aarch64.digest"], "root//:compiler-identity[darwin-aarch64]")
        self.assertEqual(discovered["crates/hirsel-compiler-id/x86-closure.digest"], "root//:compiler-x86-closure")
        for rel_path, target in (
            ("crates/hirsel-compute/compute-descriptor.ir", "root//:compute-descriptor-package"),
            ("crates/hirsel-compute/compute-descriptor.digest", "root//:compute-descriptor-package[digest]"),
            ("crates/hirsel-core-driver/baseline-fma.o", "toolchains//:baseline-fma"),
            ("crates/hirsel-core-diag/catalogue.dat", "toolchains//:core-diag-catalogue"),
            ("crates/hirsel-cli-launcher/operator_wire.rs", "root//:operator-wire[source]"),
            ("crates/hirsel-cli/schema-sources.json", "root//:schema-sources"),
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
            decode_src = staged_dir / mac_native.DATA_DECODE_COMPONENT_REL
            decode_src.parent.mkdir(parents=True, exist_ok=True)
            decode_src.write_bytes(b"!<arch>\ndecode-component\n")
            proj = staged_dir / mac_native.CONFIG_PROJECTIONS
            proj.parent.mkdir(parents=True, exist_ok=True)
            proj.write_text('{"ok":true}\n')
            preexisting = checkout / "crates/hirsel-core-eval/evaluator.ir"
            preexisting.parent.mkdir(parents=True, exist_ok=True)
            preexisting.write_text("preexisting")

            release = self.stage_codec(staged_dir)
            stage_env = {}
            with mac_native.staged_cargo_fixtures(
                checkout, mapped_srcs_dir=staged_dir, rules_path=mac_native.RUST_RULES, env=stage_env,
            ) as active:
                self.assertEqual(active, discovered)
                self.assertEqual(stage_env[mac_native.RELEASE_ZSTD_ENV], str(release.resolve()))
                for rel_path in discovered:
                    self.assertEqual((checkout / rel_path).read_text(), f"payload:{rel_path}")
                staged_decode = checkout / mac_native.DATA_DECODE_COMPONENT_REL
                self.assertEqual(staged_decode.read_bytes(), b"!<arch>\ndecode-component\n")
                self.assertEqual(stage_env[mac_native.DATA_DECODE_COMPONENT_ENV], str(staged_decode.resolve()))
                self.assertEqual((checkout / mac_native.CONFIG_PROJECTIONS).read_text(), '{"ok":true}\n')

            self.assertNotIn(mac_native.DATA_DECODE_COMPONENT_ENV, stage_env)
            self.assertNotIn(mac_native.RELEASE_ZSTD_ENV, stage_env)
            self.assertTrue(preexisting.is_file())
            self.assertFalse((checkout / "crates/hirsel-core-eval/evaluator.seal").exists())
            self.assertFalse((checkout / "crates/hirsel-core-eval/evaluator.verifier").exists())
            self.assertFalse((checkout / mac_native.DATA_DECODE_COMPONENT_REL).exists())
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

            (staged_dir / omitted).write_text("data")
            with self.assertRaisesRegex(SystemExit, r"libhirsel_data_decode_component\.a"):
                with mac_native.staged_cargo_fixtures(
                    checkout, mapped_srcs_dir=staged_dir, rules_path=mac_native.RUST_RULES, env={},
                ):
                    pass
            self.assertFalse((checkout / "crates/hirsel-core-eval/evaluator.ir").exists())

            with self.assertRaisesRegex(SystemExit, r"HIRSEL_DATA_DECODE_COMPONENT"):
                with mac_native.staged_cargo_fixtures(
                    checkout, mapped_srcs_dir=staged_dir, rules_path=mac_native.RUST_RULES,
                    env={mac_native.DATA_DECODE_COMPONENT_ENV: str(root / "missing.a")},
                ):
                    pass

            explicit_decode = root / "explicit-decode.a"
            explicit_decode.write_bytes(b"!<arch>\nexplicit\n")
            self.stage_codec(staged_dir)
            override_env = {mac_native.DATA_DECODE_COMPONENT_ENV: str(explicit_decode)}
            with mac_native.staged_cargo_fixtures(
                checkout, mapped_srcs_dir=staged_dir, rules_path=mac_native.RUST_RULES, env=override_env,
            ):
                self.assertEqual(override_env[mac_native.DATA_DECODE_COMPONENT_ENV], str(explicit_decode))
                self.assertFalse((checkout / mac_native.DATA_DECODE_COMPONENT_REL).exists())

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
            decode_file = root / "buck-out/libhirsel_data_decode_component.a"
            decode_file.write_bytes(b"!<arch>\ncomponent\n")
            release = self.stage_codec(root / "buck-out")
            dest = root / "exported"
            with (patch.object(mac_native, "ROOT", root),
                  patch.object(mac_native, "buck_outputs", return_value={
                      mac_native.RELEASE_ZSTD_TARGET: release,
                      "root//:shared-package": "buck-out/shared.ir",
                      mac_native.DATA_DECODE_COMPONENT_TARGET: "buck-out/libhirsel_data_decode_component.a",
                  }) as buck):
                mac_native.export_mapped_srcs(dest, rules_path=rules)
            buck.assert_called_once_with("root//:shared-package", mac_native.DATA_DECODE_COMPONENT_TARGET, mac_native.RELEASE_ZSTD_TARGET)
            self.assertEqual(mac_native.checked_release_archive(root, dest / mac_native.RELEASE_ZSTD).read_bytes(), release.read_bytes())
            self.assertEqual((dest / "crates/hirsel-a/shared.ir").read_text(), "shared-ir-bytes")
            self.assertEqual((dest / "crates/hirsel-b/shared.ir").read_text(), "shared-ir-bytes")
            self.assertEqual((dest / mac_native.DATA_DECODE_COMPONENT_REL).read_bytes(), b"!<arch>\ncomponent\n")

    def test_export_driver_inputs_stages_decode_component_for_runtimes(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "buck-out/kit").mkdir(parents=True)
            (root / "buck-out/kit/manifest.json").write_text("{}")
            (root / "buck-out/decode.a").write_bytes(b"!<arch>\ndecode\n")
            (root / "buck-out/libhirsel_release_zstd.a").write_bytes(b"!<arch>\nrelease\n")
            runtime_outputs = {}
            for name in mac_native.DRIVER_RUNTIMES.values():
                archive = root / f"buck-out/{name}.a"
                archive.write_text(name)
                runtime_outputs[f"root//:{name}[aarch64-apple-darwin]"] = f"buck-out/{name}.a"

            rt_dest = root / "driver-runtimes"
            release_dest = root / "release-runtimes"
            product = Mock()
            product.runtime_slots.return_value = {"slot": {"buck_suffix": "-slot"}}
            with (patch.object(mac_native, "ROOT", root),
                  patch.dict(sys.modules, product=product),
                  patch.object(sys, "path", sys.path.copy()),
                  patch.object(mac_native, "buck_outputs", return_value={
                      mac_native.LINK_KIT: "buck-out/kit",
                      mac_native.DECODE_COMPONENT: "buck-out/decode.a",
                      "root//:hirsel-release-zstd-component[aarch64-apple-darwin]": "buck-out/libhirsel_release_zstd.a",
                      "root//:hirsel-core-rt-slot-archives[aarch64-apple-darwin]": "buck-out/decode.a",
                      **runtime_outputs,
                  }) as buck):
                mac_native.export_driver_inputs(rt_dest, "runtimes", release_dest)
            for directory in (rt_dest, release_dest):
                checked = mac_native.checked_release_archive(root, directory / mac_native.RELEASE_ZSTD)
                self.assertEqual(checked.read_bytes(), b"!<arch>\nrelease\n")
            self.assertEqual((release_dest / "slot.a").read_bytes(), b"!<arch>\ndecode\n")
            self.assertIn(mac_native.DECODE_COMPONENT, buck.call_args.args)
            self.assertEqual((rt_dest / "libhirsel_data_decode_component.a").read_bytes(), b"!<arch>\ndecode\n")

    def test_cargo_builds_export_pinned_llvm_prefix_and_decode_component_when_unset(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            llvm, clang, sdk = _fake_llvm_sdk(root)
            decode_path = root / mac_native.DATA_DECODE_COMPONENT_REL
            decode_path.parent.mkdir(parents=True)
            decode_path.write_bytes(b"!<arch>\ndecode\n")

            @contextmanager
            def fake_cargo_home(env=None):
                clean = {k: v for k, v in (os.environ if env is None else env).items()
                         if k not in ("LLVM_SYS_231_PREFIX", mac_native.DATA_DECODE_COMPONENT_ENV)}
                clean.update(CARGO_HOME="/tmp/patched-cargo", SDKROOT=str(sdk))
                yield clean

            @contextmanager
            def fake_fixtures(*_args, env=None, **_kwargs):
                env[mac_native.DATA_DECODE_COMPONENT_ENV] = str(decode_path.resolve())
                yield {}

            manifest = root / "native-tests.json"
            with (patch.object(mac_native, "PINNED_LLVM_PREFIX", llvm),
                  patch.object(mac_native, "patched_cargo_home", side_effect=fake_cargo_home),
                  patch.object(mac_native, "staged_cargo_fixtures", side_effect=fake_fixtures),
                  patch.object(mac_native, "cargo_executable", side_effect=["launcher", "runtime"]) as cargo):
                mac_native.build(manifest, mac_native.FAST_SUITES)
            for call in cargo.call_args_list:
                self.assertEqual(call.args[1]["LLVM_SYS_231_PREFIX"], str(llvm.absolute()))
                self.assertEqual(call.args[1][mac_native.DATA_DECODE_COMPONENT_ENV], str(decode_path.resolve()))
            runtime_env = cargo.call_args_list[1].args[1]
            self.assertEqual(runtime_env["CC"], str(clang.absolute()))
            self.assertEqual(runtime_env["SDKROOT"], str(sdk))
            self.assertIn("-Zsanitizer=address", runtime_env["RUSTFLAGS"])

            part_dest = root / "part-unit"
            seen_envs = []

            def fake_driver_outputs(part, env):
                seen_envs.append((part, dict(env)))
                out = root / "fake-bin"
                out.write_text("bin")
                return {name: out for name in mac_native.DRIVER_PARTS[part]}

            with (patch.object(mac_native, "PINNED_LLVM_PREFIX", llvm),
                  patch.object(mac_native, "patched_cargo_home", side_effect=fake_cargo_home),
                  patch.object(mac_native, "staged_cargo_fixtures", side_effect=fake_fixtures),
                  patch.object(mac_native, "driver_cargo_outputs", side_effect=fake_driver_outputs)):
                mac_native.build_driver_part(part_dest, "unit")
            self.assertEqual(len(seen_envs), 1)
            self.assertEqual(seen_envs[0][1]["LLVM_SYS_231_PREFIX"], str(llvm.absolute()))
            self.assertEqual(seen_envs[0][1][mac_native.DATA_DECODE_COMPONENT_ENV], str(decode_path.resolve()))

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

    def test_apple_action_stages_mapped_srcs_in_isolated_workspace_without_mutating_repo(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            repo = root / "repo"
            (repo / "crates/hirsel-core-eval/src").mkdir(parents=True)
            (repo / "crates/hirsel-core-eval/src/sealed.rs").write_text("const X: &[u8] = include_bytes!(\"../evaluator.ir\");\n")
            (repo / "crates/hirsel-core-eval/evaluator.ir").write_text("stale-repo-bytes")
            (repo / "crates/hirsel-cli/src/app_bundle").mkdir(parents=True)
            (repo / "crates/hirsel-cli/src/app_bundle/mod.rs").write_text("mod app_bundle;\n")
            (repo / "crates/hirsel-other/src").mkdir(parents=True)
            (repo / "crates/hirsel-other/src/lib.rs").write_text("pub fn ok() {}\n")
            (repo / "buck-out/v2/art").mkdir(parents=True)
            (repo / ".git").mkdir()
            (repo / "Cargo.toml").write_text("[workspace]\n")

            art_eval = repo / "buck-out/v2/art/evaluator.ir"
            art_eval.write_text("buck-eval-ir")
            art_seal = repo / "buck-out/v2/art/evaluator.seal"
            art_seal.write_text("buck-eval-seal")
            art_app = repo / "buck-out/v2/art/app-image.ir"
            art_app.write_text("buck-app-ir")

            workspace = root / "isolated-workspace"
            apple_action.stage_workspace(
                repo,
                workspace,
                {
                    "crates/hirsel-core-eval/evaluator.ir": "buck-out/v2/art/evaluator.ir",
                    "crates/hirsel-core-eval/evaluator.seal": str(art_seal),
                    "crates/hirsel-cli/app-image.ir": "buck-out/v2/art/app-image.ir",
                },
            )

            self.assertFalse((workspace / "buck-out").exists())
            self.assertFalse((workspace / ".git").exists())
            self.assertTrue((workspace / "crates/hirsel-core-eval/src").is_dir())
            self.assertFalse((workspace / "crates/hirsel-core-eval/src").is_symlink())
            self.assertFalse((workspace / "crates/hirsel-cli/src/app_bundle").is_symlink())
            self.assertTrue((workspace / "crates/hirsel-other").is_symlink())

            # Relative `..` traversal from nested source dirs must stay inside workspace.
            self.assertEqual(
                (workspace / "crates/hirsel-core-eval/src/../evaluator.ir").read_text(),
                "buck-eval-ir",
            )
            self.assertEqual(
                (workspace / "crates/hirsel-core-eval/src/../evaluator.seal").read_text(),
                "buck-eval-seal",
            )
            self.assertEqual(
                (workspace / "crates/hirsel-cli/src/app_bundle/../../app-image.ir").read_text(),
                "buck-app-ir",
            )
            # Real repo tree must not be mutated.
            self.assertEqual((repo / "crates/hirsel-core-eval/evaluator.ir").read_text(), "stale-repo-bytes")
            self.assertFalse((repo / "crates/hirsel-core-eval/evaluator.seal").exists())
            self.assertFalse((repo / "crates/hirsel-cli/app-image.ir").exists())

            with self.assertRaises(ValueError):
                apple_action.stage_workspace(repo, root / "bad1", {"../escape.ir": str(art_eval)})
            with self.assertRaises(FileNotFoundError):
                apple_action.stage_workspace(repo, root / "bad2", {"crates/x/a.ir": str(root / "missing.ir")})

    def test_apple_action_check_runs_cargo_in_staged_workspace_and_uses_rust_rules_single_source(self):
        apple_bzl = (mac_native.ROOT / "tools/buck2/apple_check.bzl").read_text(encoding="utf-8")
        self.assertIn('load("//tools/buck2:rust_rules.bzl", "GENERATED_MAPPED_SRCS")', apple_bzl)
        self.assertIn("mapped_srcs = GENERATED_MAPPED_SRCS", apple_bzl)

        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            repo = root / "repo"
            (repo / "crates/hirsel-core-eval/src").mkdir(parents=True)
            (repo / "crates/hirsel-core-eval/src/sealed.rs").write_text("")
            art = root / "evaluator.ir"
            art.write_text("sealed-bytes")
            manifest = root / "mapped-srcs.json"
            manifest.write_text(json.dumps({"crates/hirsel-core-eval/evaluator.ir": str(art)}))
            out = root / "checked"
            seen = {}

            def fake_run(cmd, cwd=None, env=None):
                seen["cmd"] = cmd
                seen["cwd"] = Path(cwd)
                seen["eval_ir"] = (Path(cwd) / "crates/hirsel-core-eval/src/../evaluator.ir").read_text()
                seen["env"] = env
                return type("Result", (), {"returncode": 0})()

            old_cwd = Path.cwd()
            os.chdir(repo)
            try:
                with patch.object(apple_action.subprocess, "run", side_effect=fake_run):
                    rc = apple_action.check(
                        out, root / "cargo", root / "sysroot", root / "clang", root / "registry",
                        manifest, "aarch64-apple-darwin", "--workspace",
                    )
            finally:
                os.chdir(old_cwd)

            self.assertEqual(rc, 0)
            self.assertEqual(out.read_text(), "aarch64-apple-darwin\n")
            self.assertNotEqual(seen["cwd"], repo)
            self.assertEqual(seen["eval_ir"], "sealed-bytes")
            self.assertEqual(seen["env"]["HIRSEL_METADATA_CHECK"], "1")
            self.assertFalse((repo / "crates/hirsel-core-eval/evaluator.ir").exists())


if __name__ == "__main__":
    unittest.main()
