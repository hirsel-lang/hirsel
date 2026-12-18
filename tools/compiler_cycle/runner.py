"""Private candidate launch witnessing, cycle execution, and changed-work controls."""

from __future__ import annotations

import json
from pathlib import Path
import secrets
import shutil
import stat
import subprocess
import time

from tools.lib.atomic import atomic_write_bytes, atomic_write_json, utc_now
from tools.lib.hashutil import sha256_bytes, sha256_file

from . import construction, minimum, scoped
from .cases import (
    CaseSpec,
    RuntimeFailure,
    check_expectation,
    load_pinned_fixture,
    observe_case,
    parse_lower_graphs,
    verify_source_witness,
)
from .errors import Refused
from .producer import (
    ProducerSession,
    compiler_units,
    establish_producer,
    fresh_layout,
    load_producer,
    open_producer_session,
)
from .seed import compute_source_manifest, verify_seed_kit
from .session import SessionClosed, SessionV1Client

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
    producer_record: dict,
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
        "producer_sha256": producer_record["producer_sha256"],
        "shell_sha256": producer_record["shell_sha256"],
        "seed_sha256": producer_record["seed_sha256"],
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


def _private_launch(path: Path, env_root: Path, use_bwrap: bool) -> tuple[list[str], dict[str, str], str]:
    private_env = _make_private_candidate_env(env_root)
    if not use_bwrap:
        return [str(path)], private_env, "env-only"
    if not BWRAP.is_file():
        raise Refused(f"bubblewrap unavailable at {BWRAP}; pass --no-bwrap only for env-only isolation")
    return _build_bwrap_cmd(path), {"LC_ALL": "C"}, "bwrap-unshare-all"


def _run_program(run_dir: Path, image: bytes, digest: str, use_bwrap: bool) -> tuple[dict, dict]:
    program = run_dir / "staged" / "program"
    atomic_write_bytes(program, image, mode=0o555)
    env_root = run_dir / "program_env"
    cmd, env, isolation = _private_launch(program, env_root, use_bwrap)
    before = _verify_candidate_before_launch(program, digest)
    started = time.monotonic_ns()
    try:
        result = subprocess.run(cmd, input=b"", capture_output=True, cwd=env_root / "tmp", env=env, timeout=120)
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise Refused(f"could not run emitted program: {exc}") from exc
    launch = {
        "exec_ms": _ms_since(started),
        "isolation": isolation,
        "sha256_before": before,
        "sha256_after": _verify_candidate_before_launch(program, digest),
    }
    return {
        "rc": result.returncode,
        "stdout": result.stdout.decode("utf-8", errors="replace"),
        "stderr": result.stderr.decode("utf-8", errors="replace"),
        "program_sha256": digest,
    }, launch


class SealedSession:
    """One private `session v1` process of the exact sealed candidate.

    Every request recorded here is the candidate's own work; the producer's layout of the
    candidate is recorded separately by the cycle.
    """

    def __init__(self, launch_record_path: Path, env_root: Path, *, use_bwrap: bool = True, timeout_s: int = 120):
        record = json.loads(launch_record_path.read_text(encoding="utf-8"))
        self.candidate_path = Path(record["candidate_path"])
        self.expected_sha = record["candidate_sha256"]
        self.sha_before = _verify_candidate_before_launch(self.candidate_path, self.expected_sha)
        cmd, run_env, self.isolation = _private_launch(self.candidate_path, env_root, use_bwrap)
        self.requests: list[dict] = []
        self.unanswered: dict | None = None
        self._started = time.monotonic_ns()
        self._client = SessionV1Client(cmd, cwd=str(env_root / "tmp"), env=run_env, timeout_s=timeout_s)
        self.pid = self._client.pid

    def request(self, mode: str, payload: bytes, extra_args: tuple[str, ...] = ()) -> dict:
        try:
            reply = self._client.request(mode, payload, extra_args)
        except SessionClosed:
            self.unanswered = {"mode": mode, "payload_sha256": sha256_bytes(payload)}
            raise
        want_id = len(self.requests) + 1
        meta = reply["meta"]
        if meta.get("mode") != mode or meta.get("request") != want_id:
            self.abort()
            raise Refused(
                f"session v1 reply does not answer request {want_id} ({mode}): "
                f"mode={meta.get('mode')!r} request={meta.get('request')!r}"
            )
        body = reply["body"]
        if mode != "native" or reply["status"] != 0:
            body = body.decode("utf-8", errors="replace")
        self.requests.append(
            {
                "request": want_id,
                "mode": mode,
                "args": list(extra_args),
                "payload_sha256": reply["payload_sha256"],
                "status": reply["status"],
                "meta": meta,
                "metadata_bytes": reply["metadata_bytes"],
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
        "producer_sha256": record["producer_sha256"],
        "run_id": record["run_id"],
    }
    atomic_write_json(last_good_dir / "record.json", saved)
    return saved


def _ms_since(started: int) -> float:
    return round((time.monotonic_ns() - started) / 1_000_000.0, 3)


def run_cycle(
    case: CaseSpec,
    *,
    compiler_root: Path,
    state_dir: Path,
    producer_session: ProducerSession,
    require_changed_from: str | None = None,
    expected_override: dict | None = None,
    promote_on_pass: bool = True,
    use_bwrap: bool = True,
    run_witness: bool = True,
) -> tuple[bool, dict]:
    """Run one cycle: the resident producer lays out the edited compiler, which answers over session v1."""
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
    producer = load_producer(state_dir)
    record = producer["record"]
    source_manifest = compute_source_manifest(compiler_root)
    units = compiler_units(compiler_root)
    subject_bytes, subject_sha = load_pinned_fixture(case.subject_fixture)
    witness_bytes: bytes | None = None
    witness_sha: str | None = None
    if (run_witness or case.kind in ("construction", "minimum")) and case.witness_fixture is not None:
        witness_bytes, witness_sha = load_pinned_fixture(case.witness_fixture)
    if producer_session.sha256 != record["producer_sha256"] or producer_session.kit != producer["kit"]:
        raise Refused("producer session does not serve this state's producer and registered shell")
    prior_last_good = read_last_good(state_dir)
    verify_inputs_ms = _ms_since(t0)

    staged_candidate = run_dir / "staged" / "candidate"
    built = producer_session.lay_out(units, staged_candidate)

    receipt: dict = {
        "version": 2,
        "run_id": run_id,
        "finished_at": None,
        "case": case.name,
        "status": "unknown",
        "producer": {
            "sha256": record["producer_sha256"],
            "shell_sha256": record["shell_sha256"],
            "seed_sha256": record["seed_sha256"],
            "baseline_manifest_sha256": record["baseline_manifest_sha256"],
        },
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
            "rc": built["rc"],
            "build_ms": built["layout_ms"],
            "candidate_sha256": built["candidate_sha256"],
            "candidate_bytes": built["candidate_bytes"],
            "producer_request": producer_session.requests,
            "work": built["work"],
            "stderr_tail": built["stderr"][-4000:],
        },
        "candidate_launched": False,
        "launch": None,
        "observed": None,
        "witness": None,
        "mismatches": [],
        "last_good_before": prior_last_good["candidate_sha256"] if prior_last_good else None,
        "last_good_after": prior_last_good["candidate_sha256"] if prior_last_good else None,
        "last_good_promoted": False,
        "intervals_ms": {
            "verify_inputs_ms": verify_inputs_ms,
            "build_ms": built["layout_ms"],
            "seal_ms": 0.0,
            "exec_ms": 0.0,
            "witness_ms": 0.0,
            "observe_promote_ms": 0.0,
            "total_ms": 0.0,
        },
        "run_dir": str(run_dir),
    }

    def finish(status: str, mismatches: list[str]) -> tuple[bool, dict]:
        after_lg = read_last_good(state_dir)
        receipt["last_good_after"] = after_lg["candidate_sha256"] if after_lg else None
        receipt["status"] = status
        receipt["mismatches"] = mismatches
        receipt["finished_at"] = utc_now()
        receipt["intervals_ms"]["total_ms"] = _ms_since(total_started)
        atomic_write_json(run_dir / "receipt.json", receipt)
        return False, receipt

    if built["rc"] != 0:
        return finish("admission_refused" if built["rc"] in (75, 125) else "build_failed", [])

    if case.kind in ("scoped", "construction", "minimum"):
        receipt["build"]["checked_bodies"] = [c["name"] for c in producer_session.causes if c["checked"]]

    candidate_sha = built["candidate_sha256"]
    if (source_manifest["manifest_sha256"] == record["baseline_manifest_sha256"]
            and candidate_sha != record["producer_sha256"]):
        return finish("baseline_not_reproduced", [
            f"baseline sources laid out to {candidate_sha}, not the producer {record['producer_sha256']}"])
    if require_changed_from is not None and candidate_sha == require_changed_from:
        return finish("unchanged_candidate_refused",
                      [f"candidate executable digest did not change from {require_changed_from}"])

    t_seal = time.monotonic_ns()
    launch_record_path = run_dir / "launch_record.json"
    seal_launch_record(
        launch_record_path,
        case_name=case.name,
        candidate_path=staged_candidate,
        candidate_sha256=candidate_sha,
        source_manifest_sha256=source_manifest["manifest_sha256"],
        producer_record=record,
        subject_fixture=case.subject_fixture,
        subject_sha256=subject_sha,
        namespace_dir=run_dir / "candidate_env",
    )
    receipt["intervals_ms"]["seal_ms"] = _ms_since(t_seal)

    # One private session of the exact candidate serves every request of this cycle.
    session = SealedSession(launch_record_path, run_dir / "candidate_env", use_bwrap=use_bwrap)
    receipt["candidate_launched"] = True
    started = time.monotonic_ns()
    try:
        witness_ms = 0.0
        if case.kind == "scoped":
            launches = receipt["program_launches"] = {}

            def launch(label, image, digest):
                result, launches[label] = _run_program(run_dir / label, image, digest, use_bwrap)
                return result

            sequence = scoped.exercise(case.name, subject_bytes, session, launch)
            execution = sum(r["exec_ms"] for r in session.requests) + sum(r["exec_ms"] for r in launches.values())
            receipt["intervals_ms"]["exec_ms"] = round(execution, 3)
            witness_ms = _ms_since(started) - execution
        elif case.kind == "minimum":
            receipt["witness"] = {"fixture": case.witness_fixture, "sha256": witness_sha}
            ranges = minimum.findings(subject_bytes, session)
            receipt["intervals_ms"]["exec_ms"] = round(sum(r["exec_ms"] for r in session.requests), 3)
            started_witness = time.monotonic_ns()
            operands = minimum.findings(witness_bytes, session)
            witness_ms = _ms_since(started_witness)
            sequence = minimum.compare(subject_bytes, witness_bytes, {"range": ranges, "operands": operands})
        else:
            reply = session.request(case.session_mode, subject_bytes)
            receipt["intervals_ms"]["exec_ms"] = reply["exec_ms"]
        if witness_bytes is not None and case.kind == "construction":
            w_lower = session.request("lower", witness_bytes)
            if w_lower["status"] != 0:
                raise Refused(f"construction lower refused: {w_lower['body']!r}")
            name, graph, first, second, target = construction.construction_calls(parse_lower_graphs(w_lower["body"]))
            w_graph = session.request("graph", graph.encode())
            witness_ms = w_lower["exec_ms"] + w_graph["exec_ms"]
            receipt["witness"] = {
                "fixture": case.witness_fixture, "sha256": witness_sha, "function": name,
                "graph_sha256": sha256_bytes(graph.encode()), "graph": graph,
                "first": first, "second": second, "failure": target,
                "report": observe_case(case, w_graph["status"], w_graph["body"]),
            }
        elif witness_bytes is not None and case.kind != "minimum":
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
    except SessionClosed as exc:
        receipt["intervals_ms"]["exec_ms"] = _ms_since(started)
        receipt["launch"] = session.close()
        receipt["launch"]["stderr"] = exc.stderr.decode("utf-8", errors="replace")
        receipt["launch"]["unanswered"] = session.unanswered
        return finish("candidate_exited", [str(exc)])
    except Refused as exc:
        if case.kind in ("scoped", "construction", "minimum"):
            receipt["launch"] = session.close()
            receipt["intervals_ms"]["witness_ms"] = _ms_since(started)
            return finish("observation_mismatch", [str(exc)])
        session.abort()
        raise
    receipt["launch"] = session.close()

    t_obs = time.monotonic_ns()
    program_ms = 0.0
    expected = expected_override if expected_override is not None else case.baseline_expected
    try:
        if case.kind in ("minimum", "scoped"):
            observed = sequence
        elif case.kind == "program":
            if reply["status"] != 0:
                raise Refused(f"native compilation failed: {reply['body']!r}")
            emitted = receipt["launch"]["requests"][0]["body_sha256"]
            observed, program_launch = _run_program(run_dir, reply["body"], emitted, use_bwrap)
            receipt["program_launch"] = program_launch
            program_ms = program_launch["exec_ms"]
            receipt["intervals_ms"]["exec_ms"] = round(reply["exec_ms"] + program_ms, 3)
        else:
            observed = observe_case(case, reply["status"], reply["body"])
        mismatches = check_expectation(case, observed, expected, case.name)
        if case.kind == "construction" and receipt["witness"]:
            witness = receipt["witness"]
            try:
                construction.check_source(witness, expected_override is not None)
            except (Refused, KeyError) as exc:
                mismatches.append(f"construction witness: {exc}")
    except Refused as exc:
        observed = {"rc": reply["status"]}
        if isinstance(reply["body"], str):
            observed["body"] = reply["body"]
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
                "producer_sha256": record["producer_sha256"],
                "run_id": run_id,
            },
        )
        receipt["last_good_promoted"] = True
        receipt["last_good_after"] = promoted["candidate_sha256"]
    else:
        after_lg = read_last_good(state_dir)
        receipt["last_good_after"] = after_lg["candidate_sha256"] if after_lg else None
    receipt["status"] = "passed" if passed else "observation_mismatch"
    receipt["intervals_ms"]["observe_promote_ms"] = round(_ms_since(t_obs) - program_ms, 3)
    receipt["intervals_ms"]["total_ms"] = _ms_since(total_started)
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


def _tamper_refusal(case: CaseSpec, base: dict, control_state: Path, producer_record: dict, use_bwrap: bool) -> dict:
    """A launch record sealed for the baseline candidate must refuse a byte-flipped copy before exec."""
    tamper_dir = control_state / "tamper-check"
    tamper_dir.mkdir()
    tampered_bin = tamper_dir / "candidate"
    shutil.copyfile(Path(base["run_dir"]) / "staged" / "candidate", tampered_bin)
    tamper_record = tamper_dir / "launch_record.json"
    seal_launch_record(
        tamper_record,
        case_name=case.name,
        candidate_path=tampered_bin,
        candidate_sha256=base["build"]["candidate_sha256"],
        source_manifest_sha256=base["source_manifest"]["manifest_sha256"],
        producer_record=producer_record,
        subject_fixture=case.subject_fixture,
        subject_sha256=base["subject"]["sha256"],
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
        return {"refused": True, "reason": str(exc)}
    raise Refused("tampered candidate was not refused before launch")


def _check_runtime_failure(fault: RuntimeFailure, failed: dict, base: dict, edited: dict) -> None:
    launch = failed["launch"]
    if failed["status"] != "candidate_exited" or not failed["candidate_launched"] or not launch:
        raise Refused(f"expected a candidate runtime failure, got {failed['status']}")
    digest = failed["build"]["candidate_sha256"]
    if (failed["build"]["rc"] != 0 or not digest
            or digest in (base["build"]["candidate_sha256"], edited["build"]["candidate_sha256"])
            or launch["candidate_sha256_before"] != digest or launch["candidate_sha256_after"] != digest):
        raise Refused("runtime failure did not execute a distinct, intact compiler")
    if (launch["exit_rc"], launch["stderr"]) != (fault.exit_rc, fault.stderr):
        raise Refused(f"unexpected candidate exit {launch['exit_rc']}: {launch['stderr']!r}")
    if launch["unanswered"] != {"mode": "native", "payload_sha256": edited["subject"]["sha256"]}:
        raise Refused("candidate did not fail on the original program")
    if launch["requests"] or failed["observed"] is not None or failed["last_good_promoted"]:
        raise Refused("failed candidate returned or promoted an answer")


def _check_unchanged(base: dict, repeat: dict) -> None:
    first, second = base["build"], repeat["build"]
    if (first["producer_request"], second["producer_request"]) != (1, 2):
        raise Refused("unchanged control requires consecutive cold and warm producer requests")
    if base["run_dir"] == repeat["run_dir"] or not repeat["candidate_launched"]:
        raise Refused("unchanged control requires a fresh candidate launch")
    if (first["candidate_sha256"] != second["candidate_sha256"]
            or any(base[key] != repeat[key] for key in ("source_manifest", "subject", "observed"))
            or repeat["last_good_after"] != first["candidate_sha256"] or repeat["last_good_promoted"]):
        raise Refused("unchanged repeat changed inputs, executable, answer or last working compiler")

    cold, warm = first["work"], second["work"]
    if not cold or not warm or not cold.get("compile") or not cold.get("retained"):
        raise Refused("missing producer reuse evidence")
    bodies = cold["checked"]
    members = cold["compile"].get("compiled")
    generated = cold["compile"].get("generated")
    if any(type(n) is not int or n <= 0 for n in (bodies, members, generated)):
        raise Refused("empty or invalid cold compiler inventory")
    windows = members + generated
    if (cold["retained"].get("bodies") != bodies or cold["reused"] != 0
            or cold["compile"].get("reused") != 0 or cold["relink"] != "full"
            or cold["layout"] != {"rewritten": windows, "kept": 0}):
        raise Refused("inconsistent cold compiler inventory")
    if (warm["checked"] != 0 or warm["reused"] != bodies or warm["retained"] != cold["retained"]
            or warm["compile"] != {"compiled": 0, "reused": members, "generated": generated}
            or warm["relink"] != "repaired" or warm["layout"] != {"rewritten": 0, "kept": windows}):
        raise Refused(f"unchanged producer did not reuse all bodies, members and layout windows: {warm!r}")


def run_control(
    case: CaseSpec,
    *,
    compiler_root: Path,
    seed_kit: Path,
    kit: tuple[bytes, str],
    state_dir: Path,
    seed_sha256: str | None = None,
    seed_inventory: Path | None = None,
    runner_cmd: str | None = None,
    use_bwrap: bool = True,
) -> tuple[bool, dict]:
    """Establish a private producer and exercise one control in a single resident session."""
    state_dir = Path(state_dir).resolve()
    state_dir.mkdir(parents=True, exist_ok=True)
    # Reject a missing external source before seed work. Each cycle still
    # verifies the exact bytes it sends to the launched compiler.
    if case.kind == "construction" and case.witness_fixture:
        load_pinned_fixture(case.witness_fixture)
    scratch_compiler = state_dir / f"scratch-compiler-{case.name}-{secrets.token_hex(4)}"
    shutil.copytree(Path(compiler_root).resolve(), scratch_compiler, symlinks=True)

    control_state = state_dir / f"control-state-{case.name}-{secrets.token_hex(4)}"
    control_state.mkdir(parents=True)

    steps: dict[str, dict] = {}
    ok = True

    session: ProducerSession | None = None

    def cycle(**kwargs) -> tuple[bool, dict]:
        assert session is not None
        return run_cycle(case, compiler_root=scratch_compiler, state_dir=control_state,
                         producer_session=session, use_bwrap=use_bwrap, **kwargs)

    def exercise(producer: dict) -> None:
        assert session is not None
        base_ok, base = cycle(promote_on_pass=True, run_witness=True)
        steps["baseline"] = base
        if not base_ok:
            raise Refused(f"baseline step failed: {base['status']} {base['mismatches']}")
        base_src_sha = base["source_manifest"]["manifest_sha256"]
        base_bin_sha = base["build"]["candidate_sha256"]
        if base_bin_sha != producer["producer_sha256"]:
            raise Refused("baseline candidate is not the producer")
        last_good = read_last_good(control_state)
        if not last_good or last_good["candidate_sha256"] != base_bin_sha:
            raise Refused("baseline was not saved as the last working compiler")

        if case.mutation is None:
            repeated, repeat = cycle(promote_on_pass=False)
            steps["unchanged"] = repeat
            if not repeated:
                raise Refused(f"unchanged step failed: {repeat['status']} {repeat['mismatches']}")
            _check_unchanged(base, repeat)
            steps["tampered_candidate_refusal"] = _tamper_refusal(case, base, control_state, producer, use_bwrap)
            return

        target_file = scratch_compiler / case.mutation.relpath
        original_bytes = _apply_unique_replacement(target_file, case.mutation.old, case.mutation.new)
        mut_ok, mut = cycle(require_changed_from=base_bin_sha, expected_override=case.mutated_expected,
                            promote_on_pass=False, run_witness=False)
        steps["mutated"] = mut
        if not mut_ok:
            raise Refused(f"mutated step failed: {mut['status']} {mut['mismatches']}")
        if mut["source_manifest"]["manifest_sha256"] == base_src_sha:
            raise Refused("mutated source manifest digest did not change")
        if mut["observed"] == base["observed"]:
            raise Refused("mutated candidate produced identical output to baseline")
        if case.kind == "program" and mut["observed"]["program_sha256"] == base["observed"]["program_sha256"]:
            raise Refused("lowering edit did not change the emitted executable")
        if case.kind == "scoped":
            scoped.verify_edit(case.name, base, mut)
        if case.kind in ("construction", "minimum"):
            name = "source.number.limit" if case.kind == "minimum" else "liveness.record_sites"
            if mut["build"]["checked_bodies"] != [name] or mut["build"]["work"]["checked"] != 1:
                raise Refused(f"expected one recheck of {name}")
            if case.kind == "construction" and case.witness_fixture:
                construction.check_source_edit(base["witness"], mut["witness"])
        if mut["last_good_after"] != base_bin_sha:
            raise Refused("mutated step unexpectedly altered last_good")
        # The resident answer must be the bytes a producer with no session state lays out.
        fresh = fresh_layout(session.compiler, session.kit, compiler_units(scratch_compiler),
                             control_state / f"fresh-{secrets.token_hex(4)}" / "candidate",
                             runner_cmd=runner_cmd)
        steps["mutated_fresh_layout"] = fresh
        if fresh["rc"] != 0 or fresh["candidate_sha256"] != mut["build"]["candidate_sha256"]:
            raise Refused(f"resident edit {mut['build']['candidate_sha256']} differs from the fresh layout "
                          f"{fresh['candidate_sha256']} (rc {fresh['rc']})")

        before_break = target_file.read_bytes()
        target_file.write_bytes(before_break + b"\nfn __compiler_cycle_broken_syntax( -> {\n")
        fail_ok, fail = cycle(promote_on_pass=False, run_witness=False)
        steps["failed_build"] = fail
        if fail_ok or fail["status"] != "build_failed":
            raise Refused(f"broken compiler edit was not refused: status={fail['status']}")
        if fail["candidate_launched"]:
            raise Refused("failed build launched a candidate")
        if fail["last_good_after"] != base_bin_sha:
            raise Refused("failed build damaged or replaced last_good")

        target_file.write_bytes(before_break)
        if fault := case.runtime_failure:
            line = before_break.count(b"\n") + 2
            if (fail["build"]["rc"] != 65 or fail["build"]["candidate_sha256"] is not None
                    or fail["build"]["stderr_tail"] != f"lower:{line}:36: expected a name\n"):
                raise Refused(f"unexpected source failure: {fail['build']['stderr_tail']!r}")
            fault_file = scratch_compiler / fault.relpath
            repaired = _apply_unique_replacement(fault_file, fault.old, fault.new)
            _, failed = cycle(require_changed_from=mut["build"]["candidate_sha256"], run_witness=False)
            steps["failed_runtime"] = failed
            _check_runtime_failure(fault, failed, base, mut)
            if read_last_good(control_state) != last_good or load_producer(control_state)["record"] != producer:
                raise Refused("failure changed the producer or last working compiler")
            _verify_candidate_before_launch(control_state / "last_good" / "candidate", base_bin_sha)
            fault_file.write_bytes(repaired)

        rec_ok, rec = cycle(expected_override=case.mutated_expected, promote_on_pass=False, run_witness=False)
        steps["recovered"] = rec
        if not rec_ok:
            raise Refused(f"recovered step failed: {rec['status']} {rec['mismatches']}")
        if rec["build"]["candidate_sha256"] != mut["build"]["candidate_sha256"]:
            raise Refused("recovered edit did not lay out to the edited executable's bytes")
        if case.kind in ("construction", "minimum") and rec["witness"] != mut["witness"]:
            raise Refused("repair changed the witness")
        if rec["source_manifest"] != mut["source_manifest"] or rec["observed"] != mut["observed"]:
            raise Refused("repair did not reproduce the edited source and result")

        steps["tampered_candidate_refusal"] = _tamper_refusal(case, base, control_state, producer, use_bwrap)

        target_file.write_bytes(original_bytes)
        rest_ok, rest = cycle(promote_on_pass=True, run_witness=True)
        steps["restored"] = rest
        if not rest_ok:
            raise Refused(f"restored step failed: {rest['status']} {rest['mismatches']}")
        if rest["source_manifest"]["manifest_sha256"] != base_src_sha:
            raise Refused("restored source manifest digest does not match baseline")
        if rest["build"]["candidate_sha256"] != base_bin_sha:
            raise Refused("restored sources did not lay out to the baseline executable byte for byte")
        if case.kind in ("construction", "minimum") and rest["witness"] != base["witness"]:
            raise Refused("revert changed the witness")
        if rest["observed"] != base["observed"]:
            raise Refused("restored candidate output does not match baseline")

    try:
        seed_info = verify_seed_kit(seed_kit, seed_sha256=seed_sha256, seed_inventory=seed_inventory)
        producer = establish_producer(control_state, seed_info, scratch_compiler, kit, runner_cmd=runner_cmd)
        steps["producer"] = producer
        # Every layout below is a request to this one resident producer.
        session = open_producer_session(control_state, runner_cmd=runner_cmd)
        exercise(producer)
        steps["producer_session"] = session.close()
    except Refused as exc:
        ok = False
        steps["error"] = {"reason": str(exc)}
    finally:
        if session is not None:
            session.abort()
        shutil.rmtree(scratch_compiler, ignore_errors=True)

    receipt = {
        "version": 2,
        "finished_at": utc_now(),
        "case": case.name,
        "mutation": None if case.mutation is None else {
            "relpath": case.mutation.relpath,
            "description": case.mutation.description,
        },
        "passed": ok,
        "control_state_dir": str(control_state),
        "steps": steps,
    }
    atomic_write_json(control_state / "control-receipt.json", receipt)
    return ok, receipt
