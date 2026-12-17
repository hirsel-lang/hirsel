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
from .runner import run_control, run_cycle

ROOT = Path(__file__).resolve().parents[2]


def _default_state_dir() -> Path:
    base = os.environ.get("XDG_STATE_HOME") or tempfile.gettempdir()
    return Path(base) / "hirsel-compiler-cycle"


def _add_common_args(parser: argparse.ArgumentParser) -> None:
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
        help="Private state directory for last_good and per-run namespaces.",
    )
    parser.add_argument(
        "--runner",
        default=os.environ.get("HIRSEL_COMPILER_CYCLE_RUNNER"),
        help="Optional wrapper command invoked once per seed hirsel CLI call.",
    )
    parser.add_argument(
        "--receipt",
        type=Path,
        default=None,
        help="Optional path to write a copy of the JSON receipt.",
    )
    parser.add_argument(
        "--no-bwrap",
        action="store_true",
        help="Use stripped-env isolation without bubblewrap (recorded in receipt).",
    )
    parser.add_argument("--json", action="store_true", help="Print the full JSON receipt to stdout.")


def _print_cycle_summary(receipt: dict) -> None:
    iv = receipt["intervals_ms"]
    print(
        f"compiler-cycle {receipt['case']}: {receipt['status']} "
        f"(total={iv['total_ms']:.1f}ms build={iv['build_ms']:.1f}ms "
        f"exec={iv['exec_ms']:.1f}ms witness={iv['witness_ms']:.1f}ms)"
    )
    print(f"  seed:      {receipt['seed']['seed_sha256']}")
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


def _print_control_summary(receipt: dict) -> None:
    verdict = "passed" if receipt["passed"] else "failed"
    print(f"compiler-cycle control {receipt['case']}: {verdict}")
    for step_name in ("baseline", "mutated", "failed_build", "restored"):
        step = receipt["steps"].get(step_name)
        if not step:
            continue
        iv = step["intervals_ms"]
        print(
            f"  {step_name:12s} status={step['status']} candidate={step['build']['candidate_sha256']} "
            f"launched={step['candidate_launched']} build={iv['build_ms']:.1f}ms exec={iv['exec_ms']:.1f}ms"
        )
    tamper = receipt["steps"].get("tampered_candidate_refusal")
    if tamper:
        print(f"  tamper-check refused={tamper['refused']} ({tamper['reason']})")
    if "error" in receipt["steps"]:
        print(f"  error: {receipt['steps']['error']['reason']}", file=sys.stderr)
    print(f"  receipt: {Path(receipt['control_state_dir']) / 'control-receipt.json'}")


def main(argv: list[str] | None = None) -> int:
    args_list = list(sys.argv[1:] if argv is None else argv)
    if not args_list or args_list[0] in ("-h", "--help"):
        print(
            "usage:\n"
            "  tools/compiler-cycle <case> --seed-kit DIR (--seed-sha256 HEX | --seed-inventory FILE) [options]\n"
            "  tools/compiler-cycle control <case> --seed-kit DIR (--seed-sha256 HEX | --seed-inventory FILE) [options]\n"
            "  tools/compiler-cycle list\n"
            "\ncases: e1, e2 (alias e2-literal), e2-loan"
        )
        return 0 if args_list else 2

    if args_list[0] == "list":
        manifest = load_manifest()
        for name, spec in sorted(CASES.items()):
            fix = manifest["fixtures"][spec.subject_fixture]
            print(f"{name:10s} kind={spec.kind:5s} subject={spec.subject_fixture} sha256={fix['sha256']}")
        return 0

    mode = "cycle"
    if args_list[0] == "control":
        mode = "control"
        args_list = args_list[1:]

    parser = argparse.ArgumentParser(prog="tools/compiler-cycle", allow_abbrev=False)
    parser.add_argument("case", help="Case to execute (e1, e2, e2-literal, e2-loan).")
    _add_common_args(parser)
    if mode == "cycle":
        parser.add_argument(
            "--require-changed-from",
            default=None,
            help="Refuse if the built candidate SHA-256 matches this digest.",
        )
        parser.add_argument(
            "--skip-witness",
            action="store_true",
            help="Skip the separate E1 source-witness lower check.",
        )
    parsed = parser.parse_args(args_list)

    try:
        case = resolve_case(parsed.case)
        if parsed.seed_kit is None:
            raise Refused("missing --seed-kit (or HIRSEL_SEED_KIT)")
        state_dir = parsed.state if parsed.state is not None else _default_state_dir()

        if mode == "cycle":
            passed, receipt = run_cycle(
                case,
                compiler_root=parsed.compiler_root,
                seed_kit=parsed.seed_kit,
                state_dir=state_dir,
                seed_sha256=parsed.seed_sha256,
                seed_inventory=parsed.seed_inventory,
                runner_cmd=parsed.runner,
                require_changed_from=parsed.require_changed_from,
                use_bwrap=not parsed.no_bwrap,
                run_witness=not parsed.skip_witness,
            )
            if parsed.receipt is not None:
                atomic_write_json(parsed.receipt, receipt)
            if parsed.json:
                print(json.dumps(receipt, indent=2, sort_keys=True))
            else:
                _print_cycle_summary(receipt)
            return 0 if passed else 1

        passed, receipt = run_control(
            case,
            compiler_root=parsed.compiler_root,
            seed_kit=parsed.seed_kit,
            state_dir=state_dir,
            seed_sha256=parsed.seed_sha256,
            seed_inventory=parsed.seed_inventory,
            runner_cmd=parsed.runner,
            use_bwrap=not parsed.no_bwrap,
        )
        if parsed.receipt is not None:
            atomic_write_json(parsed.receipt, receipt)
        if parsed.json:
            print(json.dumps(receipt, indent=2, sort_keys=True))
        else:
            _print_control_summary(receipt)
        return 0 if passed else 1
    except Refused as exc:
        print(f"compiler-cycle: refused: {exc}", file=sys.stderr)
        return 2
