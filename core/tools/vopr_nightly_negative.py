"""Run nightly checker controls against bad inputs."""

import argparse
import json
import os
from pathlib import Path
import subprocess

from sim_campaign import ROOT
from fault_fixture import run_fixture


STORE_CONTROLS = {
    "index-vs-table": "store@1/store/test_index_walker_corruptions",
    "scrub": "store@1/store/disk_test_scrub_misdirected",
}


def run(command, timeout=300, **options):
    return subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True,
                          text=True, timeout=timeout, **options)


def run_controls(log, checks):
    failed = False
    with log.open("x") as output:
        for name, check in checks.items():
            try:
                result, rejected = check()
                row = {"exit_status": result.returncode, "stdout": result.stdout, "stderr": result.stderr}
            except (OSError, TypeError, ValueError, KeyError, RuntimeError,
                    subprocess.SubprocessError) as error:
                rejected = False
                row = {"exit_status": None, "error": str(error)}
            print(json.dumps({"oracle": name, "rejected": rejected, **row}), file=output, flush=True)
            print(f"{name}: {'rejected the injected fault' if rejected else 'negative control failed'}", flush=True)
            failed |= not rejected
    return int(failed)


def store_laws_passed(report, wanted):
    executed = []
    for test in json.loads(report)["result"]["tests"]:
        if test["passed"] is not True:
            return False
        if test["source"] == "checked" and test.get("refusal") is True:
            continue
        if test["source"] != "executed":
            return False
        executed.append(test["definition"])
    return len(executed) == len(wanted) and set(executed) == wanted


def store_control(args, name):
    law = STORE_CONTROLS[name]
    result = run([args.compiler, "test", "--frozen", "--all", "--rerun", "-j", "2",
                  "--libraries", ROOT / "core", "--store", args.work / "store-objects", "--json",
                  *(word for grant in ("Clock", "Random", "Tasks", "Telemetry", "Env", "Net", "Fs")
                    for word in ("--grant", grant)),
                  "--exact", law, ROOT / "core/programs/store"], timeout=900, cwd=args.work)
    if result.returncode:
        return result, False
    return result, store_laws_passed(result.stdout, {law})


def w2_control(args):
    executable = args.disk_bin
    env = dict(os.environ)
    clean = run_fixture([executable, "genesis", "0"], launch=run, env=env, cwd=args.work)
    if clean.returncode or not clean.stdout.startswith("cuts "):
        return clean, False
    result = run_fixture([executable, "genesis", "false-ack"], launch=run, env=env, cwd=args.work)
    return result, (result.returncode == 33 and result.stderr.endswith(
        "W2 false ack: no durable creation, requiring new\nstore phase read: status 33\n"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("compiler", "work", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--disk-bin", required=True, type=Path)
    args = parser.parse_args()
    args.work.mkdir()

    checks = {name: lambda name=name: store_control(args, name) for name in STORE_CONTROLS}
    checks["W2 prefix"] = lambda: w2_control(args)
    return run_controls(args.output, checks)


if __name__ == "__main__":
    raise SystemExit(main())
