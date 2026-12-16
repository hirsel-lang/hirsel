"""Publish the controller's correctness and nightly performance status."""

from contextlib import suppress
from datetime import datetime, timezone
import json
import math
from pathlib import Path

from perf_board import kyber, output, speedtest, wire
from perf_board.nightly import (COUNT, COVERAGE, CORE_STD, CROSS_PLACE_ARMS, CROSS_PLACE_ROWS, FAILED, OUTCOMES,
                                row_metrics)
from perf_board.vopr_status import stale_since

CORE_STD_CASES = Path(__file__).resolve().parents[2] / "bench/core-std/cases.json"


SEVERITY = ("failed", "timed-out", "startup-failed", "refused", "unavailable",
            "deferred", "zero-seeds", "partial", "running", "pending", "ok")


# Each evidence list shows at most this many entries; the night record keeps all of them.
SHOWN = 10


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


def nightly(state):
    try:
        report = json.loads((state / "nightly/latest.json").read_bytes())
    except FileNotFoundError:
        return ("Nightly · 0 rows admitted · awaiting the first qualified run\n\n" + cross_place({})
                + "\n\n" + core_std({}))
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
    sections = [f"Nightly · {' · '.join(fields)} · admitted a week ago {previous}", coverage(report.get("coverage"))]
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
    return "\n\n".join(sections + [cross_place(report.get("cross_place", {})), core_std(report.get("core_std", {}))])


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
