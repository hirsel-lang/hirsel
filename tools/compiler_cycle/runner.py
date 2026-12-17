"""Private candidate launch witnessing, cycle execution, and changed-work controls."""

from __future__ import annotations

import json
import os
from pathlib import Path
import secrets
import shutil
import stat
import subprocess
import time

from tools.lib.atomic import atomic_write_bytes, atomic_write_json, utc_now
from tools.lib.hashutil import sha256_bytes, sha256_file

from .cases import (
    CaseSpec,
    check_expectation,
    load_pinned_fixture,
    observe_case,
    verify_source_witness,
)
from .errors import Refused
from .seed import build_candidate, compute_source_manifest, verify_seed_kit
from .session import SessionV1Client

BWRAP = Path("/usr/bin/bwrap")
ELF_MAGIC = b"\x7fELF"


def _make_private_candidate_env(env_root: Path) -> dict[str, str]:
    home = env_root / "home"
    cache = env_root / "xdg_cache"
    state = env_root / "xdg_state"
    config = env_root / "xdg_config"
    runtime = env_root / "xdg_runtime"
    tmp = env_root / "tmp"
    for directory in (home, cache, state, config, runtime, tmp):
        directory.mkdir(parents=True, exist_ok=True)
    runtime.chmod(0o700)
    # Pair XDG_STATE_HOME and XDG_CACHE_HOME inside the candidate's private namespace.
    return {
        "HOME": str(home),
        "TMPDIR": str(tmp),
        "XDG_CACHE_HOME": str(cache),
        "XDG_STATE_HOME": str(state),
        "XDG_CONFIG_HOME": str(config),
        "XDG_RUNTIME_DIR": str(runtime),
        "LC_ALL": "C",
    }


def seal_launch_record(
    record_path: Path,
    *,
    case_name: str,
    candidate_path: Path,
    candidate_sha256: str,
    source_manifest_sha256: str,
    seed_info: dict,
    subject_fixture: str,
    subject_sha256: str,
    namespace_dir: Path,
) -> dict:
    record = {
        "version": 1,
        "sealed_at": utc_now(),
        "case": case_name,
        "candidate_path": str(candidate_path),
        "candidate_sha256": candidate_sha256,
        "source_manifest_sha256": source_manifest_sha256,
        "seed_sha256": seed_info["seed_sha256"],
        "kit_manifest_sha256": seed_info["kit_manifest_sha256"],
        "subject_fixture": subject_fixture,
        "subject_sha256": subject_sha256,
        "namespace": str(namespace_dir),
    }
    atomic_write_json(record_path, record)
    return record


def _verify_candidate_before_launch(candidate_path: Path, expected_sha256: str) -> str:
    if candidate_path.is_symlink() or not candidate_path.is_file():
        raise Refused(f"candidate executable missing or symlinked: {candidate_path}")
    mode = stat.S_IMODE(candidate_path.stat().st_mode)
    if mode & 0o222:
        raise Refused(f"refusing writable candidate executable (mode {oct(mode)}): {candidate_path}")
    with candidate_path.open("rb") as handle:
        if handle.read(4) != ELF_MAGIC:
            raise Refused(f"candidate is not an ELF executable: {candidate_path}")
    actual = sha256_file(candidate_path)
    if actual != expected_sha256:
        raise Refused(
            f"stale or tampered candidate before launch: observed {actual}, sealed {expected_sha256}"
        )
    return actual


def _build_bwrap_cmd(candidate_path: Path) -> list[str]:
    cmd = [
        str(BWRAP),
        "--unshare-all",
        "--clearenv",
        "--die-with-parent",
        "--new-session",
        "--tmpfs",
        "/tmp",
        "--chdir",
        "/tmp",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--setenv",
        "LC_ALL",
        "C",
    ]
    for sys_path in ("/usr", "/lib", "/lib64", "/etc/ld.so.cache"):
        if Path(sys_path).exists():
            cmd.extend(["--ro-bind", sys_path, sys_path])
    cmd.extend(["--ro-bind", str(candidate_path), "/candidate", "--", "/candidate"])
    return cmd


class SealedSession:
    """One private `session v1` process of the exact sealed candidate.

    Every request recorded here is the candidate's own work; the seed's build of the
    candidate is recorded separately by the cycle.
    """

    def __init__(self, launch_record_path: Path, env_root: Path, *, use_bwrap: bool = True, timeout_s: int = 120):
        record = json.loads(launch_record_path.read_text(encoding="utf-8"))
        self.candidate_path = Path(record["candidate_path"])
        self.expected_sha = record["candidate_sha256"]
        self.sha_before = _verify_candidate_before_launch(self.candidate_path, self.expected_sha)
        private_env = _make_private_candidate_env(env_root)
        if use_bwrap:
            if not BWRAP.is_file():
                raise Refused(f"bubblewrap unavailable at {BWRAP}; pass --no-bwrap only for env-only isolation")
            cmd = _build_bwrap_cmd(self.candidate_path)
            self.isolation = "bwrap-unshare-all"
            run_env = {"LC_ALL": "C"}
        else:
            cmd = [str(self.candidate_path)]
            self.isolation = "env-only"
            run_env = private_env
        self.requests: list[dict] = []
        self._started = time.monotonic_ns()
        self._client = SessionV1Client(cmd, cwd=str(env_root / "tmp"), env=run_env, timeout_s=timeout_s)
        self.pid = self._client.pid

    def request(self, mode: str, payload: bytes, extra_args: tuple[str, ...] = ()) -> dict:
        reply = self._client.request(mode, payload, extra_args)
        want_id = len(self.requests) + 1
        meta = reply["meta"]
        if meta.get("mode") != mode or meta.get("request") != want_id:
            self.abort()
            raise Refused(
                f"session v1 reply does not answer request {want_id} ({mode}): "
                f"mode={meta.get('mode')!r} request={meta.get('request')!r}"
            )
        body = reply["body"].decode("utf-8", errors="replace")
        self.requests.append(
            {
                "request": want_id,
                "mode": mode,
                "args": list(extra_args),
                "payload_sha256": reply["payload_sha256"],
                "status": reply["status"],
                "meta": meta,
                "body_sha256": reply["body_sha256"],
                "exec_ms": reply["exec_ms"],
            }
        )
        return {"status": reply["status"], "meta": meta, "body": body, "exec_ms": reply["exec_ms"]}

    def abort(self) -> None:
        self._client.__exit__(Refused, None, None)

    def close(self) -> dict:
        exit_info = self._client.close()
        session_ms = (time.monotonic_ns() - self._started) / 1_000_000.0
        after_sha = sha256_file(self.candidate_path)
        if after_sha != self.expected_sha:
            raise Refused(
                f"candidate binary mutated during execution: sealed {self.expected_sha}, after {after_sha}"
            )
        return {
            "launched": True,
            "protocol": "session v1",
            "pid": self.pid,
            "isolation": self.isolation,
            "candidate_sha256_before": self.sha_before,
            "candidate_sha256_after": after_sha,
            "exit_rc": exit_info["exit_rc"],
            "session_ms": round(session_ms, 3),
            "requests": self.requests,
        }


def read_last_good(state_dir: Path) -> dict | None:
    record_path = state_dir / "last_good" / "record.json"
    candidate_path = state_dir / "last_good" / "candidate"
    if not record_path.is_file() or not candidate_path.is_file():
        return None
    record = json.loads(record_path.read_text(encoding="utf-8"))
    actual_sha = sha256_file(candidate_path)
    if actual_sha != record.get("candidate_sha256"):
        raise Refused(
            f"corrupted last_good artifact in {state_dir / 'last_good'}: "
            f"observed {actual_sha}, recorded {record.get('candidate_sha256')}"
        )
    return record


def promote_last_good(state_dir: Path, staged_candidate: Path, record: dict) -> dict:
    last_good_dir = state_dir / "last_good"
    last_good_dir.mkdir(parents=True, exist_ok=True)
    data = staged_candidate.read_bytes()
    actual_sha = sha256_bytes(data)
    if actual_sha != record["candidate_sha256"]:
        raise Refused("staged candidate changed before promotion")
    dst_bin = last_good_dir / "candidate"
    atomic_write_bytes(dst_bin, data, mode=0o555)
    saved = {
        "version": 1,
        "promoted_at": utc_now(),
        "case": record["case"],
        "candidate_path": str(dst_bin),
        "candidate_sha256": actual_sha,
        "source_manifest_sha256": record["source_manifest_sha256"],
        "seed_sha256": record["seed_sha256"],
        "run_id": record["run_id"],
    }
    atomic_write_json(last_good_dir / "record.json", saved)
    return saved


def run_cycle(
    case: CaseSpec,
    *,
    compiler_root: Path,
    seed_kit: Path,
    state_dir: Path,
    seed_sha256: str | None = None,
    seed_inventory: Path | None = None,
    runner_cmd: str | None = None,
    require_changed_from: str | None = None,
    expected_override: dict | None = None,
    promote_on_pass: bool = True,
    use_bwrap: bool = True,
    run_witness: bool = True,
    extra_build_args: tuple[str, ...] = (),
) -> tuple[bool, dict]:
    """Run one complete cycle: verify -> seed build -> seal -> private launch -> observe."""
    total_started = time.monotonic_ns()
    state_dir = Path(state_dir).resolve()
    state_dir.mkdir(parents=True, exist_ok=True)

    run_id = f"{case.name}-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}-{secrets.token_hex(4)}"
    run_dir = state_dir / "runs" / run_id
    run_dir.parent.mkdir(parents=True, exist_ok=True)
    try:
        run_dir.mkdir()
    except FileExistsError:
        raise Refused(f"run namespace already exists: {run_dir}") from None

    t0 = time.monotonic_ns()
    seed_info = verify_seed_kit(seed_kit, seed_sha256=seed_sha256, seed_inventory=seed_inventory)
    source_manifest = compute_source_manifest(compiler_root)
    subject_bytes, subject_sha = load_pinned_fixture(case.subject_fixture)
    witness_bytes: bytes | None = None
    witness_sha: str | None = None
    if run_witness and case.witness_fixture is not None:
        witness_bytes, witness_sha = load_pinned_fixture(case.witness_fixture)
    prior_last_good = read_last_good(state_dir)
    verify_inputs_ms = (time.monotonic_ns() - t0) / 1_000_000.0

    staged_candidate = run_dir / "staged" / "candidate"
    seed_tmpdir = run_dir / "seed_tmp"
    build_result = build_candidate(
        seed_info,
        compiler_root,
        staged_candidate,
        seed_tmpdir,
        runner_cmd=runner_cmd,
        extra_build_args=extra_build_args,
    )
    shutil.rmtree(seed_tmpdir, ignore_errors=True)

    receipt: dict = {
        "version": 1,
        "run_id": run_id,
        "finished_at": None,
        "case": case.name,
        "status": "unknown",
        "seed": seed_info,
        "source_manifest": {
            "package": source_manifest["package"],
            "unit_count": source_manifest["unit_count"],
            "entry_count": source_manifest["entry_count"],
            "manifest_sha256": source_manifest["manifest_sha256"],
        },
        "subject": {
            "fixture": case.subject_fixture,
            "bytes": len(subject_bytes),
            "sha256": subject_sha,
            "request_mode": case.session_mode,
        },
        "build": {
            "rc": build_result["rc"],
            "build_ms": build_result["build_ms"],
            "candidate_sha256": build_result["candidate_sha256"],
            "candidate_bytes": build_result["candidate_bytes"],
            "stderr_tail": build_result["stderr"][-4000:],
        },
        "candidate_launched": False,
        "launch": None,
        "observed": None,
        "witness": None,
        "mismatches": [],
        "last_good_before": prior_last_good["candidate_sha256"] if prior_last_good else None,
        "last_good_after": prior_last_good["candidate_sha256"] if prior_last_good else None,
        "last_good_promoted": False,
        "last_good_preserved": prior_last_good is not None,
        "intervals_ms": {
            "verify_inputs_ms": round(verify_inputs_ms, 3),
            "build_ms": build_result["build_ms"],
            "seal_ms": 0.0,
            "exec_ms": 0.0,
            "witness_ms": 0.0,
            "observe_promote_ms": 0.0,
            "total_ms": 0.0,
        },
        "run_dir": str(run_dir),
    }

    if build_result["rc"] != 0:
        receipt["status"] = "admission_refused" if build_result["rc"] in (75, 125) else "build_failed"
        receipt["finished_at"] = utc_now()
        receipt["intervals_ms"]["total_ms"] = round((time.monotonic_ns() - total_started) / 1_000_000.0, 3)
        # Never launch last_good on a failed build; verify it remains intact.
        after_lg = read_last_good(state_dir)
        receipt["last_good_after"] = after_lg["candidate_sha256"] if after_lg else None
        atomic_write_json(run_dir / "receipt.json", receipt)
        return False, receipt

    candidate_sha = build_result["candidate_sha256"]
    if require_changed_from is not None and candidate_sha == require_changed_from:
        receipt["status"] = "unchanged_candidate_refused"
        receipt["mismatches"] = [
            f"candidate executable digest did not change from {require_changed_from}"
        ]
        receipt["finished_at"] = utc_now()
        receipt["intervals_ms"]["total_ms"] = round((time.monotonic_ns() - total_started) / 1_000_000.0, 3)
        atomic_write_json(run_dir / "receipt.json", receipt)
        return False, receipt

    t_seal = time.monotonic_ns()
    launch_record_path = run_dir / "launch_record.json"
    seal_launch_record(
        launch_record_path,
        case_name=case.name,
        candidate_path=staged_candidate,
        candidate_sha256=candidate_sha,
        source_manifest_sha256=source_manifest["manifest_sha256"],
        seed_info=seed_info,
        subject_fixture=case.subject_fixture,
        subject_sha256=subject_sha,
        namespace_dir=run_dir / "candidate_env",
    )
    seal_ms = (time.monotonic_ns() - t_seal) / 1_000_000.0
    receipt["intervals_ms"]["seal_ms"] = round(seal_ms, 3)

    # One private session of the exact candidate serves every request of this cycle.
    session = SealedSession(launch_record_path, run_dir / "candidate_env", use_bwrap=use_bwrap)
    receipt["candidate_launched"] = True
    try:
        reply = session.request(case.session_mode, subject_bytes)
        receipt["intervals_ms"]["exec_ms"] = reply["exec_ms"]

        witness_ms = 0.0
        if witness_bytes is not None:
            w_lower = session.request("lower", witness_bytes)
            witness_ms += w_lower["exec_ms"]
            witness_check = verify_source_witness(w_lower["status"], w_lower["body"])
            first_graph = witness_check["failure_edge_graphs"][0]
            # Feed the candidate's own lowered witness graph back to its liveness analysis.
            w_graph = session.request("graph", first_graph["body"].encode("utf-8"))
            witness_ms += w_graph["exec_ms"]
            w_report = observe_case(case, w_graph["status"], w_graph["body"])
            receipt["witness"] = {
                "fixture": case.witness_fixture,
                "sha256": witness_sha,
                "functions_lowered": witness_check["functions"],
                "failure_edge_function": first_graph["function"],
                "failure_edge_count": first_graph["fail_edges"],
                "lowered_graph_sha256": first_graph["graph_sha256"],
                "graph_report_sites": len(w_report["after"]),
                "frame_size": w_report["frame_size"],
            }
        receipt["intervals_ms"]["witness_ms"] = round(witness_ms, 3)
    except Refused:
        session.abort()
        raise
    receipt["launch"] = session.close()

    t_obs = time.monotonic_ns()
    expected = expected_override if expected_override is not None else case.baseline_expected
    try:
        observed = observe_case(case, reply["status"], reply["body"])
        mismatches = check_expectation(case, observed, expected, case.name)
    except Refused as exc:
        observed = {"rc": reply["status"], "body": reply["body"]}
        mismatches = [str(exc)]
    receipt["observed"] = observed
    receipt["mismatches"] = mismatches

    passed = not mismatches
    if passed and promote_on_pass:
        promoted = promote_last_good(
            state_dir,
            staged_candidate,
            {
                "case": case.name,
                "candidate_sha256": candidate_sha,
                "source_manifest_sha256": source_manifest["manifest_sha256"],
                "seed_sha256": seed_info["seed_sha256"],
                "run_id": run_id,
            },
        )
        receipt["last_good_promoted"] = True
        receipt["last_good_after"] = promoted["candidate_sha256"]
        receipt["status"] = "passed"
    else:
        after_lg = read_last_good(state_dir)
        receipt["last_good_after"] = after_lg["candidate_sha256"] if after_lg else None
        receipt["status"] = "passed" if passed else "observation_mismatch"

    observe_ms = (time.monotonic_ns() - t_obs) / 1_000_000.0
    receipt["intervals_ms"]["observe_promote_ms"] = round(observe_ms, 3)
    receipt["intervals_ms"]["total_ms"] = round((time.monotonic_ns() - total_started) / 1_000_000.0, 3)
    receipt["finished_at"] = utc_now()
    atomic_write_json(run_dir / "receipt.json", receipt)
    return passed, receipt


def _apply_unique_replacement(path: Path, old: str, new: str) -> bytes:
    original = path.read_bytes()
    text = original.decode("utf-8")
    count = text.count(old)
    if count != 1:
        raise Refused(f"expected exactly 1 occurrence in {path}, found {count}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")
    return original


def run_control(
    case: CaseSpec,
    *,
    compiler_root: Path,
    seed_kit: Path,
    state_dir: Path,
    seed_sha256: str | None = None,
    seed_inventory: Path | None = None,
    runner_cmd: str | None = None,
    use_bwrap: bool = True,
    extra_build_args: tuple[str, ...] = (),
) -> tuple[bool, dict]:
    """Execute the full changed-work control on a private scratch copy of compiler/."""
    state_dir = Path(state_dir).resolve()
    state_dir.mkdir(parents=True, exist_ok=True)
    scratch_compiler = state_dir / f"scratch-compiler-{case.name}-{secrets.token_hex(4)}"
    shutil.copytree(Path(compiler_root).resolve(), scratch_compiler, symlinks=True)

    control_state = state_dir / f"control-state-{case.name}-{secrets.token_hex(4)}"
    control_state.mkdir(parents=True)

    steps: dict[str, dict] = {}
    ok = True
    try:
        # 1. Baseline build + execution + last_good promotion.
        base_ok, base_receipt = run_cycle(
            case,
            compiler_root=scratch_compiler,
            seed_kit=seed_kit,
            state_dir=control_state,
            seed_sha256=seed_sha256,
            seed_inventory=seed_inventory,
            runner_cmd=runner_cmd,
            promote_on_pass=True,
            use_bwrap=use_bwrap,
            run_witness=True,
            extra_build_args=extra_build_args,
        )
        steps["baseline"] = base_receipt
        if not base_ok:
            raise Refused(f"baseline step failed: {base_receipt['status']} {base_receipt['mismatches']}")
        base_src_sha = base_receipt["source_manifest"]["manifest_sha256"]
        base_bin_sha = base_receipt["build"]["candidate_sha256"]

        # 2. Controlled single-body semantic mutation -> changed executable + predicted answer.
        target_file = scratch_compiler / case.mutation.relpath
        original_bytes = _apply_unique_replacement(target_file, case.mutation.old, case.mutation.new)
        mut_ok, mut_receipt = run_cycle(
            case,
            compiler_root=scratch_compiler,
            seed_kit=seed_kit,
            state_dir=control_state,
            seed_sha256=seed_sha256,
            seed_inventory=seed_inventory,
            runner_cmd=runner_cmd,
            require_changed_from=base_bin_sha,
            expected_override=case.mutated_expected,
            promote_on_pass=False,
            use_bwrap=use_bwrap,
            run_witness=False,
            extra_build_args=extra_build_args,
        )
        steps["mutated"] = mut_receipt
        if not mut_ok:
            raise Refused(f"mutated step failed: {mut_receipt['status']} {mut_receipt['mismatches']}")
        if mut_receipt["source_manifest"]["manifest_sha256"] == base_src_sha:
            raise Refused("mutated source manifest digest did not change")
        if mut_receipt["build"]["candidate_sha256"] == base_bin_sha:
            raise Refused("mutated candidate executable digest did not change")
        if mut_receipt["observed"] == base_receipt["observed"]:
            raise Refused("mutated candidate produced identical output to baseline")
        if mut_receipt["last_good_after"] != base_bin_sha:
            raise Refused("mutated step unexpectedly altered last_good")

        # 3. Failed-build refusal: broken compiler source must fail build, never launch stale candidate,
        #    and preserve last_good intact.
        broken_file = scratch_compiler / case.broken_relpath
        broken_file.write_bytes(original_bytes + b"\nfn __compiler_cycle_broken_syntax( -> {\n")
        fail_ok, fail_receipt = run_cycle(
            case,
            compiler_root=scratch_compiler,
            seed_kit=seed_kit,
            state_dir=control_state,
            seed_sha256=seed_sha256,
            seed_inventory=seed_inventory,
            runner_cmd=runner_cmd,
            promote_on_pass=False,
            use_bwrap=use_bwrap,
            run_witness=False,
            extra_build_args=extra_build_args,
        )
        steps["failed_build"] = fail_receipt
        if fail_ok or fail_receipt["status"] != "build_failed":
            raise Refused(f"broken compiler build was not refused: status={fail_receipt['status']}")
        if fail_receipt["candidate_launched"]:
            raise Refused("failed build launched a candidate")
        if fail_receipt["last_good_after"] != base_bin_sha:
            raise Refused("failed build damaged or replaced last_good")

        # 4. Tampered/stale candidate refusal before exec.
        tamper_dir = control_state / "tamper-check"
        tamper_dir.mkdir()
        tampered_bin = tamper_dir / "candidate"
        shutil.copyfile(Path(base_receipt["run_dir"]) / "staged" / "candidate", tampered_bin)
        tampered_bin.chmod(0o555)
        tamper_record = tamper_dir / "launch_record.json"
        seal_launch_record(
            tamper_record,
            case_name=case.name,
            candidate_path=tampered_bin,
            candidate_sha256=base_bin_sha,
            source_manifest_sha256=base_src_sha,
            seed_info=base_receipt["seed"],
            subject_fixture=case.subject_fixture,
            subject_sha256=base_receipt["subject"]["sha256"],
            namespace_dir=tamper_dir / "env",
        )
        tampered_bin.chmod(0o644)
        with tampered_bin.open("r+b") as handle:
            handle.seek(max(64, tampered_bin.stat().st_size // 2))
            b0 = handle.read(1)
            handle.seek(-1, 1)
            handle.write(bytes([b0[0] ^ 1]))
        tampered_bin.chmod(0o555)
        try:
            SealedSession(tamper_record, tamper_dir / "env", use_bwrap=use_bwrap).abort()
        except Refused as exc:
            if "stale or tampered candidate" not in str(exc):
                raise Refused(f"tampered candidate refused for unexpected reason: {exc}") from None
            steps["tampered_candidate_refusal"] = {"refused": True, "reason": str(exc)}
        else:
            raise Refused("tampered candidate was not refused before launch")

        # 5. Restoration: restore exact baseline source bytes, rebuild and witness original answer.
        target_file.write_bytes(original_bytes)
        if broken_file != target_file:
            shutil.copyfile(Path(compiler_root).resolve() / case.broken_relpath, broken_file)
        rest_ok, rest_receipt = run_cycle(
            case,
            compiler_root=scratch_compiler,
            seed_kit=seed_kit,
            state_dir=control_state,
            seed_sha256=seed_sha256,
            seed_inventory=seed_inventory,
            runner_cmd=runner_cmd,
            promote_on_pass=True,
            use_bwrap=use_bwrap,
            run_witness=True,
            extra_build_args=extra_build_args,
        )
        steps["restored"] = rest_receipt
        if not rest_ok:
            raise Refused(f"restored step failed: {rest_receipt['status']} {rest_receipt['mismatches']}")
        if rest_receipt["source_manifest"]["manifest_sha256"] != base_src_sha:
            raise Refused("restored source manifest digest does not match baseline")
        if rest_receipt["observed"] != base_receipt["observed"]:
            raise Refused("restored candidate output does not match baseline")
    except Refused as exc:
        ok = False
        steps["error"] = {"reason": str(exc)}
    finally:
        shutil.rmtree(scratch_compiler, ignore_errors=True)

    receipt = {
        "version": 1,
        "finished_at": utc_now(),
        "case": case.name,
        "mutation": {
            "relpath": case.mutation.relpath,
            "description": case.mutation.description,
        },
        "passed": ok,
        "control_state_dir": str(control_state),
        "steps": steps,
    }
    atomic_write_json(control_state / "control-receipt.json", receipt)
    return ok, receipt
