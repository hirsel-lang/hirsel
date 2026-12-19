#!/usr/bin/env python3
"""Runner for the Store retention models (opt-in, not pre-push).

Checks, in order:
  1. TLC baselines: each module under the current STORE-SPEC (retention v2.164 and the Format 15 direct pack projection,
     catch-up v2.161 as amended by v2.167; and the retention model
     under 3157's rejected count+restart rule), every invariant, no error
     (`--deep` adds the fork and export-lease baselines, 5-25 minutes each).
  2. Known holes: STORE-SPEC v2.157 as written must produce each listed
     counterexample (the Tiered-idle partial-probe hole, export catch-up F1), and
     so must the two park wake checks that read too little (StoreStreamPark).
  3. Mutants: every line of mutants.txt must be caught by its named invariant.
     The retention mutants include the broken idle reading. The
     StoreInPlace mutants are the in-place edit's controls (README "In-place edit")
     and the tended cut's (STORE-SPEC TEND-5, TEND-6; README "The tended cut").
  4. Reachability witnesses: each behaviour the v2.164 fold adds (the idle
     step, lineage cells under a fork row, the optional drain) must occur, and
     under "tend" a write between a cut's plan and its publish.
  5. The reclaim horizon (StoreHorizon.tla, STORE-SPEC §12.6 "The reclaim
     horizon", §12.3 "Retiring a Place with a window"): a window against scoped
     Fleet time beside `retain`, lengthened and shortened, and a removal whose
     erase waits for the end of every window.
  6. The Python crash and stream models STORE-SPEC §3.9 cites (python/).
  7. Retention traces (TraceStoreRetention.tla, seconds): the crash sim's
     trace (traces/retention-trace-green.ndjson, or --trace FILE) conforms to
     StoreRetention; the hand-edited F1 trace (a cut that retires P while its
     queue still names P) is refused at its offending cut, and the
     idle_predicts_drain mutant model admits it. `--trace-only` runs only
     these by default. With --module StoreCatchUp it checks the export law
     against StoreCatchUp actions, including a stale overlay refusal.

A check passes only on the expected outcome: "pass" needs TLC's "No error has
been found", a hole or mutant needs "Invariant <name> is violated" (or "Action
property <name> is violated"). State counts
are printed, never asserted. `--save-traces` writes each known-hole
counterexample to traces/. TLC lives under ~/.local/opt/fleet-formal (never in
the repo), as for proofs/fleet.
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from formal_tools import Checks  # noqa: E402
from tlc import Expect, run_tlc  # noqa: E402

HERE = Path(__file__).resolve().parent
# TLC_WORKERS caps the workers on a shared host.
WORKERS = os.environ.get("TLC_WORKERS") or str(min(8, os.cpu_count() or 1))

BOUNDS = {
    "retention": {
        "NKeys": "2", "MaxStamp": "3", "MaxPack": "3", "MaxCrash": "1",
        "WithExport": "FALSE", "WithFork": "FALSE", "WithBuild": "FALSE", "WithTail": "FALSE",
        "WithInPlace": "FALSE",
    },
    # Fork row and lineage cells; one key and no crash keep it tractable.
    "retention_fork": {
        "NKeys": "1", "MaxStamp": "3", "MaxPack": "3", "MaxCrash": "0",
        "WithExport": "FALSE", "WithFork": "TRUE", "WithBuild": "FALSE", "WithTail": "FALSE",
        "WithInPlace": "FALSE",
    },
    # The fork-enabled crash case: a witnessed fork, parent divergence, a crash and
    # reopen with the child durable, then delete_branch (NoForkCrashDelete).
    "retention_fork_crash": {
        "NKeys": "1", "MaxStamp": "2", "MaxPack": "2", "MaxCrash": "1",
        "WithExport": "FALSE", "WithFork": "TRUE", "WithBuild": "FALSE", "WithTail": "FALSE",
        "WithInPlace": "FALSE",
    },
    "retention_export": {
        "NKeys": "2", "MaxStamp": "3", "MaxPack": "3", "MaxCrash": "1",
        "WithExport": "TRUE", "WithFork": "FALSE", "WithBuild": "FALSE", "WithTail": "FALSE",
        "WithInPlace": "FALSE",
    },
    # The hot Tiered build pin (STORE-SPEC v2.169 as amended by v2.171): one key of
    # the built collection plus the untouched collection U.
    "retention_build": {
        "NKeys": "1", "MaxStamp": "4", "MaxPack": "3", "MaxCrash": "1",
        "WithExport": "FALSE", "WithFork": "FALSE", "WithBuild": "TRUE", "WithTail": "FALSE",
        "WithInPlace": "FALSE",
    },
    # A projector image as a capture's tail base (STORE-SPEC v2.177): a Memory
    # primary reading the image after demotion, the image released, expiry, reclaim
    # and reopen. One key and one crash.
    "retention_tail": {
        "NKeys": "1", "MaxStamp": "3", "MaxPack": "2", "MaxCrash": "1",
        "WithExport": "FALSE", "WithFork": "FALSE", "WithBuild": "FALSE",
        "WithTail": "TRUE", "WithInPlace": "FALSE",
    },
    # Tiered Hot in-place edits beside Snapshots, cuts, compaction and crashes.
    "retention_inplace": {
        "NKeys": "1", "MaxStamp": "4", "MaxPack": "2", "MaxCrash": "1",
        "WithExport": "FALSE", "WithFork": "FALSE", "WithBuild": "FALSE",
        "WithTail": "FALSE", "WithInPlace": "TRUE",
    },
    "retention_inplace_tend": {
        "NKeys": "1", "MaxStamp": "4", "MaxPack": "2", "MaxCrash": "1",
        "WithExport": "FALSE", "WithFork": "FALSE", "WithBuild": "FALSE",
        "WithTail": "FALSE", "WithInPlace": "TRUE",
    },
    "catchup": {
        "Disabled": '"none"', "Vals": '{"a", "b", "c"}', "MaxWrites": "4", "MaxDemote": "2", "MaxCrash": "1",
    },
    "sequence": {},
    "janitor": {"MaxBatch": "5"},
}

BOUNDS["direct"] = {"MaxPack": "4"}
# A live-head fork's journal frame (StoreForkJournal): two names, three ids, two crashes.
BOUNDS["fork_journal"] = {"Names": '{"a", "b"}', "MaxId": "3", "MaxCrash": "2"}
BOUNDS["direct_replay"] = {"MaxOps": "4"}
# Directory follower capture retention (STORE-SPEC §13.5 "Followers"): three
# publishes, three packs, one lost or kept unsynced rename, one erased pack.
BOUNDS["follower_capture"] = {"MaxPub": "3", "MaxPack": "3", "MaxCrash": "1", "MaxErase": "1"}
BOUNDS["bucket_follower"] = {}
BOUNDS["bucket_cycle"] = BOUNDS["retention_tail"]
BOUNDS["inplace"] = {"NSlots": "2", "MaxOps": "3", "MaxSnaps": "2", "MaxCrash": "1"}
# The tended cut (STORE-SPEC TEND-5, Rules "tend"): one key, two packs, one crash.
BOUNDS["tend"] = {**BOUNDS["retention"], "NKeys": "1", "MaxPack": "2"}
# The host stream's ack, claim and unhold rules for one Place (STORE-SPEC §12.11.4-§12.11.6), no park.
BOUNDS["stream"] = {"MaxFrame": "2", "MaxBatch": "2", "MaxHold": "2", "MaxInc": "1", "MaxSettle": "2",
                    "MaxPark": "0"}
# Idle park (§12.11.16, proposed): three frames, two claimants, one election, one park and one wake.
# `park_twice` adds a second park and a second unhold settle; `park_one` is the smallest bound that
# shows the two broken wake checks.
BOUNDS["park"] = {**BOUNDS["stream"], "MaxFrame": "3", "MaxBatch": "3", "MaxInc": "2", "MaxSettle": "1",
                  "MaxPark": "1"}
BOUNDS["park_twice"] = {**BOUNDS["park"], "MaxSettle": "2", "MaxPark": "2"}
BOUNDS["park_one"] = {**BOUNDS["stream"], "MaxSettle": "1", "MaxPark": "1"}
# The reclaim horizon (STORE-SPEC §12.6): Fleet time 1..4, two holders and one claim, 2 rows a chunk.
# `horizon` lengthens the window (1 day, then 3) and `horizon_shorten` shortens it (3, then 1): a
# base is promised one tick less than the cut that drops it waits, so a broken rule shows only
# where the two windows differ by 2. `horizon_count` adds `retain` 2 beside the window.
# `horizon_retire` removes a cut-founded Place whose head records a pool home; `horizon_retire3`
# decides a longer revision and a shorter one that no MANIFEST installs.
BOUNDS["horizon"] = {"MaxTime": "4", "MaxCuts": "4", "MaxClaims": "1", "Revisions": "2", "D1": "1", "D2": "3",
                     "D3": "0", "Retain": "1", "ChunkRows": "2", "Retire": "FALSE", "PoolHome": "FALSE"}
BOUNDS["horizon_shorten"] = {**BOUNDS["horizon"], "D1": "3", "D2": "1"}
BOUNDS["horizon_count"] = {**BOUNDS["horizon"], "Retain": "2"}
BOUNDS["horizon_retire"] = {**BOUNDS["horizon"], "MaxCuts": "3", "D2": "2", "Retire": "TRUE", "PoolHome": "TRUE"}
BOUNDS["horizon_retire3"] = {**BOUNDS["horizon"], "MaxCuts": "2", "Revisions": "3", "D3": "1", "Retire": "TRUE"}
INVARIANTS = {
    "StoreRetention": ["RetainReachable", "SnapReadable", "ImageComplete", "AckedDurable",
                       "IdleReachesNoFrame", "ProbeClaim", "Progress", "CellsListed", "IdleProgress",
                       "ListedKept", "LiveCoversCells", "HotSnapStable", "HotHeadExact",
                       "HotStampFunctional", "HotTendPinned"],
    "StoreDirectReplay": ["StampDisjoint", "CounterCovers"],
    "StoreBucketFollower": ["HeadComplete", "ProtectedClosure", "WholeCapture", "AckSelected", "NoExpiredValue",
                            "NoFalseReclaim", "MissingVerdict"],
    "StoreBucketResidency": ["RetainReachable", "SnapReadable", "SelectedCut", "BoundMark", "DirectCharge"],
    "StoreFollowerCapture": ["NoReclaimedRead", "NoFalseReclaim", "NoFalseAbsent",
                             "CaptureDurable", "FloorDurable"],
    "StoreDirectPack": ["DirectReadable", "FollowerReadable"],
    "StoreCatchUp": ["NoFalseCorrupt", "InstallExact", "BackfillNoneEmpty", "HolderNoCorrupt",
                     "RecoveredPrefix", "SupersedePremise"],
    "StoreSequence": ["CutSafe"],
    "StoreForkJournal": ["AckedSurvives", "AckedDurable", "UniqueHeads"],
    "StoreJanitor": ["HeadBatchesKept"],
    "StoreStreamPark": ["AckedDurable", "ClaimVisible", "HoldStands", "ParkedIdle", "NoStray"],
    "StoreInPlace": ["SnapshotStable", "StampFunctional", "CutComplete", "CutSnapshotStable",
                     "PlanPinned", "PlanCrashRecovers", "TendRelieves"],
    "StoreHorizon": ["WindowKept", "RetainedMonotone", "HorizonMonotone", "RunConsecutive", "HeadClosure",
                     "IndexComplete", "TombstoneHasReceipt", "NoEarlyErase", "RestoreExact",
                     "TombstoneCustody"],
}
# Action properties a baseline also checks.
PROPERTIES = {"StoreInPlace": ["CutPublishes"]}

# (name, module, rules, bounds, deep). Every invariant must hold. Deep baselines
# (about 5 minutes each on 8 workers) run only with --deep.
BASELINES = [
    ("direct-replay", "StoreDirectReplay", None, "direct_replay", False),
    ("bucket-follower", "StoreBucketFollower", None, "bucket_follower", False),
    ("bucket-residency-cycle", "StoreBucketResidency", "v2164", "bucket_cycle", False),
    ("follower-capture", "StoreFollowerCapture", None, "follower_capture", False),
    ("direct-pack", "StoreDirectPack", None, "direct", False),
    ("retention-v2164", "StoreRetention", "v2164", "retention", False),
    ("retention-v2164-fork", "StoreRetention", "v2164", "retention_fork", True),
    ("retention-v2164-fork-crash", "StoreRetention", "v2164", "retention_fork_crash", False),
    ("fork-journal", "StoreForkJournal", None, "fork_journal", False),
    ("retention-count3157", "StoreRetention", "count3157", "retention", False),
    ("retention-v2164-build", "StoreRetention", "v2164", "retention_build", False),
    ("retention-v2164-tail", "StoreRetention", "v2164", "retention_tail", False),
    ("retention-tend", "StoreRetention", "tend", "tend", False),
    ("retention-inplace", "StoreRetention", "v2164", "retention_inplace", False),
    ("retention-inplace-tend", "StoreRetention", "tend", "retention_inplace_tend", False),
    ("catchup-v2161", "StoreCatchUp", "v2161", "catchup", False),
    ("sequence", "StoreSequence", None, "sequence", False),
    ("janitor", "StoreJanitor", None, "janitor", False),
    ("stream", "StoreStreamPark", "lease_head", "stream", False),
    ("stream-park", "StoreStreamPark", "lease_head", "park", False),
    ("stream-park-void", "StoreStreamPark", "reg_drop", "park_one", False),
    ("stream-park-twice", "StoreStreamPark", "lease_head", "park_twice", True),
    ("inplace", "StoreInPlace", None, "inplace", False),
    ("horizon", "StoreHorizon", None, "horizon", False),
    ("horizon-shorten", "StoreHorizon", None, "horizon_shorten", False),
    ("horizon-count", "StoreHorizon", None, "horizon_count", False),
    ("horizon-retire", "StoreHorizon", None, "horizon_retire", False),
    ("horizon-retire3", "StoreHorizon", None, "horizon_retire3", False),
    ("retention-v2164-export", "StoreRetention", "v2164", "retention_export", True),
]

# Baselines that run as their own proofs-tla cell (`--module StoreRetention-<suffix>`).
OWN_CELL = {"retention-count3157": "count3157", "retention-v2164": "v2164",
            "retention-v2164-build": "build", "retention-v2164-tail": "tail"}

# (trace name, module, rules, bounds, invariant): the rules as named must violate it. The first five
# are v2.157 as written. The park pair are wake checks that read too little: the register body alone
# (the serving holder's own rule (c) removal hides a completed rival claim), and a head GET issued
# before the slot lease.
HOLES = [
    ("tiered-idle-v2157", "StoreRetention", "v2157", "retention", "RetainReachable"),
    ("tiered-idle-v2157-restart", "StoreRetention", "v2157_restart", "retention", "Progress"),
    ("catchup-f1-premise", "StoreCatchUp", "v2157", "catchup", "SupersedePremise"),
    ("catchup-f1-corrupt", "StoreCatchUp", "v2157", "catchup", "NoFalseCorrupt"),
    ("catchup-f1-stale-index", "StoreCatchUp", "v2157", "catchup", "BackfillNoneEmpty"),
    ("park-wake-register-only", "StoreStreamPark", "reg", "park_one", "AckedDurable"),
    ("park-wake-head-before-lease", "StoreStreamPark", "head_lease", "park_one", "AckedDurable"),
]

# (witness invariant, bounds): each must be violated under the current rules, with
# Track on, so every behaviour the v2.164 fold adds is reachable (not vacuous).
COVER_MODULE = {"catchup": "StoreCatchUp", "sequence": "StoreSequence",
                "direct_replay": "StoreDirectReplay", "direct": "StoreDirectPack",
                "follower_capture": "StoreFollowerCapture", "bucket_follower": "StoreBucketFollower",
                "bucket_cycle": "StoreBucketResidency", "park": "StoreStreamPark", "horizon": "StoreHorizon",
                "horizon_shorten": "StoreHorizon", "horizon_retire": "StoreHorizon",
                "fork_journal": "StoreForkJournal"}
UNRULED = ("sequence", "direct_replay", "direct", "follower_capture", "bucket_follower", "horizon", "horizon_shorten",
           "horizon_retire", "fork_journal")
# The rules a witness runs under; v2164 for the rest.
COVER_RULES = {"catchup": "v2161", "tend": "tend", "retention_inplace_tend": "tend", "park": "lease_head"}
CATCHUP_ACTIONS = {"NoSupersessionInstall": "Demote", "NoChunkInstall": "Build", "NoReexportInstall": "Crash"}
COVERS = [
    *((inv, "catchup") for inv in CATCHUP_ACTIONS),
    ("NoSequenceRecovery", "sequence"),
    ("NoRetainedRead", "bucket_follower"), ("NoPresentReclaim", "bucket_follower"),
    ("NoLostReplyRace", "bucket_follower"), ("NoLateCAS", "bucket_follower"),
    ("NoResidencyCycle", "bucket_cycle"),
    # One per §13.12 L66 follower-capture case (follower_laws, tiered_open_laws,
    # store_mixed_tail_laws via the warm hit, follower_crash_laws).
    ("NoWarmReclaim", "follower_capture"), ("NoColdReclaim", "follower_capture"),
    ("NoAbsent", "follower_capture"), ("NoRemovedReclaim", "follower_capture"),
    ("NoLostRenameRead", "follower_capture"), ("NoSyncedReclaim", "follower_capture"),
    ("NoReclaimAfterCatchUp", "follower_capture"), ("NoKeptRenameReclaim", "follower_capture"),
    ("NoWitIo", "follower_capture"),
    ("NoReplayRebase", "direct_replay"),
    ("NoDirectReopen", "direct"), ("NoDirectAbandon", "direct"), ("NoDirectAdopt", "direct"),
    ("NoIdleRetire", "retention_fork"), ("NoIdleUnselected", "retention_fork"),
    ("NoIdleCursor", "retention_fork"), ("NoIdleCells", "retention_fork"),
    ("NoIdleHolderCells", "retention_fork"), ("NoIdleDropped", "retention_fork"),
    ("NoDrainNotIdle", "retention_fork"), ("NoDrainSkipped", "retention_fork"),
    ("NoUnforkQueued", "retention_fork"), ("NoCellFiled", "retention_fork"),
    ("NoCellMoved", "retention_fork"),
    ("NoForkCrashDelete", "retention_fork_crash"),
    # A live-head fork's journal frame: a reply lost after the frame was sent comes back on
    # reopen, or is gone; an acknowledged fork comes back from the journal with no MANIFEST
    # naming it; a cut publishes a journaled fork; delete_branch of a child.
    ("NoLostAckRecovered", "fork_journal"), ("NoLostAckDropped", "fork_journal"),
    ("NoJournalRecovered", "fork_journal"), ("NoForkPublished", "fork_journal"),
    ("NoForkDeleted", "fork_journal"),
    ("NoBuildMovesU", "retention_build"), ("NoGraftLeavesPinFrame", "retention_build"),
    ("NoOrphanDropped", "retention_build"),
    ("NoTailRetire", "retention_tail"), ("NoTailReclaim", "retention_tail"),
    ("NoTendWrite", "tend"), ("NoTendRetire", "tend"), ("NoTendRebase", "tend"),
    ("NoHotInPlace", "retention_inplace"), ("NoHotCowOnSnap", "retention_inplace"),
    ("NoHotInPlaceThenCut", "retention_inplace"), ("NoHotCowOnTend", "retention_inplace_tend"),
    # Park (§12.11.16, proposed): a woken Place acks a frame, a rival claims a parked Place, a wake is
    # refused, a wake starts stalled and settles the row under (a), rule (b) drops a dead claim's row on
    # a parked Place, a park record meets a later incarnation, a refused wake's service was fenced, a
    # frame of a woken Place gets a sealed-cutoff verdict, rule (c) latches a woken Place, the janitor's
    # open-and-close clears a parked Place's Held row, rule (f) runs, and a woken holder dies with
    # frames in its live tail.
    ("NoWakeAck", "park"), ("NoRivalOnPark", "park"), ("NoRefusedWake", "park"),
    ("NoWakeStalled", "park"), ("NoWakeUnheld", "park"), ("NoParkAbandon", "park"),
    ("NoParkNewInc", "park"), ("NoZombieWake", "park"), ("NoVerdict", "park"),
    ("NoWakeLatched", "park"), ("NoParkJanitor", "park"), ("NoRuleF", "park"),
    ("NoWakeDropped", "park"),
    # The reclaim horizon: a base dropped by the time term and deleted; an index chunk trimmed; a
    # DELETE applied after a successor lengthened the window; a holder on an older revision cutting
    # with a recorded time; a residual; an erase; a superseded receipt; a restore of a retired
    # Place; a retired Place waiting inside its window.
    ("NoTimeReclaim", "horizon"), ("NoChunkTrim", "horizon"), ("NoLateDelete", "horizon"),
    ("NoStalePolicyCut", "horizon"), ("NoResidual", "horizon_shorten"),
    ("NoErase", "horizon_retire"), ("NoSupersededReceipt", "horizon_retire"),
    ("NoRetiredRestore", "horizon_retire"), ("NoRetiredWindow", "horizon_retire"),
]

PYTHON_MODELS = [
    "model_v2.py", "model_v25_packs.py", "model_v29_refusal.py", "model_v23_streams.py",
    "model_v24_streams.py", "model_v221_streams.py", "model_v221_scope.py",
]


def write_cfg(path, module, rules, mutant, bounds, invariants, track, properties=(), extra=None, spec=None):
    spec = spec or {"direct": "DirectSpec", "bucket_cycle": "CycleSpec"}.get(bounds, "Spec")
    lines = [f"SPECIFICATION {spec}", "CONSTANTS"]
    lines += [f"    {k} = {v}" for k, v in {**BOUNDS[bounds], **(extra or {})}.items()]
    if module in ("StoreCatchUp", "StoreBucketResidency", "StoreRetention", "StoreDirectPack", "StoreStreamPark",
                  "StoreForkJournal"):
        lines.append(f"    Track = {'TRUE' if track else 'FALSE'}")
    if rules is not None:
        lines.append(f'    Rules = "{rules}"')
    lines.append(f'    Mutant = "{mutant}"')
    if invariants:
        lines.append("INVARIANTS")
        lines += [f"    {i}" for i in invariants]
    if properties:
        lines.append("PROPERTIES")
        lines += [f"    {i}" for i in properties]
    path.write_text("\n".join(lines) + "\n")


def tlc(module, rules, mutant, bounds, invariants, tmp, track=False, properties=(), extra=None, expect=Expect()):
    tag = f"{module}-{rules}-{mutant}-{bounds}-{'-'.join(invariants) if len(invariants) == 1 else 'all'}"
    tag += "".join(f"-{re.sub(r'[^A-Za-z0-9]', '', k + v)}" for k, v in (extra or {}).items())
    tag += "".join(f"-{p}" for p in properties)
    cfg = Path(tmp) / f"{tag}.cfg"
    write_cfg(cfg, module, rules, mutant, bounds, invariants, track, properties, extra)
    t0 = time.monotonic()
    res, outcome = run_tlc(HERE / f"{module}.tla", cfg, Path(tmp) / f"meta-{tag}",
                           workers=WORKERS, expect=expect)
    out = res.stdout + res.stderr
    secs = time.monotonic() - t0
    m = re.search(r"([\d,]+) states generated, ([\d,]+) distinct states found", out)
    d = re.search(r"depth of the complete state graph search is (\d+)", out)
    stats = (f"{m.group(1)} generated, {m.group(2)} distinct" if m else "no state count") + \
            (f", depth {d.group(1)}" if d else "") + f", {secs:.1f}s"
    return outcome is not None, stats, out


# retention-trace-f1 is retention-trace-green with the generation-6 cut retiring P
# while its drain left P's rows queued.
TRACE_GREEN = HERE / "traces" / "retention-trace-green.ndjson"
TRACE_F1 = HERE / "traces" / "retention-trace-f1.ndjson"
TRACE_F1_GENERATION = 6
# fork-trace-green is test_store_fork_retention_trace: a child forked, recovered
# from the journal, published, left alone in P1 by main's rewrite, then deleted.
TRACE_FORK = HERE / "traces" / "fork-trace-green.ndjson"
PACK_FIELDS = ("listed", "queue", "files", "removed", "leased")


def row_heads(r):
    """The head records a row carries (cut and reopen rows: heads; fork rows: head)."""
    return r.get("heads", []) + ([r["head"]] if "head" in r else [])


def load_trace(path):
    rows = [json.loads(line) for line in Path(path).read_text().splitlines() if line.strip()]
    if not rows:
        raise SystemExit(f"{path}: empty trace")
    return rows


def normalize(rows):
    """Renumber pack sequence numbers 1..n in sequence order (the model's nextPack order)."""
    seqs = set()
    for r in rows:
        for k in PACK_FIELDS:
            seqs.update(r.get(k, []))
        if "pack" in r:
            seqs.add(r["pack"])
        for h in row_heads(r):
            seqs.update(h["packs"])
    rank = {s: i + 1 for i, s in enumerate(sorted(seqs))}
    out = []
    for r in rows:
        n = dict(r)
        for k in PACK_FIELDS:
            if k in n:
                n[k] = sorted(rank[s] for s in n[k])
        if "pack" in n:
            n["pack"] = rank[n["pack"]]
        if "heads" in n:
            n["heads"] = [dict(h, packs=sorted(rank[s] for s in h["packs"])) for h in n["heads"]]
        if "head" in n:
            n["head"] = dict(n["head"], packs=sorted(rank[s] for s in n["head"]["packs"]))
        out.append(n)
    return out, len(seqs)


def trace_shape(rows):
    """What a conforming trace must exercise to say anything about F1. Returns the gaps."""
    gaps = []
    gens = [r["generation"] for r in rows if r["kind"] == "cut"]
    if any(b != a + 1 for a, b in zip(gens, gens[1:])):
        gaps.append(f"cut rows skip or merge generations {gens}")
    held, held_cut, delisted_held, removed_after_drop = set(), 0, False, False
    dropped = set()
    listed = set()
    for r in rows:
        if r["kind"] == "capture":
            held = set(r["leased"])
        elif r["kind"] == "drop":
            dropped |= held
            held = set()
        elif r["kind"] == "cut":
            if set(r["queue"]) & held:
                held_cut += 1
            if (listed - set(r["listed"])) & held:
                delisted_held = True
            listed = set(r["listed"])
        elif r["kind"] == "remove" and r["pack"] in dropped:
            removed_after_drop = True
    if held_cut < 2:
        gaps.append("fewer than two cuts drain a held pack's rows")
    if not delisted_held:
        gaps.append("no cut retires a pack a held Snapshot leases")
    if not removed_after_drop:
        gaps.append("no pack file is removed after its Snapshot drops")
    if not any(r["kind"] == "reopen" for r in rows):
        gaps.append("no reopen row")
    return gaps


def early_removal(rows):
    """The trace with each removal (its cut and remove rows) moved before the drop that allowed it."""
    out = list(rows)
    for i, r in enumerate(out):
        if r["kind"] != "drop":
            continue
        j = next((k for k in range(i + 1, len(out)) if out[k]["kind"] == "remove"), None)
        if j is None:
            return None
        out.insert(j, out.pop(i))
        return out
    return None


def trace_tlc(path, mutant, tmp, rows=None, reject=None, module="TraceStoreRetention", refuse_row=None):
    """(conforms, stuck row index or None, rows, stats) for one raw trace under Mutant.

    refuse_row (TraceStoreForkJournal, whose unobserved steps make TLC's depth no row
    number): the trace must match rows before it and never match it; stuck is that row."""
    rows, packs = normalize(rows if rows is not None else load_trace(path))
    tag = f"{module}-{Path(path).stem}-{mutant}"
    norm = Path(tmp) / f"{tag}.ndjson"
    norm.write_text("".join(json.dumps(r) + "\n" for r in rows))
    crashes = str(sum(r["kind"] == "reopen" for r in rows))
    if module == "TraceStoreForkJournal":
        consts = {"Names": '{"f0", "f1", "f2"}', "MaxId": "3", "MaxCrash": crashes, "Track": "FALSE",
                  "Mutant": f'"{mutant}"', "RefuseRow": str(refuse_row or 0)}
    else:
        # One stamp for Init's Hot head and one per write row.
        writes = sum(r["kind"] == "write" for r in rows)
        consts = {"NKeys": "1", "MaxStamp": str(max(2, 1 + writes)), "MaxPack": str(max(1, packs)), "MaxCrash": crashes,
                  "WithExport": "FALSE", "WithFork": "TRUE", "WithBuild": "FALSE",
                  "WithTail": "FALSE", "WithInPlace": "FALSE", "Track": "FALSE",
                  "Rules": '"v2164"', "Mutant": f'"{mutant}"'}
    def config(invariant):
        cfg = Path(tmp) / f"{tag}-{invariant}.cfg"
        cfg.write_text("SPECIFICATION TraceSpec\nCONSTANTS\n" +
                       "".join(f"    {k} = {v}\n" for k, v in consts.items()) +
                       f"INVARIANTS\n    {invariant}\n")
        return cfg
    if refuse_row:
        t0 = time.monotonic()
        reached = run_tlc(HERE / f'{module}.tla', config("ReachedRefuseRow"), Path(tmp) / f'meta-{tag}-r',
                          workers=1, heap='1g', trace=norm,
                          expect=Expect(violation='ReachedRefuseRow', witness=True))[1]
        stopped = run_tlc(HERE / f'{module}.tla', config("StoppedAtRefuseRow"), Path(tmp) / f'meta-{tag}-s',
                          workers=1, heap='1g', trace=norm)[1]
        stats = (f"{len(rows)} rows, rows before {refuse_row} {'matched' if reached else 'NOT matched'}, "
                 f"row {refuse_row} {'refused' if stopped else 'NOT refused'}, {time.monotonic() - t0:.1f}s")
        return False, refuse_row if reached and stopped else None, rows, stats
    cfg = config("TraceUnfinished")
    # reject: a predicate on rows, or the 1-based depths of the rows to refuse.
    depths = reject if isinstance(reject, tuple) else tuple(
        i for i, row in enumerate(rows, 1) if reject(row)) if reject else None
    expect = (Expect(depths=depths,
                     rejected_trace='trace stops before the expected row')
              if reject else Expect(violation='TraceUnfinished', witness=True))
    t0 = time.monotonic()
    res, outcome = run_tlc(HERE / f'{module}.tla', cfg, Path(tmp) / f'meta-{tag}',
                           workers=1, heap='1g', trace=norm, expect=expect)
    secs = time.monotonic() - t0
    if outcome is not None:
        return not reject, outcome['RefutedExpected']['depth'] if reject else None, rows, f"{len(rows)} rows, {secs:.1f}s"
    if closed := Expect().outcome(res):
        return False, closed['Exhaustive']['depth'], rows, f"{len(rows)} rows, {secs:.1f}s"
    print((res.stdout + res.stderr)[-4000:], file=sys.stderr)
    return False, None, rows, f"TLC did not reach its expected verdict, {secs:.1f}s"


def row_name(rows, stuck):
    r = rows[stuck - 1]
    name = f"row {stuck} ({r['kind']}"
    if "step" in r:
        name += f" at sim step {r['step']}"
    if "generation" in r:
        name += f", generation {r['generation']}"
    return name + f"): {json.dumps({k: r[k] for k in r if k not in ('kind', 'step', 'generation')})}"


RETENTION_TEST = "store@1/store/test_store_retention_trace"
FORK_TEST = "store@1/store/test_store_fork_retention_trace"
CATCHUP_TEST = "store@1/store/test_store_catchup_trace"
CATCHUP_TRACE = HERE / "traces" / "catchup-trace-green.ndjson"


def report_definitions(report):
    try:
        envelope = json.loads(Path(report).read_text())
    except (OSError, ValueError):
        return set()
    body = envelope.get("result") or {} if envelope.get("v") == 2 else envelope
    return {t.get("definition") for t in body.get("tests", [])}


def trace_from_tests(report, tmp, definition):
    """The trace a fresh run of the trace law printed, from hirsel test --json."""
    try:
        envelope = json.loads(Path(report).read_text())
        body = envelope.get("result") or {} if envelope.get("v") == 2 else envelope
        if envelope.get("exit", 0) != 0 or body.get("passed") is False:
            raise SystemExit(f"{report}: failed test report")
        tests = body.get("tests", [])
    except (OSError, ValueError) as e:
        raise SystemExit(f"{report}: no test report ({e})")
    rows = [t for t in tests if t.get("definition") == definition]
    if len(rows) != 1:
        raise SystemExit(f"{report}: expected exactly one {definition} row")
    row = rows[0]
    if row.get("passed") is not True:
        raise SystemExit(f"{definition} failed: {row.get('stderr', '')[-2000:]}")
    if row.get("source") != "executed" or not row.get("stdout", "").strip():
        raise SystemExit(f"{definition} did not run fresh (source {row.get('source')}): no trace")
    path = Path(tmp) / (definition.split("/")[-1] + ".ndjson")
    path.write_text(row["stdout"])
    return path


def check_catchup(path, tmp, failures):
    rows = load_trace(path)
    if [r["kind"] for r in rows] != ["begin", "write", "round", "demote", "round", "build", "round", "install"]:
        raise SystemExit(f"{path}: expected the write, demotion and build rounds through installation")
    cfg = Path(tmp) / "catchup.cfg"
    write_cfg(cfg, "StoreCatchUp", "v2161", "none", "catchup", ["TraceUnfinished"], False,
              extra={"Vals": "{10, 20, 30}"}, spec="TraceSpec")
    stale = Path(tmp) / "stale-overlay.ndjson"
    rows[4] = dict(rows[4], entries=rows[2]["entries"])
    stale.write_text("".join(json.dumps(r) + "\n" for r in rows))
    for file, expect, claim in (
        (path, Expect(violation="TraceUnfinished", witness=True), "all eight observations conform"),
        (stale, Expect(depths=(5,), rejected_trace="stale overlay"), "stale overlay refused at row 5"),
    ):
        res, outcome = run_tlc(HERE / "StoreCatchUp.tla", cfg, Path(tmp) / f"meta-{file.stem}",
                               workers=1, heap="1g", trace=file, expect=expect)
        print(f"  {'PASS' if outcome else 'FAIL'}  {file.name}: {claim}", flush=True)
        if not outcome:
            failures.append(f"catchup/{file.name}")
            print((res.stdout + res.stderr)[-4000:], file=sys.stderr)


def selected_traces(args, checks, tmp, failures):
    requested = args.module or "StoreRetention"
    for module, definition, archived, check in (
        ("StoreRetention", RETENTION_TEST, TRACE_GREEN, check_traces),
        ("StoreRetention", FORK_TEST, TRACE_FORK, check_fork_retention),
        ("StoreForkJournal", FORK_TEST, TRACE_FORK, check_fork_journal),
        ("StoreCatchUp", CATCHUP_TEST, CATCHUP_TRACE, check_catchup),
    ):
        if not checks.want(module, str(archived.relative_to(HERE))):
            continue
        # A StoreRetention report may run only the original trace law; the fork
        # trace then replays its archive, and says so.
        fresh = args.trace_from_tests is not None and module == requested and (
            definition != FORK_TEST or module != "StoreRetention"
            or definition in report_definitions(args.trace_from_tests))
        if fresh:
            path = trace_from_tests(args.trace_from_tests, tmp, definition)
            print(f"== fresh execution of {definition}", flush=True)
        else:
            path = (Path(args.trace) if args.trace is not None and module == requested
                    and (archived == TRACE_FORK) == (module == "StoreForkJournal") else archived)
            print(f"== archived replay of {path.name}", flush=True)
        check(path, tmp, failures)


def check_traces(green, tmp, failures):
    print("== retention traces (TraceStoreRetention: the crash sim against StoreRetention)", flush=True)
    ok, stuck, rows, stats = trace_tlc(green, "none", tmp)
    gaps = trace_shape(rows)
    print(f"  {'PASS' if ok and not gaps else 'FAIL'}  {Path(green).name} conforms: {stats}", flush=True)
    if not ok:
        failures.append("trace/green")
        if stuck:
            print(f"        no StoreRetention action admits {row_name(rows, stuck)}", flush=True)
    for gap in gaps:
        failures.append("trace/green-shape")
        print(f"        vacuous trace: {gap}", flush=True)
    f1_cut = lambda row: row['kind'] == 'cut' and row['generation'] == TRACE_F1_GENERATION
    _, stuck, rows, stats = trace_tlc(TRACE_F1, 'none', tmp, reject=f1_cut)
    hit = stuck is not None and 1 <= stuck <= len(rows) and f1_cut(rows[stuck - 1])
    print(f"  {'PASS' if hit else 'FAIL'}  {TRACE_F1.name} refused at its F1 cut: {stats}", flush=True)
    if stuck:
        print(f"        no StoreRetention action admits {row_name(rows, stuck)}", flush=True)
    if not hit:
        failures.append("trace/f1")
    ok, stuck, rows, stats = trace_tlc(TRACE_F1, "idle_predicts_drain", tmp)
    print(f"  {'PASS' if ok else 'FAIL'}  {TRACE_F1.name} admitted by Mutant idle_predicts_drain: {stats}", flush=True)
    if not ok:
        failures.append("trace/f1-mutant")
    # Removal is matched apart from publication: the green trace with its
    # removal moved before the Snapshot's drop is refused at the remove row.
    early = early_removal(load_trace(green))
    if early is None:
        failures.append("trace/early-removal")
        print("  FAIL  no drop followed by a removal to reorder", flush=True)
        return
    _, stuck, rows, stats = trace_tlc(Path(tmp) / 'early-removal.ndjson', 'none', tmp, early,
                                      reject=lambda row: row['kind'] == 'remove')
    hit = stuck is not None and 1 <= stuck <= len(rows) and rows[stuck - 1]['kind'] == 'remove'
    print(f"  {'PASS' if hit else 'FAIL'}  removal before its drop refused at the remove row: {stats}", flush=True)
    if stuck:
        print(f"        no StoreRetention action admits {row_name(rows, stuck)}", flush=True)
    if not hit:
        failures.append("trace/early-removal")


def child_only_pack(rows):
    """The first cut where the child reaches a pack main does not: (row index, pack)."""
    for i, r in enumerate(rows):
        if r["kind"] != "cut":
            continue
        main = set(r["heads"][0]["packs"])
        for h in r["heads"][1:]:
            only = [p for p in h["packs"] if p not in main]
            if only and len(h["packs"]) == 1:
                return i, only[0]
    return None


def fork_shape(rows):
    """What the fork trace must exercise. Returns the gaps."""
    gaps = []
    kinds = [r["kind"] for r in rows]
    fork = kinds.index("fork") if "fork" in kinds else None
    if fork is None:
        return ["no fork row"]
    child = rows[fork]["head"]["name"]
    has = lambda r: any(h["name"] == child for h in r.get("heads", []))
    after = rows[fork + 1:]
    first_cut = next((r for r in after if r["kind"] == "cut"), None)
    first_reopen = next((r for r in after if r["kind"] == "reopen"), None)
    if not (first_reopen and first_cut and after.index(first_reopen) < after.index(first_cut)
            and has(first_reopen)):
        gaps.append("the child is not recovered by a reopen before any cut publishes it")
    if child_only_pack(rows) is None:
        gaps.append("no cut where the child alone reaches a pack")
    if not any(r["kind"] == "cut" and not has(r) for r in after):
        gaps.append("the child is never deleted")
    if not any(r["kind"] == "remove" for r in after):
        gaps.append("no pack file is removed after the fork")
    return gaps


def report_trace(name, ok, stuck, rows, stats, claim, failures, failure, module="StoreRetention"):
    print(f"  {'PASS' if ok else 'FAIL'}  {name} {claim}: {stats}", flush=True)
    if stuck:
        print(f"        no {module} action admits {row_name(rows, stuck)}", flush=True)
    if not ok:
        failures.append(failure)


def check_fork_retention(path, tmp, failures):
    print("== fork trace (TraceStoreRetention: heads and reach at each publication)", flush=True)
    ok, stuck, rows, stats = trace_tlc(path, "none", tmp)
    gaps = fork_shape(load_trace(path))
    report_trace(Path(path).name, ok and not gaps, stuck, rows, stats, "conforms", failures, "trace/fork")
    for gap in gaps:
        failures.append("trace/fork-shape")
        print(f"        vacuous trace: {gap}", flush=True)
    # The negative control: the cut where the child alone reaches P drops P
    # (delisted and its file removed) while the child still reaches it.
    raw = load_trace(path)
    hit = child_only_pack(raw)
    if hit is None:
        failures.append("trace/fork-dropped-pack")
        print("  FAIL  no cut where the child alone reaches a pack", flush=True)
        return
    i, p = hit
    cut = raw[i]
    raw[i] = dict(cut, listed=[q for q in cut["listed"] if q != p], files=[q for q in cut["files"] if q != p],
                  removed=sorted(cut["removed"] + [p]))
    raw.insert(i + 1, {"kind": "remove", "step": cut["step"], "generation": cut["generation"], "pack": p})
    _, stuck, rows, stats = trace_tlc(Path(tmp) / "fork-dropped-pack.ndjson", "none", tmp, raw,
                                      reject=(i + 1,))
    ok = stuck == i + 1
    report_trace("fork trace with the child's only pack dropped", ok, stuck, rows, stats,
                 f"refused at row {i + 1}", failures, "trace/fork-dropped-pack")


def check_fork_journal(path, tmp, failures):
    print("== fork trace (TraceStoreForkJournal: the fork's journal durability)", flush=True)
    ok, _, rows, stats = trace_tlc(path, "none", tmp, module="TraceStoreForkJournal")
    # TLC's depth names no row here (unobserved steps), so no row is blamed.
    report_trace(Path(path).name, ok, None, rows, stats, "conforms", failures, "trace/fork-journal",
                 "StoreForkJournal")
    # The negative control: the first reopen after the acknowledged fork does not
    # show the child.
    raw = load_trace(path)
    fork = next((k for k, r in enumerate(raw) if r["kind"] == "fork"), None)
    i = next((k for k in range(fork + 1, len(raw)) if raw[k]["kind"] == "reopen"), None) if fork is not None else None
    if i is None:
        failures.append("trace/fork-journal-lost")
        print("  FAIL  no reopen after the fork row", flush=True)
        return
    child = raw[fork]["head"]["name"]
    raw[i] = dict(raw[i], heads=[h for h in raw[i]["heads"] if h["name"] != child])
    _, stuck, rows, stats = trace_tlc(Path(tmp) / "fork-lost-at-reopen.ndjson", "none", tmp, raw,
                                      module="TraceStoreForkJournal", refuse_row=i + 1)
    report_trace("fork trace with the acked child missing at reopen", stuck == i + 1, stuck, rows, stats,
                 f"refused at row {i + 1}", failures, "trace/fork-journal-lost", "StoreForkJournal")


def trace_text(out):
    lines = out.splitlines()
    start = next((i for i, l in enumerate(lines) if "is violated" in l), None)
    if start is None:
        return out
    end = next((i for i in range(start, len(lines)) if re.match(r"[\d,]+ states generated", lines[i])), len(lines))
    return "\n".join(lines[start:end]) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--save-traces", action="store_true", help="write known-hole counterexamples to traces/")
    ap.add_argument("--deep", action="store_true",
                    help="also run the deep baselines (alone: --module StoreRetention-deep, StoreStreamPark-deep)")
    ap.add_argument("--skip-python", action="store_true", help="skip the §3.9 Python models")
    source = ap.add_mutually_exclusive_group()
    source.add_argument("--trace", help="archived NDJSON to replay for the selected trace module")
    source.add_argument("--trace-from-tests", metavar="JSON", help="fresh hirsel test --json report for the trace law")
    ap.add_argument("--trace-only", action="store_true", help="only trace checks (default module StoreRetention)")
    checks = Checks.from_args(ap)
    args = ap.parse_args()
    checks.configure(args)
    failures = []
    started = time.monotonic()

    if (args.trace is not None or args.trace_from_tests is not None) and args.module not in (
            None, "StoreRetention", "StoreForkJournal", "StoreCatchUp"):
        ap.error("trace input requires StoreRetention, StoreForkJournal or StoreCatchUp")
    if args.trace_only and not args.module:
        checks.module = "StoreRetention"
    with tempfile.TemporaryDirectory(prefix="tlc-store-") as tmp:
        selected_traces(args, checks, tmp, failures)
        if args.trace_only:
            return checks.finish(failures, started)

        print("== baselines (every invariant holds)", flush=True)
        for name, module, rules, bounds, deep in BASELINES:
            # The deep baselines are their own cells, <module>-deep (tier N only); a whole run
            # takes them with --deep.
            cell = f"{module}-deep" if deep else f"{module}-{OWN_CELL[name]}" if name in OWN_CELL else module
            if deep and checks.module is None and not checks.listing and not args.deep:
                print(f"  skip  {name} (--deep)", flush=True)
                continue
            if not checks.want(cell, f"baseline/{name}"):
                continue
            ok, stats, out = tlc(module, rules, "none", bounds, INVARIANTS[module], tmp,
                                 properties=PROPERTIES.get(module, ()))
            print(f"  {'PASS' if ok else 'FAIL'}  {name}: {stats}", flush=True)
            if not ok:
                failures.append(name)
                print(trace_text(out), file=sys.stderr)

        print("== known holes (each rule as named must fail)", flush=True)
        for name, module, rules, bounds, inv in HOLES:
            if not checks.want(module, f"hole/{name}"):
                continue
            hit, stats, out = tlc(module, rules, "none", bounds, [inv], tmp, expect=Expect(violation=inv))
            print(f"  {'PASS' if hit else 'FAIL'}  {name}: {inv} {'violated' if hit else 'NOT violated'}; {stats}", flush=True)
            if not hit:
                failures.append(name)
            elif args.save_traces:
                (HERE / "traces" / f"{name}.txt").write_text(
                    f"# {module} Rules={rules} bounds={bounds}: {inv}\n" + trace_text(out))

        print("== mutants (each caught by its invariant)", flush=True)
        seeded = caught = 0
        for raw in (HERE / "mutants.txt").read_text().splitlines():
            if not raw.strip() or raw.startswith("#"):
                continue
            module, rules, mutant, bounds, inv = raw.split()[:5]
            rules = None if rules == "-" else rules
            if not checks.want(module, f"mutant/{mutant}"):
                continue
            seeded += 1
            hit, stats, _ = tlc(module, rules, mutant, bounds, [inv], tmp, expect=Expect(violation=inv))
            caught += hit
            print(f"  {'CAUGHT' if hit else 'SURVIVED'}  {module}/{mutant} by {inv}; {stats}", flush=True)
            if not hit:
                failures.append(f"{module}/{mutant}")
        print(f"  {caught}/{seeded} mutants caught", flush=True)

        print("== reachability witnesses", flush=True)
        for inv, bounds in COVERS:
            module = COVER_MODULE.get(bounds, "StoreRetention")
            if not checks.want(module, f"cover/{inv}"):
                continue
            rules = None if bounds in UNRULED else COVER_RULES.get(bounds, "v2164")
            hit, stats, _ = tlc(module, rules, "none", bounds, [inv], tmp, track=True,
                                expect=Expect(violation=inv, witness=True))
            print(f"  {'REACHED' if hit else 'UNREACHED'}  {inv}; {stats}", flush=True)
            if not hit:
                failures.append(f"cover/{inv}")

        for inv, action in CATCHUP_ACTIONS.items():
            if not checks.want("StoreCatchUp", f"disable/{action}"):
                continue
            closed, stats, out = tlc("StoreCatchUp", "v2161", "none", "catchup", [inv], tmp,
                                     track=True, extra={"Disabled": f'"{action}"'})
            print(f"  {'UNREACHED' if closed else 'FAIL'}  {inv} without {action}; {stats}", flush=True)
            if not closed:
                failures.append(f"disable/{action}")
                print(trace_text(out), file=sys.stderr)

    if not args.skip_python:
        print("== STORE-SPEC §3.9 Python models", flush=True)
        for f in PYTHON_MODELS:
            if not checks.want("python", f"python/{f}"):
                continue
            t0 = time.monotonic()
            res = subprocess.run([sys.executable, "-I", f], cwd=HERE / "python", capture_output=True, text=True)
            secs = time.monotonic() - t0
            tail = (res.stdout.strip().splitlines() or [""])[0]
            print(f"  {'PASS' if res.returncode == 0 else 'FAIL'}  {f} ({secs:.1f}s): {tail[:100]}", flush=True)
            if res.returncode != 0:
                failures.append(f)
                print(res.stdout[-4000:] + res.stderr[-4000:], file=sys.stderr)

    return checks.finish(failures, started)


if __name__ == "__main__":
    sys.exit(main())
