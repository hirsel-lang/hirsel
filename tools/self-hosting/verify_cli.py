"""Opt-in checked-IR verification entry (`python3 -B tools/self-hosting/verify_cli.py`).

Exports canonical `hirsel.evidence.v2` from the same successful resident standalone
request after final image placement, checks provenance and image identity against
the verified C2==C3 fixed point, and runs the configured proof consumer uncached.
"""

from __future__ import annotations

import ctypes
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
for path in (ROOT, HERE):
    if str(path) not in sys.path:
        sys.path.insert(0, str(path))

from tools.compiler_cycle import session as producer
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.seed import read_sources
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes, sha256_file
import package_capture as framing  # noqa: E402

CONTRACTS_REL = Path("proofs/checked-ir/contracts.json")
DEFAULT_TIMEOUT_S = 180
DURATION = re.compile(r"([1-9][0-9]*)(ms|s|m|h)")
UNIT_SECONDS = {"ms": 0.001, "s": 1.0, "m": 60.0, "h": 3600.0}

EXIT_PROVED = 0
EXIT_FAILED = 1
EXIT_USAGE = 2
EXIT_INCONCLUSIVE = 3

FORBIDDEN_LEAN_PATTERNS = (
    (re.compile(r"\b(sorry|admit|native_decide|implemented_by)\b"), "forbidden proof token"),
    (re.compile(r"(?m)^\s*(?:private\s+|protected\s+)?(?:axiom|unsafe|partial)\b"), "forbidden Lean declaration"),
    (re.compile(r"@\[[^\]]*\bextern\b"), "forbidden extern attribute"),
)

RECHECK_BASE_REL = Path("verify/checked-ir/base.zst")
RECHECK_CHECKER_REL = Path("libexec/hirsel/doppio")


def usage() -> str:
    return (
        "usage: python3 -B tools/self-hosting/verify_cli.py <package-dir> [--only <claim>] [--explain] "
        "[--json] [--no-cache] [--timeout <duration>|none] [--out <new-dir>]\n"
    )


def parse_budget(text: object, what: str) -> float:
    """Seconds in a duration such as `500ms` or `3m`; `none` is infinity."""
    if text == "none":
        return math.inf
    match = DURATION.fullmatch(text) if isinstance(text, str) else None
    if match is None:
        raise Refused(f"{what} requires a positive duration such as `90s` or `5m`, or `none`")
    return int(match[1]) * UNIT_SECONDS[match[2]]


def process_timeout(seconds: float) -> float | None:
    return None if math.isinf(seconds) else seconds


def compute_unit_sources_sha256(units: list[tuple[str, bytes]]) -> str:
    h = hashlib.sha256()
    for name, text in units:
        nb = name.encode("utf-8")
        h.update(struct.pack("<I", len(nb)))
        h.update(nb)
        h.update(struct.pack("<I", len(text)))
        h.update(text)
    return h.hexdigest()


def _find_lake() -> str:
    found = shutil.which("lake")
    if found:
        return found
    elan_lake = Path.home() / ".elan" / "bin" / "lake"
    if elan_lake.is_file() and os.access(elan_lake, os.X_OK):
        return str(elan_lake)
    raise Refused("`lake` not found on PATH or in ~/.elan/bin; install Lean 4.35 via elan to run checked-IR verification")


def _strip_lean_comments_and_strings(text: str) -> str:
    # Remove line comments, block comments, and double-quoted string literals so static
    # forbidden-token checks do not false-positive on diagnostic messages or docstrings.
    out: list[str] = []
    i = 0
    n = len(text)
    block_depth = 0
    in_string = False
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if block_depth > 0:
            if ch == "/" and nxt == "-":
                block_depth += 1
                i += 2
            elif ch == "-" and nxt == "/":
                block_depth -= 1
                i += 2
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
            continue
        if in_string:
            if ch == "\\" and i + 1 < n:
                i += 2
            elif ch == '"':
                in_string = False
                i += 1
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
            continue
        if ch == "-" and nxt == "-":
            while i < n and text[i] != "\n":
                i += 1
            continue
        if ch == "/" and nxt == "-":
            block_depth = 1
            i += 2
            continue
        if ch == '"':
            in_string = True
            i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def scan_lean_sources(project_dir: Path) -> None:
    for path in sorted(project_dir.rglob("*.lean")):
        if ".lake" in path.parts:
            continue
        raw = path.read_text(encoding="utf-8")
        cleaned = _strip_lean_comments_and_strings(raw)
        for pattern, label in FORBIDDEN_LEAN_PATTERNS:
            match = pattern.search(cleaned)
            if match is not None:
                raise Refused(f"{label} `{match.group(0).strip()}` in {path.relative_to(project_dir)}")


def load_contracts(root: Path = ROOT) -> dict:
    path = root / CONTRACTS_REL
    if not path.is_file() or path.is_symlink():
        raise Refused(f"missing pinned contract registry: {path}")
    doc = json.loads(path.read_text(encoding="utf-8"))
    if (doc.get("format") != "hirsel.verify.contracts.v2" or not isinstance(doc.get("claims"), dict)
            or not isinstance(doc.get("consumers"), dict)):
        raise Refused(f"invalid contract registry format in {path}")
    return doc


def consumer_config(contracts: dict, claim_id: str, consumer: str) -> dict:
    """The shared `consumers.<consumer>` config with the claim's own keys; a claim may not override a shared key."""
    shared = contracts["consumers"].get(consumer)
    own = contracts["claims"][claim_id].get("consumers", {}).get(consumer)
    if not isinstance(shared, dict) or not isinstance(own, dict):
        raise Refused(f"unsupported proof consumer `{consumer}` for {claim_id}")
    if overlap := sorted(shared.keys() & own.keys()):
        raise Refused(f"claim `{claim_id}` overrides shared {consumer} keys {overlap}")
    return {**shared, **own}


def load_package_manifest(pkg_dir: Path) -> dict:
    path = pkg_dir / "verify.json"
    if not path.is_file() or path.is_symlink():
        raise Refused(f"missing package verification manifest: {path}")
    doc = json.loads(path.read_text(encoding="utf-8"))
    if doc.get("format") != "hirsel.verify.package.v1" or not isinstance(doc.get("claims"), list):
        raise Refused(f"invalid package verification manifest: {path}")
    if "timeout" in doc:
        parse_budget(doc["timeout"], f"`timeout` in {path}")
    return doc


def validate_claim_against_pin(pkg_doc: dict, claim: dict, contracts: dict, root: Path = ROOT) -> tuple[dict, dict, str]:
    claim_id = claim.get("claim_id")
    if not isinstance(claim_id, str) or claim_id not in contracts["claims"]:
        raise Refused(f"unpinned or unknown claim_id `{claim_id}`")
    pinned = contracts["claims"][claim_id]
    if pkg_doc.get("package") != pinned["package"]:
        raise Refused(f"package `{pkg_doc.get('package')}` does not match pinned `{pinned['package']}` for {claim_id}")
    for key in ("name", "evidence_format", "subjects", "obligations"):
        if claim.get(key) != pinned[key]:
            raise Refused(f"claim `{claim_id}` field `{key}` disagrees with pinned contract")
    consumer_name = claim.get("consumer")
    if not isinstance(consumer_name, str):
        raise Refused(f"unsupported proof consumer `{consumer_name}` for {claim_id}")
    consumer_cfg = consumer_config(contracts, claim_id, consumer_name)
    contract_file = root / consumer_cfg["project_dir"] / consumer_cfg["contract_file"]
    if not contract_file.is_file() or contract_file.is_symlink():
        raise Refused(f"missing pinned contract file: {contract_file}")
    actual_sha = sha256_file(contract_file)
    if actual_sha != consumer_cfg["contract_sha256"]:
        raise Refused(
            f"pinned contract file {consumer_cfg['contract_file']} digest {actual_sha} "
            f"differs from pinned {consumer_cfg['contract_sha256']}"
        )
    return pinned, consumer_cfg, actual_sha


COMPILER_PACKAGE = Path("compiler/hirsel-compiler")
def _build_and_export(pkg_dir: Path, selectors: tuple[str, ...], *, no_cache: bool, work: Path) -> dict:
    compiler_root = ROOT / COMPILER_PACKAGE.parent
    inputs, units = read_sources(compiler_root)
    is_compiler = pkg_dir.resolve() == (ROOT / COMPILER_PACKAGE).resolve()
    driver = producer.bootstrap_driver(work, fresh=no_cache)
    c3_path, c3_sha = driver.path, driver.digest
    if read_sources(compiler_root) != (inputs, units):
        raise Refused("compiler sources changed during verification")

    ev_flags: list[str] = []
    for sel in selectors:
        ev_flags.extend(["--evidence-def", sel])

    kit = driver.kit
    if is_compiler:
        expected_sources_sha = compute_unit_sources_sha256(units)
    else:
        member = str(pkg_dir.resolve().relative_to(pkg_dir.resolve().parent))
        workspace = pkg_dir.resolve().parent
        capture, std = framing.workspace_member([str(c3_path)], workspace, member, ROOT / "core/vendor")
        expected_sources_sha = framing.sources_sha256(member, std, capture)

    session = producer.ProducerSession(c3_path, kit, c3_sha)
    try:
        if is_compiler:
            res = session.lay_out(units, work / "resident_out", flags=tuple(ev_flags))
        else:
            res = session.lay_out_package(member, capture, std, kit, work / "resident_out", flags=tuple(ev_flags))
            if res["rc"] != 0 and "shell section .hirsel_task_abi" in res["stderr"]:
                kit = producer.tasks_kit(c3_path)
                res = session.lay_out_package(member, capture, std, kit, work / "resident_out", flags=tuple(ev_flags))
    finally:
        session.close()
    expected_shell_sha, expected_desc_sha = sha256_bytes(kit[0]), kit[1]
    if not is_compiler and framing.workspace_member([str(c3_path)], workspace, member, ROOT / "core/vendor") != (capture, std):
        raise Refused("package sources changed during verification")

    if res["rc"] != 0:
        if "evidence" in res:
            raise Refused("compiler emitted evidence on a failed standalone request")
        raise Refused(f"resident standalone build failed (rc {res['rc']}): {res['stderr'][-1500:]}")

    resident_bytes = (work / "resident_out").read_bytes()
    resident_sha = res["candidate_sha256"]
    if resident_sha != sha256_bytes(resident_bytes):
        raise Refused("resident standalone image changed after publication")
    if is_compiler and (resident_sha != c3_sha or resident_bytes != c3_path.read_bytes()):
        raise Refused(f"resident standalone image {resident_sha} differs from C3 fixed point {c3_sha}")

    evidence = res.get("evidence")
    if not isinstance(evidence, dict):
        raise Refused("resident standalone succeeded without returning canonical evidence")

    build_meta = evidence.get("build", {})
    if evidence.get("format") != "hirsel.evidence.v2":
        raise Refused(f"unexpected evidence format: {evidence.get('format')!r}")
    if evidence.get("backend") != "direct":
        raise Refused(f"unexpected evidence backend: {evidence.get('backend')!r}")
    if build_meta.get("mode") != "standalone":
        raise Refused(f"unexpected evidence build mode: {build_meta.get('mode')!r}")
    if build_meta.get("image_sha256") != resident_sha:
        raise Refused(f"evidence image_sha256 {build_meta.get('image_sha256')} != selected image {resident_sha}")
    if build_meta.get("shell_sha256") != expected_shell_sha:
        raise Refused(f"evidence shell_sha256 {build_meta.get('shell_sha256')} != {expected_shell_sha}")
    if build_meta.get("shell_descriptor_sha256") != expected_desc_sha:
        raise Refused("evidence shell_descriptor_sha256 mismatch")
    if build_meta.get("sources_sha256") != expected_sources_sha:
        raise Refused(f"evidence sources_sha256 {build_meta.get('sources_sha256')} != {expected_sources_sha}")

    defs_by_sel = {d.get("selector"): d for d in evidence.get("definitions", []) if isinstance(d, dict)}
    for sel in selectors:
        if sel not in defs_by_sel:
            raise Refused(f"evidence bundle missing requested subject `{sel}`")

    return {
        "evidence": evidence,
        "image_sha256": resident_sha,
        "image_bytes": len(resident_bytes),
        "producer_sha256": c3_sha,
        "fixpoint": driver.fixpoint,
        "resident_eq_c3": True if is_compiler else None,
        "shell_sha256": expected_shell_sha,
        "sources_sha256": expected_sources_sha,
        "layout_ms": res["layout_ms"],
        "image": work / "resident_out",
        "subjects": [
            {
                "selector": sel,
                "body_sha256": defs_by_sel[sel]["body_sha256"],
                "code_sha256": defs_by_sel[sel]["member"]["code_sha256"],
                "code_bytes": defs_by_sel[sel]["member"]["code_bytes"],
                "reused": defs_by_sel[sel]["reused"],
            }
            for sel in selectors
        ],
    }


U64_MAX = (1 << 64) - 1
UINT_RE = re.compile(r"^[0-9]+$")


def _is_u64(val: object) -> bool:
    return isinstance(val, int) and not isinstance(val, bool) and 0 <= val <= U64_MAX


def _parse_witness(stdout: str) -> dict | None:
    for line in stdout.splitlines():
        if "witness_json:" not in line:
            continue
        raw = line.split("witness_json:", 1)[1].strip()
        try:
            doc = json.loads(raw)
        except json.JSONDecodeError:
            return None
        if doc is None:
            return None
        if not isinstance(doc, dict):
            return None
        kind = doc.get("kind")
        selector = doc.get("selector")
        inputs = doc.get("inputs")
        outcome = doc.get("outcome")
        value = doc.get("value")
        detail = doc.get("detail")
        if kind not in ("disproved", "unsupported"):
            return None
        if not isinstance(selector, str) or not selector:
            return None
        if not isinstance(inputs, list) or not all(_is_u64(x) for x in inputs):
            return None
        if not isinstance(outcome, str) or not outcome:
            return None
        if outcome == "returned":
            if not _is_u64(value):
                return None
        elif value is not None:
            return None
        if not isinstance(detail, str) or not detail:
            return None
        return {
            "kind": kind,
            "selector": selector,
            "inputs": list(inputs),
            "outcome": outcome,
            "value": value,
            "detail": detail,
        }
    return None


def _independent_bitmap_spec(selector: str, inputs: list[int]) -> int | None:
    if selector == "liveness.words_for" and len(inputs) == 1 and _is_u64(inputs[0]):
        n = inputs[0]
        return 1 if n == 0 else (n + 63) // 64
    if selector == "liveness.tail_mask" and len(inputs) == 2 and all(_is_u64(x) for x in inputs):
        n, w = inputs
        expected_w = 1 if n == 0 else (n + 63) // 64
        if w != expected_w:
            return None
        used = n - (w - 1) * 64
        return U64_MAX if used >= 64 else (1 << used) - 1
    return None


def replay_disproof_native(
    witness: dict | None,
    units: list[tuple[str, bytes]],
    *,
    compiler_path: Path,
    compiler_sha256: str,
    kit: tuple[bytes, str],
    work_dir: Path,
    timeout_s: float = 30.0,
) -> dict:
    """Replay a typed disproof witness in a compiled harness built from the same
    modified source units, compiler, and kit. Refusals, traps, timeouts, and
    missing outputs never count as agreement.
    """
    if (
        not isinstance(witness, dict)
        or witness.get("kind") != "disproved"
        or witness.get("outcome") != "returned"
        or not _is_u64(witness.get("value"))
    ):
        return {
            "agreed": False,
            "selector": witness.get("selector") if isinstance(witness, dict) else None,
            "inputs": witness.get("inputs") if isinstance(witness, dict) else None,
            "outcome": "missing_witness",
            "native_value": None,
            "checked_ir_value": witness.get("value") if isinstance(witness, dict) else None,
            "spec_value": None,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    selector = witness["selector"]
    inputs = witness["inputs"]
    checked_ir_value = witness["value"]
    spec_value = _independent_bitmap_spec(selector, inputs)
    if spec_value is None:
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "unsupported_selector",
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": None,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    unit_map = {name.partition("=")[0]: data for name, data in units}
    if "ir" not in unit_map or "liveness" not in unit_map:
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "missing_source",
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": spec_value,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    if selector == "liveness.words_for":
        call_expr = f"liveness.words_for({inputs[0]}u64)"
    else:
        call_expr = f"liveness.tail_mask({inputs[0]}u64, {inputs[1]}u64)"

    harness_src = (
        "pub fn main(out: Stdout) -> Result[(), Exit] waits {\n"
        f"    let value: u64 = {call_expr}\n"
        '    stdout.write(out, "\\(value)\\n") ?=> |_| Exit(status: 74)\n'
        "    Ok(())\n"
        "}\n"
    ).encode("utf-8")

    work_dir.mkdir(parents=True, exist_ok=True)
    exe = work_dir / "replay_bin"
    res = producer.fresh_layout(
        compiler_path,
        kit,
        [("ir", unit_map["ir"]), ("liveness", unit_map["liveness"]), ("main", harness_src)],
        exe,
        expected_sha256=compiler_sha256,
    )
    if res["rc"] != 0:
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "compile_refused",
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": spec_value,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
            "stderr": res["stderr"][-500:],
        }

    try:
        proc = subprocess.run([str(exe)], capture_output=True, timeout=timeout_s)
    except subprocess.TimeoutExpired:
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "timeout",
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": spec_value,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    if proc.returncode != 0:
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "trapped",
            "returncode": proc.returncode,
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": spec_value,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    raw_out = proc.stdout.decode("utf-8", errors="replace").strip()
    if not UINT_RE.fullmatch(raw_out):
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "missing_output",
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": spec_value,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    native_value = int(raw_out)
    if not _is_u64(native_value):
        return {
            "agreed": False,
            "selector": selector,
            "inputs": inputs,
            "outcome": "out_of_range_output",
            "native_value": None,
            "checked_ir_value": checked_ir_value,
            "spec_value": spec_value,
            "native_eq_checked_ir": False,
            "native_ne_spec": False,
        }

    native_eq_ir = native_value == checked_ir_value
    native_ne_spec = native_value != spec_value
    ir_ne_spec = checked_ir_value != spec_value
    return {
        "agreed": native_eq_ir and native_ne_spec and ir_ne_spec,
        "selector": selector,
        "inputs": inputs,
        "outcome": "returned",
        "native_value": native_value,
        "checked_ir_value": checked_ir_value,
        "spec_value": spec_value,
        "native_eq_checked_ir": native_eq_ir,
        "native_ne_spec": native_ne_spec,
    }


def _zstd(data: bytes) -> bytes:
    return subprocess.run(["zstd", "-q", "-3", "--single-thread", "-c"], input=data,
                          capture_output=True, check=True).stdout


def pinned_checker(pin: dict) -> bytes:
    """The staged checker when it matches its pin, and otherwise the pinned upstream binary."""
    from tools.compiler_cycle.cache import staged_hirsel_dir
    staged = staged_hirsel_dir() / "toolchain" / RECHECK_CHECKER_REL
    if staged.is_file():
        checker = staged.read_bytes()
        if sha256_bytes(checker) == pin["sha256"]:
            return checker
    url = f"https://raw.githubusercontent.com/leanprover/doppio/{pin['revision']}/checker/bin/doppio"
    with urllib.request.urlopen(url, timeout=60) as reply:
        checker = reply.read()
    if sha256_bytes(checker) != pin["sha256"]:
        raise Refused(f"{url} does not match its pin")
    return checker


def install_recheck(base: bytes, checker: bytes) -> Path:
    """Install the shared proof base and the pinned checker beside the staged launcher.

    `hirsel verify --recheck` checks both pins."""
    from tools.compiler_cycle.cache import SELF_HOST_STAGE_CMD, staged_hirsel, staged_hirsel_dir
    hirsel = staged_hirsel()
    if not hirsel.is_file():
        raise Refused(f"no staged development launcher; run {SELF_HOST_STAGE_CMD}")
    toolchain = staged_hirsel_dir() / "toolchain"
    for rel, data, mode in ((RECHECK_BASE_REL, _zstd(base), 0o400), (RECHECK_CHECKER_REL, checker, 0o500)):
        (toolchain / rel).parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        atomic_write_bytes(toolchain / rel, data, mode=mode)
    return hirsel


def recheck_native(
    project: Path,
    lake: list[str],
    consumer_cfg: dict,
    claim_name: str,
    evidence: dict,
    image: Path,
    *,
    timeout_s: float,
    bundle: Path | None = None,
) -> dict:
    """Export the proved theorem and accept it only when native `hirsel verify --recheck` does.

    The proof bundle (`evidence.json`, `proof.zst`, `image`) is written to `bundle`, an empty
    directory the caller owns, or to temporary storage."""
    base = consumer_cfg["base"]
    roots = [*base["roots"], consumer_cfg["theorem"]]
    try:
        exported = subprocess.run([*lake, "env", "leanexport", consumer_cfg["contract_module"], "--", *roots],
                                  cwd=project, capture_output=True, timeout=process_timeout(timeout_s))
    except subprocess.TimeoutExpired:
        return {"result": "inconclusive", "reason": f"proof export timed out after {timeout_s:g}s"}
    if exported.returncode != 0:
        return {"result": "failed", "reason": f"cannot export {consumer_cfg['theorem']}: {exported.stderr.decode(errors='replace')[-500:]}"}
    prefix = exported.stdout[:base["bytes"]]
    if sha256_bytes(prefix) != base["sha256"]:
        return {"result": "failed", "reason": f"the export of {consumer_cfg['theorem']} does not extend the pinned shared base"}
    hirsel = install_recheck(prefix, pinned_checker(consumer_cfg["checker"]))
    with tempfile.TemporaryDirectory(prefix="hirsel-recheck-") as td:
        proof = bundle if bundle is not None else Path(td) / "proof"
        proof.mkdir(exist_ok=True)
        (proof / "evidence.json").write_bytes(
            json.dumps(evidence, separators=(",", ":"), ensure_ascii=False).encode("utf-8"))
        (proof / "proof.zst").write_bytes(_zstd(exported.stdout[base["bytes"]:]))
        shutil.copyfile(image, proof / "image")
        cmd = [str(hirsel), "verify", "--recheck", proof.name, "--only", claim_name,
               "--image", f"{proof.name}/image", "--json"]
        try:
            proc = subprocess.run(cmd, cwd=proof.parent, capture_output=True, text=True, timeout=process_timeout(timeout_s))
        except subprocess.TimeoutExpired:
            return {"result": "inconclusive", "reason": f"native recheck timed out after {timeout_s:g}s"}
    try:
        verdict = json.loads(proc.stdout)
        reason = verdict["reason"]
    except (ValueError, KeyError, TypeError):
        return {"result": "failed", "reason": f"native recheck exited {proc.returncode} without a verdict: {proc.stderr[-500:]}"}
    if proc.returncode == 0 and verdict.get("verdict") == "proved":
        return {"result": "proved", "reason": f"native recheck: {reason}"}
    if proc.returncode == 3:
        return {"result": "inconclusive", "reason": f"native recheck refused: {reason}"}
    return {"result": "failed", "reason": f"native recheck {verdict.get('verdict')}: {reason}"}


def run_lean_consumer(
    evidence: dict,
    consumer_cfg: dict,
    *,
    claim_name: str,
    image: Path,
    timeout_s: float = DEFAULT_TIMEOUT_S,
    root: Path = ROOT,
    bundle: Path | None = None,
) -> dict:
    lake_bin = _find_lake()
    src_dir = root / consumer_cfg["project_dir"]
    if not src_dir.is_dir():
        raise Refused(f"missing Lean consumer directory: {src_dir}")

    toolchain = consumer_cfg["toolchain"]
    contract_module = consumer_cfg["contract_module"]
    witness_module = consumer_cfg["witness_module"]

    build = evidence["build"]
    started = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="hirsel-verify-lean-") as td:
        dst = Path(td) / "checked-ir"
        shutil.copytree(
            src_dir,
            dst,
            ignore=shutil.ignore_patterns(".lake", "EvidenceData.lean", "evidence.json"),
        )
        scan_lean_sources(dst)

        ev_text = json.dumps(evidence, separators=(",", ":"), ensure_ascii=True)
        (dst / "CheckedIR" / "evidence.json").write_text(ev_text, encoding="utf-8")
        (dst / "CheckedIR" / "EvidenceData.lean").write_text(
            "import CheckedIR.ImportEvidence\n\n"
            "namespace CheckedIR\n"
            "namespace EvidenceData\n\n"
            f'load_checked_evidence "evidence.json" "{build["image_sha256"]}" '
            f'"{build["sources_sha256"]}" "{build["shell_sha256"]}"\n\n'
            "end EvidenceData\n"
            "end CheckedIR\n",
            encoding="utf-8",
        )

        cmd = [lake_bin, f"+{toolchain}", "--no-cache", "--wfail", "build", contract_module]
        try:
            proc = subprocess.run(cmd, cwd=dst, capture_output=True, text=True, timeout=process_timeout(timeout_s))
        except subprocess.TimeoutExpired:
            return {
                "result": "inconclusive",
                "reason": f"proof consumer timed out after {timeout_s:g}s",
                "elapsed_ms": round((time.monotonic() - started) * 1000.0, 1),
                "witness": None,
            }

        if proc.returncode == 0:
            recheck = recheck_native(dst, [lake_bin, f"+{toolchain}"], consumer_cfg, claim_name, evidence, image,
                                     timeout_s=max(1.0, timeout_s - (time.monotonic() - started)), bundle=bundle)
            return {**recheck, "elapsed_ms": round((time.monotonic() - started) * 1000.0, 1), "witness": None}

        # Proof failed: run WitnessCheck to classify disproved vs unsupported vs failed.
        witness_cmd = [lake_bin, f"+{toolchain}", "--no-cache", "--wfail", "build", witness_module]
        witness = None
        try:
            wproc = subprocess.run(witness_cmd, cwd=dst, capture_output=True, text=True, timeout=process_timeout(max(30.0, timeout_s)))
            if wproc.returncode == 0:
                witness = _parse_witness(wproc.stdout)
        except subprocess.TimeoutExpired:
            pass

        if witness and witness["kind"] == "disproved":
            return {
                "result": "disproved",
                "reason": witness["detail"],
                "elapsed_ms": round((time.monotonic() - started) * 1000.0, 1),
                "witness": witness,
            }
        if witness and witness["kind"] == "unsupported":
            return {
                "result": "unsupported",
                "reason": witness["detail"],
                "elapsed_ms": round((time.monotonic() - started) * 1000.0, 1),
                "witness": witness,
            }
        excerpt = (proc.stdout + "\n" + proc.stderr).strip()[-1500:]
        return {
            "result": "failed",
            "reason": "proof consumer rejected candidate",
            "elapsed_ms": round((time.monotonic() - started) * 1000.0, 1),
            "witness": witness,
            "diagnostics": excerpt,
        }


def _publish(staging: Path, out: Path) -> None:
    """Durably rename the complete proof bundle to `out`, never replacing an existing path."""
    for item in staging.iterdir():
        with open(item, "rb") as f:
            os.fsync(f.fileno())
    for directory in (staging, out.parent):
        fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)
    libc = ctypes.CDLL(None, use_errno=True)
    at_fdcwd, rename_noreplace = -100, 1
    if libc.renameat2(at_fdcwd, os.fsencode(staging), at_fdcwd, os.fsencode(out), rename_noreplace) != 0:
        err = ctypes.get_errno()
        raise Refused(f"cannot publish the proof bundle at {out}: {os.strerror(err)}")
    fd = os.open(out.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def verify_package(
    pkg_dir: Path,
    *,
    only: str | None = None,
    no_cache: bool = False,
    timeout_s: float | None = None,
    root: Path = ROOT,
    out: Path | None = None,
) -> dict:
    """Verify the selected claims. With `out`, publish the one claim's proof bundle there,
    atomically and only when native recheck proved it; any other outcome leaves no `out`."""
    contracts = load_contracts(root)
    pkg_doc = load_package_manifest(pkg_dir)
    if timeout_s is None:
        timeout_s = parse_budget(pkg_doc.get("timeout", f"{DEFAULT_TIMEOUT_S}s"), "`timeout`")
    claims = pkg_doc["claims"]
    if only is not None:
        claims = [c for c in claims if c.get("name") == only]
        if not claims:
            raise Refused(f"no verification claim named `{only}` in {pkg_dir / 'verify.json'}")
    if not claims:
        raise Refused(f"no verification claims declared in {pkg_dir / 'verify.json'}")
    staging: Path | None = None
    if out is not None:
        if len(claims) != 1:
            raise Refused("`--out` writes one proof bundle; select its claim with `--only`")
        if os.path.lexists(out):
            raise Refused(f"`--out` must name a new path; {out} exists")
        if not out.parent.is_dir():
            raise Refused(f"`--out` parent directory {out.parent} does not exist")
        staging = Path(tempfile.mkdtemp(prefix=f".{out.name}.", dir=out.parent))
    try:
        report = _verify_claims(pkg_doc, claims, contracts, pkg_dir, no_cache=no_cache, timeout_s=timeout_s,
                                root=root, bundle=staging)
        if staging is not None and report["result"] == "proved":
            _publish(staging, out)
            staging = None
            report["out"] = str(out)
        return report
    finally:
        if staging is not None:
            shutil.rmtree(staging, ignore_errors=True)


def _verify_claims(pkg_doc: dict, claims: list, contracts: dict, pkg_dir: Path, *, no_cache: bool,
                   timeout_s: float, root: Path, bundle: Path | None) -> dict:
    reports = []
    with tempfile.TemporaryDirectory(prefix="hirsel-verify-") as td:
        work_root = Path(td)
        for idx, claim in enumerate(claims):
            pinned, consumer_cfg, contract_sha = validate_claim_against_pin(pkg_doc, claim, contracts, root)
            selectors = tuple(sub["selector"] for sub in pinned["subjects"])
            export = _build_and_export(pkg_dir, selectors, no_cache=no_cache, work=work_root / f"claim-{idx}")
            proof = run_lean_consumer(export["evidence"], consumer_cfg, claim_name=claim["name"],
                                      image=export["image"], timeout_s=timeout_s, root=root, bundle=bundle)
            reports.append({
                "name": claim["name"],
                "claim_id": claim["claim_id"],
                "package": pkg_doc["package"],
                "evidence_format": claim["evidence_format"],
                "consumer": claim["consumer"],
                "toolchain": consumer_cfg["toolchain"],
                "contract_module": consumer_cfg["contract_module"],
                "contract_sha256": contract_sha,
                "obligations": pinned["obligations"],
                "assumptions": claim.get("assumptions", []),
                "allowed_axioms": sorted(consumer_cfg["allowed_axioms"]),
                "build": {
                    "fixpoint": export["fixpoint"],
                    "resident_eq_c3": export["resident_eq_c3"],
                    "image_sha256": export["image_sha256"],
                    "image_bytes": export["image_bytes"],
                    "producer_sha256": export["producer_sha256"],
                    "shell_sha256": export["shell_sha256"],
                    "sources_sha256": export["sources_sha256"],
                    "layout_ms": export["layout_ms"],
                    "relink": export["evidence"]["build"]["relink"],
                    "unit_count": export["evidence"]["build"]["unit_count"],
                },
                "subjects": export["subjects"],
                "result": proof["result"],
                "reason": proof["reason"],
                "proof_ms": proof["elapsed_ms"],
                "witness": proof["witness"],
                **({"diagnostics": proof["diagnostics"]} if "diagnostics" in proof else {}),
            })

    results = {r["result"] for r in reports}
    if results == {"proved"}:
        overall = "proved"
        exit_code = EXIT_PROVED
    elif "inconclusive" in results and not (results & {"disproved", "unsupported", "failed"}):
        overall = "inconclusive"
        exit_code = EXIT_INCONCLUSIVE
    else:
        overall = "disproved" if "disproved" in results else ("unsupported" if "unsupported" in results else "failed")
        exit_code = EXIT_FAILED
    return {"format": "hirsel.verify.report.v1", "result": overall, "exit_code": exit_code, "claims": reports}


def format_report(report: dict, *, explain: bool) -> str:
    lines: list[str] = []
    for c in report["claims"]:
        lines.append(f"{c['result'].upper()} {c['name']} ({c['claim_id']})")
        if explain or c["result"] != "proved":
            b = c["build"]
            lines.append(f"  package:         {c['package']}")
            lines.append(f"  evidence_format: {c['evidence_format']}")
            lines.append(f"  consumer:        {c['consumer']} ({c['toolchain']}, {c['contract_module']})")
            lines.append(f"  contract_sha256: {c['contract_sha256']}")
            lines.append(f"  image_sha256:    {b['image_sha256']} ({b['image_bytes']} bytes, fixpoint={b['fixpoint']}, resident==C3={b['resident_eq_c3']})")
            lines.append(f"  shell_sha256:    {b['shell_sha256']}")
            lines.append(f"  sources_sha256:  {b['sources_sha256']} ({b['unit_count']} units, relink={b['relink']})")
            lines.append(f"  obligations:     {', '.join(c['obligations'])}")
            lines.append("  subjects:")
            for s in c["subjects"]:
                lines.append(
                    f"    - {s['selector']} body_sha256={s['body_sha256'][:16]} "
                    f"code_sha256={s['code_sha256'][:16]} ({s['code_bytes']} bytes)"
                )
            lines.append(f"  permitted_axioms:{' ' + ', '.join(c['allowed_axioms'])}")
            if c["assumptions"]:
                lines.append("  assumptions:")
                for a in c["assumptions"]:
                    lines.append(f"    - {a}")
            lines.append(f"  reason:          {c['reason']}")
            if c["witness"]:
                lines.append(f"  witness:         {c['witness']['detail']}")
            if c.get("diagnostics"):
                lines.append("  diagnostics:")
                for dline in c["diagnostics"].splitlines()[-12:]:
                    lines.append(f"    {dline}")
    if report.get("out"):
        lines.append(f"published proof bundle: {report['out']}")
    return "\n".join(lines) + "\n"


def parse_args(args: list[str], *, json_default: bool = False) -> dict:
    pkg_arg: str | None = None
    only: str | None = None
    explain = False
    as_json = json_default
    no_cache = False
    timeout_s: float | None = None
    out: str | None = None
    i = 0
    while i < len(args):
        arg = args[i]
        if arg in ("-h", "--help"):
            return {"help": True}
        if arg == "--only":
            if i + 1 >= len(args) or only is not None:
                raise Refused("`--only` requires one claim name")
            only = args[i + 1]
            i += 2
            continue
        if arg == "--out":
            if i + 1 >= len(args) or out is not None:
                raise Refused("`--out` requires one new directory path")
            out = args[i + 1]
            i += 2
            continue
        if arg == "--explain":
            explain = True
            i += 1
            continue
        if arg == "--json":
            as_json = True
            i += 1
            continue
        if arg == "--no-cache":
            no_cache = True
            i += 1
            continue
        if arg == "--timeout":
            if i + 1 >= len(args) or timeout_s is not None:
                raise Refused("`--timeout` requires one duration")
            timeout_s = parse_budget(args[i + 1], "`--timeout`")
            i += 2
            continue
        if arg.startswith("-"):
            raise Refused(f"unknown option `{arg}`")
        if pkg_arg is not None:
            raise Refused(f"unexpected positional argument `{arg}`")
        pkg_arg = arg
        i += 1
    if pkg_arg is None:
        raise Refused("missing <package-dir>")
    return {
        "help": False,
        "pkg_dir": Path(pkg_arg).resolve(),
        "only": only,
        "explain": explain,
        "as_json": as_json,
        "no_cache": no_cache,
        "timeout_s": timeout_s,
        "out": None if out is None else Path(os.path.abspath(out)),
    }


def main(args: list[str], *, json_default: bool = False) -> int:
    try:
        opts = parse_args(args, json_default=json_default)
    except Refused as exc:
        sys.stderr.write(f"hirsel verify: {exc}\n{usage()}")
        return EXIT_USAGE
    if opts["help"]:
        sys.stdout.write(usage())
        return EXIT_PROVED
    try:
        report = verify_package(
            opts["pkg_dir"],
            only=opts["only"],
            no_cache=opts["no_cache"],
            timeout_s=opts["timeout_s"],
            out=opts["out"],
        )
    except Refused as exc:
        if opts["as_json"]:
            sys.stdout.write(json.dumps({"format": "hirsel.verify.report.v1", "result": "refused", "error": str(exc)}) + "\n")
        else:
            sys.stderr.write(f"hirsel verify: {exc}\n")
        return EXIT_USAGE
    if opts["as_json"]:
        sys.stdout.write(json.dumps(report, indent=2, sort_keys=True) + "\n")
    else:
        sys.stdout.write(format_report(report, explain=opts["explain"]))
    return int(report["exit_code"])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
