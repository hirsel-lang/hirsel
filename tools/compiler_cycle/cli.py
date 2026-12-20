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
from .session import establish_producer, open_producer_session
from .runner import run_control, run_cycle

ROOT = Path(__file__).resolve().parents[2]


def _default_state_dir() -> Path:
    base = os.environ.get("XDG_STATE_HOME") or tempfile.gettempdir()
    return Path(base) / "hirsel-compiler-cycle"


def _add_seed_args(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--seed", type=Path, required=True, help="Pinned Direct compiler executable.")
    parser.add_argument("--seed-sha256", required=True, help="Expected SHA-256 of the Direct executable.")
    parser.add_argument("--shell", type=Path, required=True, help="Registered Linux x86-64 target shell.")
    parser.add_argument("--shell-sha256", required=True, help="Expected SHA-256 of the shell bytes.")
    parser.add_argument("--descriptor", required=True, help="Registered target shell descriptor digest.")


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
        help="Optional wrapper command invoked once per isolated layout or resident producer session.",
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
        help="Use stripped-env isolation for the candidate and emitted program only. Producers always use bubblewrap.",
    )


def _direct_inputs(parsed: argparse.Namespace) -> dict:
    if parsed.shell.is_symlink() or not parsed.shell.is_file():
        raise Refused(f"need registered shell {parsed.shell_sha256} at {parsed.shell}")
    return {"seed": parsed.seed, "seed_sha256": parsed.seed_sha256,
            "kit": (parsed.shell.read_bytes(), parsed.descriptor), "shell_sha256": parsed.shell_sha256}


def _print_producer_summary(record: dict) -> None:
    print(f"compiler-cycle baseline: producer {record['producer_sha256']} ({record['producer_bytes']} bytes) "
          f"total={record['intervals_ms']['total_ms']:.1f}ms")
    print(f"  seed:      {record['seed_sha256']}")
    for name, stage in record["stages"].items():
        print(f"  {name}:        {stage['sha256']} ({stage['bytes']} bytes) layout={stage['layout_ms']:.1f}ms")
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
    "  tools/compiler-cycle baseline DIRECT_INPUTS [options]\n"
    "  tools/compiler-cycle <case> [options]\n"
    "  tools/compiler-cycle control <case> DIRECT_INPUTS [options]\n"
    "  tools/compiler-cycle list\n"
    "  tools/compiler-cycle native           stage this checkout's CLI from the pinned seed; print HIRSEL_BIN\n"
    "  tools/compiler-cycle config-exporter  stage the native config exporter; print HIRSEL_CONFIG_EXPORTER\n"
    "\nDIRECT_INPUTS: --seed FILE --seed-sha256 HEX --shell FILE --shell-sha256 HEX --descriptor HEX\n"
    "Supply the Direct compiler and registered x86-64 shell with their external pins.\n"
    "Baseline and control build three generations. A cycle uses the established producer.\n"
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

    if args_list[0] in ("native", "config-exporter") and len(args_list) == 1:
        from . import cache, seed

        try:
            print(seed.fetch_seed_cli() if args_list[0] == "native" else cache.stage_config_export(out_rel="target/hirsel-config-export")["exporter"])
        except (Refused, OSError, ValueError) as exc:
            print(f"compiler-cycle: refused: {exc}", file=sys.stderr)
            return 2
        return 0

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
            record = establish_producer(state_dir, compiler_root=parsed.compiler_root, runner_cmd=parsed.runner,
                                        **_direct_inputs(parsed))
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

        passed, receipt = run_control(
            case,
            compiler_root=parsed.compiler_root,
            state_dir=state_dir,
            **_direct_inputs(parsed),
            runner_cmd=parsed.runner,
            use_bwrap=not parsed.no_bwrap,
        )
        _emit(parsed, receipt, _print_control_summary)
        return 0 if passed else 1
    except (Refused, OSError) as exc:
        print(f"compiler-cycle: refused: {exc}", file=sys.stderr)
        return 2
