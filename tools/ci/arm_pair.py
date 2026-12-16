#!/usr/bin/env python3
"""Run the targeted AArch64 pair on `ubuntu-24.04-arm` and `macos-26`.

    arm_pair.py matrix [--runner R]               the runners a dispatch selects, as a GitHub output line
    arm_pair.py guard [--ref REF]                 refuse unpublished code, grant feeds or an empty case set
    arm_pair.py run --runner R --report FILE [--dry-run] [--ref REF]

The entry runs only public synthetic cases on published code. `guard` refuses
a ref that origin/main does not contain (an unpushed or private pin), a dirty
checkout, and any non-empty `protected.components` or `protected.qualified`
grant feed. `run` refuses an empty case set and emulated execution, checks the
host (exact macOS 26 on arm64, or AArch64 Linux), builds the
`hirsel-native-link` unit harness, checks every case is in its inventory, and
runs each case alone. `--dry-run` checks the source and prints the plan on any
host without running it.

A case expected to execute on a runner passes only when its output carries
`hirsel-native-executed: <triple>` for that runner's target, so a case that
silently falls back to inspecting its images fails instead of passing.

The report lists every case as `passed` or `failed`, and every observation a
hosted synthetic run cannot make as `unsupported_on_target` or
`not_observed_requires_native_host`. Those statuses are fixed here, never
derived from a run, so no report from this entry claims host timing, live
pages, breakpoints or physical provenance, and none qualifies code that is
not the published commit it names.
"""

import argparse
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
UBUNTU_ARM = "ubuntu-24.04-arm"
MACOS = "macos-26"
RUNNERS = (UBUNTU_ARM, MACOS)
TRIPLES = {UBUNTU_ARM: "aarch64-unknown-linux-gnu", MACOS: "aarch64-apple-darwin"}
MACOS_MAJOR = 26

PASSED = "passed"
FAILED = "failed"
UNSUPPORTED = "unsupported_on_target"
NOT_OBSERVED = "not_observed_requires_native_host"
EXECUTE = "execute"
INSPECT = "inspect"

GRANT_FEEDS = ("protected.components", "protected.qualified")
HARNESS_TARGET = "//:hirsel-native-link-unittest-harness"
HARNESS_DIR = ROOT / "crates/hirsel-native-link"
LLVM = ROOT / "tools/buck2/toolchains/llvm-files"
# Set, these route the AArch64 fixtures through an emulator: not native execution.
EMULATION_ENV = ("HIRSEL_QEMU_AARCH64", "HIRSEL_AARCH64_SYSROOT")
EXECUTED = re.compile(r"^hirsel-native-executed: (\S+)$", re.MULTILINE)

# The public-safe synthetic cases in `hirsel-native-link`, by libtest name,
# with each runner's expected mode. Only cases on origin/main belong here; an
# empty set refuses every run, so nothing is dispatched without substance.
CASES = {
    "native_images::loaded_module": {UBUNTU_ARM: EXECUTE, MACOS: EXECUTE},
    "native_images::linux::direct": {UBUNTU_ARM: EXECUTE, MACOS: INSPECT},
    "native_images::macos::executable": {UBUNTU_ARM: INSPECT, MACOS: EXECUTE},
}

# What no synthetic run on a hosted VM can establish, per runner.
NON_CLAIMS = {
    "physical_machine_provenance": {UBUNTU_ARM: NOT_OBSERVED, MACOS: NOT_OBSERVED},
    "live_rx_pages": {UBUNTU_ARM: NOT_OBSERVED, MACOS: NOT_OBSERVED},
    "hardware_breakpoints": {UBUNTU_ARM: NOT_OBSERVED, MACOS: NOT_OBSERVED},
    "stock_backend_host_checks": {UBUNTU_ARM: NOT_OBSERVED, MACOS: NOT_OBSERVED},
    "dudect_timing": {UBUNTU_ARM: NOT_OBSERVED, MACOS: NOT_OBSERVED},
    "pmu_counters": {UBUNTU_ARM: NOT_OBSERVED, MACOS: NOT_OBSERVED},
    "signed_macos_fixture_darwin_exit_abi": {UBUNTU_ARM: UNSUPPORTED, MACOS: NOT_OBSERVED},
}
SCOPE = ("Public synthetic cases on the named origin/main commit only. This run cannot qualify "
         "private, pinned or unpublished code, and a hosted VM qualifies no physical host.")


class Refused(Exception):
    pass


def git(*args, cwd):
    return subprocess.run(["git", *args], cwd=cwd, check=False, text=True,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)


def guard(ref="HEAD", cwd=None):
    """Return the commit `ref` names, or raise Refused when it is not publishable."""
    cwd = cwd or ROOT
    commit = git("rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}", cwd=cwd).stdout.strip()
    if not commit:
        raise Refused(f"{ref} names no commit")
    if git("rev-parse", "--verify", "--quiet", "refs/remotes/origin/main", cwd=cwd).returncode:
        raise Refused("origin/main is not fetched")
    if git("merge-base", "--is-ancestor", commit, "refs/remotes/origin/main", cwd=cwd).returncode:
        raise Refused(f"{commit} is not on origin/main (an unpushed or private pin)")
    if ref == "HEAD" and git("status", "--porcelain", "--untracked-files=no", cwd=cwd).stdout:
        raise Refused("the checkout has uncommitted changes")
    listed = git("ls-tree", "-r", "-l", "-z", commit, cwd=cwd).stdout.split("\0")
    for row in filter(None, listed):
        meta, path = row.split("\t", 1)
        if Path(path).name in GRANT_FEEDS and meta.split()[3] not in ("-", "0"):
            raise Refused(f"{path} is a non-empty production grant feed")
    return commit


def substance_problem(cases, env):
    """Return why this case set cannot make a meaningful run, or None."""
    if not cases:
        return "no public-safe cases are wired in arm_pair.CASES"
    for case, modes in cases.items():
        if set(modes) != set(RUNNERS) or not set(modes.values()) <= {EXECUTE, INSPECT}:
            return f"{case} must name execute or inspect for each of {', '.join(RUNNERS)}"
    if emulated := [name for name in EMULATION_ENV if env.get(name)]:
        return f"{', '.join(emulated)} would emulate the fixtures instead of running them natively"
    return None


def host_problem(runner, system=None, machine=None, macos_version=None):
    """Return why this host is not `runner`'s platform, or None."""
    system = system or platform.system()
    machine = machine or platform.machine()
    if runner == MACOS:
        if (system, machine) != ("Darwin", "arm64"):
            return f"expected macOS {MACOS_MAJOR} on arm64, got {system}/{machine}"
        version = macos_version or platform.mac_ver()[0]
        if version.split(".")[0] != str(MACOS_MAJOR):
            return f"expected macOS {MACOS_MAJOR}, got {version or 'no version'}"
        return None
    if (system, machine) != ("Linux", "aarch64"):
        return f"expected Linux on aarch64, got {system}/{machine}"
    return None


def plan(runner, cases):
    """Return the ordered commands for `runner`, each as (name, argv, extra env)."""
    path = f"{LLVM / 'bin'}{os.pathsep}{os.environ.get('PATH', '')}"
    if runner == UBUNTU_ARM:
        build = [
            ("prepare", ["python3", "tools/buck2/prepare.py", "--local"], {}),
            ("build", [".buck2/bin/buck2", "build", HARNESS_TARGET, "--show-full-output"], {}),
        ]
        run_env = {"LLVM_SYS_231_PREFIX": str(LLVM), "PATH": path, "LD_LIBRARY_PATH": str(LLVM / "lib")}
    else:
        build = [
            ("projections", ["python3", "tools/buck2/bootstrap_config_exporter.py", "--projections"], {}),
            ("llvm", ["python3", "tools/buck2/bootstrap_llvm.py"], {}),
            ("build", ["cargo", "test", "--locked", "--no-run", "-p", "hirsel-native-link", "--lib",
                       "--message-format=json"],
             {"LLVM_SYS_231_PREFIX": str(LLVM), "RUSTFLAGS": f"-C link-arg=-Wl,-rpath,{LLVM / 'lib'}"}),
        ]
        run_env = {"LLVM_SYS_231_PREFIX": str(LLVM), "PATH": path}
    runs = [(case, ["<harness>", "--exact", "--nocapture", "--test-threads=1", case], run_env)
            for case in cases]
    return build + runs


def harness_path(runner, output):
    """Find the built harness in the build step's output."""
    if runner == UBUNTU_ARM:
        for line in output.splitlines():
            target, _, path = line.partition(" ")
            if target.endswith(HARNESS_TARGET.removeprefix("/")) and path:
                return path.strip()
        raise SystemExit(f"buck2 printed no output for {HARNESS_TARGET}")
    found = [event["executable"] for event in map(json.loads, filter(None, output.splitlines()))
             if event.get("reason") == "compiler-artifact" and event.get("executable")
             and event["profile"]["test"]]
    if len(found) != 1:
        raise SystemExit(f"cargo built {found}, expected one hirsel-native-link harness")
    return found[0]


def missing_cases(listing, cases):
    """Return the cases a harness's `--list` output does not name."""
    names = {line.removesuffix(": test") for line in listing.splitlines() if line.endswith(": test")}
    return sorted(set(cases) - names)


def one_pass(output):
    summary = re.findall(r"^test result: ((?:ok|FAILED)\. .*)$", output, re.MULTILINE)
    return len(summary) == 1 and re.fullmatch(
        r"ok\. 1 passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out;.*", summary[0]) is not None


def case_row(runner, mode, output):
    if output is None or not one_pass(output):
        return {"mode": mode, "status": FAILED, "reason": "no single libtest pass"}
    executed = EXECUTED.findall(output)
    if mode == EXECUTE and executed != [TRIPLES[runner]]:
        return {"mode": mode, "status": FAILED,
                "reason": f"expected native execution on {TRIPLES[runner]}, saw {executed or 'none'}"}
    if mode == INSPECT and executed:
        return {"mode": mode, "status": FAILED, "reason": f"an inspect case executed on {executed}"}
    return {"mode": mode, "status": PASSED}


def report(runner, commit, cases, results, *, dry_run=False):
    """Assemble the machine-readable report. `results` maps each case to its libtest output, or None."""
    rows = {case: case_row(runner, modes[runner], results.get(case)) for case, modes in cases.items()}
    failed = any(row["status"] == FAILED for row in rows.values())
    return {
        "runner": runner,
        "target": TRIPLES[runner],
        "commit": commit,
        "dry_run": dry_run,
        "scope": SCOPE,
        "synthetic_only": True,
        "qualifies_private_code": False,
        "qualifies_physical_host": False,
        "planned_cases": {case: modes[runner] for case, modes in cases.items()},
        "cases": {} if dry_run else rows,
        "observations": {name: status[runner] for name, status in NON_CLAIMS.items()},
        "verdict": "planned" if dry_run else (FAILED if failed else "passed_synthetic_only"),
    }


def run(runner, report_path, *, ref="HEAD", dry_run=False, cases=None):
    cases = CASES if cases is None else cases
    try:
        commit = guard(ref)
        if problem := substance_problem(cases, os.environ):
            raise Refused(problem)
    except Refused as refusal:
        print(f"arm_pair: refused: {refusal}", file=sys.stderr)
        return 2
    steps = plan(runner, cases)
    if dry_run:
        for name, argv, env in steps:
            shown = " ".join(f"{key}={value}" for key, value in env.items() if key != "PATH")
            print(f"{name}: {shown + ' ' if shown else ''}{' '.join(argv)}")
        result = report(runner, commit, cases, {}, dry_run=True)
    else:
        if problem := host_problem(runner):
            print(f"arm_pair: {problem}", file=sys.stderr)
            return 1
        harness = None
        results = {}
        for name, argv, extra in steps:
            env = dict(os.environ, **extra)
            if argv[0] == "<harness>":
                try:
                    done = subprocess.run([harness, *argv[1:]], cwd=HARNESS_DIR, env=env, text=True,
                                          timeout=300, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
                except subprocess.TimeoutExpired:
                    results[name] = None
                    continue
                print(done.stdout, end="", flush=True)
                results[name] = done.stdout if done.returncode == 0 else None
                continue
            print(f"arm_pair: {name}", flush=True)
            done = subprocess.run(argv, cwd=ROOT, env=env, text=True, check=False,
                                  stdout=subprocess.PIPE if name == "build" else None)
            if done.returncode:
                print(f"arm_pair: {name} failed with exit {done.returncode}", file=sys.stderr)
                return 1
            if name == "build":
                harness = harness_path(runner, done.stdout)
                listing = subprocess.check_output([harness, "--list"], cwd=HARNESS_DIR, env=env, text=True)
                if missing := missing_cases(listing, cases):
                    print(f"arm_pair: the harness lacks {missing}", file=sys.stderr)
                    return 1
        result = report(runner, commit, cases, results)
    text = json.dumps(result, indent=2, sort_keys=True)
    print(text)
    Path(report_path).write_text(text + "\n")
    return 1 if result["verdict"] == FAILED else 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("matrix", "guard", "run"))
    parser.add_argument("--runner", choices=(*RUNNERS, "both"), default="both")
    parser.add_argument("--report", type=Path)
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)
    if (args.command == "run") != (args.report is not None):
        parser.error("run requires --report, and only it takes one")
    if args.command == "run" and args.runner == "both":
        parser.error("run takes one runner")
    match args.command:
        case "matrix":
            print(f"runners={json.dumps(list(RUNNERS) if args.runner == 'both' else [args.runner])}")
            return 0
        case "guard":
            try:
                commit = guard(args.ref)
                if problem := substance_problem(CASES, os.environ):
                    raise Refused(problem)
                print(commit)
            except Refused as refusal:
                print(f"arm_pair: refused: {refusal}", file=sys.stderr)
                return 2
            return 0
        case "run":
            return run(args.runner, args.report, ref=args.ref, dry_run=args.dry_run)


if __name__ == "__main__":
    raise SystemExit(main())
