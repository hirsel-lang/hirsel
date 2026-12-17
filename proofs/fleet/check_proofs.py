#!/usr/bin/env python3
"""Standalone runner for Fleet T1/T2 formal specs and proofs (opt-in, not pre-push).

Checks, by module (--module, a proofs/cells.py cell; --list prints them):
  1. TLC bounded FleetControl checks, with an Adopt witness and a pair-only claim control, plus a
     crash check and a witness that a dead leader's beat is decided after its successor's Adopt.
  2. Closed topology, admission, evidence and issuer worlds with witnesses and progress controls.
  3. Veil (Lean 4) all-N inductive fencing proof in proofs/fleet/FleetMoveVeil.lean.

External toolchains live under ~/.local/opt/fleet-formal and /tmp/ref-veil (never in the repo),
pinned in proofs/formal_tools.py.
"""

import argparse
import os
from pathlib import Path
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import formal_tools  # noqa: E402
from lean_check import fleet_veil  # noqa: E402
from tlc import Expect, run_tlc  # noqa: E402

HERE = Path(__file__).resolve().parent


def adaptive(module, witnesses, negatives, extra=()):
    for suffix in ("", *extra):
        yield module, module + suffix, Expect()
    for name in witnesses:
        yield module, module + name.removeprefix("No") + "Witness", Expect(violation=name, witness=True)
    for fault, name in negatives.items():
        yield module, module + fault + "Negative", Expect(violation=name)
    yield "FleetProgress", module + "Progress", Expect()
    yield "FleetProgress", module + "Unfair", Expect(violation="Usable", temporal=True)


def configurations():
    yield "FleetControl", [
        ("FleetControl", "FleetControl" + suffix, expectation) for suffix, expectation in (
            ("", Expect()),
            ("Witness", Expect(violation="NoAdoptApplied", witness=True)),
            ("Negative", Expect(violation="AdoptReplacesWatchedHead", continue_after_violation=True)),
            ("Crash", Expect()),
            ("CrashWitness", Expect(violation="NoDelayedBeatAfterTakeover", witness=True)),
        )
    ]
    yield "FleetTopology", adaptive(
        "FleetTopology", ["NoSwitch", "NoRefusal", "NoRenewal", "NoExpiry", "NoRecovery", "NoSibling"],
        {"Receipt": "RenewalBound", "Retry": "RenewalBound", "Reuse": "NoRevival",
         "Queue": "NoRevival", "Close": "GenerationIsolation"}, extra=["Isolation"])
    yield "FleetAdmission", adaptive(
        "FleetAdmission", ["NoPartial", "NoReplyLoss", "NoRecovery"], {"Fresh": "OneLogicalChild"})
    yield "FleetEvidence", adaptive(
        "FleetEvidence", ["NoIndependentPair", "NoSharedRefusal", "NoCancellation"], {"Shared": "IndependentEvidence"})
    yield "FleetIssuer", adaptive(
        "FleetIssuer", ["NoBlockedIssuer", "NoSuccessor", "NoLateApproval", "NoRecoveredValue"],
        {"Cached": "FencedIssuance", "Replay": "HeadLineage", "Stale": "StaleSourceFenced",
         "Early": "AckSurvivesLoss"})


def check_model(module, name, expect):
    with tempfile.TemporaryDirectory(prefix="tlc-fleet-") as meta:
        result, outcome = run_tlc(HERE / f"{module}.tla", HERE / f"{name}.cfg", Path(meta) / name,
                                  heap="1g", workers=os.environ.get("TLC_WORKERS", "2"), expect=expect)
    output = result.stdout + result.stderr
    if outcome is None or (expect.temporal and
                           (f"Temporal property {expect.violation} was violated." not in output
                            or "Back to state " not in output)):
        print(output, file=sys.stderr)
        raise SystemExit(f"{name}: TLC did not produce the expected verdict ({expect})")
    if not expect.violation or expect.temporal:
        print(output, end="", flush=True)
    verdict = f"reached {expect.violation}" if expect.violation else "closed"
    print(f"PASS {name}: TLC {verdict}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    checks = formal_tools.Checks.from_args(parser)
    args = parser.parse_args()
    checks.configure(args)
    started = time.monotonic()
    for cell, configs in configurations():
        for module, name, expect in configs:
            if checks.want(cell, f"tlc/{module}/{name}.cfg"):
                check_model(module, name, expect)
    if checks.want("Veil", "veil/FleetMoveVeil.lean"):
        fleet_veil()
    return checks.finish([], started)


if __name__ == "__main__":
    sys.exit(main())
