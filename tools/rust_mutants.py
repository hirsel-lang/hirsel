#!/usr/bin/env python3
"""Scoped cargo-mutants runner for allowlisted pure Rust state-machine files.

Runs nightly (zero PR drag) against the five high-risk Rust state-machine files:
  - crates/hirsel-rt-host/src/os_tls/cache.rs
  - crates/hirsel-guard/src/admission/budget.rs
  - crates/hirsel-code/src/slot.rs
  - crates/hirsel-client-tap/src/lib.rs
  - crates/hirsel-core-ir/src/ir/residue/domain.rs
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


@dataclass(frozen=True)
class RustMutantTarget:
    name: str
    file: str
    packages: tuple[str, ...]
    test_args: tuple[str, ...] = ("--lib",)
    extra_env: tuple[tuple[str, str], ...] = ()
    extra_mutants_args: tuple[str, ...] = ()


ALLOWLIST: tuple[RustMutantTarget, ...] = (
    RustMutantTarget(
        name="os_tls_cache",
        file="crates/hirsel-rt-host/src/os_tls/cache.rs",
        packages=("hirsel-rt-host", "hirsel-core-rt"),
        test_args=("--lib", "unwrap_cache"),
    ),
    RustMutantTarget(
        name="guard_budget",
        file="crates/hirsel-guard/src/admission/budget.rs",
        packages=("hirsel-guard",),
        test_args=("--lib",),
    ),
    RustMutantTarget(
        name="code_slot",
        file="crates/hirsel-code/src/slot.rs",
        packages=("hirsel-code",),
        test_args=("--lib",),
    ),
    RustMutantTarget(
        name="client_tap",
        file="crates/hirsel-client-tap/src/lib.rs",
        packages=("hirsel-client-tap",),
        test_args=("--lib",),
        extra_env=(("RUSTFLAGS", "--cfg hirsel_tap"),),
    ),
    RustMutantTarget(
        name="residue_domain",
        file="crates/hirsel-core-ir/src/ir/residue/domain.rs",
        packages=("hirsel-core-ir", "hirsel-core-program-tests"),
        test_args=("--lib", "residue_soundness"),
    ),
)

TARGETS_BY_NAME = {target.name: target for target in ALLOWLIST}


@dataclass
class TargetSummary:
    name: str
    file: str
    caught: int = 0
    missed: int = 0
    timeout: int = 0
    unviable: int = 0
    missed_details: list[str] = field(default_factory=list)

    @property
    def tested(self) -> int:
        return self.caught + self.missed + self.timeout

    @property
    def total(self) -> int:
        return self.tested + self.unviable

    @property
    def kill_rate(self) -> float:
        return 100.0 * (self.caught + self.timeout) / self.tested if self.tested else 0.0


def validate_allowlist(root: Path = ROOT) -> list[str]:
    """Return problems if any allowlisted file is missing or duplicated."""
    problems: list[str] = []
    seen_names: set[str] = set()
    seen_files: set[str] = set()
    for target in ALLOWLIST:
        if target.name in seen_names:
            problems.append(f"duplicate target name: {target.name}")
        seen_names.add(target.name)
        if target.file in seen_files:
            problems.append(f"duplicate target file: {target.file}")
        seen_files.add(target.file)
        if not (root / target.file).is_file():
            problems.append(f"missing allowlisted file: {target.file}")
        if not target.packages:
            problems.append(f"target {target.name} has no cargo packages")
    return problems


def build_command(
    target: RustMutantTarget,
    output_dir: Path,
    *,
    jobs: int = 2,
    timeout_multiplier: int = 3,
    list_only: bool = False,
) -> tuple[list[str], dict[str, str]]:
    """Build the cargo-mutants command and extra env for one allowlisted target."""
    cmd = [
        "cargo",
        "mutants",
        "--file",
        target.file,
        "--timeout-multiplier",
        str(timeout_multiplier),
        "-j",
        str(jobs),
        "--output",
        str(output_dir),
    ]
    for pkg in target.packages:
        cmd.extend(["-p", pkg])
    cmd.extend(target.extra_mutants_args)
    if list_only:
        cmd.append("--list")
    elif target.test_args:
        cmd.append("--")
        cmd.extend(target.test_args)
    return cmd, dict(target.extra_env)


def summarize_outcomes(target: RustMutantTarget, outcomes_path: Path) -> TargetSummary:
    """Parse cargo-mutants outcomes.json into a TargetSummary."""
    summary = TargetSummary(name=target.name, file=target.file)
    if not outcomes_path.is_file():
        return summary
    data = json.loads(outcomes_path.read_text(encoding="utf-8"))
    for item in data.get("outcomes", ()):
        scenario = item.get("scenario")
        if scenario == "Baseline" or isinstance(scenario, str):
            continue
        verdict = item.get("summary", "")
        if verdict == "CaughtMutant":
            summary.caught += 1
        elif verdict == "MissedMutant":
            summary.missed += 1
            mutant = scenario.get("Mutant", {}) if isinstance(scenario, dict) else {}
            loc = mutant.get("span", {}).get("start", {}).get("line", "?")
            repl = mutant.get("replacement", "")
            summary.missed_details.append(f"{target.file}:{loc}: {repl}")
        elif verdict == "Timeout":
            summary.timeout += 1
        elif verdict == "Unviable":
            summary.unviable += 1
    return summary


def format_markdown(summaries: list[TargetSummary]) -> str:
    lines = [
        "### Rust cargo-mutants nightly summary",
        "",
        "| target | file | caught | timeout | missed | unviable | kill rate |",
        "|---|---|---:|---:|---:|---:|---:|",
    ]
    for s in summaries:
        lines.append(
            f"| `{s.name}` | `{s.file}` | {s.caught} | {s.timeout} | {s.missed} | {s.unviable} | {s.kill_rate:.1f}% |"
        )
    missed = [detail for s in summaries for detail in s.missed_details]
    if missed:
        lines.extend(["", "#### Missed mutants", ""])
        lines.extend(f"- `{item}`" for item in missed)
    return "\n".join(lines) + "\n"


def select_targets(names: list[str]) -> list[RustMutantTarget]:
    if not names:
        return list(ALLOWLIST)
    selected: list[RustMutantTarget] = []
    for name in names:
        if name not in TARGETS_BY_NAME:
            known = ", ".join(TARGETS_BY_NAME)
            raise SystemExit(f"rust_mutants: unknown target {name!r}; expected one of: {known}")
        selected.append(TARGETS_BY_NAME[name])
    return selected


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", action="append", default=[], help="Allowlist target name (repeatable).")
    parser.add_argument("--list", action="store_true", help="List allowlisted targets and verify paths.")
    parser.add_argument("--dry-run", action="store_true", help="Print cargo-mutants commands without running.")
    parser.add_argument("--list-mutants", action="store_true", help="Pass --list to cargo-mutants.")
    parser.add_argument("-j", "--jobs", type=int, default=2, help="Parallel cargo-mutants workers (default: 2).")
    parser.add_argument("--timeout-multiplier", type=int, default=3, help="Timeout multiplier (default: 3).")
    parser.add_argument("--output", type=Path, help="Directory for cargo-mutants output artifacts.")
    parser.add_argument("--summary", type=Path, help="Write Markdown summary table to this path.")
    parser.add_argument("--enforce", action="store_true", help="Exit non-zero if any mutant is missed.")
    args = parser.parse_args(argv)

    problems = validate_allowlist(ROOT)
    if problems:
        for problem in problems:
            print(f"rust_mutants: {problem}", file=sys.stderr)
        return 1

    targets = select_targets(args.target)
    if args.list:
        for target in targets:
            print(f"{target.name}\t{target.file}\t{','.join(target.packages)}")
        return 0

    if not args.dry_run and shutil.which("cargo-mutants") is None:
        print("rust_mutants: cargo-mutants is not installed on PATH", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory(prefix="hirsel-rust-mutants-") as tmp:
        out_root = args.output.resolve() if args.output else Path(tmp)
        out_root.mkdir(parents=True, exist_ok=True)
        summaries: list[TargetSummary] = []
        failed = False
        for target in targets:
            target_out = out_root / target.name
            cmd, extra_env = build_command(
                target,
                target_out,
                jobs=args.jobs,
                timeout_multiplier=args.timeout_multiplier,
                list_only=args.list_mutants,
            )
            env_prefix = " ".join(f"{k}={v!r}" for k, v in extra_env.items())
            rendered = f"{env_prefix} " if env_prefix else ""
            rendered += " ".join(cmd)
            if args.dry_run:
                print(rendered)
                continue
            env = os.environ.copy()
            for key, value in extra_env.items():
                if key == "RUSTFLAGS" and env.get("RUSTFLAGS"):
                    env[key] = f"{env[key]} {value}"
                else:
                    env[key] = value
            print(f"==> {target.name}: {rendered}", flush=True)
            done = subprocess.run(cmd, cwd=ROOT, env=env)
            # cargo-mutants exits 2 when mutants are missed, 0 when all caught, other on infra error.
            if done.returncode not in (0, 2):
                print(f"rust_mutants: {target.name} failed with exit {done.returncode}", file=sys.stderr)
                failed = True
            if not args.list_mutants:
                summaries.append(summarize_outcomes(target, target_out / "mutants.out" / "outcomes.json"))
        if args.dry_run or args.list_mutants:
            return 1 if failed else 0
        report = format_markdown(summaries)
        print(report, end="", flush=True)
        if args.summary:
            args.summary.parent.mkdir(parents=True, exist_ok=True)
            args.summary.write_text(report, encoding="utf-8")
        missed_total = sum(s.missed for s in summaries)
        if failed or (args.enforce and missed_total > 0):
            return 1
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
