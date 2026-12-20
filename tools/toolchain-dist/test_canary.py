"""Exercise the canary CLI against a local Git remote and a scripted builder."""
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Barrier
import time
import unittest
from unittest.mock import patch

import linux_cut
import release_decision

HERE = Path(__file__).resolve().parent


class CanaryTest(unittest.TestCase):
    def setUp(self):
        if git := os.environ.get("HIRSEL_TEST_GIT"):
            tree = Path(git).resolve()
            self.enterContext(patch.dict(os.environ, PATH=str(tree / "bin") + os.pathsep + os.defpath,
                                         GIT_EXEC_PATH=str(tree / "libexec/git-core"),
                                         GIT_TEMPLATE_DIR=str(tree / "share/git-core/templates")))
        temporary = TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name)
        self.remote = self.home / "origin"
        self.remote.mkdir()
        self.git("init", "--quiet", "-b", "main")
        self.git("remote", "add", "origin", str(self.remote))
        self.commit("docs/spec/package-minimum-base", "0.4.4\n")
        self.first_reader("0.4.4")
        with patch.dict(os.environ, HOME=str(self.home), HIRSEL_CANARY_REPOSITORY=str(self.remote),
                        HIRSEL_CANARY_PUBLISH="0", TMPDIR=str(self.home / "tmp")):
            self.main = runpy.run_path(str(HERE / "canary"))["main"]
        self.state = self.home / ".local/state/hirsel-canary/status.json"

    def git(self, *args):
        fixture = dict(os.environ, GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
                       GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid")
        return subprocess.check_output(["git", "-C", self.remote, *args], text=True, env=fixture).strip()

    def tick(self, *arguments, **overrides):
        with patch.dict(self.main.__globals__, mem_available=lambda: 10**12, **overrides), \
             patch.dict(os.environ, HIRSEL_CANARY_PUBLISH="0", TMPDIR=str(self.home / "tmp")), \
             patch.object(sys, "argv", ["canary", "tick", *arguments]):
            return self.main()

    def commit(self, path, text):
        file = self.remote / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        self.git("add", path)
        self.git("commit", "--quiet", "-m", path)
        return self.git("rev-parse", "HEAD")

    def first_reader(self, core):
        major, minor, patch = core.split(".")
        return self.commit("compiler/hirsel-read-source/content.hirsel",
                           f"pub const ENCODING_FIRST_READER: Release = Release(major: {major}, minor: {minor}, patch: {patch})\n")

    def vendor(self, encoding, core):
        # Canonical content opens with the encoding, then (from 7) min_hirsel, as unsigned LEB128.
        file = self.remote / "core/vendor/ab" / ("cd" * 31)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(bytes([encoding, *map(int, core.split("."))]) + b"\x19rest-of-content")
        self.git("add", "core/vendor")
        self.git("commit", "--quiet", "-m", "vendor")
        return self.git("rev-parse", "HEAD")

    def attempt(self):
        return json.loads(self.state.read_text())["last_attempt"]

    def test_tag_core_meets_the_commits_distribution_floor(self):
        def finish_build(*args):
            raise self.main.__globals__["Red"]("test builder stops before signing")

        def tag():
            self.assertEqual(self.tick(build=finish_build), 1)
            return self.attempt()["tag"]

        # The package minimum base alone floors the tag.
        self.git("tag", "v0.4.2-pre")
        commit = self.git("rev-parse", "HEAD")
        self.assertRegex(tag(), rf"^v0\.4\.4-canary\.[0-9]{{14}}\.g{commit[:7]}$")
        # A later encoding's first reader lifts it above the next patch, with the base still 0.4.4.
        self.git("tag", "v0.5.2-pre")
        commit = self.first_reader("0.6.0")
        self.assertRegex(tag(), rf"^v0\.6\.0-canary\.[0-9]{{14}}\.g{commit[:7]}$")
        # So does a vendored package's declared minimum; an older encoding declares none.
        commit = self.vendor(6, "9.9.9")
        self.assertRegex(tag(), rf"^v0\.6\.0-canary\.")
        commit = self.vendor(7, "0.7.0")
        self.assertRegex(tag(), rf"^v0\.7\.0-canary\.[0-9]{{14}}\.g{commit[:7]}$")
        # A release past the floor takes precedence with its next patch.
        self.git("tag", "v0.7.4")
        self.assertRegex(tag(), rf"^v0\.7\.5-canary\.[0-9]{{14}}\.g{commit[:7]}$")

    def test_tag_orders_off_main_release_above_main_and_ignores_rolling_tags(self):
        main = self.git("rev-parse", "HEAD")
        self.git("tag", "v0.4.9")
        self.git("checkout", "--quiet", "-b", "release/0.4.10")
        self.git("commit", "--quiet", "--allow-empty", "-m", "release outside main")
        self.git("tag", "-a", "v0.4.10-pre.2+build.1", "-m", "release")
        self.git("tag", "v0.5.0-canary.20261202090000.g0123456")
        self.git("tag", "v0.6.0-nightly.20261202090000.g0123456")
        self.git("tag", "v1.0.0-pre.+build")
        self.git("tag", "v2.0.0-pre.01")
        self.git("checkout", "--quiet", "main")

        def finish_build(*args):
            raise self.main.__globals__["Red"]("test builder stops before signing")

        self.assertEqual(self.tick(build=finish_build), 1)
        attempt = self.attempt()
        self.assertEqual(attempt["commit"], main)
        self.assertRegex(attempt["tag"], rf"^v0\.4\.11-canary\.[0-9]{{14}}\.g{main[:7]}$")
        self.assertEqual(attempt["reason"], "test builder stops before signing")

    def test_build_red_skips_unrelated_commits_until_an_input_or_sentinel_changes(self):
        self.git("tag", "v0.4.3-pre")
        failed = self.commit("compiler/front.rs", "broken")
        builds = []
        action = {"error_tags": ["ACTION_COMMAND_FAILURE"], "action_error": {
            "key": {"owner": "root//:compiler (root//tools/buck2:dist#abc)"},
        }}
        report = {"error_category": "USER",
                  "results": {"root//:bundle": {"configured": {"config": {"errors": [action]}}}}}

        def builder(*command, **kwargs):
            if str(command[0]) == "tools/toolchain-dist/build":
                builds.append(self.git("rev-parse", "HEAD"))
                if "--buck-report" in command:
                    command[command.index("--buck-report") + 1].write_text(json.dumps(report))
                raise subprocess.CalledProcessError(1, command)
            if command[:2] == (".buck2/bin/buck2", "uquery"):
                self.assertIn("root//:compiler", command[2])
                return subprocess.CompletedProcess(command, 0, stdout=json.dumps(["compiler/front.rs"]))
            return subprocess.CompletedProcess(command, 0)

        def tick():
            return self.tick(in_checkout=builder)

        self.assertEqual(tick(), 1)
        unrelated = self.commit("docs/usage.md", "unrelated")
        self.assertEqual(tick(), 0)
        self.assertEqual(builds, [failed])
        self.assertEqual(self.attempt()["commit"], failed)
        self.assertIn("root//:compiler", self.attempt()["failed_check"])

        sentinel = self.home / ".local/share/hirsel-main-sentinel/state.json"
        sentinel.parent.mkdir(parents=True)
        sentinel.write_text(json.dumps({"last_green_sha": unrelated}))
        self.assertEqual(tick(), 1)
        self.assertEqual(tick(), 0)
        self.assertEqual(builds, [failed, unrelated])

        self.commit("compiler/front.rs", "edited")
        restored = self.commit("compiler/front.rs", "broken")
        self.commit("docs/usage.md", "also unrelated")
        self.assertEqual(tick(), 1)
        self.assertEqual(builds[-1], self.git("rev-parse", "HEAD"))
        self.assertNotEqual(builds[-1], restored)

        report["error_category"] = "INFRA"
        changed = self.commit("compiler/front.rs", "changed again")
        self.assertEqual(tick(), 1)
        self.assertEqual(tick(), 1)
        self.assertEqual(builds[-2:], [changed, changed])

    def test_release_gate_red_prevents_the_bundle_and_retries_only_after_an_input_changes(self):
        self.git("tag", "v0.4.3-pre")
        failed = self.commit("NOTICES.md", "out of date")
        checks = []

        def builder(*command, **kwargs):
            self.assertEqual(command[:2], ("python3", "tools/toolchain-dist/release-gates"))
            checks.append(self.git("rev-parse", "HEAD"))
            self.assertTrue(command[command.index("--tag") + 1].endswith(f".g{checks[-1][:7]}"))
            path = command[command.index("--failure") + 1]
            self.assertTrue(command[command.index("--work") + 1].is_dir())
            path.write_text(json.dumps({"check": "native notices", "inputs": ["NOTICES.md"]}))
            raise subprocess.CalledProcessError(2, command)

        self.assertEqual(self.tick(in_checkout=builder), 1)
        self.assertEqual(self.attempt()["failed_check"], "native notices")
        self.commit("docs/usage.md", "unrelated")
        self.assertEqual(self.tick(in_checkout=builder), 0)
        changed = self.commit("NOTICES.md", "different")
        self.assertEqual(self.tick(in_checkout=builder), 1)
        self.assertEqual(checks, [failed, changed])

    def test_release_gate_tag_refusal_retries_the_same_commit(self):
        # A stale caller tag is no verdict on source: the gate records no inputs,
        # so the next tick rebuilds the unchanged commit instead of skipping it.
        self.git("tag", "v0.5.2-pre")
        commit = self.first_reader("0.6.0")
        tags = []

        def gates(*command, **kwargs):
            tags.append(command[command.index("--tag") + 1])
            if len(tags) == 1:
                raise subprocess.CalledProcessError(3, command)
            raise self.main.__globals__["Red"]("stop after the gates")

        self.assertEqual(self.tick(in_checkout=gates), 1)
        self.assertNotIn("input_red", self.attempt())
        self.assertEqual(self.tick(in_checkout=gates), 1)
        self.assertEqual(len(tags), 2)
        self.assertEqual(self.attempt()["commit"], commit)

    def test_failed_install_run_prevents_signing_and_publication(self):
        self.git("tag", "v0.4.3-pre")
        hosts = []

        def build_host(checkout, target, *args, **kwargs):
            hosts.append(target)

        def refuse(checkout, targets, *args, **kwargs):
            self.assertEqual(hosts, ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"])
            self.assertEqual(tuple(hosts), targets)
            raise subprocess.CalledProcessError(1, ["smoke"])

        def cheap_gates(*command, **kwargs):
            self.assertEqual(command[:2], ("python3", "tools/toolchain-dist/release-gates"))

        local_signature = self.home / "signed"
        self.assertEqual(self.tick("--publish", "--sign-into", str(local_signature),
                                   in_checkout=cheap_gates, build_host=build_host, qualify=refuse,
                                   publish=lambda *args: self.fail("a red candidate reached publication")), 1)
        self.assertEqual(self.attempt()["failed_check"], "installer smoke")
        self.assertNotIn("last_green", json.loads(self.state.read_text()))
        self.assertFalse(local_signature.exists())

    def test_green_build_alone_cannot_sign_or_publish_a_canary(self):
        self.git("tag", "v0.4.3-pre")

        def built(tag, commit, work, timings):
            work.mkdir(parents=True)
            (work / "hirsel-release").write_bytes(b"fixture")
            return work

        def refused(*args):
            self.fail("unsigned preparation reached signing or publication")

        with patch.dict(os.environ, HIRSEL_RELEASE_STATE=str(self.home / "state")):
            self.assertEqual(self.tick("--publish", "--sign-into", str(self.home / "signed"),
                                       build=built, sign_record=refused, publish=refused,
                                       maintain=lambda *args: None, nightly_age=lambda now: 0), 1)
        self.assertIn("missing release evidence", self.attempt()["reason"])
        self.assertFalse((self.home / "signed").exists())

    def decide(self, tag, commit, *, named_tag=None):
        now = int(time.time())
        row = dict(commit=commit, configuration="linux", scope="canary", result="passed",
                   evidence_sha256="e" * 64, finished_at=now - 10, expires_at=now + 3600, executed=1, expected=1)
        decision = dict(owner="Verification", result="approved", holds="cleared", tag=named_tag or tag,
                        commit=commit, configuration="linux", scope="canary", decided_at=now - 5,
                        expires_at=now + 3600, rows={name: dict(row) for name in release_decision.ROWS})
        directory = self.home / "state/candidates" / tag
        directory.mkdir(parents=True, exist_ok=True)
        directory.chmod(0o700)
        (directory / "ready.json").write_text(json.dumps(dict(verification=decision)))
        (directory / "ready.json").chmod(0o600)

    def release_tick(self, builds, published):
        host = self.main.__globals__["HOST"]

        def built(tag, commit, work, timings):
            builds.append(commit)
            (work / host).mkdir(parents=True)
            (work / host / "hirsel-release").write_bytes(b"verifier " + commit.encode())
            (work / "release").mkdir()
            (work / "release" / f"hirsel-{tag}.tar.zst").write_bytes(b"archive " + commit.encode())
            (work / "qualified.json").write_text(json.dumps({"record": {"tag": tag, "commit": commit}}))
            return work / host

        def publish(tag, source, verifier, tags):
            published.append((tag, sorted(p.name for p in (source / "release").iterdir()), verifier.read_bytes()))

        with patch.dict(os.environ, HIRSEL_RELEASE_STATE=str(self.home / "state")):
            return self.tick("--publish", build=built, publish=publish, sign_record=self.fail,
                             maintain=lambda *args: None, nightly_age=lambda now: 0)

    def status(self):
        return json.loads(self.state.read_text())

    def test_refused_candidate_is_retained_and_published_after_its_exact_decision_without_rebuild(self):
        self.git("tag", "v0.4.3-pre")
        commit = self.git("rev-parse", "HEAD")
        retained_dir = self.main.__globals__["RETAINED"]
        builds, published = [], []
        self.assertEqual(self.release_tick(builds, published), 1)
        status = self.status()
        tag = status["last_attempt"]["tag"]
        self.assertIn("missing release evidence", status["last_attempt"]["reason"])
        self.assertEqual((status["retained"]["tag"], status["retained"]["commit"]), (tag, commit))
        self.assertIn(f"cut record-decision {tag} --commit {commit}", status["retained"]["approve"])
        self.assertTrue((retained_dir / "release" / f"hirsel-{tag}.tar.zst").is_file())
        self.assertFalse(self.main.__globals__["WORK"].exists())

        # Awaiting approval at the same commit: no rebuild, nothing published.
        self.assertEqual(self.release_tick(builds, published), 0)
        self.assertIn("awaiting approval", self.status()["last_skip"]["reason"])
        # Decisions for another commit or another tag still refuse it.
        self.decide(tag, "f" * 40)
        self.assertEqual(self.release_tick(builds, published), 0)
        self.assertIn("wrong candidate", self.status()["last_skip"]["reason"])
        self.decide(tag, commit, named_tag=tag.replace("canary.", "canary.1"))
        self.assertEqual(self.release_tick(builds, published), 0)
        self.assertEqual((builds, published), ([commit], []))

        self.decide(tag, commit)
        self.assertEqual(self.release_tick(builds, published), 0)
        self.assertEqual(builds, [commit])
        self.assertEqual(published, [(tag, [f"hirsel-{tag}.tar.zst"], b"verifier " + commit.encode())])
        status = self.status()
        self.assertNotIn("retained", status)
        self.assertEqual((status["last_green"]["tag"], status["last_attempt"]["reused"]), (tag, True))
        self.assertFalse(retained_dir.exists())

    def test_changed_retained_candidate_is_refused_and_discarded_despite_its_decision(self):
        self.git("tag", "v0.4.3-pre")
        commit = self.git("rev-parse", "HEAD")
        retained_dir = self.main.__globals__["RETAINED"]
        builds, published = [], []
        self.assertEqual(self.release_tick(builds, published), 1)
        tag = self.status()["retained"]["tag"]
        self.decide(tag, commit)
        (retained_dir / "release" / f"hirsel-{tag}.tar.zst").write_bytes(b"substituted")
        self.assertEqual(self.release_tick(builds, published), 1)
        self.assertEqual((builds, published), ([commit], []))
        status = self.status()
        self.assertIn("files changed", status["last_attempt"]["reason"])
        self.assertNotIn("retained", status)
        self.assertFalse(retained_dir.exists())

    def test_one_retained_candidate_is_replaced_by_a_newer_one_and_published_once_approved(self):
        self.git("tag", "v0.4.3-pre")
        first = self.git("rev-parse", "HEAD")
        work = self.main.__globals__["SHARE"] / "work"
        builds, published = [], []
        self.assertEqual(self.release_tick(builds, published), 1)
        second = self.commit("docs/usage.md", "newer")
        self.assertEqual(self.release_tick(builds, published), 1)
        self.assertEqual(builds, [first, second])
        self.assertEqual(sorted(p.name for p in work.iterdir()), ["retained"])
        retained = self.status()["retained"]
        self.assertEqual(retained["commit"], second)
        manifest = json.loads((work / "retained/retained.json").read_text())
        self.assertEqual((manifest["tag"], manifest["commit"]), (retained["tag"], second))

        # Approved while main moved on: published from the slot before building the new head.
        self.decide(retained["tag"], second)
        third = self.commit("docs/usage.md", "newest")
        self.assertEqual(self.release_tick(builds, published), 0)
        self.assertEqual(builds, [first, second])
        self.assertEqual([tag for tag, *_ in published], [retained["tag"]])
        self.assertEqual(self.release_tick(builds, published), 1)
        self.assertEqual(builds, [first, second, third])

    def test_install_live_disables_the_timer_without_starting_the_service(self):
        calls = []

        def systemctl(*command, **kwargs):
            calls.append(command)

        with patch.dict(self.main.__globals__, run=systemctl), \
             patch.object(sys, "argv", ["canary", "install", "--live"]):
            self.assertEqual(self.main(), 0)
        self.assertEqual(calls, [
            ("systemctl", "--user", "daemon-reload"),
            ("systemctl", "--user", "disable", "--now", "hirsel-canary.timer"),
        ])
        units = self.home / ".config/systemd/user"
        self.assertIn("canary tick", (units / "hirsel-canary.service").read_text())
        self.assertIn("HIRSEL_CANARY_PUBLISH=1",
                      (units / "hirsel-canary.service.d/publish.conf").read_text())

    def test_commit_without_install_run_evidence_cannot_replace_the_service_checkout(self):
        self.git("tag", "v0.4.3-pre")
        old = self.git("rev-parse", "HEAD")
        current = self.commit(self.main.__globals__["CLAIM_SCHEMA"], "qualification")

        def red(*args):
            raise self.main.__globals__["Red"]("stop after updating the checkout")

        self.assertEqual(self.tick(build=red), 1)
        self.assertEqual(self.tick("--commit", old, build=red), 1)
        attempt = json.loads(self.state.read_text())["last_manual_attempt"]
        self.assertIn("canary install-run evidence", attempt["reason"])
        checkout = self.main.__globals__["CHECKOUT"]
        self.assertEqual(subprocess.check_output(
            ["git", "-C", checkout, "rev-parse", "HEAD"], text=True).strip(), current)

    def test_canary_forwards_host_signing_key_to_docs_sidecar_build(self):
        self.git("tag", "v0.4.3-pre")
        key = self.main.__globals__["KEY"]
        key.parent.mkdir(parents=True, exist_ok=True)
        key.write_bytes(b"fixture-key")
        seen_keys = []

        def build_host(checkout, target, *args, **kwargs):
            seen_keys.append((target, kwargs.get("docs_signing_key")))

        def cheap_gates(*command, **kwargs):
            self.assertEqual(command[:2], ("python3", "tools/toolchain-dist/release-gates"))

        def refuse(*args, **kwargs):
            raise subprocess.CalledProcessError(1, ["smoke"])

        self.assertEqual(self.tick(in_checkout=cheap_gates, build_host=build_host, qualify=refuse), 1)
        self.assertEqual(seen_keys, [(target, key) for target in linux_cut.TARGETS])

    def test_tick_clears_stale_work_from_interrupted_tick(self):
        self.git("tag", "v0.4.3-pre")
        work = self.main.__globals__["SHARE"] / "work/tick"
        stale_release = work / "release"
        stale_release.mkdir(parents=True)
        (stale_release / "stale.tar.zst").write_text("leftover")
        stale_host = work / linux_cut.TARGETS[0]
        stale_host.mkdir(parents=True)
        (stale_host / "stale-file").write_text("leftover")

        built = []

        def cheap_gates(*command, **kwargs):
            self.assertEqual(command[:2], ("python3", "tools/toolchain-dist/release-gates"))

        def build_host(checkout, target, tag, target_work, release, *args, **kwargs):
            self.assertTrue(release.is_dir())
            self.assertFalse((release / "stale.tar.zst").exists())
            self.assertFalse(target_work.exists())
            target_work.mkdir(parents=True)
            built.append(target)

        def refuse(*args, **kwargs):
            raise subprocess.CalledProcessError(1, ["smoke"])

        self.assertEqual(self.tick(in_checkout=cheap_gates, build_host=build_host, qualify=refuse), 1)
        self.assertEqual(self.attempt()["failed_check"], "installer smoke")
        self.assertEqual(built, list(linux_cut.TARGETS))

        work.mkdir(parents=True)
        (work / "release").write_text("stale file")
        built.clear()
        self.assertEqual(self.tick(in_checkout=cheap_gates, build_host=build_host, qualify=refuse), 1)
        self.assertEqual(self.attempt()["failed_check"], "installer smoke")
        self.assertEqual(built, list(linux_cut.TARGETS))


class LinuxQualificationTest(unittest.TestCase):
    def test_build_host_wires_docs_signing_key_and_requires_verified_sidecar(self):
        with TemporaryDirectory() as raw:
            root = Path(raw)
            checkout = root / "checkout"
            work = root / "work"
            release = root / "release"
            release.mkdir()
            key = root / "signing.der"
            key.write_bytes(b"fixture-der")
            helpers_out = {}
            for label, name in linux_cut.HELPERS.items():
                built = checkout / "buck-out" / name
                built.parent.mkdir(parents=True, exist_ok=True)
                built.write_bytes(b"elf")
                helpers_out["root" + label] = str(built.relative_to(checkout))
            invocations = []

            def invoke(*args, **kwargs):
                invocations.append((tuple(str(a) for a in args), kwargs.get("env")))
                if str(args[0]) == linux_cut.BUCK and args[1] == "build":
                    return subprocess.CompletedProcess(args, 0, stdout=json.dumps(helpers_out))
                if str(args[0]).endswith("tools/toolchain-dist/build") and "--output" in args:
                    prefix = Path(args[args.index("--output") + 1])
                    prefix.mkdir(parents=True, exist_ok=True)
                return subprocess.CompletedProcess(args, 0, stdout="")

            linux_cut.build_host(
                checkout,
                linux_cut.TARGETS[0],
                "v0.4.6-pre",
                work,
                release,
                invoke=invoke,
                rolling=False,
                docs_signing_key=key,
            )

            build_cmd = next(cmd for cmd, _ in invocations if cmd[0].endswith("tools/toolchain-dist/build") and "--output" in cmd)
            signer, env = next((cmd, env) for cmd, env in invocations if cmd[0].endswith("sdk-dist/build.sh") and cmd[1] == "--candidate")
            self.assertEqual(signer[2], str(work / "hirsel-candidate"))
            self.assertEqual(env["HIRSEL"], str((work / "prefix/hirsel").resolve()))
            self.assertIn("--docs-signing-key", build_cmd)
            self.assertEqual(build_cmd[build_cmd.index("--docs-signing-key") + 1], str(key))

            floors = [cmd for cmd, _ in invocations if "--check-glibc" in cmd]
            self.assertEqual(len(floors), 1)
            self.assertEqual([floors[0][i + 1] for i, flag in enumerate(floors[0]) if flag == "--check-worker"],
                             [str(release / f"{name}-{linux_cut.TARGETS[0]}") for name in ("hirsel-install", "hirsel-launcher")])

            pack_cmd = next(cmd for cmd, _ in invocations if cmd[0].endswith("tools/toolchain-dist/pack-release"))
            self.assertIn("--require-signed-docs", pack_cmd)
            self.assertIn("--verifier", pack_cmd)
            self.assertEqual(pack_cmd[pack_cmd.index("--verifier") + 1], str(work / "hirsel-release"))

    def test_both_exact_smokes_start_before_evidence_and_one_red_blocks_it(self):
        with TemporaryDirectory() as raw:
            work = Path(raw)
            release = work / "release"
            release.mkdir()
            archives = dict(zip(linux_cut.TARGETS, ["a" * 64, "b" * 64]))
            barrier = Barrier(2, timeout=5)

            def seal(command, **kwargs):
                self.assertIn(work / linux_cut.TARGETS[0] / "hirsel-candidate", command)
                candidate = work / "candidate"
                candidate.mkdir()
                (candidate / "candidate.json").write_text(json.dumps({
                    "hosts": [{"host": host, "sha256": digest} for host, digest in archives.items()]
                }))

            def smoke(checkout, target, tag, scratch, assets, candidate, digest, invoke):
                self.assertEqual(digest, archives[target])
                self.assertFalse((work / "qualified.json").exists())
                barrier.wait()
                if target == linux_cut.TARGETS[1]:
                    raise subprocess.CalledProcessError(1, ["arm64-smoke"])

            with patch.object(linux_cut.subprocess, "run", seal), patch.object(linux_cut, "qualify_host", smoke):
                with self.assertRaises(subprocess.CalledProcessError):
                    linux_cut.qualify(work, linux_cut.TARGETS, "tag", "commit", work, release, rolling=True)
            self.assertFalse((work / "qualified.json").exists())


if __name__ == "__main__":
    unittest.main()
