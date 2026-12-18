"""Case definitions, pinned fixtures, and independent output observers."""

from __future__ import annotations

from dataclasses import dataclass, replace
import json
import os
from pathlib import Path
import re

from tools.lib.hashutil import sha256_bytes

from .construction import graph_expectation
from .errors import Refused

FIXTURES_DIR = Path(__file__).resolve().parent / "fixtures"
MANIFEST_PATH = FIXTURES_DIR / "MANIFEST.json"

AFTER_RE = re.compile(r"^after i(\d+):(.*)$")
FRAME_SIZE_RE = re.compile(r"^frame size (\d+)$")
HOME_RE = re.compile(r"^home ([va]\d+) (\d+)$")
SITE_RE = re.compile(r"^site i(\d+):(.*)$")
RESUME_OK_RE = re.compile(r"^resume i(\d+):(.*)$")
RESUME_REFUSED_RE = re.compile(r"^resume refused i(\d+) (a\d+)$")
ACCEPTED_RE = re.compile(r"^accepted: (\d+) functions$")
REFUSAL_RE = re.compile(r"^(?:([^:]+):)?(\d+):(\d+): (.+)$")
FAIL_EDGE_RE = re.compile(r"^  .* fail b(\d+)$", re.M)


@dataclass(frozen=True)
class MutationSpec:
    relpath: str
    old: str
    new: str
    description: str


@dataclass(frozen=True)
class RuntimeFailure(MutationSpec):
    exit_rc: int
    stderr: str


@dataclass(frozen=True)
class CaseSpec:
    name: str
    kind: str
    session_mode: str
    subject_fixture: str
    witness_fixture: str | None
    mutation: MutationSpec | None
    baseline_expected: dict
    mutated_expected: dict | None
    runtime_failure: RuntimeFailure | None = None


def load_manifest(manifest_path: Path = MANIFEST_PATH) -> dict:
    if not manifest_path.is_file():
        raise Refused(f"missing fixture manifest: {manifest_path}")
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    if data.get("version") != 1 or not isinstance(data.get("fixtures"), dict):
        raise Refused(f"invalid fixture manifest: {manifest_path}")
    return data


def load_pinned_fixture(name: str, fixtures_dir: Path = FIXTURES_DIR) -> tuple[bytes, str]:
    manifest = load_manifest(fixtures_dir / "MANIFEST.json")
    entry = manifest["fixtures"].get(name)
    if not isinstance(entry, dict):
        raise Refused(f"unlisted fixture: {name}")
    path = fixtures_dir / name
    if key := entry.get("external"):
        if not os.environ.get(key):
            raise Refused(f"set {key} to the pinned {name} file")
        path = Path(os.environ[key])
    if not path.is_file() or path.is_symlink():
        raise Refused(f"missing or symlinked fixture: {path}")
    raw = path.read_bytes()
    actual_sha = sha256_bytes(raw)
    if len(raw) != entry.get("bytes") or actual_sha != entry.get("sha256"):
        raise Refused(
            f"fixture digest mismatch for {name}: got {actual_sha} ({len(raw)} bytes), "
            f"expected {entry.get('sha256')} ({entry.get('bytes')} bytes)"
        )
    return raw, actual_sha


def parse_graph_report(text: str) -> dict:
    after: dict[int, list[str]] = {}
    homes: dict[str, int] = {}
    sites: dict[int, list[str]] = {}
    resume: dict[int, list[str]] = {}
    resume_refused: list[tuple[int, str]] = []
    frame_size: int | None = None
    for lineno, line in enumerate(text.splitlines(), 1):
        if m := AFTER_RE.match(line):
            after[int(m[1])] = m[2].split()
        elif m := FRAME_SIZE_RE.match(line):
            frame_size = int(m[1])
        elif m := HOME_RE.match(line):
            homes[m[1]] = int(m[2])
        elif m := SITE_RE.match(line):
            sites[int(m[1])] = m[2].split()
        elif m := RESUME_OK_RE.match(line):
            resume[int(m[1])] = m[2].split()
        elif m := RESUME_REFUSED_RE.match(line):
            resume_refused.append((int(m[1]), m[2]))
        else:
            raise Refused(f"unrecognized graph report line {lineno}: {line!r}")
    if frame_size is None or not after:
        raise Refused("incomplete graph report: missing live sets or frame size")
    return {
        "after": after,
        "frame_size": frame_size,
        "homes": homes,
        "sites": sites,
        "resume": resume,
        "resume_refused": resume_refused,
    }


def parse_lower_graphs(text: str) -> list[tuple[str, str]]:
    graphs: list[tuple[str, str]] = []
    current_name: str | None = None
    lines: list[str] = []
    for line in text.splitlines():
        if re.fullmatch(r"f\d+", line):
            if current_name is not None:
                graphs.append((current_name, "\n".join(lines) + "\n"))
            current_name = line
            lines = []
        else:
            lines.append(line)
    if current_name is not None:
        graphs.append((current_name, "\n".join(lines) + "\n"))
    if not graphs:
        raise Refused("lower witness produced no raw graphs")
    return graphs


def parse_check_reply(status: int, body: str) -> dict:
    """Observe a `check` reply body independently of the compiler's own metadata."""
    lines = [line for line in body.splitlines() if line]
    if status == 0:
        if len(lines) != 1:
            raise Refused(f"unexpected accepted body: {body!r}")
        m = ACCEPTED_RE.match(lines[0])
        if not m:
            raise Refused(f"unrecognized accepted message: {lines[0]!r}")
        return {"outcome": "accepted", "rc": status, "functions": int(m[1])}
    if status == 65:
        if len(lines) != 1:
            raise Refused(f"unexpected refusal body: {body!r}")
        m = REFUSAL_RE.match(lines[0])
        if not m:
            raise Refused(f"unrecognized refusal location/message: {lines[0]!r}")
        result = {
            "outcome": "refused",
            "rc": status,
            "line": int(m[2]),
            "col": int(m[3]),
            "message": m[4],
        }
        if m[1] is not None:
            result["unit"] = m[1]
        return result
    raise Refused(f"candidate replied with unexpected status {status}: {body!r}")


def observe_case(case: CaseSpec, status: int, body: str) -> dict:
    if case.kind in ("graph", "construction"):
        if status != 0:
            raise Refused(f"graph case {case.name} failed (status={status}): {body.strip()!r}")
        parsed = parse_graph_report(body)
        return {
            "rc": status,
            "after": {str(k): v for k, v in sorted(parsed["after"].items())},
            "frame_size": parsed["frame_size"],
            **({"homes": parsed["homes"], "resume": {str(k): v for k, v in parsed["resume"].items()}}
               if case.kind == "construction" else {}),
            "sites": {str(k): v for k, v in sorted(parsed["sites"].items())},
            "resume_refused": [[s, a] for s, a in parsed["resume_refused"]],
        }
    if case.kind == "check":
        return parse_check_reply(status, body)
    raise Refused(f"unknown case kind: {case.kind}")


def check_expectation(case: CaseSpec, observed: dict, expected: dict, label: str) -> list[str]:
    mismatches: list[str] = []
    for key, want in expected.items():
        got = observed.get(key)
        if got != want:
            mismatches.append(f"{label}: {key}: expected {want!r}, got {got!r}")
    return mismatches


def verify_source_witness(status: int, body: str) -> dict:
    if status != 0:
        raise Refused(f"source witness lower failed (status={status}): {body.strip()!r}")
    graphs = parse_lower_graphs(body)
    fail_graphs = []
    for name, body in graphs:
        if not body.startswith("graph v1\n"):
            raise Refused(f"lowered witness {name} does not start with canonical 'graph v1'")
        targets = FAIL_EDGE_RE.findall(body)
        if targets:
            fail_graphs.append({"function": name, "fail_edges": len(targets), "graph_sha256": sha256_bytes(body.encode()), "body": body})
    if not fail_graphs:
        raise Refused("source witness lowered no raw graph with a failure edge")
    return {"functions": len(graphs), "failure_edge_graphs": fail_graphs}


ARITHMETIC = CaseSpec(
    name="e4",
    kind="program",
    session_mode="native",
    subject_fixture="e4_arithmetic.hirsel",
    witness_fixture=None,
    mutation=MutationSpec(
        relpath="hirsel-compiler/lower_number.hirsel",
        old="if op == source.syntax.ADD {\n        ir.Add",
        new="if op == source.syntax.ADD {\n        ir.Sub",
        description="lower integer addition as subtraction in binary_inst",
    ),
    baseline_expected={"rc": 37 + 5, "stdout": "", "stderr": ""},
    mutated_expected={"rc": 37 - 5, "stdout": "", "stderr": ""},
)


CASES: dict[str, CaseSpec] = {
    "e0": replace(ARITHMETIC, name="e0", mutation=None, mutated_expected=None),
    "e3": CaseSpec(
        name="e3",
        kind="scoped",
        session_mode="native",
        subject_fixture="e3_driver.json",
        witness_fixture=None,
        mutation=MutationSpec(
            relpath="hirsel-compiler/native_session.hirsel",
            old="if proof.environment == prefix && proof.body == d {",
            new="if false && proof.environment == prefix && proof.body == d {",
            description="rediscover demand instead of replaying the previous discovery proof",
        ),
        baseline_expected={"repeat_replayed": ["app.entry.main", "bridge.api.relay", "left.leaf.value"]},
        mutated_expected={"repeat_replayed": []},
    ),
    "e4": ARITHMETIC,
    "e5": CaseSpec(
        name="e5",
        kind="scoped",
        session_mode="native",
        subject_fixture="e5_ripple.json",
        witness_fixture=None,
        mutation=MutationSpec(
            relpath="hirsel-source/syntax.hirsel",
            old="pub const SUB: u8 = 5",
            new="pub const SUB: u8 = 4",
            description="assign subtraction the public addition tag across source and compiler packages",
        ),
        # Sign extension selects 37 or 27, then the operator combines it with 5.
        baseline_expected={"answers": [32, 32, 22, 32, 5, 5, 5]},
        mutated_expected={"answers": [42, 42, 32, 42, 5, 5, 5]},
    ),
    "e6": replace(
        ARITHMETIC,
        name="e6",
        runtime_failure=RuntimeFailure(
            relpath=ARITHMETIC.mutation.relpath,
            old=ARITHMETIC.mutation.new,
            new='if op == source.syntax.ADD {\n        fail("integer addition")',
            description="fail while lowering integer addition in binary_inst",
            exit_rc=101,
            stderr="Fail at lower.hirsel:68:9\n",
        ),
    ),
    "e1": CaseSpec(
        name="e1",
        kind="graph",
        session_mode="graph",
        subject_fixture="e1_failure_edge.graph",
        witness_fixture="e1_source_witness.hirsel",
        mutation=MutationSpec(
            relpath="hirsel-compiler/liveness.hirsel",
            old="rows[base + i] = s.now[i] | live_in[from + i]",
            new="rows[base + i] = s.now[i]",
            description="omit instruction-local failure-edge union in record_sites",
        ),
        baseline_expected={
            "rc": 0,
            "after": {
                "0": ["v0", "v1", "a0"],
                "1": ["v1", "a0", "a1"],
                "2": ["v1", "v2", "a0", "a1"],
                "3": ["v3", "a1"],
            },
            "frame_size": 40,
            "sites": {"2": ["v1", "a0", "a1"]},
            "resume_refused": [[2, "a1"]],
        },
        mutated_expected={
            "rc": 0,
            "after": {
                "0": ["v0", "v1", "a0"],
                "1": ["v1", "a0", "a1"],
                "2": ["v1", "v2", "a1"],
                "3": ["v3"],
            },
            "frame_size": 32,
            "sites": {"2": ["v1", "a1"]},
            "resume_refused": [[2, "a1"]],
        },
    ),
    "e2": CaseSpec(
        name="e2",
        kind="check",
        session_mode="check",
        subject_fixture="e2_literal_refusal.hirsel",
        witness_fixture=None,
        mutation=MutationSpec(
            relpath="hirsel-compiler/check_number.hirsel",
            old="    if t == types.U8 {\n        source.number.U8",
            new="    if t == types.U8 {\n        source.number.U16",
            description="widen u8 literal range check to u16 in number_type",
        ),
        baseline_expected={
            "outcome": "refused",
            "rc": 65,
            "line": 3,
            "col": 27,
            "message": "literal out of range for u8",
        },
        mutated_expected={
            "outcome": "refused",
            "rc": 65,
            "line": 4,
            "col": 28,
            "message": "literal out of range for u8",
        },
    ),
    "e2-minimum": CaseSpec(
        name="e2-minimum",
        kind="minimum",
        session_mode="check",
        subject_fixture="e2_literal_range.hirsel",
        witness_fixture="e2_literal_operands.hirsel",
        mutation=MutationSpec(
            relpath="hirsel-source/number.hirsel",
            old="} else if negative {\n        1u64 << int.widen(b - 1)",
            new="} else if negative {\n        (1u64 << int.widen(b - 1)) - 1",
            description="raise the lower signed literal bound by one in number.limit",
        ),
        baseline_expected={"minimum": None},
        mutated_expected={"minimum": ["LANG-3", 11, 16, "-128", "i8"]},
    ),
    "e2-loan": CaseSpec(
        name="e2-loan",
        kind="check",
        session_mode="check",
        subject_fixture="e2_loan_refusal.hirsel",
        witness_fixture=None,
        mutation=MutationSpec(
            relpath="hirsel-compiler/check_moves.hirsel",
            old=(
                '    if w.state[k] != LIVE {\n'
                '        return Error(refuse(m, t, "`\\(token_text(m, w.names[k]))` was moved"))'
            ),
            new=(
                '    if w.state[k] == MAYBE {\n'
                '        return Error(refuse(m, t, "`\\(token_text(m, w.names[k]))` was moved"))'
            ),
            description="restrict moved-slot check in available to MAYBE state only",
        ),
        baseline_expected={
            "outcome": "refused",
            "rc": 65,
            "line": 4,
            "col": 14,
            "message": "`xs` was moved",
        },
        mutated_expected={
            "outcome": "refused",
            "rc": 65,
            "line": 13,
            "col": 14,
            "message": "`buf` was moved",
        },
    ),
}

CASES["e1-construction"] = replace(
    CASES["e1"],
    name="e1-construction",
    kind="construction",
    subject_fixture="e1_construction.graph",
    witness_fixture="e1_failure_edge_source.hirsel",
    baseline_expected=graph_expectation(False),
    mutated_expected=graph_expectation(True),
)
CASES["e1-construction-graph"] = replace(
    CASES["e1-construction"], name="e1-construction-graph", witness_fixture=None,
)

ALIASES: dict[str, str] = {
    "e1-construction": "e1-construction",
    "e1-construction-graph": "e1-construction-graph",
    "e0": "e0",
    "e1": "e1",
    "e2": "e2",
    "e2-literal": "e2",
    "e2-loan": "e2-loan",
    "e2-minimum": "e2-minimum",
    "e3": "e3",
    "e4": "e4",
    "e5": "e5",
    "e6": "e6",
}


def resolve_case(name: str) -> CaseSpec:
    key = ALIASES.get(name.strip().lower())
    if key is None:
        supported = ", ".join(sorted(ALIASES))
        raise Refused(f"unknown compiler-cycle case {name!r} (expected one of: {supported})")
    return CASES[key]
