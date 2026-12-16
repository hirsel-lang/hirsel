"""Private pre-dispatch snapshot and post-night differential replay."""

from datetime import date, datetime
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory

from lib.atomic import atomic_write_json
from perf_board import incremental as keys, nightly, planner, render, shadow_evidence as evidence, wire


def differences(full, candidate, path=()):
    if isinstance(full, dict) and isinstance(candidate, dict):
        for name in sorted(full.keys() | candidate.keys()):
            if name in full and name in candidate:
                yield from differences(full[name], candidate[name], (*path, name))
            else:
                yield {"path": [*path, name], **({"full": full[name]} if name in full else {"candidate": candidate[name]})}
    elif isinstance(full, list) and isinstance(candidate, list):
        for i in range(max(len(full), len(candidate))):
            if i < min(len(full), len(candidate)):
                yield from differences(full[i], candidate[i], (*path, i))
            else:
                yield {"path": [*path, i], **({"full": full[i]} if i < len(full) else {"candidate": candidate[i]})}
    elif type(full) is not type(candidate) or full != candidate:
        yield {"path": list(path), "full": full, "candidate": candidate}


def seed(state, destination, snapshot):
    root = destination / "nightly"
    atomic_write_json(destination / "deployment.json", snapshot["deployment"])
    atomic_write_json(root / "admission.json", snapshot["policy"])
    for record in [*snapshot["slots"].values(), snapshot["latest"], snapshot["anchor"]]:
        if record:
            day = datetime.fromisoformat(record["night"]).date().isoformat()
            atomic_write_json(root / "nights" / (day + ".json"), record)
    atomic_write_json(root / "latest.json", snapshot["latest"])
    for source in [state / "nightly/flows.json", *sorted((state / "flows").glob("*.json"))]:
        if source.is_file():
            target = destination / source.relative_to(state)
            target.parent.mkdir(exist_ok=True)
            shutil.copyfile(source, target)


def view(state, record, now):
    root = state / "nightly"
    policy = nightly.read_json(root / "admission.json", {})
    eligible, _ = nightly.eligibility(root, record)
    last, restored = render.last_valid(state)
    return {"record": record, "policy": policy, "eligible": eligible, "next_base": nightly.anchor(root)["head"],
            "unmeasured": sorted(policy.keys() - record["readings"].keys()),
            "freshness": {"head": last["head"], **keys.age({"measured_at": restored}, now)},
            "status": int(record["outcome"] in nightly.FAILED), "render": render.nightly(state, now)}


def full_replay(state, record, files, now):
    result = nightly.summarize(state, record["night"], record["base"], record["head"], "complete", files,
                               reason=record["reason"], waits=record["waits"], kits=record["kits"])
    return view(state, result, now)


def project(snapshot, rows, samples):
    """Only selected observations cross this boundary. A diagnostic has no nightly ledger transitions."""
    eligible = snapshot["eligible"]
    readings, compared, suspects, partial, totals = {}, {}, [], [], {}
    coverage = {nightly.family(row): dict.fromkeys(nightly.COVERAGE, 0) for row in [*eligible, *rows]}
    for row in eligible:
        coverage[nightly.family(row)]["admitted"] += 1
    for row in rows:
        counts = coverage[nightly.family(row)]
        trials = samples[row]
        if row.startswith("frames/") and row.endswith("/over_budget"):
            for index, arm in enumerate(("base", "head")):
                totals[arm] = totals.get(arm, 0) + sum(pair[index]["metrics"]["over"] for pair in trials
                                                      if pair[index] and pair[index]["outcome"] == "ok")
        if row not in eligible:
            counts["uncovered"] += 1
            continue
        rule = eligible[row]
        if any(not value or value["outcome"] != "ok" or value["contract"] != rule["contract"]
               for trial in trials for value in trial):
            counts["failed"] += 1
            continue
        counts["measured"] += 1
        metrics = [(a["metrics"], b["metrics"]) for a, b in trials]
        readings[row] = {}
        compared[row] = {key: rule[key] for key in ("contract", "generation")}
        for name, kind in nightly.row_metrics(row).items():
            values, over, bound = nightly.COMPARATORS[kind](metrics, name, rule)
            readings[row][name] = median(values)
            if sum(over) >= nightly.PARTIAL_SUPPORT:
                (suspects if all(over) else partial).append({
                    "metric": f"{row}/{name}", "kind": kind, "reading": median(values), "support": sum(over),
                    "pairs": len(over), "bound": bound, "spread": rule["spreads"][name]})

    def rank(item):
        return item["kind"] != nightly.COUNT, -item["reading"], item["metric"]

    def table(prefix):
        return {row: {metric: median(b["metrics"][metric] for _, b in samples[row]) for metric in readings[row]}
                for row in readings if row.startswith(prefix)}

    return {"outcome": "diagnostic", "readings": readings, "measured": len(readings), "compared": compared,
            "suspects": sorted(suspects, key=rank), "partial": sorted(partial, key=rank), "coverage": coverage,
            "frames_over": totals, "core_std": table("core-std/"), "cross_place": table("cross-place/"),
            "admitted": len(eligible), "failures": snapshot["failures"], "evicted": [], "retired": [], "drift": []}


def subset(state, frozen, pairs, now):
    snapshot = frozen["snapshot"]
    rows = frozen["rows"]
    observations = {row: [tuple(pair["arms"][arm]["samples"].get(row) for arm in ("base", "head"))
                          for pair in pairs] for row in rows}
    record = project(snapshot, rows, observations)
    origin = frozen["origin"]
    historical = {"head": origin["head"], "pairs": origin["pairs"], **keys.age(origin, now)}
    skipped = sorted(snapshot["eligible"].keys() - set(rows))
    return {"record": record, "policy": snapshot["policy"], "eligible": snapshot["eligible"],
            "unmeasured": sorted(snapshot["policy"].keys() - record["readings"].keys()),
            "next_base": origin["head"], "freshness": historical, "historical_rows": skipped,
            "status": None, "render": render.nightly(state, now)}


def compare(state, scratch, frozen, actual, pairs, now, problems=()):
    cases = list(problems)
    mask = frozen["proposed_mask"]
    snapshot = frozen.get("snapshot")
    skipped = sorted(snapshot["eligible"].keys() - set(frozen["rows"])) if snapshot and frozen["mode"] != "FULL" else []
    if not mask or not skipped:
        cases.append("empty selection" if not mask else "no skipped eligible row")
    if frozen["mode"] == "FULL":
        cases.append("FULL only")
    timeouts = [{"lease": pair["lease"], "arm": arm, "row": row, "skipped": row in skipped}
                for pair in pairs for arm, value in pair["arms"].items()
                for row, sample in value["samples"].items() if sample["outcome"] == "timeout"]
    if actual["outcome"] == "timeout":
        timeouts.append({"outcome": "timeout"})
    flags = [item["metric"] for field in ("suspects", "partial", "drift") for item in actual.get(field, [])
             if item["metric"].rsplit("/", 1)[0] in skipped]
    result = {"inconclusive_cases": cases, "projected_savings": {"rows": len(skipped), "eligible_rows": skipped},
              "hidden_regression_flags": flags, "timeout_control_flags": timeouts, "field_diffs": [],
              "reference_diffs": [], "selected_diffs": [], "recommendation": "FULL"}
    if actual["outcome"] != "complete" or not snapshot:
        cases.append("no complete comparison or pre-night snapshot")
        return result
    wire.require(len(pairs) == nightly.PAIR_COUNT and [p["receipt_sha256"] for p in pairs] == actual["pairs"],
                 "incomplete comparison")
    files = [state / "nightly/pairs" / (key + ".json") for key in actual["pairs"]]
    reference, candidate = scratch / "reference", scratch / "candidate"
    seed(state, reference, snapshot)
    shutil.copytree(reference, candidate)
    full = full_replay(reference, actual, files, now)
    observed = view(state, actual, now)
    result["reference_diffs"] = list(differences(observed, full))
    if result["reference_diffs"]:
        cases.append("authoritative replay mismatch")
    if frozen["mode"] == "FULL":
        projected = full_replay(candidate, actual, files, now)
    else:
        projected = subset(candidate, frozen, pairs, now)
        result["historical"] = {"rows": skipped, **projected["freshness"]}
        if projected["freshness"]["refresh_due"]:
            cases.append("expired at completion")
        for field in ("readings", "compared", "suspects", "partial"):
            values = full["record"][field]
            selected = ({k: v for k, v in values.items() if k in frozen["rows"]} if isinstance(values, dict)
                        else [v for v in values if v["metric"].rsplit("/", 1)[0] in frozen["rows"]])
            result["selected_diffs"].extend(differences(selected, projected["record"][field], (field,)))
    result["field_diffs"] = list(differences(observed, projected))
    return result


def check(label, problems, fn, *args):
    try:
        return fn(*args)
    except (ValueError, KeyError, TypeError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        problems.append(f"{label}: {error}")
        return None


def origin_inputs(root, snapshot, reservation, base, problems):
    record = snapshot["anchor"]
    wire.require(record and record["head"] == base and record["outcome"] == "complete", "no complete anchor")
    pairs = evidence.receipts(root, record["pairs"], "ab")
    archived = evidence.plans(root, record["night"], record["base"], base, reservation)
    host = evidence.epoch(root, record, archived, reservation, pairs)
    # A failed intervening night blocks skipping, but does not change the measured anchor.
    check("eligibility", problems, evidence.validate_origin, snapshot, pairs, dict(archived["contracts"]))
    origin = {"head": base, "pairs": record["pairs"], "policy": snapshot["policy"],
              "measured_at": pairs[-1]["restored_at"],
              "anchor_digest": keys.digest("anchor", [record, archived["pins"]["head"]]),
              "history_digest": keys.digest("history", [snapshot["slots"], snapshot["latest"]])}
    return host, origin, archived


def observation(directory, night):
    wire.require(date.fromisoformat(night).isoformat() == night, "invalid shadow night")
    path = directory / (night + ".json")
    wire.require(not path.is_symlink(), "redirected shadow observation")
    return path


def previous_inputs(state, record, archived, snapshot, host):
    path = observation(state / "nightly-shadow", record["night"])
    previous = evidence.read(path) if path.exists() else None
    wire.require(previous and previous["phase"] == "compared" and previous["schema"] == keys.SCHEMA
                 and previous["night"] == record["night"]
                 and previous["snapshot_digest"] == keys.digest("snapshot", previous["frozen"])
                 and previous["frozen"]["inputs"] == archived and previous["pairs"] == record["pairs"]
                 and previous["dispatch"] == previous["frozen"]["staged"]
                 and previous["frozen"]["head"] == record["head"] and previous["confirmed"] is True
                 and previous["frozen"]["snapshot"]["policy"] == snapshot["policy"], "missing anchor provenance")
    prior = previous["frozen"]["current"]
    wire.require(previous["host"] == host and prior["host"] == host, "incomparable anchor epoch")
    wire.object_fields(prior["external"], {"tools", "libraries", "generated"})
    confirm_runtime(state / "nightly/evidence" / record["night"] / "box", prior["external"])
    return prior


def runtime_digests(runtime):
    wire.object_fields(runtime, {"tools", "libraries"})
    result = {}
    for kind, entries in runtime.items():
        wire.require(isinstance(entries, dict) and entries, f"missing host {kind}")
        for path, content in entries.items():
            wire.require(Path(wire.text(path, kind)).is_absolute(), f"unresolved host {kind} path")
            wire.digest(content, path)
        result[kind] = keys.digest(kind, entries)
    return result


def attested_inputs(closure, pins, build):
    """The producer must enumerate required inputs independently of the available hashes.

    This is an offline evidence boundary. The live action log can verify provenance
    but cannot supply that inventory, even when every action ran remotely.
    """
    wire.require(closure is not None, "missing generated input and measurement tool/library attestations")
    wire.object_fields(closure, {"pins", "required", "artifacts", "host", "runtime"}, {"provenance"})
    wire.require(closure["pins"] == pins, "generated closure for different kits")
    host = wire.digest(closure["host"], "preflight host epoch")
    required, artifacts = closure["required"], closure["artifacts"]
    wire.object_fields(required, {"shared", *keys.KITS, "tools", "libraries"})
    runtime = runtime_digests(closure["runtime"])
    for kind in runtime:
        wire.object_fields(closure["runtime"][kind], required[kind])
    seen, groups = set(), {}
    for scope in ("shared", *keys.KITS):
        paths = required[scope]
        wire.require(isinstance(paths, list) and paths, f"missing generated inventory for {scope}")
        entries = {}
        for path in paths:
            wire.identifier(path)
            wire.require(path not in seen, f"ambiguous generated input {path}")
            seen.add(path)
            wire.require(path in artifacts, f"missing generated input {path}")
            entries[path] = wire.digest(artifacts[path], path)
        groups[scope] = keys.digest("generated", entries)
    wire.object_fields(artifacts, seen)
    # Only common dependencies enter the selector's global external key.
    external = {"generated": groups["shared"], **runtime}
    combined = {**build, **{name: keys.digest("family inputs", [build[name], groups[name]]) for name in keys.KITS}}
    return combined, host, external


def freeze(state, request, now, scratch, *, closure=None):
    night, base, head, staged = (request[key] for key in ("night", "base", "head", "staged"))
    root = state / "nightly"
    problems = []
    snapshot = check("ledger", problems, evidence.ledger, state, night)
    inputs = prior = current = origin = None
    bundles = request["expected"][0]["kits"]
    if snapshot:
        reservation = snapshot["deployment"]["placements"]["kiln-language"]["reservation"]
        inputs = check("plans", problems, evidence.plans, root, night, base, head, reservation, request["expected"])
        if inputs:
            for arm, commit in (("base", base), ("head", head)):
                check(arm, problems, evidence.verify_build, root, inputs["pins"][arm], commit)
            ladders = check("controls", problems, evidence.controls, root, snapshot["policy"], scratch)
            build = check("producer sources", problems, evidence.sources, head)
            dispatch = build if head == staged else check("staged sources", problems, evidence.sources, staged)
            attested = build and check("closure", problems, attested_inputs, closure, inputs["pins"]["head"], build[0])
            if attested and dispatch and not problems:
                combined, host, external = attested
                current = check("keys", problems, keys.inputs, inputs["pins"]["head"], combined, dispatch[1],
                                dict(inputs["contracts"]), snapshot["policy"], snapshot["failures"],
                                host, external, ladders)
            # A first complete run may seed its own verified epoch, even without a comparable prior.
            old = check("anchor", problems, origin_inputs, root, snapshot, reservation, base, problems)
            if old:
                measured_host, origin, archived = old
                prior = check("provenance", problems, previous_inputs, state, snapshot["anchor"], archived,
                              snapshot, measured_host)
                if archived["pins"]["head"] != inputs["pins"]["base"]:
                    problems.append("BASE differs from measured HEAD")
                if prior and current:
                    for kind in ("tools", "libraries"):
                        if prior["external"][kind] != current["external"][kind]:
                            problems.append(f"host {kind} changed")
    decision = keys.select(base, head, bundles, prior, current, origin, now, problems)
    return {**decision, "snapshot": snapshot, "inputs": inputs, "prior": prior, "current": current,
            "origin": origin, "base": base, "head": head, "staged": staged, "planner": staged,
            "frozen_at": now.isoformat(), "refusals": problems}


def confirm_runtime(box, external):
    for index in range(1, nightly.PAIR_COUNT + 1):
        facts = evidence.read(box / str(index) / "acquisition/host.json")
        for kind, value in runtime_digests(facts["runtime"]).items():
            wire.require(value == external[kind], f"host {kind} changed in window {index}")
    return True


def finish(state, request, now, bundle, scratch):
    night = request["night"]
    root = state / "nightly"
    actual = evidence.read(root / "nights" / (night + ".json"))
    problems = []
    if request["token"]:
        wire.require(bundle["schema"] == keys.SCHEMA and bundle["night"] == night
                     and request["token"] == bundle["snapshot_digest"] == keys.digest("snapshot", bundle["frozen"]),
                     "frozen selection changed")
        frozen = bundle["frozen"]
        if request["dispatch"] != frozen["staged"]:
            problems.append("changed or unconfirmed dispatch revision")
        if frozen["snapshot"] != check("ledger", problems, evidence.ledger, state, night):
            problems.append("pre-night policy or history changed")
    else:
        problems.append("did not reach changed-input dispatch")
        frozen = {"mode": "FULL", "proposed_mask": list(keys.KITS), "rows": [], "snapshot": None}
        bundle = {"schema": keys.SCHEMA, "night": night, "frozen": frozen}
    directory = root / "evidence" / night
    box = directory / "box"
    pairs = (evidence.receipts(root, actual["pairs"], "ab") if actual["outcome"] == "complete" else
             [nightly.pair_receipt(root / "pairs" / (wire.digest(key, "pair") + ".json")) for key in actual["pairs"]])
    host = None
    confirmed = False
    if frozen.get("inputs") and actual["outcome"] == "complete":
        reservation = frozen["snapshot"]["deployment"]["placements"]["kiln-language"]["reservation"]
        host = check("acquisitions", problems, evidence.epoch, root, actual, frozen["inputs"], reservation, pairs)
        if frozen["current"] and host != frozen["current"]["host"]:
            problems.append("host epoch unconfirmed or changed")
        if frozen["current"] and not problems:
            confirmed = bool(check("runtime", problems, confirm_runtime, box, frozen["current"]["external"]))
    result = compare(state, scratch, frozen, actual, pairs, now, [*frozen.get("refusals", []), *problems])
    if actual["outcome"] != "complete":
        valid, restored = check("refresh", result["inconclusive_cases"], render.last_valid, state) or (None, None)
        result["outstanding_refresh"] = ({"head": valid["head"], **keys.age({"measured_at": restored}, now)}
                                         if restored else {"refresh_due": True})
    leases = {file.parent.name for pattern in ("*/restoration.json", "*/lease-owned.json", "*/pair.json")
              for file in box.glob(pattern)}
    work = {"builds": int((directory / "build/outputs.json").exists()), "leases": len(leases),
            "sealed_pairs": len(pairs), "measured_rows": actual["measured"], "outcome": actual["outcome"]}
    return {**bundle, **result, "phase": "compared", "dispatch": request["dispatch"], "host": host,
            "confirmed": confirmed and not result["reference_diffs"], "scheduled_mask": list(keys.KITS),
            "scorer": frozen.get("planner"), "producer": actual["head"], "pairs": actual["pairs"],
            "actual_work": work, "proposed_mask": frozen["proposed_mask"], "finished_at": now.isoformat()}


def observe(state, request, *, closure=None):
    now = datetime.fromisoformat(request["now"])
    directory = state / "nightly-shadow"
    wire.require(not directory.is_symlink(), "redirected shadow directory")
    directory.mkdir(mode=0o700, exist_ok=True)
    night = request["night"]
    artifact = observation(directory, night)
    # Planner serializes both phases under the nightly runner lock. Only a
    # matching finish may replace a frozen file. Compared observations are final.
    token = None
    with TemporaryDirectory(dir=directory) as tmp:
        if request["phase"] == "freeze":
            wire.require(not artifact.exists(), "shadow night already recorded")
            frozen = freeze(state, request, now, Path(tmp), closure=closure)
            token = keys.digest("snapshot", frozen)
            result = {"schema": keys.SCHEMA, "phase": "frozen", "night": night,
                      "frozen": frozen, "snapshot_digest": token}
        else:
            wire.require(request["phase"] == "finish", "unknown shadow phase")
            bundle = evidence.read(artifact) if request["token"] else None
            wire.require(bundle["phase"] == "frozen" if bundle else not artifact.exists(), "shadow night already recorded")
            result = finish(state, request, now, bundle, Path(tmp))
        atomic_write_json(artifact, result)
        atomic_write_json(directory / "latest.json", {"night": night})
    if token is None:
        anchor = nightly.anchor(state / "nightly")
        nights = sorted(directory.glob("[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9].json"), reverse=True)
        for path in nights[planner.EVIDENCE_KEPT:]:
            if path.stem != night and (not anchor or path.stem != anchor["night"]):
                path.unlink()
    return token


if __name__ == "__main__":
    print(observe(Path(sys.argv[1]), wire.decode(sys.stdin.buffer.read())) or "")
