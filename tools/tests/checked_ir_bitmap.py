#!/usr/bin/env python3
"""End-to-end verification suite for checked-IR liveness.bitmap.

Covers:
1. C2==C3 fixed point and byte-identical image with/without --evidence-def.
2. Cold vs warm determinism in one resident session.
3. Success -> placement refusal -> repair with zero evidence on refusal.
4. Native compiled boundary execution of actual liveness.words_for and liveness.tail_mask.
5. `python3 -B tools/self-hosting/verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --explain --no-cache`.
6. Real compiler mutation witnesses at 65 (words_for) and 64 (tail_mask).
7. Negative controls: timeout -> inconclusive, unknown --only, tampered verify.json,
   tampered contract file, static validator/decoder negative tests.
8. Zero proof-tool dependency for ordinary standalone builds (empty PATH).
9. `--out` publishes the proof bundle atomically only on success; moved into an empty
   directory with the image beside it, native `hirsel verify --recheck` proves it offline.
10. Native `hirsel verify --recheck` refuses a tampered ELF, tampered evidence, a missing
   dependency, a wrong theorem statement and a bad proof value.
"""

from __future__ import annotations

import inspect
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))

from tools.compiler_cycle import development, session as producer
from tools.compiler_cycle.cache import staged_hirsel
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.seed import read_sources
import verify_cli

BOUNDARY_POINTS = [0, 1, 2, 63, 64, 65, 127, 128, 129, (1 << 64) - 1]


def _expected_words(n: int) -> int:
    return 1 if n == 0 else (n + 63) // 64


def _expected_tail_mask(n: int, w: int) -> int:
    used = n - (w - 1) * 64
    return (1 << 64) - 1 if used >= 64 else (1 << used) - 1


def _run_cmd(cmd: list[str], *, cwd: Path = ROOT, env: dict[str, str] | None = None,
             timeout: float = 300) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)


def _check_boundary_execution(c3_path: Path, c3_sha: str, kit: tuple[bytes, str], work: Path) -> None:
    ir_src = (ROOT / "compiler/hirsel-compiler/ir.hirsel").read_bytes()
    liveness_src = (ROOT / "compiler/hirsel-compiler/liveness.hirsel").read_bytes()
    checks = []
    for n in BOUNDARY_POINTS:
        w = _expected_words(n)
        m = _expected_tail_mask(n, w)
        checks.append(
            f"    if liveness.words_for({n}u64) != {w}u64 {{ return 1 }}\n"
            f"    if liveness.tail_mask({n}u64, {w}u64) != {m}u64 {{ return 2 }}\n"
        )
    driver_src = (
        "pub fn main() -> i64 {\n"
        + "".join(checks)
        + "    0\n"
        + "}\n"
    ).encode("utf-8")
    exe = work / "bitmap_boundary_bin"
    res = producer.fresh_layout(
        c3_path,
        kit,
        [("ir", ir_src), ("liveness", liveness_src), ("main", driver_src)],
        exe,
        expected_sha256=c3_sha,
    )
    assert res["rc"] == 0, f"boundary harness compile failed: {res['stderr']}"
    run = subprocess.run([str(exe)], capture_output=True, timeout=30)
    assert run.returncode == 0, f"compiled liveness boundary execution failed (rc={run.returncode})"
    print(f"PASS compiled boundary execution ({len(BOUNDARY_POINTS)} points, rc=0)", flush=True)


def _check_cold_warm_and_refusal(c3_path: Path, c3_sha: str, c3_bytes: bytes,
                                 kit: tuple[bytes, str], units: list[tuple[str, bytes]],
                                 work: Path) -> None:
    flags = ("--evidence-def", "liveness.words_for", "--evidence-def", "liveness.tail_mask")
    session = producer.ProducerSession(c3_path, kit, c3_sha)
    try:
        plain = session.lay_out(units, work / "plain_out")
        assert plain["rc"] == 0 and "evidence" not in plain
        assert plain["candidate_sha256"] == c3_sha
        assert (work / "plain_out").read_bytes() == c3_bytes

        cold_ev_session = producer.ProducerSession(c3_path, kit, c3_sha)
        try:
            cold = cold_ev_session.lay_out(units, work / "cold_ev_out", flags=flags)
            warm = cold_ev_session.lay_out(units, work / "warm_ev_out", flags=flags)
        finally:
            cold_ev_session.close()

        assert cold["rc"] == 0 and warm["rc"] == 0
        assert cold["candidate_sha256"] == c3_sha and warm["candidate_sha256"] == c3_sha
        assert (work / "cold_ev_out").read_bytes() == c3_bytes
        assert (work / "warm_ev_out").read_bytes() == c3_bytes
        assert cold["evidence"]["build"]["relink"] == "full"
        assert warm["evidence"]["build"]["relink"] == "repaired"
        for i in range(2):
            dc = cold["evidence"]["definitions"][i]
            dw = warm["evidence"]["definitions"][i]
            assert dc["reused"] is False and dw["reused"] is True
            assert dc["body_sha256"] == dw["body_sha256"]
            assert dc["member"]["code_sha256"] == dw["member"]["code_sha256"]
            assert dc["body"] == dw["body"]
            assert dc["signature"] == dw["signature"]
            assert dc["dependencies"] == dw["dependencies"]

        # Success -> placement refusal (truncated shell) -> repair in one session.
        bad_shell = kit[0][:1024]
        orig_kit = session.kit
        session.kit = (bad_shell, kit[1])
        refused = session.lay_out(units, work / "refused_out", flags=flags)
        assert refused["rc"] != 0, "expected refusal on truncated shell"
        assert "evidence" not in refused, "evidence escaped on placement refusal"
        assert not (work / "refused_out").exists()

        session.kit = orig_kit
        repaired = session.lay_out(units, work / "repaired_out", flags=flags)
        assert repaired["rc"] == 0
        assert repaired["candidate_sha256"] == c3_sha
        assert (work / "repaired_out").read_bytes() == c3_bytes
        assert repaired["evidence"]["definitions"][0]["body_sha256"] == cold["evidence"]["definitions"][0]["body_sha256"]
        assert repaired["evidence"]["definitions"][1]["body_sha256"] == cold["evidence"]["definitions"][1]["body_sha256"]
    finally:
        session.close()
    print("PASS C2==C3, identical image, cold/warm determinism, placement refusal -> repair", flush=True)


def _check_empty_path_build(c3_path: Path, c3_sha: str, kit: tuple[bytes, str],
                            units: list[tuple[str, bytes]], work: Path) -> None:
    saved_path = os.environ.get("PATH")
    try:
        os.environ["PATH"] = ""
        res = producer.fresh_layout(c3_path, kit, units, work / "no_path_out", expected_sha256=c3_sha)
    finally:
        if saved_path is not None:
            os.environ["PATH"] = saved_path
    assert res["rc"] == 0, f"ordinary standalone failed with empty PATH: {res['stderr']}"
    assert res["candidate_sha256"] == c3_sha
    oneshot_args, oneshot_stdin = producer._standalone_args(
        kit, units, ("--evidence-def", "liveness.words_for")
    )
    oneshot = subprocess.run(
        [str(c3_path), "standalone", *oneshot_args],
        input=oneshot_stdin,
        capture_output=True,
        timeout=60,
    )
    assert oneshot.returncode == 64, f"one-shot --evidence-def expected rc 64, got {oneshot.returncode}"
    print("PASS ordinary standalone build requires no proof tools (PATH='') and one-shot refuses --evidence-def", flush=True)


def _copy_compiler_tree(dst: Path) -> Path:
    shutil.copytree(ROOT / "compiler/hirsel-compiler", dst / "hirsel-compiler", ignore=shutil.ignore_patterns(".lake"))
    shutil.copytree(ROOT / "compiler/hirsel-source", dst / "hirsel-source")
    shutil.copytree(ROOT / "compiler/hirsel-unicode-text", dst / "hirsel-unicode-text")
    for fname in ("hirsel.hcfg", "hirsel.lock"):
        src = ROOT / "compiler" / fname
        if src.is_file():
            shutil.copy2(src, dst / fname)
    return dst / "hirsel-compiler"


def _check_mutation(label: str, old: str, new: str, want_selector: str, want_inputs: list[int],
                    want_value: int, want_spec: int, want_substrings: tuple[str, ...],
                    unmod_units: list[tuple[str, bytes]],
                    c3_path: Path, c3_sha: str, kit: tuple[bytes, str], work: Path) -> dict:
    pkg_dir = _copy_compiler_tree(work / f"mut-{label}")
    liveness = pkg_dir / "liveness.hirsel"
    text = liveness.read_text(encoding="utf-8")
    assert text.count(old) == 1, f"expected unique mutation site `{old}` in liveness.hirsel"
    liveness.write_text(text.replace(old, new, 1), encoding="utf-8")
    _, mut_units = read_sources(pkg_dir.parent)
    flags = ("--evidence-def", "liveness.words_for", "--evidence-def", "liveness.tail_mask")
    session = producer.ProducerSession(c3_path, kit, c3_sha)
    try:
        res = session.lay_out(mut_units, work / f"mut-{label}-out", flags=flags)
    finally:
        session.close()
    assert res["rc"] == 0, f"mutated standalone compile failed ({label}): {res['stderr'][-1000:]}"
    evidence = res["evidence"]
    assert evidence["build"]["image_sha256"] == res["candidate_sha256"]
    contracts = verify_cli.load_contracts(ROOT)
    consumer_cfg = verify_cli.consumer_config(contracts, "hirsel.claim.liveness.bitmap.v2", "lean4")
    proof = verify_cli.run_lean_consumer(evidence, consumer_cfg, claim_name="liveness.bitmap",
                                         image=work / f"mut-{label}-out", root=ROOT)
    assert proof["result"] == "disproved", f"mutation {label} expected disproved, got {proof}"
    witness = proof["witness"]
    assert isinstance(witness, dict), witness
    assert witness["kind"] == "disproved", witness
    assert witness["selector"] == want_selector, witness
    assert witness["inputs"] == want_inputs, witness
    assert witness["outcome"] == "returned", witness
    assert witness["value"] == want_value, witness
    for sub in want_substrings:
        assert sub in witness["detail"], f"missing `{sub}` in witness `{witness['detail']}`"

    # Replay the exact disproof witness through a compiled harness built from the
    # same modified source, compiler, and kit: native == checked IR != independent spec.
    replay = verify_cli.replay_disproof_native(
        witness,
        mut_units,
        compiler_path=c3_path,
        compiler_sha256=c3_sha,
        kit=kit,
        work_dir=work / f"replay-{label}-mut",
    )
    assert replay["agreed"] is True, f"disproof replay failed ({label}): {replay}"
    assert replay["outcome"] == "returned", replay
    assert replay["native_value"] == witness["value"] == want_value, replay
    assert replay["spec_value"] == want_spec, replay
    assert replay["native_value"] != replay["spec_value"], replay

    # Negative control: substituting unmodified code must fail agreement even though
    # the proof checker produced the expected disproof witness.
    unmod_replay = verify_cli.replay_disproof_native(
        witness,
        unmod_units,
        compiler_path=c3_path,
        compiler_sha256=c3_sha,
        kit=kit,
        work_dir=work / f"replay-{label}-unmod",
    )
    assert unmod_replay["agreed"] is False, f"unmodified substitution must fail agreement ({label}): {unmod_replay}"
    assert unmod_replay["outcome"] == "returned", unmod_replay
    assert unmod_replay["native_value"] == want_spec, unmod_replay
    assert unmod_replay["native_eq_checked_ir"] is False, unmod_replay
    assert unmod_replay["native_ne_spec"] is False, unmod_replay

    print(
        f"PASS mutation witness + native replay ({label}): "
        f"{want_selector}({want_inputs}) native={replay['native_value']} == ir={witness['value']} != spec={want_spec}; "
        f"unmodified={unmod_replay['native_value']} rejected",
        flush=True,
    )
    return witness


def _check_replay_negative_controls(
    sample_witness: dict,
    unmod_units: list[tuple[str, bytes]],
    c3_path: Path,
    c3_sha: str,
    kit: tuple[bytes, str],
    work: Path,
) -> None:
    # 1. Missing witness and non-returned witness never count.
    miss = verify_cli.replay_disproof_native(
        None, unmod_units, compiler_path=c3_path, compiler_sha256=c3_sha, kit=kit, work_dir=work / "neg-miss"
    )
    assert miss["agreed"] is False and miss["outcome"] == "missing_witness", miss

    failed_w = {**sample_witness, "outcome": "failed", "value": None}
    nonret = verify_cli.replay_disproof_native(
        failed_w, unmod_units, compiler_path=c3_path, compiler_sha256=c3_sha, kit=kit, work_dir=work / "neg-nonret"
    )
    assert nonret["agreed"] is False and nonret["outcome"] == "missing_witness", nonret

    # 2. Trapping native execution never counts as agreement.
    ir_bytes = dict(unmod_units)["ir"]
    trap_liveness = b'pub fn words_for(names: u64) -> u64 { let z = names - names\n 1u64 / z }\n'
    trapped = verify_cli.replay_disproof_native(
        sample_witness,
        [("ir", ir_bytes), ("liveness", trap_liveness)],
        compiler_path=c3_path,
        compiler_sha256=c3_sha,
        kit=kit,
        work_dir=work / "neg-trap",
    )
    assert trapped["agreed"] is False and trapped["outcome"] == "trapped" and trapped["native_value"] is None, trapped

    # 3. Compile refusal never counts as agreement.
    bad_liveness = b"pub fn words_for(names: u64) -> u64 { ??? }\n"
    refused = verify_cli.replay_disproof_native(
        sample_witness,
        [("ir", ir_bytes), ("liveness", bad_liveness)],
        compiler_path=c3_path,
        compiler_sha256=c3_sha,
        kit=kit,
        work_dir=work / "neg-refuse",
    )
    assert refused["agreed"] is False and refused["outcome"] == "compile_refused" and refused["native_value"] is None, refused

    # 4. Timeout never counts as agreement.
    loop_liveness = b"pub fn words_for(names: u64) -> u64 { let mut x = names\n loop { x = x ^ 1u64 }\n x }\n"
    timed_out = verify_cli.replay_disproof_native(
        sample_witness,
        [("ir", ir_bytes), ("liveness", loop_liveness)],
        compiler_path=c3_path,
        compiler_sha256=c3_sha,
        kit=kit,
        work_dir=work / "neg-timeout",
        timeout_s=0.5,
    )
    assert timed_out["agreed"] is False and timed_out["outcome"] == "timeout" and timed_out["native_value"] is None, timed_out
    print("PASS replay negative controls (missing, non-returned, trapped, compile_refused, timeout)", flush=True)


def _check_negative_controls(work: Path) -> None:
    # 1. Timeout -> inconclusive (exit 3), never reusing prior success.
    timed_out_parent = work / "timeout-out"
    timed_out_parent.mkdir()
    proc = _run_cmd([
        sys.executable, "-B", str(ROOT / "tools/self-hosting/verify_cli.py"),
        "compiler/hirsel-compiler", "--only", "liveness.bitmap", "--timeout", "0.01", "--json",
        "--out", str(timed_out_parent / "proof"),
    ])
    assert proc.returncode == 3, f"timeout expected exit 3, got {proc.returncode}: {proc.stdout}\n{proc.stderr}"
    rep = json.loads(proc.stdout)
    assert rep["result"] == "inconclusive", rep
    assert list(timed_out_parent.iterdir()) == [], list(timed_out_parent.iterdir())
    print("PASS timeout -> inconclusive (exit 3) and publishes nothing", flush=True)

    # An existing --out path is never replaced or reported as this run's result.
    earlier = work / "earlier-proof"
    earlier.mkdir()
    (earlier / "evidence.json").write_text("earlier", encoding="utf-8")
    proc = _run_cmd([
        sys.executable, "-B", str(ROOT / "tools/self-hosting/verify_cli.py"),
        "compiler/hirsel-compiler", "--only", "liveness.bitmap", "--out", str(earlier),
    ])
    assert proc.returncode == 2 and "must name a new path" in proc.stderr, (proc.returncode, proc.stderr)
    assert [p.name for p in earlier.iterdir()] == ["evidence.json"], list(earlier.iterdir())
    assert (earlier / "evidence.json").read_text(encoding="utf-8") == "earlier"

    # A rejected recheck after the whole bundle was written publishes nothing and leaves no staging.
    rejected_parent = work / "rejected-out"
    rejected_parent.mkdir()
    reject = work / "rejecting-hirsel"
    reject.write_text("#!/bin/sh\necho '{\"verdict\":\"rejected\",\"reason\":\"forced\"}'\nexit 1\n", encoding="utf-8")
    reject.chmod(0o700)
    with mock.patch.object(verify_cli, "install_recheck", return_value=reject):
        report = verify_cli.verify_package(ROOT / "compiler/hirsel-compiler", only="liveness.bitmap",
                                           out=rejected_parent / "proof")
    assert report["result"] == "failed" and "forced" in report["claims"][0]["reason"], report
    assert list(rejected_parent.iterdir()) == [], list(rejected_parent.iterdir())
    print("PASS --out refuses an existing path and publishes nothing on a rejected recheck", flush=True)

    # 2. Unknown --only selector -> refused (exit 2).
    proc = _run_cmd([
        sys.executable, "-B", str(ROOT / "tools/self-hosting/verify_cli.py"),
        "compiler/hirsel-compiler", "--only", "does.not.exist",
    ])
    assert proc.returncode == 2, f"unknown --only expected exit 2, got {proc.returncode}"

    # 3. Tampered verify.json (dropped obligation) -> refused (exit 2).
    tamper_pkg = _copy_compiler_tree(work / "tamper-manifest")
    vpath = tamper_pkg / "verify.json"
    vdoc = json.loads(vpath.read_text(encoding="utf-8"))
    vdoc["claims"][0]["obligations"] = ["provenance", "words_for_spec"]
    vpath.write_text(json.dumps(vdoc, indent=2), encoding="utf-8")
    proc = _run_cmd([
        sys.executable, "-B", str(ROOT / "tools/self-hosting/verify_cli.py"),
        str(tamper_pkg), "--only", "liveness.bitmap",
    ])
    assert proc.returncode == 2, f"dropped obligation expected exit 2, got {proc.returncode}"
    assert "disagrees with pinned contract" in proc.stderr, proc.stderr

    # 4. Tampered contract file digest -> refused.
    fake_root = work / "fake-root"
    shutil.copytree(ROOT / "proofs/checked-ir", fake_root / "proofs/checked-ir", ignore=shutil.ignore_patterns(".lake"))
    cfile = fake_root / "proofs/checked-ir/CheckedIR/LivenessBitmapContract.lean"
    cfile.write_text(cfile.read_text(encoding="utf-8") + "\n-- tampered\n", encoding="utf-8")
    try:
        verify_cli.verify_package(ROOT / "compiler/hirsel-compiler", only="liveness.bitmap", root=fake_root)
    except verify_cli.Refused as exc:
        assert "differs from pinned" in str(exc), str(exc)
    else:
        raise AssertionError("tampered contract file was not refused")

    # 5. Uncached static semantics + validator negative tests via proofs/lean_check.py checked-ir.
    proc = _run_cmd([sys.executable, str(ROOT / "proofs/lean_check.py"), "checked-ir"])
    assert proc.returncode == 0, f"proofs/lean_check.py checked-ir failed:\n{proc.stdout}\n{proc.stderr}"
    print("PASS negative controls (timeout, unknown --only, tampered manifest/contract, validator tests)", flush=True)


def _check_offline_recheck(published: Path, c3_sha: str, work: Path) -> Path:
    assert [p.name for p in published.iterdir()] == ["proof"], list(published.iterdir())
    assert sorted(p.name for p in (published / "proof").iterdir()) == ["evidence.json", "image", "proof.zst"]
    offline = work / "offline"
    offline.mkdir()
    (published / "proof").rename(offline / "proof")
    (offline / "proof/image").rename(offline / "compiler-elf")
    assert verify_cli.sha256_file(offline / "compiler-elf") == c3_sha
    proc = subprocess.run([str(staged_hirsel()), "verify", "--recheck", "proof", "--only", "liveness.bitmap",
                           "--image", "./compiler-elf", "--json"], cwd=offline, capture_output=True, text=True,
                          timeout=300)
    verdict = json.loads(proc.stdout)
    assert proc.returncode == 0 and verdict["verdict"] == "proved", (proc.returncode, verdict, proc.stderr[-500:])
    assert sorted(p.name for p in offline.iterdir()) == ["compiler-elf", "proof"]
    assert sorted(p.name for p in (offline / "proof").iterdir()) == ["evidence.json", "proof.zst"]
    print(f"PASS offline recheck in an empty directory: {verdict['reason']}", flush=True)
    return offline


def _check_recheck_negative_controls(keep: Path) -> None:
    """`keep` is the offline directory holding `proof/` and `compiler-elf` that recheck proved."""
    suffix = subprocess.run(["zstd", "-q", "-d", "-c", str(keep / "proof/proof.zst")],
                            capture_output=True, check=True).stdout.splitlines(keepends=True)
    # The suffix closes with fileProof; its first theorem is a lemma fileProof depends on.
    first = next(i for i, line in enumerate(suffix) if line.startswith(b'{"thm"'))
    lemma = json.loads(suffix[first])

    def proof_case(name: str, lines: list[bytes]) -> str:
        case = keep / name
        case.mkdir()
        shutil.copyfile(keep / "proof/evidence.json", case / "evidence.json")
        (case / "proof.zst").write_bytes(verify_cli._zstd(b"".join(lines)))
        return name

    def retarget(field: str) -> list[bytes]:
        changed = json.loads(suffix[-1])
        changed["thm"][field] = lemma["thm"][field]
        return [*suffix[:-1], json.dumps(changed, separators=(",", ":")).encode() + b"\n"]

    image = bytearray((keep / "compiler-elf").read_bytes())
    image[-1] ^= 1
    (keep / "tampered.image").write_bytes(image)
    (keep / "evidence").mkdir()
    shutil.copyfile(keep / "proof/proof.zst", keep / "evidence/proof.zst")
    text = (keep / "proof/evidence.json").read_text(encoding="utf-8")
    at = text.index('"frame":') + len('"frame":')
    digits = len(text[at:]) - len(text[at:].lstrip("0123456789"))
    (keep / "evidence/evidence.json").write_text(text[:at] + str(int(text[at:at + digits]) + 8) + text[at + digits:],
                                                 encoding="utf-8")
    cases = (
        ("tampered ELF", "proof", "tampered.image", "the image is not the one the evidence names"),
        ("tampered evidence", "evidence", "compiler-elf", "the evidence is not the bundle the proof is about"),
        ("missing dependency", proof_case("missing", suffix[:first] + suffix[first + 1:]), "compiler-elf", "con-leche --verified rejected"),
        ("wrong theorem", proof_case("wrong", retarget("type")), "compiler-elf", "does not state"),
        ("bad proof", proof_case("bad", retarget("value")), "compiler-elf", "con-leche --verified rejected"),
    )
    hirsel = str(staged_hirsel())
    for label, proof_dir, image_name, reason in cases:
        proc = subprocess.run([hirsel, "verify", "--recheck", proof_dir, "--only", "liveness.bitmap",
                               "--image", image_name, "--json"], cwd=keep, capture_output=True, text=True, timeout=300)
        verdict = json.loads(proc.stdout)
        assert proc.returncode == 1 and verdict["verdict"] == "rejected" and reason in verdict["reason"], \
            f"{label}: exit {proc.returncode} {verdict} {proc.stderr[-500:]}"
        print(f"PASS recheck refuses {label}: {verdict['reason']}", flush=True)


def _check_layout_limit_refusals(c3_path: Path, c3_sha: str, kit: tuple[bytes, str],
                                 units: list[tuple[str, bytes]], work: Path) -> None:
    assert producer.LAYOUT_LIMIT == 16 << 20, f"expected 16 MiB cap, got {producer.LAYOUT_LIMIT}"
    for fn in (producer._publish, producer.fresh_layout, producer.ProducerSession.lay_out):
        params = set(inspect.signature(fn).parameters)
        assert not (params & {"limit", "layout_limit", "max_bytes", "budget"}), (
            f"unexpected caller-selectable size override on {fn.__name__}: {params}"
        )

    exact = b"\x7fELF" + b"\x00" * ((16 << 20) - 4)
    oversized = b"\x7fELF" + b"\x00" * (16 << 20)

    # 1. Exact 16 MiB succeeds; 16 MiB + 4 refuses without publication.
    ok_dest = work / "limit_exact_ok"
    pub = producer._publish(exact, ok_dest)
    assert pub["candidate_bytes"] == 16 << 20 and ok_dest.is_file()
    ok_dest.unlink()

    bad_dest = work / "limit_pub_over"
    try:
        producer._publish(oversized, bad_dest)
    except Refused as exc:
        assert "exceeds its 16777216-byte budget" in str(exc), str(exc)
    else:
        raise AssertionError("_publish accepted >16 MiB image")
    assert not bad_dest.exists(), "oversized _publish created destination file"

    # 2. Ordinary one-shot fresh_layout refuses >16 MiB without publication.
    fresh_dest = work / "limit_fresh_over"
    fake_proc = subprocess.CompletedProcess(["compiler"], 0, stdout=oversized, stderr=b"")
    with mock.patch.object(producer.subprocess, "run", return_value=fake_proc):
        try:
            producer.fresh_layout(c3_path, kit, units, fresh_dest, expected_sha256=c3_sha)
        except Refused as exc:
            assert "exceeds its 16777216-byte budget" in str(exc), str(exc)
        else:
            raise AssertionError("fresh_layout accepted >16 MiB image")
    assert not fresh_dest.exists(), "oversized fresh_layout created destination file"

    # 3. Resident ProducerSession.lay_out refuses >16 MiB without publication.
    res_dest = work / "limit_resident_over"
    sess = object.__new__(producer.ProducerSession)
    sess.compiler = c3_path
    sess.sha256 = c3_sha
    sess.kit = kit
    sess.requests = 0
    sess.causes = []

    class _FakeClient:
        def request(self, mode, payload, args):
            return {
                "status": 0,
                "exec_ms": 1.0,
                "body": oversized,
                "meta": {"mode": "standalone", "request": 1},
            }

    sess._client = _FakeClient()
    try:
        sess.lay_out(units, res_dest)
    except Refused as exc:
        assert "exceeds its 16777216-byte budget" in str(exc), str(exc)
    else:
        raise AssertionError("ProducerSession.lay_out accepted >16 MiB image")
    assert not res_dest.exists(), "oversized ProducerSession.lay_out created destination file"

    # 4. Final stages (C2 and C3) in _fixed_point refuse >16 MiB without publication.
    for fail_stage in ("c2", "c3"):
        fp_over = work / f"limit_fp_{fail_stage}"
        fp_over.mkdir()
        real_fresh = producer.fresh_layout
        calls = {"n": 0}

        def _stage_stub(compiler, sk, u, dest, **kw):
            calls["n"] += 1
            stage_name = dest.name
            if stage_name == fail_stage:
                with mock.patch.object(producer.subprocess, "run", return_value=fake_proc):
                    return real_fresh(compiler, sk, u, dest, **kw)
            dest.write_bytes(exact)
            dest.chmod(0o555)
            return {
                "rc": 0,
                "layout_ms": 1.0,
                "stderr": "",
                "candidate_sha256": producer.sha256_bytes(exact),
                "candidate_bytes": len(exact),
            }

        with mock.patch.object(producer, "fresh_layout", side_effect=_stage_stub), \
             mock.patch.object(producer, "_verified_compiler", return_value=None):
            try:
                producer._fixed_point(fp_over, c3_path, c3_sha, kit, units)
            except Refused as exc:
                assert "exceeds its 16777216-byte budget" in str(exc), str(exc)
            else:
                raise AssertionError(f"_fixed_point accepted >16 MiB at {fail_stage}")
        assert not (fp_over / fail_stage).exists(), f"oversized {fail_stage} created destination file"

    print("PASS 16 MiB layout cap refusals without publication (_publish, fresh_layout, resident, c2, c3)", flush=True)


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="hirsel-checked-ir-suite-", dir="/dev/shm") as td:
        work = Path(td)
        dev_dir = work / "dev"
        dev_dir.mkdir()
        dev = development.open_development(dev_dir)
        _, units = read_sources(ROOT / "compiler")

        fp_dir = work / "fp"
        fp_dir.mkdir()
        c3_path, c3_sha, stages = producer._fixed_point(
            fp_dir, dev["path"], dev["record"]["producer_sha256"], dev["kit"], units
        )
        for st in ("c1", "c2", "c3"):
            assert stages[st]["bytes"] <= 16 << 20, f"{st} exceeded 16 MiB: {stages[st]['bytes']}"
        assert stages["c2"]["sha256"] == stages["c3"]["sha256"] == c3_sha
        c3_bytes = c3_path.read_bytes()
        print(
            f"PASS fresh C1->C2->C3 fixed point under 16 MiB: "
            f"c1={stages['c1']['bytes']} c2=c3={len(c3_bytes)} sha={c3_sha}",
            flush=True,
        )

        _check_layout_limit_refusals(c3_path, c3_sha, dev["kit"], units, work)

        _check_cold_warm_and_refusal(c3_path, c3_sha, c3_bytes, dev["kit"], units, work)
        _check_boundary_execution(c3_path, c3_sha, dev["kit"], work)
        _check_empty_path_build(c3_path, c3_sha, dev["kit"], units, work)

        # Full uncached CLI verification, publishing the proof bundle.
        published = work / "published"
        published.mkdir()
        proc = _run_cmd([
            sys.executable, "-B", str(ROOT / "tools/self-hosting/verify_cli.py"),
            "compiler/hirsel-compiler", "--only", "liveness.bitmap", "--explain", "--no-cache",
            "--out", str(published / "proof"),
        ])
        assert proc.returncode == 0, f"verify --no-cache failed:\n{proc.stdout}\n{proc.stderr}"
        assert "PROVED liveness.bitmap (hirsel.claim.liveness.bitmap.v2)" in proc.stdout, proc.stdout
        assert f"image_sha256:    {c3_sha}" in proc.stdout, proc.stdout
        assert "fixpoint=compared, resident==C3=True" in proc.stdout, proc.stdout
        print("PASS verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --explain --no-cache --out", flush=True)
        offline = _check_offline_recheck(published, c3_sha, work)

        w_words = _check_mutation(
            "words-for-65",
            "    let w = if names % 64 == 0 {\n        whole\n    } else {\n        whole + 1\n    }",
            "    let w = if names % 64 == 0 {\n        whole\n    } else {\n        whole + 0\n    }",
            "liveness.words_for",
            [65],
            1,
            2,
            ("names=65", "expected 2", "returned 1"),
            units,
            c3_path,
            c3_sha,
            dev["kit"],
            work,
        )
        _check_mutation(
            "tail-mask-64",
            "    if used >= 64 {\n        18446744073709551615\n    } else {\n        (1u64 << int.narrow(used)) - 1\n    }",
            "    if used >= 64 {\n        0\n    } else {\n        (1u64 << int.narrow(used)) - 1\n    }",
            "liveness.tail_mask",
            [64, 1],
            0,
            (1 << 64) - 1,
            ("names=64", "words=1", "bit 0 expected 1", "returned 0"),
            units,
            c3_path,
            c3_sha,
            dev["kit"],
            work,
        )
        _check_replay_negative_controls(w_words, units, c3_path, c3_sha, dev["kit"], work)
        _check_negative_controls(work)
        _check_recheck_negative_controls(offline)
    print("ALL CHECKED-IR BITMAP CHECKS PASSED", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
