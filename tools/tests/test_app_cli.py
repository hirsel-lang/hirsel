#!/usr/bin/env python3
"""Check migrated App consumers and enforce the public CLI cutover."""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
for rel in ("tools", "core/tools", "tools/tests", "bench/cross-place"):
    entry = str(ROOT / rel)
    if entry not in sys.path:
        sys.path.insert(0, entry)

import app_acceptance_fixtures as fx  # noqa: E402
import cross_place_bench  # noqa: E402
import deploy_e2e_golden_manifest as golden  # noqa: E402
import operator_fixture  # noqa: E402
from scratch_xdg import scratch_xdg  # noqa: E402
import sdk_recovery  # noqa: E402

APP_CONSTRUCTORS = {
    "app.program",
    "app.place",
    "app.template",
    "app.entry",
    "app.default",
    "app.host",
    "app.local",
    "app.job",
    "app.assets",
    "app.bundle",
    "app.optional",
    "app.require",
    "app.endpoint",
    "app.expose",
    "app.argument",
    "app.sdk",
    "app.workdir",
    "app.tool",
    "app.pinned",
    "app.published",
    "app.class",
    "app.place_assets",
    "app.private_env",
    "app.template_sdk",
    "app.sdk_protocol",
    "app.placement",
    "app.limits",
    "app.retention",
    "app.policy",
    "app.readiness",
    "app.group",
    "app.new",
    "http.site",
    "http.site_path",
    "http.publish",
    "http.private_path",
    "stream.publish",
    "turn.site",
    "turn.publish",
}

CALL_RE = re.compile(r"\b((?:app|http|turn|stream)\.[a-z_]+)\s*\(")
STRING_RE = re.compile(r'"(?:[^"\\]|\\.)*"')


def assert_valid_app_source(case: unittest.TestCase, source: str, label: str) -> None:
    """Assert `source` uses only known `app`/`http`/`turn` constructors."""
    case.assertIn("pub fn compose() -> app.App {", source, label)
    case.assertIn("app.new(", source, label)
    stripped = STRING_RE.sub('""', source)
    calls = set(CALL_RE.findall(stripped))
    unknown = sorted(calls - APP_CONSTRUCTORS)
    case.assertEqual(unknown, [], f"{label} used unknown App constructors: {unknown}")


def discover_hirsel_binary() -> Path | None:
    explicit = os.environ.get("HIRSEL_CLI_BIN")
    if explicit:
        candidate = Path(explicit).resolve()
        return candidate if candidate.is_file() else None
    bundle = os.environ.get("HIRSEL_TOOLCHAIN_BUNDLE")
    if bundle:
        candidate = (Path(bundle) / "hirsel").resolve()
        return candidate if candidate.is_file() else None
    return None


class AppConsumersTests(unittest.TestCase):
    def test_cross_place_bench_stages_an_app(self):
        with tempfile.TemporaryDirectory() as tmp:
            app_file = cross_place_bench.stage_app(Path(tmp) / "app", laws=True)
            source = app_file.read_text(encoding="utf-8")
            assert_valid_app_source(self, source, "cross_place_bench")
            self.assertIn('app.place("caller", "caller")', source)
            self.assertIn('app.template("callee", "callee")', source)
            self.assertIn('app.class(caller, "near", app.pinned(callee), app.ClassPolicy(children: 1u64, memory: 2147483648u64, retire: app.Keep, room: app.Packed, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))', source)
            self.assertIn('app.class(caller, "apart", app.pinned(callee), app.ClassPolicy(children: 1u64, memory: 2147483648u64, retire: app.Keep, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))', source)
            self.assertTrue((app_file.parent / "caller/hirsel.hcfg").is_file())
            self.assertTrue((app_file.parent / "callee/hirsel.hcfg").is_file())

    def test_golden_manifest_stages_pinned_published_fork_and_origin_variants(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            pinned = golden.stage_golden_app(base / "pinned", allow_fork=True, item_origin="*.apps.golden.test")
            pinned_src = pinned.read_text(encoding="utf-8")
            assert_valid_app_source(self, pinned_src, "golden_pinned")
            self.assertIn('app.class(hub, "items", app.pinned(item_worker), app.ClassPolicy(children: 4u64, memory: 268435456u64, retire: app.Keep, room: app.Process, fork: true, origin: Some(app.Suffix("*.apps.golden.test")), asset_bytes: 0, net_allowances: None, delegation: None))', pinned_src)
            self.assertIn('http.site("*.apps.golden.test", hub)', pinned_src)
            self.assertNotIn("app.policy(", pinned_src)
            self.assertIn("rights: [app.Ensure, app.List]", pinned_src)
            args = golden.golden_deploy_args("aa" * 32, "bb" * 32, "cc" * 32, "dd" * 32)
            self.assertIn(f"hub={'aa' * 32}", args)
            self.assertIn(f"sidecar={'bb' * 32}", args)
            self.assertIn(f"item_worker={'cc' * 32}", args)
            self.assertIn(f"session_worker={'dd' * 32}", args)

            published = golden.stage_golden_app(
                base / "published",
                include_sidecar=False,
                published_items=True,
                extra_item_dependencies=('("approved_0", Published(package: "fixture.test/approved", major: 1, root: "sha256:' + "11" * 32 + '", locator: Store, authority: [])),',),
            )
            pub_src = published.read_text(encoding="utf-8")
            assert_valid_app_source(self, pub_src, "golden_published")
            self.assertIn('app.published(item_worker, 4u64)', pub_src)
            self.assertNotIn("sidecar", pub_src)
            pub_args = golden.golden_deploy_args("aa" * 32, include_sidecar=False, published_items=True)
            self.assertIn(f"hub={'aa' * 32}", pub_args)
            self.assertFalse(any(a.startswith("item_worker=") for a in pub_args))

    def test_operator_fixture_and_sdk_recovery_emit_apps(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            standalone = base / "standalone"
            args = operator_fixture.deploy_fixture(standalone, "solo", "127.0.0.1:9000", tenant="t1")
            self.assertIn("deploy.tenant=t1", args)
            self.assertFalse((standalone / "app.hirsel").exists())
            self.assertNotIn("Deploy(", (standalone / "hirsel.hcfg").read_text(encoding="utf-8"))

            fronted = base / "fronted"
            operator_fixture.deploy_fixture(
                fronted, "web", "127.0.0.1:9001", recording=True, front='http.publish(http.site("web.test", root))',
            )
            front_src = (fronted / "app.hirsel").read_text(encoding="utf-8")
            assert_valid_app_source(self, front_src, "operator_fixture_fronted")
            self.assertIn("app.retention(root, 2592000u64)", front_src)
            self.assertIn('http.site("web.test", root)', front_src)

            plan_src = operator_fixture.render_app_plan()
            assert_valid_app_source(self, plan_src, "operator_fixture_app_plan")
            self.assertIn("app.readiness(control, media, app.Healthy)", plan_src)
            self.assertIn('turn.site("turn.example.org", media, 14400u64)', plan_src)

            sdk_src = sdk_recovery.render_dev_reload_app()
            assert_valid_app_source(self, sdk_src, "sdk_recovery")
            self.assertIn("app.local(board)", sdk_src)
            self.assertIn('app.sdk(board, "ts", "sdk/board")', sdk_src)


class CrossPlaceCompilerStoreLaw(unittest.TestCase):
    def test_a_moved_kit_deploys_from_sources_its_own_compiler_cache_checked(self):
        """Bug: a deployment assembled the recipes its kit had published under another
        machine's store key, so creating the `apart` class was refused with an untrusted
        core work cursor."""
        bundle = Path(os.environ["HIRSEL_TOOLCHAIN_BUNDLE"]).resolve()
        with tempfile.TemporaryDirectory(dir="/var/tmp") as tmp:
            base = Path(tmp)

            def private(name):
                env = {key: value for key, value in os.environ.items() if key != "HIRSEL_CACHE_DIR"}
                return env | {"HIRSEL_JOBS": "2", "HIRSEL_MEMORY_LIMIT": "2G"} | scratch_xdg(
                    base / name / "cache", base / name / "state")

            kit = base / "kit"
            with mock.patch.dict(os.environ, private("producer"), clear=True):
                cross_place_bench.prepare(bundle, kit)
            with cross_place_bench.deployment(kit, base / "local", private("consumer"), base):
                pass

            publish = cross_place_bench.publish

            def elsewhere(hirsel, work, env, **options):
                return publish(hirsel, work, private("foreign"), **options)

            with mock.patch.object(cross_place_bench, "publish", elsewhere):
                with self.assertRaisesRegex(ValueError, "untrusted core work cursor"):
                    with cross_place_bench.deployment(kit, base / "foreign", private("other"), base):
                        pass


class LockToolchainClosureLaw(unittest.TestCase):
    def test_offline_lock_is_the_lock_frozen_check_accepts(self):
        """Bug: native `lock` wrote a toolchain binding as an edgeless row without its closure,
        so `check --frozen` from the same toolchain called the lock it had just written stale."""
        hirsel = discover_hirsel_binary()
        if hirsel is None:
            raise RuntimeError("set HIRSEL_CLI_BIN or HIRSEL_TOOLCHAIN_BUNDLE to run real CLI checks")
        with tempfile.TemporaryDirectory() as tmp:
            workspace = Path(tmp)
            app = workspace / "app"
            app.mkdir()
            (workspace / "store").mkdir()
            (workspace / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["app"])\n')
            (app / "hirsel.hcfg").write_text(
                'pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, '
                'sources: [("main.hirsel", "main")], dependencies: ['
                '("std", Toolchain(package: "std", major: 1, authority: [])), '
                '("runner", Toolchain(package: "runner", major: 1, authority: []))])\n'
            )
            (app / "main.hirsel").write_text("pub fn answer() -> u64 { 42 }\n")
            env = dict(os.environ, HOME=str(workspace), XDG_CONFIG_HOME=str(workspace / "config"),
                       XDG_CACHE_HOME=str(workspace / "cache"))

            def run(*args: str) -> subprocess.CompletedProcess[str]:
                return subprocess.run([str(hirsel), *args, "--package-store", workspace / "store"], cwd=workspace, env=env,
                                      capture_output=True, text=True, timeout=120)

            locked = run("lock", ".", "--offline")
            self.assertEqual(locked.returncode, 0, locked.stderr)
            checked = run("check", "app", "--frozen")
            self.assertEqual(checked.returncode, 0, checked.stderr)


class AppCliAndRejectionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.hirsel = discover_hirsel_binary()
        if cls.hirsel is None:
            raise RuntimeError("set HIRSEL_CLI_BIN or HIRSEL_TOOLCHAIN_BUNDLE to run real CLI checks")
        for command, option in (("inspect", "--member"), ("deploy", "MEMBER=HASH")):
            help_text = subprocess.run([str(cls.hirsel), command, "--help"], check=True,
                                       capture_output=True, text=True, timeout=15).stdout
            if option not in help_text:
                raise AssertionError(f"{command} help is missing {option}")

    def _run(self, *args: str, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [str(self.hirsel), *args],
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=60,
        )

    def test_inspect_notes_and_render_and_plan_equivalence(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            baseline = fx.stage_notes_workspace(base / "notes-base", variant="baseline")
            reordered = fx.stage_notes_workspace(base / "notes-reordered", variant="reordered_grouped")
            helper = fx.stage_notes_workspace(base / "notes-helper", variant="helper_extraction")
            render = fx.stage_render_workspace(base / "render")

            res_base = self._run("inspect", str(baseline), "--member", "editor", "--json")
            self.assertEqual(res_base.returncode, 0, res_base.stderr)
            plan_base = json.loads(res_base.stdout)["result"]

            for label, ws in (("reordered_grouped", reordered), ("helper_extraction", helper)):
                res = self._run("inspect", str(ws), "--member", "editor", "--json")
                self.assertEqual(res.returncode, 0, f"{label}: {res.stderr}")
                plan = json.loads(res.stdout)["result"]
                self.assertEqual(plan["desired_state_digest"], plan_base["desired_state_digest"], label)

            res_render = self._run("inspect", str(render), "--json")
            self.assertEqual(res_render.returncode, 0, res_render.stderr)

    def test_inspect_rejects_invalid_notes_mutations(self):
        negative_variants = (
            "wrong_package_same_name",
            "double_default",
            "duplicate_key",
            "missing_publication",
            "missing_provider",
            "type_wrong_role",
            "type_wrong_endpoint",
            "type_heterogeneous_list",
        )
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            for variant in negative_variants:
                ws = fx.stage_notes_workspace(base / variant, variant=variant)
                res = self._run("inspect", str(ws), "--json")
                self.assertNotEqual(res.returncode, 0, f"expected refusal for {variant}, got stdout={res.stdout!r}")

    def test_deploy_offline_rejects_local_only_render_app(self):
        with tempfile.TemporaryDirectory() as tmp:
            render = fx.stage_render_workspace(Path(tmp) / "render")
            res = self._run("deploy", str(render), "--plan", "--offline", "--json")
            self.assertNotEqual(res.returncode, 0, f"expected empty-hosted refusal: {res.stdout!r}")

    def test_app_build_refuses_remote_instead_of_building_its_bare_package(self):
        """Bug: `build --remote` took the package path, so an App subject either failed on
        `app.hirsel` as a directory or silently built the package beside it remotely."""
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            render = fx.stage_render_workspace(base / "render")
            plain = base / "plain"
            plain.mkdir()
            (plain / "hirsel.hcfg").write_text(
                'pkg_v1.Package(name: "local/plain", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, '
                'sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))\n'
            )
            (plain / "main.hirsel").write_text("pub fn main() -> () {}\n")
            (base / "config").mkdir()
            env = dict(os.environ, XDG_CONFIG_HOME=str(base / "config"))
            remote = ("--release", "--remote", "https://127.0.0.1:9")

            def build(*args: str, cwd: Path) -> subprocess.CompletedProcess[str]:
                return subprocess.run([str(self.hirsel), "build", *args, *remote], cwd=cwd, env=env,
                                      capture_output=True, text=True, timeout=60)

            for label, res in (
                ("app file", build("app.hirsel", cwd=render)),
                ("app directory", build(cwd=render)),
                ("app path", build(str(render), cwd=base)),
            ):
                self.assertEqual(res.returncode, 2, f"{label}: {res.stdout} {res.stderr}")
                self.assertIn("an App build takes no --remote", res.stderr, label)
            self.assertFalse((render / "dist").exists())
            res = build(cwd=plain)
            self.assertEqual(res.returncode, 2, res.stderr)
            self.assertIn("build --remote requires", res.stderr)
            self.assertNotIn("App build", res.stderr)


if __name__ == "__main__":
    unittest.main()
