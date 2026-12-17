#!/usr/bin/env python3
"""Unit tests for tools/compiler-cycle and tools/compiler_cycle."""

from __future__ import annotations

import json
import os
from pathlib import Path
import platform
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import cases, cli, runner, seed, session  # noqa: E402
from tools.compiler_cycle.errors import Refused  # noqa: E402
from tools.lib.hashutil import sha256_bytes, sha256_file  # noqa: E402


def make_static_x86_64_elf(stdout: bytes = b"", rc: int = 0) -> bytes:
    """Build a minimal static x86-64 Linux ELF that writes `stdout`, drains stdin to EOF, and exits rc."""
    vaddr_base = 0x400000
    header_size = 64 + 56
    code = bytearray()
    patch_at = None
    if stdout:
        code.extend(b"\xb8\x01\x00\x00\x00")  # mov eax, 1 (SYS_write)
        code.extend(b"\xbf\x01\x00\x00\x00")  # mov edi, 1
        code.extend(b"\x48\xbe")  # movabs rsi, imm64
        patch_at = len(code)
        code.extend(b"\x00" * 8)
        code.extend(b"\xba" + struct.pack("<I", len(stdout)))  # mov edx, len
        code.extend(b"\x0f\x05")  # syscall
    code.extend(b"\x48\x81\xec\x00\x20\x00\x00")  # sub rsp, 0x2000
    loop = bytes.fromhex("31c0" "31ff" "4889e6" "ba00100000" "0f05" "4885c0")  # read(0, rsp, 4096)
    code.extend(loop)
    code.extend(bytes([0x7F, (-(len(loop) + 2)) & 0xFF]))  # jg loop
    code.extend(b"\xb8\x3c\x00\x00\x00")  # mov eax, 60 (SYS_exit)
    code.extend(b"\xbf" + struct.pack("<I", rc & 0xFF))  # mov edi, rc
    code.extend(b"\x0f\x05")  # syscall
    if patch_at is not None:
        code[patch_at : patch_at + 8] = struct.pack("<Q", vaddr_base + header_size + len(code))

    entry = vaddr_base + header_size
    total_size = header_size + len(code) + len(stdout)
    ident = b"\x7fELF" + bytes([2, 1, 1]) + bytes(9)
    ehdr = ident + struct.pack("<HHIQQQIHHHHHH", 2, 62, 1, entry, 64, 0, 0, 64, 56, 1, 0, 0, 0)
    phdr = struct.pack("<IIQQQQQQ", 1, 5, 0, vaddr_base, vaddr_base, total_size, total_size, 0x1000)
    return ehdr + phdr + bytes(code) + stdout


def make_session_candidate(mode: str, status: int, body: bytes) -> bytes:
    """A candidate that answers exactly one `session v1` request with a canned reply."""
    frame = session.encode_response_frame(status, {"mode": mode, "request": 1}, body)
    return make_static_x86_64_elf(stdout=frame)


def make_fake_compiler_root(root: Path) -> Path:
    comp = root / "compiler"
    (comp / "hirsel-source").mkdir(parents=True)
    (comp / "hirsel-compiler").mkdir(parents=True)
    (comp / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["hirsel-compiler", "hirsel-source"])\n')
    (comp / "hirsel.lock").write_text("lock v1\n")
    (comp / "hirsel-source" / "hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "hirsel.ai/source",\n'
        '    version: "1.0.0",\n'
        '    sources: [\n'
        '        ("lex.hirsel", "lex"),\n'
        '    ],\n'
        ')\n'
    )
    (comp / "hirsel-source" / "lex.hirsel").write_text("pub fn tok() -> u64 { 1 }\n")
    (comp / "hirsel-compiler" / "hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "local/hirsel_compiler",\n'
        '    version: "0.1.0",\n'
        '    sources: [\n'
        '        ("liveness.hirsel", "liveness"),\n'
        '        ("main.hirsel", "main"),\n'
        '    ],\n'
        '    dependencies: [\n'
        '        ("source", Path(package: "hirsel.ai/source", major: 1, path: "../hirsel-source", authority: [])),\n'
        '    ],\n'
        '    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")])),\n'
        ')\n'
    )
    (comp / "hirsel-compiler" / "liveness.hirsel").write_text(
        "pub fn f() -> u64 { 1 }\n"
    )
    (comp / "hirsel-compiler" / "main.hirsel").write_text("pub fn main() -> u64 { 0 }\n")
    return comp


def make_fake_seed_kit(root: Path, script_body: str) -> tuple[Path, Path, str]:
    kit = root / "kit"
    (kit / "runtime").mkdir(parents=True)
    (kit / "link").mkdir(parents=True)
    seed_bin = kit / "hirsel"
    seed_bin.write_text(script_body, encoding="utf-8")
    seed_bin.chmod(0o555)
    rt = kit / "runtime" / "rt.a"
    rt.write_bytes(b"!<arch>\n")
    lnk = kit / "link" / "x86_64.json"
    lnk.write_text('{"target":"x86_64-unknown-linux-gnu"}\n')
    tc = kit / "hirsel-core-toolchain.json"
    tc.write_text(
        json.dumps(
            {
                "version": 12,
                "runtimes": [{"path": "runtime/rt.a"}],
                "links": {"x86_64-unknown-linux-gnu": "link/x86_64.json"},
                "exec_helpers": {},
            }
        )
        + "\n"
    )
    seed_sha = sha256_file(seed_bin)
    (kit / "hirsel-build.json").write_text(json.dumps({"hirsel_sha256": seed_sha}) + "\n")
    inv = root / "kit.sha256"
    lines = []
    for rel in ("hirsel", "hirsel-core-toolchain.json", "runtime/rt.a", "link/x86_64.json"):
        lines.append(f"{sha256_file(kit / rel)}  {rel}")
    inv.write_text("\n".join(lines) + "\n")
    return kit, inv, seed_sha


class FixturesAndParsersTest(unittest.TestCase):
    def test_tampered_fixture_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "fixtures"
            shutil.copytree(cases.FIXTURES_DIR, copy)
            victim = copy / "e1_failure_edge.graph"
            victim.write_bytes(victim.read_bytes() + b"\n")
            with self.assertRaisesRegex(Refused, "fixture digest mismatch"):
                cases.load_pinned_fixture("e1_failure_edge.graph", copy)

    def test_graph_report_parser_and_e1_delta(self):
        baseline_out = (
            "after i0: v0 v1 a0\n"
            "after i1: v1 a0 a1\n"
            "after i2: v1 v2 a0 a1\n"
            "after i3: v3 a1\n"
            "frame size 40\n"
            "home v1 16\n"
            "home a0 24\n"
            "home a1 32\n"
            "site i2: v1 a0 a1\n"
            "resume refused i2 a1\n"
        )
        mutated_out = (
            "after i0: v0 v1 a0\n"
            "after i1: v1 a0 a1\n"
            "after i2: v1 v2 a1\n"
            "after i3: v3\n"
            "frame size 32\n"
            "home v1 16\n"
            "home a1 24\n"
            "site i2: v1 a1\n"
            "resume refused i2 a1\n"
        )
        e1 = cases.resolve_case("e1")
        obs_base = cases.observe_case(e1, 0, baseline_out)
        self.assertEqual(cases.check_expectation(e1, obs_base, e1.baseline_expected, "base"), [])
        obs_mut = cases.observe_case(e1, 0, mutated_out)
        self.assertEqual(cases.check_expectation(e1, obs_mut, e1.mutated_expected, "mut"), [])
        self.assertNotEqual(cases.check_expectation(e1, obs_mut, e1.baseline_expected, "base"), [])

    def test_check_result_parser_and_e2_deltas(self):
        e2 = cases.resolve_case("e2")
        obs = cases.observe_case(e2, 65, "3:27: literal out of range for u8\n")
        self.assertEqual(cases.check_expectation(e2, obs, e2.baseline_expected, "base"), [])
        obs_mut = cases.observe_case(e2, 65, "4:28: literal out of range for u8\n")
        self.assertEqual(cases.check_expectation(e2, obs_mut, e2.mutated_expected, "mut"), [])

        loan = cases.resolve_case("e2-loan")
        obs_loan = cases.observe_case(loan, 65, "4:14: `xs` was moved\n")
        self.assertEqual(cases.check_expectation(loan, obs_loan, loan.baseline_expected, "base"), [])
        obs_loan_mut = cases.observe_case(loan, 65, "13:14: `buf` was moved\n")
        self.assertEqual(cases.check_expectation(loan, obs_loan_mut, loan.mutated_expected, "mut"), [])

        with self.assertRaisesRegex(Refused, "unexpected status 70"):
            cases.observe_case(e2, 70, "internal error\n")

    def test_source_witness_verification(self):
        good = "f0\ngraph v1\nvalues 3\nb0(v0, v1):\n  v2 = add u64 v0, v1 fail b1\n  return v2\nb1:\n  propagate\n"
        res = cases.verify_source_witness(0, good)
        self.assertEqual(res["functions"], 1)
        self.assertEqual(res["failure_edge_graphs"][0]["fail_edges"], 1)

        no_fail = "f0\ngraph v1\nvalues 1\nb0(v0):\n  return v0\n"
        with self.assertRaisesRegex(Refused, "no raw graph with a failure edge"):
            cases.verify_source_witness(0, no_fail)


class SeedAndManifestTest(unittest.TestCase):
    def test_seed_verification_requires_external_digest_and_catches_tampering(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            kit, inv, sha = make_fake_seed_kit(root, "#!/bin/sh\nexit 0\n")

            with self.assertRaisesRegex(Refused, "requires --seed-sha256 or --seed-inventory"):
                seed.verify_seed_kit(kit)

            info = seed.verify_seed_kit(kit, seed_inventory=inv)
            self.assertEqual(info["seed_sha256"], sha)
            self.assertEqual(info["verified_file_count"], 4)

            with self.assertRaisesRegex(Refused, "seed executable digest mismatch"):
                seed.verify_seed_kit(kit, seed_sha256="0" * 64)

            # Mutating a runtime file referenced by hirsel-core-toolchain.json must be refused.
            (kit / "runtime" / "rt.a").write_bytes(b"tampered")
            with self.assertRaisesRegex(Refused, "kit file runtime/rt.a mismatch"):
                seed.verify_seed_kit(kit, seed_inventory=inv)

    def test_seed_build_metadata_contradiction_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            kit, _, sha = make_fake_seed_kit(root, "#!/bin/sh\nexit 0\n")
            (kit / "hirsel-build.json").write_text(json.dumps({"hirsel_sha256": "f" * 64}) + "\n")
            with self.assertRaisesRegex(Refused, "contradicts observed seed binary"):
                seed.verify_seed_kit(kit, seed_sha256=sha)

    def test_source_manifest_excludes_checkout_path_and_detects_body_edit(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
            c1 = make_fake_compiler_root(Path(a))
            c2 = make_fake_compiler_root(Path(b))
            m1 = seed.compute_source_manifest(c1)
            m2 = seed.compute_source_manifest(c2)
            self.assertEqual(m1["manifest_sha256"], m2["manifest_sha256"])
            self.assertEqual(m1["unit_count"], 3)

            (c2 / "hirsel-compiler" / "liveness.hirsel").write_text("pub fn f() -> u64 { 2 }\n")
            m3 = seed.compute_source_manifest(c2)
            self.assertNotEqual(m1["manifest_sha256"], m3["manifest_sha256"])


@unittest.skipUnless(sys.platform == "linux" and platform.machine() == "x86_64", "Linux x86-64 static ELF test")
class CycleLifecycleTest(unittest.TestCase):
    def test_cycle_promotion_failed_build_and_tamper_refusal(self):
        e2 = cases.resolve_case("e2")
        base_elf = make_session_candidate("check", 65, b"3:27: literal out of range for u8\n")
        mut_elf = make_session_candidate("check", 65, b"4:28: literal out of range for u8\n")

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            comp = make_fake_compiler_root(root)
            (root / "base.elf").write_bytes(base_elf)
            (root / "mut.elf").write_bytes(mut_elf)
            mode_file = root / "seed_mode"
            mode_file.write_text("base")

            # Fake seed script mimics `hirsel build hirsel-compiler ... -o OUT`.
            seed_script = f"""#!/usr/bin/env python3
import shutil, sys
from pathlib import Path
mode = Path({str(mode_file)!r}).read_text().strip()
if mode == "fail":
    sys.stderr.write("compile error: synthetic failure\\n")
    sys.exit(1)
if mode == "admit_fail":
    sys.stderr.write("admission refused: load1=50.0\\n")
    sys.exit(75)
out = Path(sys.argv[sys.argv.index("-o") + 1])
src = Path({str(root / "base.elf")!r}) if mode == "base" else Path({str(root / "mut.elf")!r})
shutil.copyfile(src, out)
"""
            kit, inv, _ = make_fake_seed_kit(root, seed_script)
            runner_log = root / "runner.log"
            runner_script = root / "runner.sh"
            runner_script.write_text(
                f"#!/bin/sh\necho invoked >> {str(runner_log)!r}\nexec \"$@\"\n", encoding="utf-8"
            )
            runner_script.chmod(0o755)

            state = root / "state"
            # 1. Baseline passes and promotes last_good.
            ok, rec1 = runner.run_cycle(
                e2,
                compiler_root=comp,
                seed_kit=kit,
                state_dir=state,
                seed_inventory=inv,
                runner_cmd=str(runner_script),
                use_bwrap=False,
            )
            self.assertTrue(ok, rec1)
            self.assertEqual(rec1["status"], "passed")
            self.assertTrue(rec1["candidate_launched"])
            self.assertTrue(rec1["last_good_promoted"])
            self.assertEqual(rec1["launch"]["protocol"], "session v1")
            self.assertEqual([r["mode"] for r in rec1["launch"]["requests"]], ["check"])
            base_sha = rec1["build"]["candidate_sha256"]
            self.assertEqual(base_sha, sha256_bytes(base_elf))
            self.assertEqual(runner_log.read_text().splitlines(), ["invoked"])

            # 2. Unchanged candidate refused when require_changed_from matches.
            ok_same, rec_same = runner.run_cycle(
                e2,
                compiler_root=comp,
                seed_kit=kit,
                state_dir=state,
                seed_inventory=inv,
                require_changed_from=base_sha,
                use_bwrap=False,
            )
            self.assertFalse(ok_same)
            self.assertEqual(rec_same["status"], "unchanged_candidate_refused")
            self.assertFalse(rec_same["candidate_launched"])

            # 3. Failed build never launches stale candidate and preserves last_good.
            mode_file.write_text("fail")
            ok_fail, rec_fail = runner.run_cycle(
                e2,
                compiler_root=comp,
                seed_kit=kit,
                state_dir=state,
                seed_inventory=inv,
                use_bwrap=False,
            )
            self.assertFalse(ok_fail)
            self.assertEqual(rec_fail["status"], "build_failed")
            self.assertFalse(rec_fail["candidate_launched"])
            self.assertEqual(rec_fail["last_good_after"], base_sha)

            # 3b. Runner admission refusal (exit 75) stays distinct from build_failed and preserves last_good.
            mode_file.write_text("admit_fail")
            ok_adm, rec_adm = runner.run_cycle(
                e2,
                compiler_root=comp,
                seed_kit=kit,
                state_dir=state,
                seed_inventory=inv,
                use_bwrap=False,
            )
            self.assertFalse(ok_adm)
            self.assertEqual(rec_adm["status"], "admission_refused")
            self.assertFalse(rec_adm["candidate_launched"])
            self.assertEqual(rec_adm["last_good_after"], base_sha)

            # 4. Mutated candidate builds new ELF, launches, and produces predicted mutated refusal.
            mode_file.write_text("mut")
            ok_mut, rec_mut = runner.run_cycle(
                e2,
                compiler_root=comp,
                seed_kit=kit,
                state_dir=state,
                seed_inventory=inv,
                require_changed_from=base_sha,
                expected_override=e2.mutated_expected,
                promote_on_pass=False,
                use_bwrap=False,
            )
            self.assertTrue(ok_mut, rec_mut)
            self.assertNotEqual(rec_mut["build"]["candidate_sha256"], base_sha)
            self.assertEqual(rec_mut["last_good_after"], base_sha)

            # 5. Tampered staged binary refused before launch.
            staged = Path(rec1["run_dir"]) / "staged" / "candidate"
            staged.chmod(0o644)
            with self.assertRaisesRegex(Refused, "refusing writable candidate"):
                runner.SealedSession(Path(rec1["run_dir"]) / "launch_record.json", root / "env1", use_bwrap=False)
            data = bytearray(staged.read_bytes())
            data[-1] ^= 1
            staged.write_bytes(bytes(data))
            staged.chmod(0o555)
            with self.assertRaisesRegex(Refused, "stale or tampered candidate"):
                runner.SealedSession(Path(rec1["run_dir"]) / "launch_record.json", root / "env2", use_bwrap=False)

    def test_bwrap_session_isolates_candidate(self):
        if not runner.BWRAP.is_file():
            self.skipTest("bwrap not installed")
        elf = make_session_candidate("graph", 0, b"frame size 8\n")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cand = root / "candidate"
            cand.write_bytes(elf)
            cand.chmod(0o555)
            rec = root / "launch_record.json"
            runner.seal_launch_record(
                rec,
                case_name="e1",
                candidate_path=cand,
                candidate_sha256=sha256_bytes(elf),
                source_manifest_sha256="0" * 64,
                seed_info={"seed_sha256": "1" * 64, "kit_manifest_sha256": "2" * 64},
                subject_fixture="e1_failure_edge.graph",
                subject_sha256="3" * 64,
                namespace_dir=root / "env",
            )
            sess = runner.SealedSession(rec, root / "env", use_bwrap=True)
            try:
                reply = sess.request("graph", b"graph v1\n")
            except Refused as exc:
                if "Operation not permitted" in str(exc):
                    self.skipTest("user namespaces unavailable in this container")
                raise
            launch = sess.close()
            self.assertEqual(launch["isolation"], "bwrap-unshare-all")
            self.assertEqual(reply["status"], 0)
            self.assertEqual(reply["body"], "frame size 8\n")
            self.assertEqual(launch["exit_rc"], 0)
            self.assertEqual(launch["candidate_sha256_after"], sha256_bytes(elf))

    def test_session_reply_for_other_request_is_refused(self):
        elf = make_session_candidate("graph", 0, b"frame size 8\n")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cand = root / "candidate"
            cand.write_bytes(elf)
            cand.chmod(0o555)
            rec = root / "launch_record.json"
            runner.seal_launch_record(
                rec,
                case_name="e2",
                candidate_path=cand,
                candidate_sha256=sha256_bytes(elf),
                source_manifest_sha256="0" * 64,
                seed_info={"seed_sha256": "1" * 64, "kit_manifest_sha256": "2" * 64},
                subject_fixture="e2_literal_refusal.hirsel",
                subject_sha256="3" * 64,
                namespace_dir=root / "env",
            )
            sess = runner.SealedSession(rec, root / "env", use_bwrap=False)
            with self.assertRaisesRegex(Refused, "does not answer request 1 \\(check\\)"):
                sess.request("check", b"fn f() {}\n")

if __name__ == "__main__":
    unittest.main()
