#!/usr/bin/env python3
"""Unit tests for tools/compiler-cycle and tools/compiler_cycle."""

from __future__ import annotations

import contextlib
import fcntl
import io
import json
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, call, patch

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import cases, cli, construction, declared, minimum, runner, scoped, seed, session  # noqa: E402
from tools.compiler_cycle.errors import Refused  # noqa: E402
from tools.tests import checker_custody, generation_platform  # noqa: E402
from tools.lib.hashutil import sha256_bytes, sha256_file  # noqa: E402


def make_static_x86_64_elf(stdout: bytes = b"", rc: int = 0, *, read_once: bool = False, echo_image: bool = False) -> bytes:
    """Write stdout, read stdin and exit rc."""
    vaddr_base = 0x400000
    header_size = 64 + 56
    code = bytearray()
    patch_at = None
    if stdout or echo_image:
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
    if not read_once:
        code.extend(bytes([0x7F, (-(len(loop) + 2)) & 0xFF]))  # jg loop
    code.extend(b"\xb8\x3c\x00\x00\x00")  # mov eax, 60 (SYS_exit)
    code.extend(b"\xbf" + struct.pack("<I", rc & 0xFF))  # mov edi, rc
    code.extend(b"\x0f\x05")  # syscall
    if echo_image:
        struct.pack_into("<Q", code, patch_at, vaddr_base)
        struct.pack_into("<I", code, patch_at + 9, header_size + len(code))
    elif patch_at is not None:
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


class FixturesAndParsersTest(unittest.TestCase):
    def test_cold_walk_uses_only_the_callers_bindings_and_keeps_duplicate_edges(self):
        raw, _ = cases.load_pinned_fixture(cases.resolve_case("e3").subject_fixture)
        steps = {rev.label: rev for rev in scoped.revisions("e3", raw)}
        baseline = scoped.cold_walk(steps["cold"])
        retarget = scoped.cold_walk(steps["retarget"])
        self.assertEqual(steps["cold"].request()[0], steps["retarget"].request()[0])
        self.assertEqual(baseline.edges[4], [2, 2])
        self.assertEqual(baseline.pending, [4, 2, 0])
        self.assertEqual(retarget.pending, [4, 2, 1])
        self.assertEqual(scoped.cold_walk(steps["root"]).pending, [3, 1])
        self.assertEqual(scoped.cold_walk(steps["missing_alias"]).refusal, "bridge.api:1:29: unknown function")
        # A stale closure with identical cardinality and image must be refused.
        stale = {"root": 4, "members": [{"id": i} for i in baseline.pending], "declarations": []}
        with self.assertRaisesRegex(Refused, "demand closure"):
            scoped.verify_reach(steps["retarget"], retarget, {"reach": stale}, b"")
        lost = scoped.cold_walk(steps["lost"])
        self.assertEqual(lost.missing, 0)
        self.assertIsNone(scoped.cold_walk(steps["unreachable_loss"]).missing)
        for pending, status in (([4, 2, 1], 70), (lost.pending, 0)):
            fault = "demanded body unavailable"
            reply = {"status": status, "body": fault + "\n",
                     "meta": {"missing": 0, "pending": pending, "error": fault, "retained": {}}}
            with self.assertRaises(Refused):
                scoped.verify_refusal(steps["lost"], lost, reply, {})

    def test_ripple_distinguishes_changed_specialization_and_refuses_a_declined_patch(self):
        raw, _ = cases.load_pinned_fixture(cases.resolve_case("e5").subject_fixture)
        steps = {rev.label: rev for rev in scoped.revisions("e5", raw)}
        cold, header = (scoped.cold_walk(steps[label]) for label in ("cold", "header"))
        self.assertEqual(cold.edges[2], [0, 5])
        self.assertEqual(cold.names[5], "common.identity.id[F11]")
        self.assertEqual(header.names[5], "common.identity.id[F8]")
        self.assertEqual(header.names[6], cold.names[6])
        self.assertEqual(scoped.cold_walk(steps["fixed_header"]).pending, [3, 6])
        with self.assertRaisesRegex(Refused, "requires repaired"):
            scoped.verify_link(steps["header"], {"relink": "full"},
                               [{"id": i} for i in header.pending], cold.pending)

    def test_equal_output_does_not_cover_rechecks_recompiles_or_relinks(self):
        cold = {
            "checked": 5, "reused": 0, "retained": {"bodies": 5},
            "compile": {"compiled": 3, "reused": 0, "generated": 1},
            "layout": {"rewritten": 4, "kept": 0}, "relink": "full",
        }
        warm = {
            "checked": 0, "reused": 5, "retained": {"bodies": 5},
            "compile": {"compiled": 0, "reused": 3, "generated": 1},
            "layout": {"rewritten": 0, "kept": 4}, "relink": "repaired",
        }
        base = {
            "run_dir": "cold", "candidate_launched": True, "source_manifest": "source",
            "subject": "program", "observed": {"rc": 42}, "last_good_after": "compiler",
            "last_good_promoted": True,
            "build": {"candidate_sha256": "compiler", "producer_request": 1, "work": cold},
        }
        repeat = dict(base, run_dir="warm", last_good_promoted=False,
                      build=dict(base["build"], producer_request=2, work=warm))
        runner._check_unchanged(base, repeat)
        for bad in (
            dict(warm, checked=1, reused=4),
            dict(warm, compile={"compiled": 1, "reused": 2, "generated": 1}),
            dict(warm, layout={"rewritten": 1, "kept": 3}),
            dict(warm, relink="full"),
            dict(warm, reused=0),
        ):
            with self.subTest(work=bad), self.assertRaisesRegex(Refused, "did not reuse"):
                runner._check_unchanged(base, dict(repeat, build=dict(repeat["build"], work=bad)))

    def test_tampered_fixture_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "fixtures"
            shutil.copytree(cases.FIXTURES_DIR, copy)
            victim = copy / "e1_failure_edge.graph"
            victim.write_bytes(victim.read_bytes() + b"\n")
            with self.assertRaisesRegex(Refused, "fixture digest mismatch"):
                cases.load_pinned_fixture("e1_failure_edge.graph", copy)

    def test_construction_keeps_earlier_flow_homes_and_resume(self):
        case = cases.resolve_case("e1-construction")
        raw, digest = cases.load_pinned_fixture(case.subject_fixture)
        self.assertEqual(digest, "050d95cc561c9f8f61c5f7634f57183597fdcc4dda21b11e4feae3e148e0e4bf")
        self.assertEqual(construction.cleanup_names(raw.decode(), "b1"), {"a3"})
        self.assertEqual(case.mutation, cases.resolve_case("e1").mutation)
        base, edit = case.baseline_expected, case.mutated_expected
        for key in ("after", "sites", "resume"):
            self.assertEqual([k for k in base[key] if base[key][k] != edit[key][k]], ["6"])
            self.assertEqual(base[key]["6"], [*edit[key]["6"], "a3"])
            self.assertIn("a3", edit[key]["4"])
        self.assertEqual(edit["homes"]["a3"], 56)
        for omitted, report in ((False, base), (True, edit)):
            witness = {"graph": raw.decode(), "report": report, "first": 4, "second": 6, "failure": "b1"}
            construction.check_source(witness, omitted)
            self.assertEqual(witness["cleanup_name"], "a3")
        construction.check_capture(edit, 4, 6)
        with self.assertRaisesRegex(Refused, "frame or homes"):
            construction.check_capture(dict(edit, frame_size=56), 4, 6)
        with self.assertRaisesRegex(Refused, "resume plan"):
            construction.check_capture(dict(edit, resume=base["resume"]), 4, 6)
        for key in ("after", "sites", "resume"):
            stale = dict(edit, **{key: {**edit[key], "4": edit[key]["4"][:-1]}})
            self.assertTrue(cases.check_expectation(case, stale, edit, "lost flow"))

    def test_construction_finds_calls_by_callee_and_refuses_bare_propagation(self):
        make = "graph v1\nvalues 0\nb0:\n  raise unwrap\n"
        duo = ("graph v1\nvalues 4\nb0(v0, v1):\n  v2 = call f8 (v0)\n  step fail b1\n"
               "  v3 = call f8 (v1) fail b1\n  return v0\nb1:\n  propagate\n")
        _, _, first, second, target = construction.construction_calls([("f8", make), ("f9", duo)])
        self.assertEqual((first, second, target), (0, 2, "b1"))
        with self.assertRaisesRegex(Refused, "0 drops"):
            construction.cleanup_names(duo, target)
        cleanup = duo.replace("  propagate", "  call f5 (v2)\n  propagate")
        self.assertEqual(construction.cleanup_names(cleanup, target), {"v2"})
        before = {"graph_sha256": "same", "second": second, "cleanup_name": "v2",
                  "report": {"after": {"1": ["v2"], "2": ["v2"]}, "sites": {"1": ["v2"], "2": ["v2"]}}}
        after = dict(before, report={"after": {"1": ["v2"], "2": []}, "sites": {"1": ["v2"], "2": []}})
        construction.check_source_edit(before, after)
        after["report"]["sites"]["1"] = []
        with self.assertRaisesRegex(Refused, "sites delta"):
            construction.check_source_edit(before, after)

    def test_cleanup_also_read_on_success_is_not_a_failure_only_witness(self):
        graph = (
            "graph v1\nvalues 4\nb0(v0, v1):\n  v2 = call f0 (v0) fail b1\n"
            "  v3 = call f0 (v1) fail b2\n  return v2\nb1:\n  propagate\nb2:\n  call f3 (v2)\n  jump b1\n"
        )
        after, sites = construction.source_rows(graph, False)
        self.assertEqual((after, sites), construction.source_rows(graph, True))
        report = {"after": after, "sites": sites, "frame_size": 32, "homes": {"v1": 16, "v2": 24},
                  "resume": {"0": [], "1": [], "2": []}, "resume_refused": []}
        with self.assertRaisesRegex(Refused, "not failure-only"):
            construction.check_source({"graph": graph, "report": report, "first": 0, "second": 1, "failure": "b2"}, False)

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

    def test_signed_minimum_requires_the_minus_and_exact_unaffected_comparisons(self):
        case = cases.resolve_case("e2-minimum")
        subject, pin = cases.load_pinned_fixture(case.subject_fixture)
        control, control_pin = cases.load_pinned_fixture(case.witness_fixture)
        self.assertEqual(pin, "49c2270b3feca6e03d97830fb54c0786e54627bb36cd29ab650bdbf25ed82103")
        self.assertEqual(control_pin, "bb765a8063eb471a9c16ac4e44ab40fb06d3ad3da781b5503b0f10dc31ddcb23")
        ranges = minimum.expectations(subject)
        operands = minimum.expectations(control)
        self.assertEqual(len(ranges), 3)
        self.assertEqual(len(operands), 4)
        self.assertEqual(operands[-1], ["LANG-3", 17, 17, "8", "a shift count from 0 to 7"])
        for col, value, ty in ((16, "-128", "i8"), (17, "-128", "i8"), (16, "128", "i8"), (16, "-128", "u8")):
            new = ["LANG-3", 11, col, value, ty]
            reply = {"range": [*ranges[:2], new, ranges[-1]], "operands": operands}
            observed = minimum.compare(subject, control, reply)
            mismatches = cases.check_expectation(case, observed, case.mutated_expected, "mutation")
            self.assertEqual(bool(mismatches), (col, value, ty) != (16, "-128", "i8"))
            self.assertTrue(cases.check_expectation(case, observed, case.baseline_expected, "baseline"))
        for bad in (operands[:-1], [*operands, operands[-1]], [operands[0], [*operands[1][:3], "255", "u8"], *operands[2:]]):
            with self.assertRaisesRegex(Refused, "literal-operands"):
                minimum.compare(subject, control, {"range": ranges, "operands": bad})

    def test_literal_checks_start_exact_and_only_remove_reported_functions(self):
        source = b"// cases\nfn f() -> u8 { 300 }\nfn g() -> u8 { 1 }\n"
        finding = {"at": "2:16", "rule": "LANG-3", "declared": "300", "required": "u8"}
        error = "2:16: literal out of range for u8"
        refusal = {"status": 65, "body": error + "\n", "meta": {"error": error, "finding": finding}}
        accept = {"status": 0, "body": "accepted: 1 functions\n", "meta": {}}
        client = Mock()
        client.request.side_effect = [refusal, accept]
        self.assertEqual(minimum.findings(source, client), [["LANG-3", 2, 16, "300", "u8"]])
        self.assertEqual(client.request.call_args_list, [
            call("check", source), call("check", b"// cases\n" + b" " * 20 + b"\nfn g() -> u8 { 1 }\n"),
        ])
        for replies, message in (
            ([refusal, refusal], "unexpected literal refusal"),
            ([accept], "inconsistent literal acceptance"),
            ([dict(refusal, meta={"error": error})], "missing literal finding"),
            ([dict(refusal, meta={"error": error, "finding": dict(finding, at="2:17")})], "inconsistent literal location"),
        ):
            client.request.side_effect = replies
            with self.assertRaisesRegex(Refused, message):
                minimum.findings(source, client)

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
    def test_declared_producer_rechecks_the_source_and_independent_pin_after_reuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            compiler = make_fake_compiler_root(root)
            state = root / "state"
            folder = state / "producer"
            folder.mkdir(parents=True)
            image = make_static_x86_64_elf(rc=42)
            (folder / "compiler").write_bytes(image)
            (folder / "compiler").chmod(0o555)
            (folder / "shell").write_bytes(FAKE_SHELL)
            digest = sha256_bytes(image)
            manifest, _ = seed.read_sources(compiler)
            record = {
                "version": 2, "descriptor": FAKE_DESCRIPTOR, "isolation": "bwrap-unshare-all",
                "baseline_manifest_sha256": manifest["manifest_sha256"], "baseline_unit_count": 3,
                "producer_sha256": digest, "producer_bytes": len(image),
                "seed_sha256": digest, "shell_sha256": sha256_bytes(FAKE_SHELL),
                "stages": {k: {"input_sha256": digest, "sha256": digest, "bytes": len(image)}
                           for k in ("c1", "c2", "c3")},
            }
            lock = folder / "record.json"
            lock.write_text(json.dumps(record, sort_keys=True, separators=(",", ":")) + "\n")
            pin = sha256_file(lock)

            def reopen():
                with tempfile.TemporaryDirectory(dir=root) as work:
                    loaded = declared.open_declared(state, pin, compiler, Path(work))
                    return loaded["path"].read_bytes(), loaded["kit"]

            self.assertEqual(reopen(), (image, (FAKE_SHELL, FAKE_DESCRIPTOR)))
            for path, replacement, reason in (
                (compiler / "hirsel-compiler/main.hirsel", b"pub fn main() -> u64 { 2 }", "source manifest"),
                (lock, lock.read_bytes().replace(FAKE_DESCRIPTOR.encode(), b"b" * 64), "independent pin"),
                (folder / "compiler", make_static_x86_64_elf(rc=1), "no longer matches"),
                (folder / "shell", b"another registered shell", "no longer matches"),
            ):
                with self.subTest(path=path):
                    saved = path.read_bytes()
                    mode = path.stat().st_mode
                    path.unlink()
                    with self.assertRaises((Refused, FileNotFoundError)):
                        reopen()
                    path.write_bytes(replacement)
                    path.chmod(mode)
                    with self.assertRaisesRegex(Refused, reason):
                        reopen()
                    path.unlink()
                    path.write_bytes(saved)
                    path.chmod(mode)
            self.assertEqual(reopen(), (image, (FAKE_SHELL, FAKE_DESCRIPTOR)))

    def test_declared_producer_does_not_publish_when_an_input_changes_during_layout(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            compiler = make_fake_compiler_root(root)
            manifest, _ = seed.read_sources(compiler)
            inputs = direct_inputs(root)
            shell = root / "shell"
            shell.write_bytes(FAKE_SHELL)
            image = make_static_x86_64_elf(rc=42)
            digest = sha256_bytes(image)
            stages = {k: {"input_sha256": digest, "sha256": digest, "bytes": len(image)}
                      for k in ("c1", "c2", "c3")}
            stages["c1"]["input_sha256"] = inputs["seed_sha256"]
            lock = root / "lock"
            lock.write_text(json.dumps({
                "version": 2, "descriptor": FAKE_DESCRIPTOR, "isolation": "bwrap-unshare-all",
                "baseline_manifest_sha256": manifest["manifest_sha256"], "baseline_unit_count": 3,
                "producer_sha256": digest, "producer_bytes": len(image), "stages": stages,
                "seed_sha256": inputs["seed_sha256"], "shell_sha256": inputs["shell_sha256"],
            }, sort_keys=True, separators=(",", ":")) + "\n")
            pin = sha256_file(lock)

            def layout(previous, kit, units, dest, **kwargs):
                if dest.name == "c3" and change:
                    shell.write_bytes(b"replaced after verification")
                dest.write_bytes(image)
                dest.chmod(0o555)
                return {"rc": 0, "candidate_sha256": digest, "candidate_bytes": len(image), "layout_ms": 1}

            def publish(out):
                declared.establish_declared(out, compiler, inputs["seed"], shell, lock, pin)

            wrong = {"rc": 0, "candidate_sha256": "0" * 64, "candidate_bytes": len(image), "layout_ms": 1}
            with patch.object(session, "fresh_layout", return_value=wrong) as mismatch:
                with self.assertRaisesRegex(Refused, "c1 differs"):
                    publish(root / "bad")
                mismatch.assert_called_once()
                self.assertFalse((root / "bad").exists())

            with patch.object(session, "fresh_layout", side_effect=layout):
                change = False
                publish(root / "good")
                self.assertEqual((root / "good/producer/compiler").read_bytes(), image)
                self.assertEqual((root / "good/producer/record.json").read_bytes(), lock.read_bytes())
                change = True
                with self.assertRaisesRegex(Refused, "changed during bootstrap"):
                    publish(root / "changed")
                self.assertFalse((root / "changed").exists())
                with self.assertRaisesRegex(Refused, "shell differs"):
                    publish(root / "stale")
                self.assertFalse((root / "stale").exists())

    def test_guest_producer_needs_only_its_declared_sources(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = make_fake_compiler_root(Path(tmp))
            package = root / "hirsel-compiler"
            manifest = package / "hirsel.hcfg"
            manifest.write_text(manifest.read_text().replace(
                '        ("liveness.hirsel", "liveness"),',
                '        ("driver.hirsel", "driver"),\n'
                '        ("test_selection.hirsel", "test_selection"),\n'
                '        ("body.hirsel", "closed"),\n'
                '        ("release_address.hirsel", "release"), ("release.hirsel", "release"),\n'
                '        ("standalone.hirsel", "standalone"),\n'
                '        ("compact.hirsel", "closed"),\n'
                '        ("standalone_sha256.hirsel", "standalone"),',
            ))
            (package / "driver.hirsel").write_bytes(b"pkg fn instances() {}")
            (package / "test_selection.hirsel").write_bytes(b"pub fn select_tests() {}")
            (package / "release_address.hirsel").write_bytes(b"pkg fn revision() {}")
            (package / "body.hirsel").write_bytes(b"fn body() { driver.instances() }")
            (package / "compact.hirsel").write_bytes(b"fn compact() { body() }")
            (package / "standalone_sha256.hirsel").write_bytes(b"fn digest() {}")
            (package / "main.hirsel").unlink()
            selected = seed.guest_producer(package)
            self.assertEqual(selected.units, (
                ("source.lex", (root / "hirsel-source/lex.hirsel").read_bytes()),
                ("driver", b"pkg fn instances() {}"),
                ("test_selection", b"pub fn select_tests() {}"),
                ("closed", b"fn body() { driver.instances() }"),
                ("release", b"pkg fn revision() {}"),
                ("closed", b"fn compact() { body() }"),
                ("standalone", b"fn digest() {}"),
            ))
            with self.assertRaisesRegex(Refused, "missing input: .*main.hirsel"):
                seed.package_units(package)
            for name in ("driver", "test_selection", "release_address", "compact"):
                path = package / f"{name}.hirsel"
                content = path.read_bytes()
                path.unlink()
                with self.assertRaisesRegex(Refused, f"missing input: .*{name}.hirsel"):
                    seed.guest_producer(package)
                path.write_bytes(content)
            staged = root / "staged"
            shutil.copytree(root / "hirsel-source", staged / "hirsel-source")
            selected.write_package(staged / package.name)
            self.assertEqual(seed.guest_producer(staged / package.name).units, selected.units)

    def test_source_manifest_excludes_checkout_path_and_detects_body_edit(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
            c1 = make_fake_compiler_root(Path(a))
            c2 = make_fake_compiler_root(Path(b))
            m1, units = seed.read_sources(c1)
            m2, other = seed.read_sources(c2)
            self.assertEqual(units, other)
            self.assertEqual(m1["manifest_sha256"], m2["manifest_sha256"])
            self.assertEqual(m1["unit_count"], 3)

            (c2 / "hirsel-compiler" / "liveness.hirsel").write_text("pub fn f() -> u64 { 2 }\n")
            m3, edited = seed.read_sources(c2)
            self.assertNotEqual(units, edited)
            self.assertNotEqual(m1["manifest_sha256"], m3["manifest_sha256"])


FAKE_SHELL = b"\x7fELF-registered-shell"
FAKE_DESCRIPTOR = "ab" * 32
PRODUCER_RECORD = {"producer_sha256": "1" * 64, "shell_sha256": "2" * 64, "seed_sha256": "4" * 64}


def direct_inputs(root: Path, c2: bytes | None = None) -> dict:
    c1 = make_static_x86_64_elf(stdout=c2 or make_static_x86_64_elf(echo_image=True))
    executable = root / "seed"
    executable.write_bytes(make_static_x86_64_elf(stdout=c1))
    executable.chmod(0o755)
    return dict(seed=executable, seed_sha256=sha256_file(executable),
                kit=(FAKE_SHELL, FAKE_DESCRIPTOR), shell_sha256=sha256_bytes(FAKE_SHELL))


def resident_fixture(path: Path, edited: Path, drift: Path) -> str:
    """A runner for the resident protocol tests that supplies controlled layout responses."""
    script = f"""#!/usr/bin/env python3
import json, sys
from pathlib import Path

def lay_out(args, data):
    assert args[0] == "--shell" and args[2] == "--descriptor" and args[3] == {FAKE_DESCRIPTOR!r}
    shell = int(args[1])
    assert data[:shell] == {FAKE_SHELL!r}
    sources = data[shell:]
    if sum(int(spec.rsplit(":", 1)[1]) for spec in args[4:]) != len(sources):
        return 64, b"units must be `name:bytes` covering the input\\n"
    if b"BROKEN" in sources:
        return 65, b"liveness:2:1: expected a name\\n"
    if b"{{ 2 }}" in sources:
        return 0, Path({str(edited)!r}).read_bytes()
    if Path({str(drift)!r}).exists():
        return 0, {make_static_x86_64_elf(rc=1)!r}
    return 0, {make_static_x86_64_elf(echo_image=True)!r}

assert sys.argv[-2:] == ["--", "/candidate"]
inp, outp = sys.stdin.buffer, sys.stdout.buffer
assert inp.readline() == b"session v1\\n"
request = 0
while line := inp.readline():
    words = line.decode().split()
    assert words[:2] == ["request", "standalone"]
    request += 1
    status, body = lay_out(words[3:], inp.read(int(words[2])))
    meta = json.dumps({{"mode": "standalone", "request": request}}).encode()
    outp.write(b"response %d %d %d\\n" % (status, len(meta), len(body)) + meta + body)
    outp.flush()
"""
    path.write_text(script, encoding="utf-8")
    path.chmod(0o555)
    return str(path)


@unittest.skipUnless(sys.platform == "linux" and platform.machine() == "x86_64", "Linux x86-64 static ELF test")
class ProducerCycleTest(unittest.TestCase):
    def test_native_answer_and_unrelated_runtime_exit_cannot_replace_last_good(self):
        case = cases.resolve_case("e6")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            comp = make_fake_compiler_root(root)
            edited = root / "edited"
            state = root / "state"
            session.establish_producer(state, compiler_root=comp, **direct_inputs(root))
            fixture = resident_fixture(root / "resident", edited, root / "drift")
            resident = session.open_producer_session(state, runner_cmd=fixture)
            self.addCleanup(resident.abort)
            (comp / "hirsel-compiler/liveness.hirsel").write_text("pub fn f() -> u64 { 2 }\n")

            def cycle(binary, expected):
                edited.write_bytes(binary)
                return runner.run_cycle(case, compiler_root=comp, state_dir=state,
                                        producer_session=resident, expected_override=expected)

            program = make_static_x86_64_elf(rc=42)
            candidate = make_session_candidate("native", 0, program)
            ok, good = cycle(candidate, case.baseline_expected)
            self.assertTrue(ok, good)
            self.assertEqual(good["observed"]["program_sha256"], sha256_bytes(program))
            saved = runner.read_last_good(state)

            ok, stale = cycle(candidate, case.mutated_expected)
            self.assertFalse(ok)
            self.assertEqual(stale["status"], "observation_mismatch")
            self.assertEqual(stale["observed"]["rc"], 42)
            self.assertEqual(runner.read_last_good(state), saved)

            ok, failed = cycle(make_static_x86_64_elf(rc=101, read_once=True), case.mutated_expected)
            self.assertFalse(ok)
            self.assertEqual(failed["status"], "candidate_exited")
            self.assertEqual(failed["launch"]["exit_rc"], 101)
            self.assertIsNone(failed["observed"])
            with self.assertRaisesRegex(Refused, "unexpected candidate exit"):
                runner._check_runtime_failure(case.runtime_failure, failed, good, stale)
            self.assertEqual(runner.read_last_good(state), saved)
            resident.close()

    def test_direct_baseline_requires_pins_and_executes_three_isolated_layouts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            comp = make_fake_compiler_root(root)
            state = root / "state"
            inputs = direct_inputs(root)
            shell = root / "shell"
            shell.write_bytes(FAKE_SHELL)
            log = root / "invocations"
            wrapper = root / "runner"
            wrapper.write_text(
                f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> {str(log)!r}\nexec \"$@\"\n"
            )
            wrapper.chmod(0o755)
            args = ["baseline", "--compiler-root", str(comp), "--state", str(state), "--runner", str(wrapper),
                    "--shell", str(shell), "--shell-sha256", inputs["shell_sha256"], "--descriptor", FAKE_DESCRIPTOR,
                    "--seed", str(inputs["seed"]), "--seed-sha256", inputs["seed_sha256"]]
            for flag, value, reason in (
                ("--seed", str(root / "missing"), inputs["seed_sha256"]),
                ("--seed-sha256", "0" * 64, "seed digest mismatch"),
                ("--seed-sha256", "bad", "64 lowercase hex"),
                ("--shell-sha256", "0" * 64, "shell digest mismatch"),
                ("--descriptor", "bad", "64 lowercase hex"),
            ):
                wrong = args.copy()
                wrong[wrong.index(flag) + 1] = value
                with self.subTest(flag=flag), contextlib.redirect_stderr(io.StringIO()) as err:
                    self.assertEqual(cli.main(wrong), 2)
                    self.assertIn(reason, err.getvalue())
                    self.assertFalse(log.exists())
                    self.assertFalse((state / "producer").exists())
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(cli.main(args), 0)
            calls = log.read_text().splitlines()
            self.assertEqual(len(calls), 3)
            for name, cmd in zip(("seed", "c1", "c2"), calls):
                self.assertIn("/usr/bin/bwrap --unshare-all --clearenv", cmd)
                self.assertIn(f"/{name} /candidate -- /candidate standalone --shell {len(FAKE_SHELL)} "
                              f"--descriptor {FAKE_DESCRIPTOR} source.lex:", cmd)
            loaded = session.load_producer(state)
            record = loaded["record"]
            self.assertEqual(loaded["path"].read_bytes(), make_static_x86_64_elf(echo_image=True))
            self.assertNotEqual(record["stages"]["c1"]["sha256"], record["producer_sha256"])
            self.assertEqual(record["stages"]["c2"]["sha256"], record["stages"]["c3"]["sha256"])
            inputs["seed"].write_bytes(inputs["seed"].read_bytes() + b"changed")
            with contextlib.redirect_stderr(io.StringIO()) as err:
                self.assertEqual(cli.main(args), 2)
                self.assertIn("seed digest mismatch", err.getvalue())
            self.assertEqual(log.read_text().splitlines(), calls)
            self.assertEqual(session.load_producer(state), loaded)

    def test_changed_predecessor_and_stale_record_cannot_replace_the_producer(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            comp = make_fake_compiler_root(root)
            state = root / "state"
            inputs = direct_inputs(root)
            record = session.establish_producer(state, compiler_root=comp, **inputs)
            wrapper = root / "wrapper"
            wrapper.write_text(
                "#!/bin/sh\nset -e\n\"$@\"\n"
                "for arg do case $arg in */c1) chmod u+w \"$arg\"; echo changed >> \"$arg\"; "
                "chmod a-w \"$arg\";; esac; done\n"
            )
            wrapper.chmod(0o755)
            with self.assertRaisesRegex(Refused, "c1 no longer matches"):
                session.establish_producer(state, compiler_root=comp, runner_cmd=str(wrapper), **inputs)
            self.assertEqual(session.load_producer(state)["record"], record)
            saved = state / "producer/record.json"
            record["stages"]["c3"]["input_sha256"] = record["seed_sha256"]
            saved.write_text(json.dumps(record))
            with self.assertRaisesRegex(Refused, "broken producer chain at c3"):
                session.open_producer_session(state)
            saved.write_text(json.dumps({"version": 1}))
            with self.assertRaisesRegex(Refused, "unsupported producer record"):
                session.open_producer_session(state)

    def test_nonconvergent_or_failed_layout_never_publishes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            comp = make_fake_compiler_root(root)
            state = root / "state"
            for c2, reason in ((make_static_x86_64_elf(stdout=make_static_x86_64_elf()), "no fixpoint"),
                               (make_static_x86_64_elf(rc=65), "c3 layout failed"),
                               (b"not an executable", "ELF executable")):
                with self.subTest(reason=reason), self.assertRaisesRegex(Refused, reason):
                    session.establish_producer(state, compiler_root=comp, **direct_inputs(root, c2))
                with self.assertRaisesRegex(Refused, "no baseline producer"):
                    session.load_producer(state)

    def test_edit_refusal_admission_revert_and_tamper(self):
        e2 = cases.resolve_case("e2")
        mut_elf = make_session_candidate("check", 65, b"4:28: literal out of range for u8\n")

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            comp = make_fake_compiler_root(root)
            (root / "mut.elf").write_bytes(mut_elf)
            drift = root / "drift"
            fixture = resident_fixture(root / "resident", root / "mut.elf", drift)
            runner_log = root / "runner.log"
            admit = root / "admit"
            runner_script = root / "runner.sh"
            runner_script.write_text(
                f"#!/bin/sh\necho invoked >> {str(runner_log)!r}\n"
                f"if [ -e {str(admit)!r} ]; then echo 'G-110 refused: load1=50' >&2; exit 75; fi\nexec {fixture!r} \"$@\"\n",
                encoding="utf-8",
            )
            runner_script.chmod(0o755)
            state = root / "state"
            session.establish_producer(state, compiler_root=comp, **direct_inputs(root))
            # Every layout below goes to this one resident producer, started once by the runner.
            sess = session.open_producer_session(state, runner_cmd=str(runner_script))

            def cycle(producer_session=sess, **kwargs):
                return runner.run_cycle(e2, compiler_root=comp, state_dir=state, use_bwrap=False,
                                        producer_session=producer_session, **kwargs)

            # 1. An edit lays out to a new executable whose session answers the predicted refusal.
            liveness = comp / "hirsel-compiler" / "liveness.hirsel"
            liveness.write_text("pub fn f() -> u64 { 2 }\n")
            ok, rec1 = cycle(expected_override=e2.mutated_expected)
            self.assertTrue(ok, rec1)
            self.assertTrue(rec1["candidate_launched"])
            self.assertTrue(rec1["last_good_promoted"])
            self.assertEqual([r["mode"] for r in rec1["launch"]["requests"]], ["check"])
            edit_sha = rec1["build"]["candidate_sha256"]
            self.assertEqual(edit_sha, sha256_bytes(mut_elf))

            ok_same, rec_same = cycle(require_changed_from=edit_sha)
            self.assertEqual((ok_same, rec_same["status"], rec_same["candidate_launched"]),
                             (False, "unchanged_candidate_refused", False))

            # 2. An invalid edit is refused by the producer; nothing launches and last_good stays.
            liveness.write_text("pub fn f() -> u64 { 2 }\nBROKEN\n")
            ok_fail, rec_fail = cycle()
            self.assertEqual((ok_fail, rec_fail["status"], rec_fail["candidate_launched"]),
                             (False, "build_failed", False))
            self.assertIn("expected a name", rec_fail["build"]["stderr_tail"])
            self.assertEqual(rec_fail["last_good_after"], edit_sha)

            # 3. A runner admission refusal of a new session stays distinct from a refused edit.
            admit.touch()
            refused = session.open_producer_session(state, runner_cmd=str(runner_script))
            ok_adm, rec_adm = cycle(producer_session=refused)
            refused.abort()
            self.assertEqual((ok_adm, rec_adm["status"], rec_adm["candidate_launched"]),
                             (False, "admission_refused", False))
            admit.unlink()

            # 4. Reverted sources must lay out to the producer byte for byte, or nothing launches.
            liveness.write_text("pub fn f() -> u64 { 1 }\n")
            drift.touch()
            ok_rev, rec_rev = cycle()
            self.assertEqual((ok_rev, rec_rev["status"], rec_rev["candidate_launched"]),
                             (False, "baseline_not_reproduced", False))
            self.assertEqual(rec_rev["last_good_after"], edit_sha)

            # 5. A writable or byte-flipped sealed candidate is refused before launch.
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

            # The resident producer served every layout from one runner invocation.
            self.assertEqual(runner_log.read_text().splitlines(), ["invoked", "invoked"])

            # 6. A producer changed while it serves is refused at close, and before any new session.
            kept = state / "producer" / "compiler"
            kept.chmod(0o755)
            kept.write_bytes(kept.read_bytes() + b"# changed\n")
            kept.chmod(0o555)
            with self.assertRaisesRegex(Refused, "changed while it served"):
                sess.close()
            with self.assertRaisesRegex(Refused, "no longer matches"):
                session.open_producer_session(state)

    def test_generation_platform_reads_only_the_running_image(self):
        generation_platform.reads_only_the_running_image(self)

    def test_generation_platform_inherits_only_the_held_lease(self):
        generation_platform.inherits_only_the_held_lease(self)

    def test_private_checker_refuses_invalid_delivery(self):
        checker_custody.refusals(self)

    def test_private_checker_static_entry_retains_only_the_held_root(self):
        entry = checker_custody.entry()
        pin = sha256_file(entry)
        with tempfile.TemporaryDirectory() as tmp, patch.object(session, "_CHECKER_IMAGE_SHA256", pin):
            area = Path(tmp)
            with session._CheckerRoot(area) as held:
                original, = area.iterdir()
                expected = original.stat()
                observer = os.open(original, os.O_RDONLY | os.O_DIRECTORY)
                self.addCleanup(os.close, observer)
                for turn in range(2):
                    with session._CheckerSession(entry.read_bytes(), held) as client:
                        reply = client.request("check", b"")
                        self.assertEqual(reply["body"], struct.pack("<QQ", expected.st_dev, expected.st_ino))
                    with self.assertRaises(BlockingIOError):
                        fcntl.flock(observer, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    if turn == 0:
                        original.rename(area / "moved")
                        original.mkdir(mode=0o700)
                        with self.assertRaisesRegex(Refused, "pin"):
                            session._CheckerSession(entry.read_bytes() + b"x", held)
                with self.assertRaisesRegex(Refused, "closed without response"):
                    with session._CheckerSession(entry.read_bytes(), held) as client:
                        client.request("wrong", b"")
                self.assertEqual(list(original.iterdir()), [])
            fcntl.flock(observer, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_private_checker_files_refuse_aliases_and_replacement(self):
        image = checker_custody.law_image("HIRSEL_CHECKER_FILES")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "mounted").mkdir(mode=0o700)
            source = root / "same-device"
            source.mkdir(mode=0o700)
            command = [*session._isolation(), "--bind", root, "/fixture",
                       "--bind", source, "/fixture/mounted", "--ro-bind", image,
                       "/probe", "--", "/probe"]
            subprocess.run(command, env={}, check=True, timeout=10)
            self.assertEqual(list(source.iterdir()), [])

    def test_private_checker_root_holds_the_same_lock_through_exit(self):
        with tempfile.TemporaryDirectory() as tmp:
            area = Path(tmp)
            with session._CheckerRoot(area) as held:
                original, = area.iterdir()
                observer = os.open(original, os.O_RDONLY | os.O_DIRECTORY)
                self.addCleanup(os.close, observer)
                with self.assertRaises(BlockingIOError):
                    fcntl.flock(observer, fcntl.LOCK_EX | fcntl.LOCK_NB)
                fd = held._checked()
                self.assertFalse(os.get_inheritable(fd))
                other = area / "other"
                other.mkdir(mode=0o700)
                replacement = os.open(other, os.O_RDONLY | os.O_DIRECTORY)
                try:
                    os.dup2(replacement, fd, inheritable=False)
                    with self.assertRaisesRegex(Refused, "invalid private checker root"):
                        held._checked()
                finally:
                    os.close(replacement)
            with self.assertRaises(OSError):
                os.fstat(fd)
            fcntl.flock(observer, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_private_checker_image_is_sealed_before_handoff(self):
        with tempfile.TemporaryDirectory() as tmp, session._CheckerRoot(Path(tmp)) as held:
            image = make_static_x86_64_elf()
            def inspect(*args, pass_fds, **kwargs):
                fd, = pass_fds
                self.assertNotEqual(fd, held._checked())
                self.assertEqual(os.pread(fd, len(image), 0), image)
                with self.assertRaises(PermissionError):
                    os.pwrite(fd, b"x", 0)
                raise Refused("observed sealed image")

            with patch.object(session, "_CHECKER_IMAGE_SHA256", sha256_bytes(image)), \
                    patch.object(session, "_isolation", return_value=[]), \
                    patch.object(session.subprocess, "Popen", side_effect=inspect), \
                    self.assertRaisesRegex(Refused, "observed sealed image"):
                session._CheckerSession(image, held)

    def test_private_checker_handoff_is_bound_and_closes_on_exec(self):
        # The synthetic entry checks the real namespace, ancillary data and
        # exec boundary. Only its interpreter is added to the test sandbox.
        image = b"""#!/python -IS
import array, os, socket, stat, struct, subprocess, sys
s = socket.socket(fileno=0)
assert not os.path.exists('/proc/self/fd')
assert s.send(b'R') == 1
data, ancillary, flags, _ = s.recvmsg(1, socket.CMSG_LEN(4), socket.MSG_CMSG_CLOEXEC)
assert data == b'D' and not flags & (socket.MSG_TRUNC | socket.MSG_CTRUNC)
[(level, kind, value)] = ancillary
assert (level, kind) == (socket.SOL_SOCKET, socket.SCM_RIGHTS)
[held] = array.array('i', value)
assert not os.get_inheritable(held)
st = os.fstat(held)
assert stat.S_ISDIR(st.st_mode) and stat.S_IMODE(st.st_mode) == 0o700
assert st.st_uid == os.geteuid() and st.st_nlink > 0
assert s.recv(16, socket.MSG_WAITALL) == struct.pack('<QQ', st.st_dev, st.st_ino)
probe = 'import os,sys; os.fstat(int(sys.argv[1]))'
child = subprocess.run(['/python', '-ISc', probe, str(held)], close_fds=False, capture_output=True)
assert child.returncode != 0 and b'Bad file descriptor' in child.stderr
os.close(held)
assert s.send(b'A') == 1
assert sys.stdin.buffer.readline() == b'session v1\\n'
assert sys.stdin.buffer.readline() == b'request check 0\\n'
body = f'{st.st_dev} {st.st_ino}'.encode()
sys.stdout.buffer.write(b'response 0 2 %d\\n{}' % len(body) + body)
sys.stdout.buffer.flush()
assert not sys.stdin.buffer.read()
"""
        prefix = session._isolation() + ["--ro-bind", "/usr/bin/python3", "/python"]
        with tempfile.TemporaryDirectory() as tmp, patch.object(session, "_isolation", return_value=prefix):
            area = Path(tmp)
            with session._CheckerRoot(area) as held:
                original, = area.iterdir()
                expected = original.stat()
                with self.assertRaisesRegex(Refused, "unbound"):
                    session._CheckerSession(image, held)
                with patch.object(session, "_CHECKER_IMAGE_SHA256", sha256_bytes(image)):
                    with self.assertRaisesRegex(Refused, "pin"):
                        session._CheckerSession(image + b"# changed", held)
                    with self.assertRaisesRegex(Refused, "missing"):
                        session._CheckerSession(image, None)
                    with patch.object(platform, "machine", return_value="aarch64"):
                        with self.assertRaisesRegex(Refused, "target"):
                            session._CheckerSession(image, held)
                    # A second launch must keep the original open directory.
                    for turn in range(2):
                        with session._CheckerSession(image, held) as client:
                            reply = client.request("check", b"")
                            self.assertEqual(reply["body"], f"{expected.st_dev} {expected.st_ino}".encode())
                        if turn == 0:
                            original.rename(area / "moved")
                            original.mkdir(mode=0o700)
                    (area / "moved").chmod(0o755)
                    with self.assertRaisesRegex(Refused, "root"):
                        session._CheckerSession(image, held)
                    (area / "moved").chmod(0o700)
                with patch.object(session, "_CHECKER_IMAGE_SHA256", sha256_bytes(b"#!/python -IS\n")):
                    with self.assertRaisesRegex(Refused, "handoff"):
                        session._CheckerSession(b"#!/python -IS\n", held)
                self.assertEqual(list((area / "moved").iterdir()), [])
                self.assertEqual(list(original.iterdir()), [])
            with patch.object(session, "_CHECKER_IMAGE_SHA256", sha256_bytes(image)):
                with self.assertRaisesRegex(Refused, "closed private checker root"):
                    session._CheckerSession(image, held)

    def test_bwrap_session_isolates_candidate(self):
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
                producer_record=PRODUCER_RECORD,
                subject_fixture="e1_failure_edge.graph",
                subject_sha256="3" * 64,
                namespace_dir=root / "env",
            )
            sess = runner.SealedSession(rec, root / "env", use_bwrap=True)
            reply = sess.request("graph", b"graph v1\n")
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
                producer_record=PRODUCER_RECORD,
                subject_fixture="e2_literal_refusal.hirsel",
                subject_sha256="3" * 64,
                namespace_dir=root / "env",
            )
            sess = runner.SealedSession(rec, root / "env", use_bwrap=False)
            with self.assertRaisesRegex(Refused, "does not answer request 1 \\(check\\)"):
                sess.request("check", b"fn f() {}\n")

if __name__ == "__main__":
    unittest.main()
