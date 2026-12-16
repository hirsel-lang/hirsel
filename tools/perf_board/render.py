"""Publish the controller's correctness and nightly performance status."""

from contextlib import suppress
from datetime import date, datetime, timedelta, timezone
import json
import math
from pathlib import Path
from statistics import median

from perf_board import kyber, output, speedtest, wire
from perf_board.nightly import (COUNT, COVERAGE, CORE_STD, CROSS_PLACE_ARMS, CROSS_PLACE_ROWS, FAILED, OUTCOMES,
                                row_metrics)
from perf_board.vopr_status import stale_since

CORE_STD_CASES = Path(__file__).resolve().parents[2] / "bench/core-std/cases.json"


SEVERITY = ("failed", "timed-out", "startup-failed", "refused", "unavailable",
            "deferred", "zero-seeds", "partial", "running", "pending", "ok")


# Each evidence list shows at most this many entries; the night record keeps all of them.
SHOWN = 10
# A measured value older than this is shown as stale; a newest night record older than this means the producer
# stopped recording nights at all.
VALID_FOR = timedelta(hours=72)
RECORDS_FOR = timedelta(days=2)


def _safe(text, limit=240):
    """One line of untrusted text for the page; a cut is marked."""
    line = " ".join(str(text).split())
    if len(line) > limit:
        line = line[:limit] + "… (cut; full text in the record)"
    return line.translate(str.maketrans({"<": "&lt;", ">": "&gt;", "|": "\\|", "`": "\\`"}))


def correctness(catalog, checks, now=None):
    declared = {(suite, subject)
                for suite, spec in catalog.suites.items()
                for shard in spec["shards"].values() if shard["kind"] == "check"
                for subject in shard["subjects"]}
    records = {(record["job"], record["subject"]): record for record in checks}
    fields = []
    for suite, label in (("laws", "Laws"), ("vopr", "VOPR")):
        selected = [records.get(key) for key in declared if key[0] == suite]
        present = [record for record in selected if record is not None]
        if not present:
            fields.append(f"{label} awaiting status")
            continue
        outcomes = {record["outcome"] if record is not None else "pending" for record in selected}
        status = next((state for state in SEVERITY if state in outcomes), "unavailable")
        checked = sum(record["checked"] for record in present)
        expected = [record["expected"] for record in present]
        total = f"/{sum(expected)}" if len(present) == len(selected) and None not in expected else ""
        unit = "seeds" if suite == "vopr" else "checked"
        since = stale_since(present, now or datetime.now(timezone.utc)) if suite == "vopr" else None
        if since:
            # The owner stopped delivering receipts: the last one is history, not tonight's verdict.
            newest = max(present, key=lambda record: record["finished_at"] or record["started_at"] or "")
            fields.append(f"{label} stale, no receipt since {since} (last {status}, {checked}{total} {unit}"
                          f" at {newest['commit'][:8]})")
            continue
        fields.append(f"{label} {status}, {checked}{total} {unit}")

    other = {key[0] for key in declared if key[0] not in ("laws", "vopr")}
    green = {job for job in other if all(records.get(key, {}).get("outcome") == "ok"
                                         for key in declared if key[0] == job)}
    if other:
        fields.append(f"Other checks {len(green)}/{len(other)} jobs ok")
    failures = [record for key, record in records.items()
                if key in declared and record["first_error"]]
    if failures:
        newest = max(failures, key=lambda record: (record["finished_at"] or record["started_at"] or "",
                                                   record["job"], record["subject"]))
        fields.append(f"{newest['job']}/{newest['subject']} at {newest['commit'][:8]} · {_safe(newest['first_error'])}")
    return "Correctness · " + " · ".join(fields)


def last_valid(state):
    """The newest complete night and the time its last pair was restored, or (None, None).

    The time is read from the retained pair receipts the record names by SHA-256, not from the record; it is None
    when a receipt is missing."""
    for path in sorted((state / "nightly/nights").glob("*.json"), reverse=True):
        record = json.loads(path.read_bytes())
        if record["outcome"] != "complete":
            continue
        receipts = [state / "nightly/pairs" / f"{sha}.json" for sha in record.get("pairs", [])]
        times = [wire.utc(json.loads(path.read_bytes())["restored_at"]) for path in receipts if path.exists()]
        return record, (max(times) if times and len(times) == len(receipts) else None)
    return None, None


def _age(delta):
    hours = max(0, int(delta.total_seconds() // 3600))
    return f"{hours // 24}d {hours % 24}h"


def nightly(state, now=None):
    """The newest night as it ended, and beside a night that measured nothing the newest complete night's values,
    labelled as reuse with its measured SHA, time and age. Reuse is never counted as a run or a measured row."""
    now = now or datetime.now(timezone.utc)
    try:
        report = json.loads((state / "nightly/latest.json").read_bytes())
    except FileNotFoundError:
        return "\n\n".join(["Nightly · 0 rows admitted · awaiting the first qualified run",
                            flows(None, {}, _admission(state)), flow_results(state, now), cross_place({}),
                            core_std({})])
    admitted = wire.count(report["admitted"], "admitted rows")
    measured = wire.count(report["measured"], "measured rows")
    previous = report["admitted_week_ago"]
    previous = "unavailable" if previous is None else wire.count(previous, "previously admitted rows")
    commit = wire.digest(report["head"], "nightly head", (40,))
    outcome = report["outcome"]
    wire.require(outcome in OUTCOMES, "invalid nightly outcome")
    wire.require(measured <= admitted, "nightly measured count exceeds admission")
    suspects = report["suspects"]
    fields = [f"{outcome} at {commit[:12]}" + (" (failed run)" if outcome in FAILED else ""),
              f"{measured}/{admitted} admitted rows measured" if admitted else "0 rows admitted"]
    if not measured:
        # Nothing compared is not the same as nothing regressed.
        fields.append("no comparison, so no regression verdict")
    elif suspects:
        fields.append(f"{len(suspects)} suspect{'s' if len(suspects) != 1 else ''}")
    else:
        fields.append(f"no suspect in {measured} measured row{'s' if measured != 1 else ''}")
    if outcome != "complete" and report["reason"]:
        fields.append(_safe(report["reason"]))
    if over := report.get("frames_over"):
        fields.append(f"Frames {wire.count(over['head'], 'head frames over budget')} over budget")
    sections = [f"Nightly · {' · '.join(fields)} · admitted a week ago {previous}"]
    recorded = datetime.combine(date.fromisoformat(report["night"]), datetime.min.time(), timezone.utc)
    if now - recorded > RECORDS_FOR:
        sections.append(f"Nightly stale · no night recorded since {report['night']}, {_age(now - recorded)} ago")
    shown = report
    if outcome != "complete":
        valid, measured_at = last_valid(state)
        if valid is None:
            sections.append("Last valid · none: no night has completed a comparison")
        else:
            moment = None if measured_at is None else datetime.fromisoformat(measured_at)
            age = None if moment is None else now - moment
            fresh = age is not None and age <= VALID_FOR
            when = ("measurement time unknown, a pair receipt is missing" if age is None
                    else f"on {moment:%Y-%m-%d %H:%M}Z, age {_age(age)}")
            sections.append(
                f"Last valid · {'current' if fresh else f'stale, older than {VALID_FOR.days * 24}h'}"
                f" · measured at {valid['head'][:12]} {when}"
                f" · {valid['measured']}/{valid['admitted']} admitted rows measured"
                f" · {len(valid['suspects'])} suspect{'s' if len(valid['suspects']) != 1 else ''}"
                f" · the tables below reuse `nightly/nights/{valid['night']}.json`; reuse is not a run")
            shown = valid
    sections.append(coverage(report.get("coverage")))
    record = f"nightly/nights/{report['night']}.json"
    for title, items, describe in (
            ("Suspects: over the bound in all five pairs, ranked", suspects, _suspect),
            ("Partial agreement, diagnostic only (not a gate)", report.get("partial", []), _suspect),
            ("Cumulative drift over comparable nights, diagnostic only (not a gate)", report.get("drift", []),
             _drift)):
        if items:
            lines = [f"{title}:", *(f"- {describe(item)}" for item in items[:SHOWN])]
            if len(items) > SHOWN:
                lines.append(f"- {len(items) - SHOWN} more not shown; all {len(items)} are in `{record}`")
            sections.append("\n".join(lines))
    return "\n\n".join(sections + [flows(shown, report.get("coverage"), _admission(state)), flow_results(state, now),
                                    cross_place(shown.get("cross_place", {})), core_std(shown.get("core_std", {}))])


# The flows of health-20261215 PROFILE.md that decide whether Hirsel feels fast, each with the nightly families
# that measure it on this board. A flow without a family names the producer that exists elsewhere, or none.
FLOWS = (
    ("Native compute and stdlib", ("arena", "awfy", "core-std", "pool"), None),
    ("Frame pacing", ("frames",), None),
    ("Cross-Place call latency", ("cross-place",), None),
    ("Cold install to first runnable app", (), "cold-install"),
    ("Edit to diagnostic to live response", (), "edit-live"),
    ("Wasm fresh start and reuse", (), "wasm-start"),
    ("Compile, test and cache cost", (), "compile-cache"),
)
# A flow without a nightly family is measured by its own producer, which writes one `hirsel.perf-flow/1` record per
# actual run to `flows/<flow>/` in the state directory; README.md gives the contract.
FLOW_SCHEMA = "hirsel.perf-flow/1"
FLOW_UNITS = ("s", "ms", "bytes", "count", "ratio")
FLOW_OUTCOMES = ("ok", "failed", "timeout", "invalid")


def flow_record(raw, flow):
    """One producer run of `flow`, or ValueError with the refusal."""
    record = wire.decode(raw)
    wire.object_fields(record, {"schema", "flow", "commit", "inputs", "environment", "started_at", "finished_at",
                                "rows"})
    wire.require(record["schema"] == FLOW_SCHEMA and record["flow"] == flow, "foreign flow record")
    wire.digest(record["commit"], "flow commit", (40,))
    wire.digest(record["inputs"], "flow inputs")
    wire.digest(record["environment"], "flow environment")
    wire.require(wire.utc(record["started_at"]) <= wire.utc(record["finished_at"]), "flow run ends before it starts")
    wire.require(isinstance(record["rows"], dict) and bool(record["rows"]), "flow run has no rows")
    for row, result in record["rows"].items():
        wire.require(wire.identifier(row).startswith(flow + "/"), f"flow row {row} is outside {flow}/")
        wire.require(isinstance(result, dict) and result.get("outcome") in FLOW_OUTCOMES, "invalid flow outcome")
        if result["outcome"] != "ok":
            wire.object_fields(result, {"outcome", "reason"})
            wire.text(result["reason"], "flow failure")
            continue
        wire.object_fields(result, {"outcome", "unit", "samples"})
        wire.require(result["unit"] in FLOW_UNITS, "invalid flow unit")
        wire.require(isinstance(result["samples"], list) and bool(result["samples"])
                     and all(type(value) in (int, float) and math.isfinite(value) and value >= 0
                             for value in result["samples"]), "invalid flow samples")
    return record


def flow_results(state, now):
    """Each producer flow's newest run, and per row the newest run that measured it: a row the newest run did not
    measure shows its last valid value, labelled with that run's commit, time and age. Reuse is never a run."""
    lines = ["| Flow row | Median | Samples | Measured at | Status |", "| --- | ---: | ---: | --- | --- |"]
    notes = []
    for title, _, flow in FLOWS[3:]:
        runs, refused = [], []
        for path in sorted((state / "flows" / flow).glob("*.json")):
            try:
                runs.append(flow_record(path.read_bytes(), flow))
            except (KeyError, OSError, ValueError) as error:
                refused.append(f"`flows/{flow}/{path.name}` refused: {_safe(error)}")
        notes += refused
        if not runs:
            lines.append(f"| {title} | not measured | – | – | no producer run recorded |")
            continue
        runs.sort(key=lambda run: run["finished_at"])
        newest = runs[-1]
        for row in sorted({row for run in runs for row in run["rows"]}):
            run = next((run for run in reversed(runs) if run["rows"].get(row, {}).get("outcome") == "ok"), None)
            tonight = newest["rows"].get(row)
            failed = "" if tonight is None or tonight["outcome"] == "ok" else (
                f"newest run {tonight['outcome']}: {_safe(tonight['reason'], 120)}; ")
            if run is None:
                lines.append(f"| `{row}` | not measured | – | – | {failed}no valid run |")
                continue
            result = run["rows"][row]
            moment = datetime.fromisoformat(wire.utc(run["finished_at"]))
            fresh = now - moment <= VALID_FOR
            reused = "" if run is newest else "last valid, reused; "
            lines.append(f"| `{row}` | {median(result['samples']):g} {result['unit']} | {len(result['samples'])}"
                         f" | {run['commit'][:12]} on {moment:%Y-%m-%d %H:%MZ} | {failed}{reused}"
                         f"{'current' if fresh else 'stale'}, age {_age(now - moment)} |")
    return "\n".join(lines + ([""] + [f"- {note}" for note in notes] if notes else []))


def _admission(state):
    """Admitted rows by family, from the admission policy the next night plans with."""
    path = state / "nightly/admission.json"
    counts = {}
    for row in json.loads(path.read_bytes()) if path.exists() else {}:
        counts[row.split("/", 1)[0]] = counts.get(row.split("/", 1)[0], 0) + 1
    return counts


def flows(shown, tonight, admitted):
    """One row per flow: admitted rows, rows measured at the shown night, and tonight's failed or stale rows of
    its nightly families. A night that ended before measuring records no coverage: that count is unknown."""
    families = tonight or {}
    lines = ["| Flow | Families | Admitted | Measured at last valid | Failed or stale tonight | Producer |",
             "| --- | --- | ---: | ---: | ---: | --- |"]
    measured = {}
    for row in (shown or {}).get("readings", {}):
        measured[row.split("/", 1)[0]] = measured.get(row.split("/", 1)[0], 0) + 1
    for name, members, elsewhere in FLOWS:
        if not members:
            # Not a nightly family: its own producer's runs are in the flow table, never counted as nightly rows.
            lines.append(f"| {name} | none | not nightly | not nightly | not nightly | `flows/{elsewhere}/` |")
            continue
        entries = [families.get(member, {}) for member in members]
        troubled = ("unknown" if tonight is None
                    else sum((entry.get("failed") or 0) + (entry.get("stale") or 0) for entry in entries))
        lines.append(f"| {name} | {', '.join(members)} | {sum(admitted.get(m, 0) for m in members)}"
                     f" | {sum(measured.get(m, 0) for m in members)} | {troubled} | nightly i9 pairs |")
    return "\n".join(lines)


def coverage(families):
    """Rows by family: admitted, and how each admitted row ended, plus produced rows without admission."""
    if families is None:
        return "Coverage by family not recorded for this night."
    lines = ["| Family | " + " | ".join(field.capitalize() for field in COVERAGE) + " |",
             "| --- |" + " ---: |" * len(COVERAGE)]
    for name, entry in sorted(families.items()):
        wire.object_fields(entry, set(COVERAGE))
        cells = ["unknown" if entry[field] is None else str(wire.count(entry[field], f"{field} rows"))
                 for field in COVERAGE]
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    if not families:
        lines.append("| none | " + " | ".join("0" for _ in COVERAGE) + " |")
    return "\n".join(lines)


def _change(kind, value):
    return f"+{value:g}" if kind == COUNT else f"{100 * math.expm1(value):+.2f}%"


def _suspect(item):
    noise = "" if item["kind"] == COUNT else f", A/A spread {100 * item['spread']:.2f}%"
    return (f"`{item['metric']}` {_change(item['kind'], item['reading'])} median, {item['support']}/{item['pairs']}"
            f" pairs over the bound {_change(item['kind'], item['bound'])}{noise}")


def _drift(item):
    return (f"`{item['metric']}` {_change(item['kind'], item['reading'])} over {item['nights']} comparable nights"
            f" since {item['since']} ({item['rising']} rising), above the larger"
            f" of the bound {_change(item['kind'], item['bound'])} and the {item['nights']}-night A/A noise"
            f" {_change(item['kind'], item['noise'])}")


def cross_place(results):
    wire.object_fields(results, set(), CROSS_PLACE_ROWS)
    lines = ["| Workload | Tier 0 link p50 / p99 | Tier 1 link p50 / p99 | Public route p50 / p99 |",
             "| --- | ---: | ---: | ---: |"]
    for row, name in CROSS_PLACE_ROWS.items():
        metrics = results.get(row)
        if metrics is None:
            lines.append(f"| {name} | Awaiting qualified measurement | Awaiting qualified measurement | Awaiting qualified measurement |")
            continue
        wire.object_fields(metrics, row_metrics(row))
        def display(arm):
            p50, p99 = (wire.count(metrics[f"{arm}_p{p}_ns"], "cross-Place latency") for p in (50, 99))
            return f"{p50 / 1000:,.1f} / {p99 / 1000:,.1f} µs"
        lines.append(f"| {name} | " + " | ".join(display(arm) for arm in CROSS_PLACE_ARMS) + " |")
    return "\n".join(lines)


def core_std(results):
    """The core & stdlib table: every case, its head Hirsel/SOTA wall ratio, target and tag."""
    cases = json.loads(CORE_STD_CASES.read_bytes())
    wire.object_fields(results, set(), {CORE_STD + case["id"] for case in cases})
    lines = ["## Core & Stdlib vs SOTA Baselines", "",
             "Hirsel/SOTA is the head arm's wall ratio; above 1 is slower than the SOTA baseline.", "",
             "| Case | SOTA baseline | Hirsel / SOTA | Hirsel | SOTA | Target | Tag |",
             "| --- | --- | ---: | ---: | ---: | ---: | --- |"]
    for case in cases:
        metrics = results.get(CORE_STD + case["id"])
        head = f"| `{case['id']}` | {case['sota']} |"
        tail = f" {case['target']} | {case['tag']} |"
        if metrics is None:
            lines.append(head + " Awaiting qualified measurement | | |" + tail)
            continue
        wire.object_fields(metrics, row_metrics(CORE_STD + case["id"]))
        ratio = metrics["wall"]
        wire.require(type(ratio) in (int, float) and ratio > 0, "invalid core-std ratio")
        walls = [wire.count(round(metrics[name]), "core-std wall") / 1e6 for name in ("hirsel_ns", "sota_ns")]
        lines.append(head + f" {ratio:.2f}x | {walls[0]:,.2f} ms | {walls[1]:,.2f} ms |" + tail)
    return "\n".join(lines)


def publish(store, catalog, destination, *, wait=True):
    """Replace PERF.md atomically from one correctness snapshot and the latest nightly receipt."""
    destination = Path(destination)
    with output.renderer_lock(store.base, wait=wait):
        with store.snapshot() as db:
            checks = store.check_status(db=db)
            generation = db.execute("SELECT version FROM page_generation WHERE id=1").fetchone()[0]
            rendered = db.execute("SELECT acknowledged_generation FROM page_render WHERE id=1").fetchone()[0]
        content = (f"# Hirsel performance\n\n{correctness(catalog, checks)}\n\n{nightly(store.base)}\n\n"
                   f"{speedtest.section(store.base)}\n\n{kyber.section(store.base)}\n").encode()
        previous = None
        with suppress(FileNotFoundError):
            previous = destination.read_bytes()
        if generation != rendered or previous != content:
            output.replace_file(destination, content)
            store.acknowledge_page(generation)
        return generation
