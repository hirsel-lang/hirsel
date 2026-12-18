"""CLI entry point for tools/compiler-cycle."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import sys
import tempfile

from tools.lib.atomic import atomic_write_json

from .cases import CASES, load_manifest, resolve_case
from .errors import Refused
from .producer import compose_registered_shell, establish_producer, open_producer_session
from .runner import run_control, run_cycle
from .seed import verify_seed_kit

ROOT = Path(__file__).resolve().parents[2]


def _default_state_dir() -> Path:
    base = os.environ.get("XDG_STATE_HOME") or tempfile.gettempdir()
    return Path(base) / "hirsel-compiler-cycle"


def _add_seed_args(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--seed-kit",
        type=Path,
        default=Path(os.environ["HIRSEL_SEED_KIT"]) if os.environ.get("HIRSEL_SEED_KIT") else None,
        help="Path to the installed verified seed kit directory (or HIRSEL_SEED_KIT).",
    )
    parser.add_argument(
        "--seed-sha256",
        default=os.environ.get("HIRSEL_SEED_SHA256"),
        help="Expected 64-hex SHA-256 of <seed-kit>/hirsel (or HIRSEL_SEED_SHA256).",
    )
    parser.add_argument(
        "--seed-inventory",
        type=Path,
        default=Path(os.environ["HIRSEL_SEED_INVENTORY"]) if os.environ.get("HIRSEL_SEED_INVENTORY") else None,
        help="External kit.sha256 inventory file verifying the seed binary and kit files.",
    )


def _add_common_args(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--compiler-root",
        type=Path,
        default=ROOT / "compiler",
        help="Compiler workspace directory containing hirsel-compiler (default: <repo>/compiler).",
    )
    parser.add_argument(
        "--state",
        type=Path,
        default=None,
        help="Private state directory for the baseline producer, last_good and per-run namespaces.",
    )
    parser.add_argument(
        "--runner",
        default=os.environ.get("HIRSEL_COMPILER_CYCLE_RUNNER"),
        help="Optional wrapper command invoked once per seed build, one-shot layout and resident producer session.",
    )
    parser.add_argument(
        "--receipt",
        type=Path,
        default=None,
        help="Optional path to write a copy of the JSON receipt.",
    )
    parser.add_argument("--json", action="store_true", help="Print the full JSON receipt to stdout.")


def _add_launch_args(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--no-bwrap",
        action="store_true",
        help="Use stripped-env isolation without bubblewrap (recorded in receipt).",
    )


def _seed_info(parsed: argparse.Namespace) -> dict:
    if parsed.seed_kit is None:
        raise Refused("missing --seed-kit (or HIRSEL_SEED_KIT)")
    return verify_seed_kit(parsed.seed_kit, seed_sha256=parsed.seed_sha256, seed_inventory=parsed.seed_inventory)


def _registered_kit() -> tuple[bytes, str]:
    with tempfile.TemporaryDirectory(prefix="compiler-cycle-shell-") as work:
        return compose_registered_shell(Path(work))


def _print_producer_summary(record: dict) -> None:
    iv = record["intervals_ms"]
    print(
        f"compiler-cycle baseline: producer {record['producer_sha256']} ({record['producer_bytes']} bytes) "
        f"total={iv['total_ms']:.1f}ms seed_build={iv['seed_build_ms']:.1f}ms "
        f"seeded_layout={iv['seeded_layout_ms']:.1f}ms fixpoint_layout={iv['fixpoint_layout_ms']:.1f}ms"
    )
    print(f"  seed:      {record['seed_sha256']} built {record['seeded_sha256']}")
    print(f"  shell:     {record['shell_sha256']} descriptor {record['descriptor']}")
    print(f"  baseline:  {record['baseline_manifest_sha256']} ({record['baseline_unit_count']} units)")


def _print_cycle_summary(receipt: dict) -> None:
    iv = receipt["intervals_ms"]
    print(
        f"compiler-cycle {receipt['case']}: {receipt['status']} "
        f"(total={iv['total_ms']:.1f}ms layout={iv['build_ms']:.1f}ms "
        f"exec={iv['exec_ms']:.1f}ms witness={iv['witness_ms']:.1f}ms)"
    )
    print(f"  producer:  {receipt['producer']['sha256']}")
    print(f"  source:    {receipt['source_manifest']['manifest_sha256']} ({receipt['source_manifest']['unit_count']} units)")
    print(f"  candidate: {receipt['build']['candidate_sha256']} launched={receipt['candidate_launched']}")
    launch = receipt.get("launch") or {}
    for req in launch.get("requests", ()):
        meta = req["meta"]
        work = f" checked={meta['checked']} reused={meta['reused']} relink={meta['relink']}" if "checked" in meta else ""
        print(f"  request {req['request']}: {req['mode']} status={req['status']} exec={req['exec_ms']:.1f}ms{work}")
    print(f"  last_good: before={receipt['last_good_before']} after={receipt['last_good_after']} promoted={receipt['last_good_promoted']}")
    print(f"  receipt:   {Path(receipt['run_dir']) / 'receipt.json'}")
    if receipt["status"] in ("build_failed", "admission_refused") and receipt["build"]["stderr_tail"]:
        first_err = receipt["build"]["stderr_tail"].strip().splitlines()[0]
        print(f"  build_err: {first_err}", file=sys.stderr)
    for mismatch in receipt["mismatches"]:
        print(f"  mismatch:  {mismatch}", file=sys.stderr)


def _work_text(work: dict | None) -> str:
    if not work or work.get("compile") is None:
        return ""
    compile_, layout = work["compile"], work["layout"]
    return (f" checked={work['checked']} compiled={compile_['compiled']} reused={compile_['reused']}"
            f" relink={work['relink']} rewritten={layout['rewritten']} kept={layout['kept']}")


def _print_control_summary(receipt: dict) -> None:
    verdict = "passed" if receipt["passed"] else "failed"
    print(f"compiler-cycle control {receipt['case']}: {verdict}")
    if "producer" in receipt["steps"]:
        _print_producer_summary(receipt["steps"]["producer"])
    for step_name in ("baseline", "unchanged", "mutated", "failed_build", "failed_runtime", "recovered", "restored"):
        step = receipt["steps"].get(step_name)
        if not step:
            continue
        iv = step["intervals_ms"]
        print(
            f"  {step_name:12s} status={step['status']} candidate={step['build']['candidate_sha256']} "
            f"launched={step['candidate_launched']} layout={iv['build_ms']:.1f}ms exec={iv['exec_ms']:.1f}ms "
            f"total={iv['total_ms']:.1f}ms{_work_text(step['build'].get('work'))}"
        )
    fresh = receipt["steps"].get("mutated_fresh_layout")
    if fresh:
        print(f"  fresh edit   candidate={fresh['candidate_sha256']} layout={fresh['layout_ms']:.1f}ms")
    tamper = receipt["steps"].get("tampered_candidate_refusal")
    if tamper:
        print(f"  tamper-check refused={tamper['refused']} ({tamper['reason']})")
    if "error" in receipt["steps"]:
        print(f"  error: {receipt['steps']['error']['reason']}", file=sys.stderr)
    print(f"  receipt: {Path(receipt['control_state_dir']) / 'control-receipt.json'}")


USAGE = (
    "usage:\n"
    "  tools/compiler-cycle baseline --seed-kit DIR (--seed-sha256 HEX | --seed-inventory FILE) [options]\n"
    "  tools/compiler-cycle <case> [options]\n"
    "  tools/compiler-cycle control <case> --seed-kit DIR (--seed-sha256 HEX | --seed-inventory FILE) [options]\n"
    "  tools/compiler-cycle list\n"
    "\nbaseline and control compose the registered shell from the Direct kit inputs\n"
    "HIRSEL_DIRECT_KIT, HIRSEL_KIT_{KERNEL,PROVIDER,SUPERVISOR,LOADER,PROVIDER_X86_64} and\n"
    "HIRSEL_TARGET_SHELL_X86_64; a cycle lays the edited compiler out with the baseline producer.\n"
    "\ne1-construction needs HIRSEL_COMPILER_CYCLE_CONSTRUCTION_SOURCE set to the pinned source file."
    "\ne1-construction-graph checks the raw graph alone."
    "\ncases: e0 (control only), e1, e1-construction, e1-construction-graph, e2 (alias e2-literal), e2-loan, e2-minimum, e3, e4, e5, e6"
)


def _emit(parsed: argparse.Namespace, receipt: dict, summary) -> None:
    if parsed.receipt is not None:
        atomic_write_json(parsed.receipt, receipt)
    if parsed.json:
        print(json.dumps(receipt, indent=2, sort_keys=True))
    else:
        summary(receipt)


def main(argv: list[str] | None = None) -> int:
    args_list = list(sys.argv[1:] if argv is None else argv)
    if not args_list or args_list[0] in ("-h", "--help"):
        print(USAGE)
        return 0 if args_list else 2

    if args_list[0] == "list":
        manifest = load_manifest()
        for name, spec in sorted(CASES.items()):
            fix = manifest["fixtures"][spec.subject_fixture]
            print(f"{name:10s} kind={spec.kind:5s} subject={spec.subject_fixture} sha256={fix['sha256']}")
        return 0

    mode = args_list[0] if args_list[0] in ("baseline", "control") else "cycle"
    if mode != "cycle":
        args_list = args_list[1:]

    parser = argparse.ArgumentParser(prog=f"tools/compiler-cycle {mode}", allow_abbrev=False)
    if mode != "baseline":
        parser.add_argument("case", help="Case to execute (e0 control only, e1, e1-construction, e1-construction-graph, e2, e2-literal, e2-loan, e2-minimum, e3, e4, e5, e6).")
        _add_launch_args(parser)
    if mode != "cycle":
        _add_seed_args(parser)
    _add_common_args(parser)
    if mode == "cycle":
        parser.add_argument(
            "--require-changed-from",
            default=None,
            help="Refuse if the laid-out candidate SHA-256 matches this digest.",
        )
        parser.add_argument(
            "--skip-witness",
            action="store_true",
            help="Skip the separate E1 source-witness lower check.",
        )
    parsed = parser.parse_args(args_list)

    try:
        state_dir = parsed.state if parsed.state is not None else _default_state_dir()
        if mode == "baseline":
            seed_info = _seed_info(parsed)
            record = establish_producer(state_dir, seed_info, parsed.compiler_root, _registered_kit(),
                                        runner_cmd=parsed.runner)
            _emit(parsed, record, _print_producer_summary)
            return 0

        case = resolve_case(parsed.case)
        if mode == "cycle":
            if parsed.skip_witness and case.kind == "construction":
                raise Refused("use e1-construction-graph for the graph alone")
            if case.mutation is None:
                raise Refused("unchanged work requires two revisions in one session: use 'control e0'")
            # One command is one cold resident session; `control` keeps one across its edits.
            session = open_producer_session(state_dir, runner_cmd=parsed.runner)
            try:
                passed, receipt = run_cycle(
                    case,
                    compiler_root=parsed.compiler_root,
                    state_dir=state_dir,
                    producer_session=session,
                    require_changed_from=parsed.require_changed_from,
                    use_bwrap=not parsed.no_bwrap,
                    run_witness=not parsed.skip_witness,
                )
                receipt["producer_session"] = session.close()
            finally:
                session.abort()
            _emit(parsed, receipt, _print_cycle_summary)
            return 0 if passed else 1

        if parsed.seed_kit is None:
            raise Refused("missing --seed-kit (or HIRSEL_SEED_KIT)")
        passed, receipt = run_control(
            case,
            compiler_root=parsed.compiler_root,
            seed_kit=parsed.seed_kit,
            kit=_registered_kit(),
            state_dir=state_dir,
            seed_sha256=parsed.seed_sha256,
            seed_inventory=parsed.seed_inventory,
            runner_cmd=parsed.runner,
            use_bwrap=not parsed.no_bwrap,
        )
        _emit(parsed, receipt, _print_control_summary)
        return 0 if passed else 1
    except Refused as exc:
        print(f"compiler-cycle: refused: {exc}", file=sys.stderr)
        return 2
