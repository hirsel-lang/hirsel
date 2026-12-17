"""Validate i9 pair receipts and maintain the nightly admission inventory."""

from datetime import date, datetime, timedelta
from hashlib import sha256
import math
import os
from pathlib import Path
import re
from statistics import median
from tempfile import NamedTemporaryFile

from lib.atomic import atomic_write_bytes, atomic_write_json, sync_dir
from perf_board import output, wire


PAIR_SCHEMA = "hirsel.perf-i9-pair/2"
RATIO, COUNT, INSTRUCTIONS = "ratio", "count", "instructions"
INSTRUCTION_PERCENT = 2
# A measured night compares pairs. A no-work night legitimately compares nothing: HEAD's kits have BASE's content
# (the same commit, or kit trees identical byte for byte), HEAD becomes the new BASE, no admitted row fits this environment, or the box had no capacity before the last start. A failed
# night had work it could not compare: the scheduler sees it as a failed run.
MEASURED = ("complete",)
NO_WORK = ("rebased", "unchanged", "stale-admission", "deferred-capacity")
FAILED = ("producer-failed", "invalid-input", "timeout", "infrastructure")
OUTCOMES = MEASURED + NO_WORK + FAILED
# The nights whose head becomes the next night's base.
ANCHORS = ("complete", "rebased")
PAIR_COUNT = 5
# Diagnostic only, never a gate: a metric over its bound in this many of the five pairs.
PARTIAL_SUPPORT = PAIR_COUNT - 1
# Diagnostic only: the longest run of comparable nights whose readings are summed for drift.
DRIFT_NIGHTS = 14
COVERAGE = ("admitted", "measured", "stale", "failed", "retired", "uncovered")
QUALIFY_COUNT = 3
LEASE_SECONDS = 20 * 60
# A box preflight digests every file of both arms' kits; it runs before any lease starts.
PREFLIGHT_SECONDS = 600

CROSS_PLACE_ROWS = {
    "cross-place/read-only": "Cross-Place read-only call",
    "cross-place/recovered-write": "Cross-Place recovered write",
}
CROSS_PLACE_ARMS = ("tier0", "tier1", "public")
# Core & stdlib rows time a Hirsel arm and a SOTA Rust arm in one sample: `wall` is their ratio.
CORE_STD = "core-std/"
KITS = ("awfy", "langarena", "frames", "cross-place", "core-std")


class IncompatibleMethod(ValueError):
    """An authenticated kit cannot supply rows under the current measurement method."""


def kit_inventory(pins, *, parent=False):
    """Only an older AB parent can predate the two added families. HEAD always supplies the full inventory."""
    added = {"cross-place", "core-std"} if parent else set()
    wire.object_fields(pins, set(KITS) - added, added)
    return [name for name in KITS if name in pins]


def i9_host():
    host = os.environ.get("HIRSEL_I9_HOST", "")
    wire.require(re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", host) is not None,
                 "HIRSEL_I9_HOST must name the reserved i9 host by its short hostname")
    return host


def row_metrics(row):
    """The metrics a row's sample carries, with how each is compared."""
    if row in CROSS_PLACE_ROWS:
        names = ["p50_ns", "p99_ns"]
        if row == "cross-place/recovered-write":
            names += ["caller_started_p50_ns", "callee_wire_p50_ns", "caller_fold_p50_ns",
                      "transport_p50_ns", "durable_path_p50_ns"]
        return {f"{arm}_{name}": RATIO for arm in CROSS_PLACE_ARMS for name in names}
    if row.startswith(CORE_STD):
        return {"wall": RATIO, "hirsel_ns": RATIO, "sota_ns": RATIO}
    if row.startswith("frames/"):
        if row.endswith("/over_budget"):
            return {"over": COUNT, "missed_arrivals": COUNT}
        return {"work_ns": RATIO, "arrival_ns": RATIO}
    return {"wall": RATIO, "cycles": RATIO, "peak_rss": RATIO, "instructions": INSTRUCTIONS}


def gate_bound(kind, name, rules):
    """A metric's bound in reading units: a log ratio, or a count difference."""
    if kind == RATIO:
        return math.log1p(max(rules["bound"], 2 * rules["spreads"][name]))
    return math.log1p(INSTRUCTION_PERCENT / 100) if kind == INSTRUCTIONS else 0


# Each comparator returns every pair's reading, whether that pair is over the bound, and the bound.
def compare_ratio(trials, name, rules):
    values = [math.log(b[name]) - math.log(a[name]) for a, b in trials]
    bound = gate_bound(RATIO, name, rules)
    return values, [value > bound for value in values], bound


def compare_count(trials, name, rules):
    values = [b[name] - a[name] for a, b in trials]
    return values, [value > 0 for value in values], gate_bound(COUNT, name, rules)


def compare_instructions(trials, name, rules):
    values = [math.log(b[name]) - math.log(a[name]) for a, b in trials]
    over = [100 * b[name] > (100 + INSTRUCTION_PERCENT) * a[name] for a, b in trials]
    return values, over, gate_bound(INSTRUCTIONS, name, rules)


COMPARATORS = {RATIO: compare_ratio, COUNT: compare_count, INSTRUCTIONS: compare_instructions}


def verify_metric_contract(row, metrics):
    kinds = row_metrics(row)
    unhooked = metrics.keys() - kinds.keys() | {name for name, kind in kinds.items() if kind not in COMPARATORS}
    missing = kinds.keys() - metrics.keys()
    wire.require(not (unhooked or missing),
                 f"{row}: metrics without comparators {sorted(unhooked)}; metrics without producer output {sorted(missing)}")
    return kinds


def relative_error(before, after):
    return abs(after - before) / min(before, after)


def pair_receipt(path):
    data = path.read_bytes()
    return pair_document(data) | {"raw": data}


def pair_document(raw):
    receipt = wire.decode(raw)
    wire.object_fields(receipt, {"schema", "lease", "base", "head", "mode", "host", "boot", "environment",
                                 "started_at", "restored_at", "order", "released", "arms"})
    wire.require(receipt["schema"] == PAIR_SCHEMA and receipt["host"] == i9_host()
                 and receipt["released"] is True, "pair requires a restored lease on the configured i9 host")
    wire.uuid(receipt["lease"], "pair lease")
    wire.uuid(receipt["boot"], "host boot")
    wire.digest(receipt["environment"], "measurement environment")
    start = datetime.fromisoformat(wire.utc(receipt["started_at"]))
    end = datetime.fromisoformat(wire.utc(receipt["restored_at"]))
    wire.require(0 < (end - start).total_seconds() <= LEASE_SECONDS, "pair exceeds the 20-minute lease")
    for name in ("base", "head"):
        wire.digest(receipt[name], "measurement revision", (40,))
    is_control = receipt["mode"] == "aa"
    wire.require(receipt["mode"] in ("aa", "ab") and (receipt["base"] == receipt["head"]) == is_control,
                 "control arms must use the same commit")
    wire.require(receipt["order"] in (["base", "head"], ["head", "base"]), "invalid pair order")
    wire.object_fields(receipt["arms"], {"base", "head"})
    for name, arm in receipt["arms"].items():
        wire.object_fields(arm, {"kit_sha256", "release_platform", "samples"})
        wire.digest(arm["kit_sha256"], "kit")
        wire.require(arm["release_platform"] == "//tools/buck2:release", "timed arm must use release inputs")
        wire.require(isinstance(arm["samples"], dict) and bool(arm["samples"]), "timed arm has no workload results")
        for row, sample in arm["samples"].items():
            wire.identifier(row)
            wire.object_fields(sample, {"contract", "outcome"}, {"metrics", "reason"})
            wire.digest(sample["contract"], "physical workload contract")
            wire.require(sample["outcome"] in ("ok", "invalid-oracle", "counter-unavailable", "timeout")
                         or (not is_control and sample["outcome"] == "incomparable"), "invalid workload outcome")
            if sample["outcome"] != "ok":
                wire.require("metrics" not in sample, "unqualified workload supplied measurements")
                wire.text(sample["reason"], "workload failure")
                continue
            wire.require(isinstance(sample["metrics"], dict), "invalid physical measurements")
            kinds = verify_metric_contract(row, sample["metrics"])
            for metric, value in sample["metrics"].items():
                if kinds[metric] == COUNT:
                    wire.require(type(value) is int and value >= 0, "invalid counted measurement")
                    continue
                wire.require(type(value) in (float, int) and math.isfinite(value) and value > 0
                             and (metric == "wall" or type(value) is int), "invalid physical measurement")
            if row in CROSS_PLACE_ROWS:
                metrics = sample["metrics"]
                for arm in CROSS_PLACE_ARMS:
                    p50 = metrics[f"{arm}_p50_ns"]
                    wire.require(metrics[f"{arm}_p99_ns"] >= p50, "cross-Place p99 is below p50")
                    if row == "cross-place/recovered-write":
                        transport = metrics[f"{arm}_transport_p50_ns"]
                        durable = metrics[f"{arm}_durable_path_p50_ns"]
                        wire.require(transport + durable == p50, "cross-Place latency split does not match p50")
    if is_control:
        wire.require(len({arm["kit_sha256"] for arm in receipt["arms"].values()}) == 1,
                     "control arms must use the same exact kit")
    return receipt | {"receipt_sha256": sha256(raw).hexdigest()}


def seal_pair(acquisition_path, restoration_path, destination):
    """Seals one window's receipt from its acquisition and restoration receipts, never over an existing one."""
    acquisition = wire.decode(acquisition_path.read_bytes())
    restoration = wire.decode(restoration_path.read_bytes())
    wire.object_fields(restoration, {"lease", "restored_at", "host", "released", "worker_id"})
    wire.require(restoration["lease"] == acquisition["lease"] and restoration["host"] == acquisition["host"],
                 "restoration belongs to a different lease")
    wire.text(restoration["worker_id"], "restored worker registration")
    wire.require(restoration["released"] is True, "executor restoration is incomplete")
    if destination.exists():
        raise ValueError("pair receipt already exists")
    raw = wire.canonical(acquisition | {key: restoration[key] for key in ("restored_at", "released")})
    pair_document(raw)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=destination.parent) as staged:
        staged.write(raw)
        staged.flush()
        os.fsync(staged.fileno())
        os.link(staged.name, destination)
        sync_dir(destination.parent)


def windows(files, count, mode):
    pairs = sorted((pair_receipt(path) for path in files), key=lambda pair: wire.utc(pair["started_at"]))
    wire.require(len(pairs) == count and len({pair["lease"] for pair in pairs}) == count
                 and len({pair["receipt_sha256"] for pair in pairs}) == count
                 and all(pair["mode"] == mode for pair in pairs), "missing or repeated independent pair")
    identity = ("host", "environment", "boot", "base", "head")
    wire.require(len({tuple(pair[k] for k in identity) for pair in pairs}) == 1,
                 "physical windows span incompatible revisions or host epochs")
    wire.require(all(wire.utc(a["restored_at"]) <= wire.utc(b["started_at"]) for a, b in zip(pairs, pairs[1:])),
                 "physical windows overlap")
    pins = {tuple(pair["arms"][arm]["kit_sha256"] for arm in ("base", "head")) for pair in pairs}
    wire.require(len(pins) == 1, "an arm changed release inputs between windows")
    if mode == "ab":
        orders = sum(pair["order"][0] == "base" for pair in pairs)
        wire.require(orders in (2, 3) and all(a["order"] != b["order"] for a, b in zip(pairs, pairs[1:])),
                     "nightly pairs must alternate AB and BA")
    return pairs


def paired_samples(windows, row, contract):
    for pair in windows:
        before = pair["arms"]["base"]["samples"].get(row)
        after = pair["arms"]["head"]["samples"].get(row)
        if any(value is None or value["outcome"] != "ok" or value["contract"] != contract
               for value in (before, after)):
            return None
    return [(pair["arms"]["base"]["samples"][row]["metrics"], pair["arms"]["head"]["samples"][row]["metrics"])
            for pair in windows]


def read_json(path, default):
    try:
        return wire.decode(path.read_bytes())
    except FileNotFoundError:
        return default


def retain_pairs(root, pairs):
    for pair in pairs:
        path = root / "pairs" / (pair["receipt_sha256"] + ".json")
        if path.exists():
            wire.require(path.read_bytes() == pair["raw"], "historical pair receipt changed")
        else:
            atomic_write_bytes(path, pair["raw"])


def anchor(root):
    """The latest night record whose head is the next night's base, or None."""
    for path in sorted((root / "nights").glob("*.json"), reverse=True):
        record = read_json(path, {})
        if record["outcome"] in ANCHORS:
            return record
    return None


def control_spreads(pairs, row):
    """The contract of `row` in A/A windows and each metric's worst control spread.

    A ratio metric's spread is its largest relative error between the arms; a count metric's is
    the largest count in any control sample, because its healthy value is zero."""
    sample = pairs[0]["arms"]["base"]["samples"].get(row)
    contract = sample["contract"] if sample else None
    trials = paired_samples(pairs, row, contract)
    wire.require(trials is not None, "control did not produce the same qualified row in all windows")
    return contract, {name: max(max(a[name], b[name]) if kind == COUNT else relative_error(a[name], b[name])
                                for a, b in trials)
                      for name, kind in row_metrics(row).items()}


def admit(state, row, bounds, files):
    """Admit `row` from three A/A windows: a ratio row at the smallest of `bounds` its spread fits,
    a count row when every control sample counted zero."""
    row = wire.identifier(row)
    counted = COUNT in row_metrics(row).values()
    if counted:
        wire.require(not bounds, "a count row is admitted at all-zero controls and takes no noise bound")
    else:
        wire.require(bool(bounds) and all(type(bound) in (float, int) and math.isfinite(bound) and 0 < bound < 1
                                          for bound in bounds), "invalid admission noise bound")
    pairs = windows(files, QUALIFY_COUNT, "aa")
    contract, spreads = control_spreads(pairs, row)
    if "instructions" in spreads:
        wire.require(2 * spreads["instructions"] <= INSTRUCTION_PERCENT / 100,
                     f"retired instructions exceed the admission noise bound: {spreads['instructions']}")
    if counted:
        wire.require(not any(spreads.values()), f"count row has a nonzero control: {spreads}")
        bound = 0
    else:
        worst = max(spreads.values())
        bound = min((bound for bound in bounds if worst <= bound), default=None)
        wire.require(bound is not None, f"row exceeds its admission noise bound: {spreads}")
    with output.renderer_lock(state):
        root = state / "nightly"
        path = root / "admission.json"
        admitted = read_json(path, {})
        prior = admitted.get(row)
        if prior:
            history = sorted((root / "nights").glob("*.json"))
            previous = read_json(history[-1], {}) if history else {}
            failed_at = previous.get("failures", {}).get(row, {}).get("latest_at")
            cutoff = max(wire.utc(prior["generation"]), wire.utc(failed_at) if failed_at else "")
            wire.require(wire.utc(pairs[0]["started_at"]) >= cutoff,
                         "requalification needs three new A/A windows after the prior admission and failure")
        retain_pairs(root, pairs)
        admitted[row] = {"contract": contract, "environment": pairs[0]["environment"], "spreads": spreads,
                         "bound": bound, "controls": [pair["receipt_sha256"] for pair in pairs],
                         "generation": pairs[-1]["restored_at"]}
        atomic_write_json(path, admitted)
    return admitted[row]


def eligibility(root, previous):
    policy = read_json(root / "admission.json", {})
    failures = dict(previous.get("failures", {}))
    for row, rules in policy.items():
        if row in failures and failures[row]["generation"] != rules["generation"]:
            del failures[row]
    eligible = {row: rules for row, rules in policy.items() if failures.get(row, {}).get("count", 0) < 3}
    return eligible, failures


def family(row):
    return row.split("/", 1)[0]


def _coverage(eligible, measurement=None):
    """Rows by family: admitted at the start of the night, and on a complete night how each one ended,
    plus the produced rows no admission covers. A night that measured nothing knows nothing uncovered."""
    coverage = {}
    for row in eligible:
        entry = coverage.setdefault(family(row), dict.fromkeys(COVERAGE, 0))
        entry["admitted"] += 1
    if measurement is None:
        for entry in coverage.values():
            entry["uncovered"] = None
        return coverage
    for field in ("measured", "stale", "failed", "retired", "uncovered"):
        for row in measurement[field]:
            coverage.setdefault(family(row), dict.fromkeys(COVERAGE, 0))[field] += 1
    return coverage


def _measure(pairs, eligible, failed, expected_rows=()):
    """Classify every eligible row of a complete night; updates `failed` in place.

    A suspect is over its bound in all five pairs. A metric over its bound in four of them is partial agreement:
    diagnostic evidence beside the suspects, never one of them."""
    environment = pairs[0]["environment"]
    samples = {}
    for pair in pairs:
        for arm in ("base", "head"):
            for row, sample in pair["arms"][arm]["samples"].items():
                samples.setdefault(row, []).append(sample)
    readings, compared, suspects, partial = {}, {}, [], []
    evicted, stale, struck = [], [], []
    inventory = eligible.keys() | samples.keys() | set(expected_rows)
    missing = {row for row in inventory if len(samples.get(row, ())) != 2 * len(pairs)}
    incomparable = {}
    for row, results in samples.items():
        if any(s["outcome"] == "incomparable" for s in results):
            wire.require(all(s == results[0] for s in results), f"{row}: inconsistent incomparable results")
            if row not in missing:
                incomparable[row] = results[0]["reason"]
    for row, rules in eligible.items():
        # Missing inputs are a producer error. Only complete trials can change a workload's strike history.
        if row in missing:
            continue
        if (row in incomparable or rules["environment"] != environment
                or any(s["contract"] != rules["contract"] for s in samples[row])):
            # A changed method is not a failing workload: it waits for qualify, without a strike.
            stale.append(row)
            continue
        trials = paired_samples(pairs, row, rules["contract"])
        if trials is None:
            struck.append(row)
            streak = failed.get(row, {}).get("count", 0) + 1
            failed[row] = {"count": streak, "generation": rules["generation"], "latest_at": pairs[-1]["restored_at"]}
            if streak == 3:
                evicted.append(row)
            continue
        failed.pop(row, None)
        readings[row] = {}
        compared[row] = {"contract": rules["contract"], "generation": rules["generation"]}
        for name, kind in row_metrics(row).items():
            values, over, bound = COMPARATORS[kind](trials, name, rules)
            readings[row][name] = median(values)
            evidence = {"metric": f"{row}/{name}", "kind": kind, "reading": readings[row][name],
                        "support": sum(over), "pairs": len(over), "bound": bound, "spread": rules["spreads"][name]}
            if all(over):
                suspects.append(evidence)
            elif sum(over) >= PARTIAL_SUPPORT:
                partial.append(evidence)
    # A frame over budget in every window outranks a ratio drift of any size. Every suspect is kept.
    rank = lambda item: (item["kind"] != COUNT, -item["reading"], item["metric"])  # noqa: E731
    return {"readings": readings, "compared": compared, "suspects": sorted(suspects, key=rank),
            "partial": sorted(partial, key=rank), "evicted": evicted, "stale": stale, "retired": [], "missing": sorted(missing),
            "incomparable": incomparable, "failed": struck + sorted(missing), "measured": list(readings),
            "uncovered": sorted(samples.keys() - eligible.keys() - missing)}


def _comparable_run(history, tonight):
    """Tonight and the nights before it that compare like it: each complete, on the calendar day before the
    next, with its head as the next night's base, on the same host and environment. A rebase, an incomplete
    night, a missing day or a host change ends the run."""
    run = [tonight]
    for path in reversed(history[-(DRIFT_NIGHTS - 1):]):
        prior, newer = read_json(path, {}), run[-1]
        day = date.fromisoformat(newer["night"]) - timedelta(days=1)
        if (prior.get("outcome") != "complete" or prior.get("night") != day.isoformat()
                or prior.get("head") != newer["base"]
                or (prior.get("host"), prior.get("environment")) != (newer["host"], newer["environment"])):
            break
        run.append(prior)
    return run


def _drift(history, tonight, eligible, flagged):
    """Cumulative deterioration of each measured ratio or instruction metric over the comparable run in which
    the row kept its contract and admission and was measured every night. Diagnostic only, never a gate.

    Night readings are log ratios, so they add. The threshold is the larger of the metric's gate bound and the
    A/A noise of that many independent nights, sqrt(n) times one night's control spread."""
    run = _comparable_run(history, tonight)
    drift = []
    for row, identity in tonight["compared"].items():
        nights = []
        for record in run:
            if record.get("compared", {}).get(row) != identity:
                break
            nights.append(record)
        if len(nights) < 2:
            continue
        rules = eligible[row]
        for name, kind in row_metrics(row).items():
            if kind == COUNT or f"{row}/{name}" in flagged:
                continue
            values = [record["readings"][row][name] for record in nights]
            bound = gate_bound(kind, name, rules)
            noise = math.sqrt(len(values)) * math.log1p(2 * rules["spreads"][name])
            if sum(values) > max(bound, noise):
                drift.append({"metric": f"{row}/{name}", "kind": kind, "reading": sum(values),
                              "nights": len(values), "rising": sum(value > 0 for value in values),
                              "since": nights[-1]["night"], "base": nights[-1]["base"], "bound": bound,
                              "noise": noise, "spread": rules["spreads"][name]})
    return sorted(drift, key=lambda item: (-item["reading"], item["metric"]))


def _frames_over(pairs):
    return {arm: sum(sample["metrics"]["over"] for pair in pairs
                     for row, sample in pair["arms"][arm]["samples"].items()
                     if row.startswith("frames/") and row.endswith("/over_budget") and sample["outcome"] == "ok")
            for arm in ("base", "head")}


def _cross_place(pairs, readings):
    """Report head latency in ns, as the median of the five qualified windows."""
    return {row: {metric: median(pair["arms"]["head"]["samples"][row]["metrics"][metric] for pair in pairs)
                  for metric in row_metrics(row)}
            for row in CROSS_PLACE_ROWS if row in readings}


def _core_std(pairs, readings):
    """Report the head arm's Hirsel/SOTA ratio and both walls, as the median of the qualified windows."""
    return {row: {metric: median(pair["arms"]["head"]["samples"][row]["metrics"][metric] for pair in pairs)
                  for metric in row_metrics(row)}
            for row in sorted(readings) if row.startswith(CORE_STD)}


def summarize(state, night, base, head, outcome, files, *, reason=None, waits=(), kits=None, expected_rows=()):
    """Record one night. `base` is the head of the last complete or rebased night, None before the first."""
    day = date.fromisoformat(night)
    wire.require(night == day.isoformat(), "night must be a UTC calendar date")
    wire.require(outcome in OUTCOMES, "invalid nightly outcome")
    wire.digest(head, "head", (40,))
    if base is not None:
        wire.digest(base, "base", (40,))
    wire.require(base != head or outcome == "unchanged",
                 "a nightly comparison requires distinct revisions, and only an unchanged night has none")
    wire.require(base is not None or outcome not in ("complete", "unchanged"), "a measured night requires a base")
    wire.require(reason is None or bool(wire.text(reason, "night reason")), "invalid night reason")
    wire.require(isinstance(waits, (list, tuple)) and all(isinstance(wait, dict) for wait in waits)
                 and (kits is None or isinstance(kits, dict)), "invalid night waits or kits")
    pairs = windows(files, PAIR_COUNT, "ab") if outcome == "complete" else [pair_receipt(path) for path in files]
    wire.require(all((pair["base"], pair["head"]) == (base, head) and pair["started_at"][:10] == night
                     and pair["restored_at"][:10] == night for pair in pairs), "foreign nightly pair")
    wire.require(len({pair["lease"] for pair in pairs}) == len(pairs) <= PAIR_COUNT, "invalid nightly lease set")
    with output.renderer_lock(state):
        root = state / "nightly"
        archive = root / "nights"
        history = sorted(archive.glob("*.json"))
        destination = archive / f"{night}.json"
        evidence = [pair["receipt_sha256"] for pair in pairs]
        if destination.exists():
            prior = read_json(destination, {})
            recorded = prior.get("acquisition_outcome", prior["outcome"])
            wire.require((prior["base"], prior["head"], recorded, prior["pairs"]) ==
                         (base, head, outcome, evidence), "night already has a different result")
            if destination == history[-1]:
                atomic_write_json(root / "latest.json", prior)
            return prior
        wire.require(not history or destination > history[-1], "nightly results require chronological order")
        previous = read_json(history[-1], {}) if history else {}
        expected = anchor(root)
        wire.require(base == (expected["head"] if expected else None),
                     "a night's base is the head of the last complete or rebased night")
        eligible, failed = eligibility(root, previous)
        measurement = _measure(pairs, eligible, failed, expected_rows) if outcome == "complete" else None
        found = measurement or {"readings": {}, "compared": {}, "suspects": [], "partial": [], "evicted": [],
                                "stale": [], "retired": []}
        readings = found["readings"]
        acquisition = outcome
        missing = found.get("missing", [])
        if measurement and (missing or not readings):
            outcome = "producer-failed"
            reason = ("missing paired inputs: " + ", ".join(missing) if missing
                      else "zero admitted comparisons across all windows")
        week = archive / f"{(day - timedelta(days=7)).isoformat()}.json"
        old = read_json(week, {})
        result = {"night": night, "base": base, "head": head, "outcome": outcome, "reason": reason, "pairs": evidence,
                  "admitted": len(eligible), "missing": missing,
                  "measured": len(readings), "admitted_week_ago": old.get("admitted"), "failures": failed,
                  "evicted": found["evicted"], "stale": found["stale"], "retired": found["retired"],
                  "readings": readings, "compared": found["compared"], "suspects": found["suspects"],
                  "partial": found["partial"], "drift": [], "coverage": _coverage(eligible, measurement),
                  "waits": list(waits), "kits": kits}
        if acquisition != outcome:
            result["acquisition_outcome"] = acquisition
        if measurement:
            result |= {"host": pairs[0]["host"], "environment": pairs[0]["environment"]}
            flagged = {item["metric"] for item in found["suspects"] + found["partial"]}
            result["incomparable"] = found["incomparable"]
            result["drift"] = _drift(history, result, eligible, flagged)
            result["frames_over"] = _frames_over(pairs)
            result["cross_place"] = _cross_place(pairs, readings)
            result["core_std"] = _core_std(pairs, readings)
        retain_pairs(root, pairs)
        atomic_write_json(destination, result)
        atomic_write_json(root / "latest.json", result)
        return result
