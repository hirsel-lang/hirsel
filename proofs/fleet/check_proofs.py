#!/usr/bin/env python3
"""Standalone runner for Fleet T1/T2 formal specs and proofs (opt-in, not pre-push).

Checks, by module (--module, a proofs/cells.py cell; --list prints them):
  1. TLC bounded FleetControl checks, with an Adopt witness and a pair-only claim control, plus a
     crash check and a witness that a dead leader's beat is decided after its successor's Adopt.
  2. Closed topology, admission, evidence and issuer worlds with witnesses and progress controls.
  3. Complete observed fixture traces (--trace-only) against the four adaptive worlds.
  4. Veil (Lean 4) all-N inductive fencing proof in proofs/fleet/FleetMoveVeil.lean.
  5. Abstract authority, writer projection, receipt, capacity and evidence inductions.

External toolchains live under ~/.local/opt/fleet-formal and /tmp/ref-veil (never in the repo),
pinned in proofs/formal_tools.py.
"""

import argparse
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import formal_tools  # noqa: E402
from lean_check import fleet_veil  # noqa: E402
from tlc import Expect, run_tlc  # noqa: E402

HERE = Path(__file__).resolve().parent


INDUCTIONS = {
    "FleetAuthority": ["AuthorizedUse", "RenewalBound", "NoRevival", "WordBoundary", "emptyUntilConfirmed",
                       "GenerationIsolation", "SiblingIsolation", "CloseNegative", "QueueNegative",
                       "ReceiptNegative", "RetryNegative", "ReuseNegative"],
    "FleetProjection": ["TransportPreservesWriter", "ReplayNegative"],
    "FleetReceipts": ["ReceiptUnique", "FreshNegative"],
    "FleetCapacity": ["ConservedCapacity", "ReplayReturnNegative"],
    "FleetEvidenceVeil": [f"{action}_{prop}"
                          for action in ("initializer", "laterOrRestart", "receiveTimeout", "receiveSuccess",
                                         "assess", "refuse", "deliverResult")
                          for prop in ("doesNotThrow", "FreshVotes", "IndependentEvidence")],
}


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
        "FleetAdmission", ["NoPartial", "NoReplyLoss", "NoRecovery"],
        {"Fresh": "OneLogicalChild", "KeyOnly": "NoConflict", "KeyJoin": "ResultJoin",
         "Late": "ReconciledAnswer", "Forget": "ReconciledAnswer"})
    yield "FleetEvidence", adaptive(
        "FleetEvidence", ["NoIndependentPair", "NoSharedRefusal", "NoCancellation"], {"Shared": "IndependentEvidence"})
    yield "FleetIssuer", adaptive(
        "FleetIssuer", ["NoBlockedIssuer", "NoSuccessor", "NoLateApproval", "NoRecoveredValue"],
        {"Cached": "FencedIssuance", "Replay": "HeadLineage", "Stale": "StaleSourceFenced",
         "Early": "AckSurvivesLoss"})


def traces():
    # Each rejection must exhaust exactly the indicated number of matched rows.
    yield "FleetTopology", "", "switch-refused", {"missing-drain": 8, "wrong-intent": 11}
    yield "FleetAdmission", "", "reconcile", {"reversed-receipts": 9}
    yield "FleetEvidence", "", "independent", {
        "corrupt-decision": 6, "index-order": 2, "unknown-tag": 3,
        "wrong-state": 4, "truncated": 6, "overflow": 7,
    }
    yield "FleetEvidence", "Windows", "witness-path-change", {"shared-suspicion": 7}
    yield "FleetIssuer", "", "successor", {}
    yield "FleetIssuer", "Refused", "deposed", {}
    yield "FleetIssuer", "Lost", "reply-lost", {}
    yield "FleetTopology", "Renewals", "renewals", {"receipt-extension": 9}
    yield "FleetTopology", "Stall", "control-stall", {"missed-lag": 8}
    yield "FleetEvidence", "Transit", "transit", {"reroute-suspicion": 9}
    yield "FleetIssuer", "Takeover", "takeover", {"unknown-signed": 3}
    yield "FleetIssuer", "Tenure", "tenure", {"lost-value": 2}
    yield "FleetAdmission", "Publication", "publication", {"wrong-marker": 1}
    yield "FleetAdmission", "Pinned", "pinned-child", {"late-receipt": 3}
    yield "FleetAdmission", "Pin", "catalog-pin", {"foreign-write": 0}
    yield "FleetAdmission", "Withdrawal", "withdrawn-key", {"revoked-work": 1}
    yield "FleetTopology", "Settlement", "service-cuts", {"stale-refund": 5}
    yield "FleetEvidence", "Hops", "directed-hops", {"last-route-only": 0}
    yield "FleetTopology", "Migration", "one-way-loss", {"accepted-as-delivered": 2}
    yield "FleetEvidence", "Answers", "watched-answers", {"timeout-votes": 14}
    yield "FleetTopology", "Pressure", "writer-pressure", {"retry-as-beat": 6}
    yield "FleetTopology", "Selection", "path-selection", {"early-promotion": 30}
    yield "FleetTopology", "Clients", "packet-clients", {"late-knowledge": 10}
    yield "FleetTopology", "Outbound", "negotiated-loss", {"premature-read": 2}
    yield "FleetTopology", "Return", "reply-loss", {"premature-echo": 2}
    yield "FleetTopology", "Settled", "observed-route", {"probe-payload": 3}
    yield "FleetIssuer", "SlowHead", "slow-head", {"completion-age": 3}
    yield "FleetAdmission", "RecoveredCall", "recovered-call", {"second-increment": 5}


def trace_rows(path):
    # CommunityModules narrows JSON numbers to TLC integers. Never alias an
    # overflowing observation to an in-range seed, index or identifier.
    def integer(value):
        if not value.isdecimal() or int(value) > 2**31 - 1:
            raise SystemExit(f"{path}: expected a nonnegative TLC integer, got {value}")
        return int(value)

    def record(items):
        fields = dict(items)
        if len(fields) != len(items):
            raise SystemExit(f"{path}: duplicate field")
        return fields

    lines = path.read_text().splitlines()
    for line in lines:
        json.loads(line, parse_int=integer, parse_float=integer, parse_constant=integer, object_pairs_hook=record)
    return len(lines)


def check_model(module, name, expect, trace=None):
    length = trace_rows(trace) if trace else None
    with tempfile.TemporaryDirectory(prefix="tlc-fleet-") as meta:
        result, outcome = run_tlc(HERE / f"{module}.tla", HERE / f"{name}.cfg", Path(meta) / name,
                                  heap="1g", workers=os.environ.get("TLC_WORKERS", "2"), expect=expect, trace=trace)
    output = result.stdout + result.stderr
    if trace and expect.witness:
        states = re.findall(r"^State (\d+):", output, re.MULTILINE)
        if not length or list(map(int, states)) != list(range(1, length + 2)):
            outcome = None
    if outcome is None or (expect.temporal and
                           (f"Temporal property {expect.violation} was violated." not in output
                            or "Back to state " not in output)):
        print(output, file=sys.stderr)
        raise SystemExit(f"{trace or name}: TLC did not produce the expected verdict ({expect})")
    if trace:
        matched = outcome["RefutedExpected"]["depth"] - 1 if expect.rejected_trace else length
        verdict = "unreachable" if expect.rejected_trace else "reached"
        print(f"PASS {trace.name}: TraceUnfinished {verdict} ({matched}/{length} rows matched)", flush=True)
        return
    if not expect.violation or expect.temporal:
        print(output, end="", flush=True)
    verdict = f"reached {expect.violation}" if expect.violation else "closed"
    print(f"PASS {name}: TLC {verdict}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    checks = formal_tools.Checks.from_args(parser)
    parser.add_argument("--trace-only", action="store_true", help="run just the observed fixture traces")
    args = parser.parse_args()
    checks.configure(args)
    started = time.monotonic()
    for cell, suffix, accepted, rejected in traces():
        module = "Trace" + cell
        name = module + suffix
        for fixture in (accepted, *rejected):
            path = f"traces/{fixture}.ndjson"
            if checks.want(cell, f"tlc/{module}/{name}.cfg/{path}"):
                expect = (Expect(rejected_trace="TraceUnfinished", depths=(rejected[fixture] + 1,))
                          if fixture in rejected else Expect(violation="TraceUnfinished", witness=True))
                check_model(module, name, expect, HERE / path)
    if not args.trace_only:
        for cell, configs in configurations():
            for module, name, expect in configs:
                if checks.want(cell, f"tlc/{module}/{name}.cfg"):
                    check_model(module, name, expect)
        if checks.want("Veil", "veil/FleetMoveVeil.lean"):
            fleet_veil()
        for module, obligations in INDUCTIONS.items():
            if checks.want(module, f"veil/{module}.lean"):
                fleet_veil(module, obligations)
                negatives = 1 if module == "FleetEvidenceVeil" else sum(n.endswith("Negative") for n in obligations)
                print(f"{negatives}/{negatives} mutants caught")
    return checks.finish([], started)


if __name__ == "__main__":
    sys.exit(main())
