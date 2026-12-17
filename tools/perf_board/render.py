"""Publish the controller's correctness and nightly performance status."""

from contextlib import suppress
from datetime import date, datetime, timedelta, timezone
import json
import math
from pathlib import Path
import re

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
    if outcome != "complete" and not measured:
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
    reasons = {}
    for row, reason in report.get("incomparable", {}).items():
        reasons.setdefault(reason, []).append(row)
    for reason, rows in reasons.items():
        sections.append(f"Incomparable · {_safe(', '.join(sorted(rows)))} · {_safe(reason)}")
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
    ("Cold install to first runnable app", (), "cold_install_first_runnable"),
    ("Edit to diagnostic to live response", (), "edit_diagnostic_live_reply"),
    ("Wasm fresh start and reuse", (), "wasm_fresh_vs_reused"),
    ("Compile, test and cache cost", (), "compile_test_cache_hits"),
)
# A flow without a nightly family is measured by tools/perf_producers/run_flows.py, whose `hirsel-perf-flows/1`
# reports land in `flows/` in the state directory, named by their UTC finish time; README.md gives the intake.
FLOW_SCHEMA = "hirsel-perf-flows/1"
FLOW_METRICS = {"cold_install_first_runnable": ("install_ms", "first_run_ms", "total_ms"),
                "edit_diagnostic_live_reply": ("edit_diag_ms", "live_reply_ms", "total_ms"),
                "wasm_fresh_vs_reused": ("fresh_ms", "reused_ms"),
                "compile_test_cache_hits": ("cold_ms", "warm_after_noop_ms", "warm_after_edit_ms")}
FLOW_NAME = re.compile(r"(\d{4}-\d\d-\d\dT\d{6}Z)\.json")
FLOW_FIELDS = {"status", "unit", "runs", "metrics", "input_digest", "reused_producer", "blocked_reason",
               "upstream_hook_needed"}


def _positive(value):
    return type(value) in (int, float) and math.isfinite(value) and value > 0


def flow_report(raw):
    """The flows of one producer report, or ValueError with the refusal. A measured flow has `runs` positive
    samples for each metric; a blocked one has none and a reason."""
    report = wire.decode(raw)
    wire.object_fields(report, {"schema", "contract_version", "harness_sha256", "kit_sha256", "env_fingerprint",
                                "flows"})
    wire.require(report["schema"] == FLOW_SCHEMA and report["contract_version"] == 1, "foreign flow report")
    wire.digest(report["harness_sha256"], "flow harness")
    wire.digest(report["kit_sha256"], "flow kit")
    wire.require(isinstance(report["flows"], dict) and bool(report["flows"])
                 and report["flows"].keys() <= FLOW_METRICS.keys(), "unknown or missing flows")
    for flow, result in report["flows"].items():
        cache = flow == "compile_test_cache_hits" and result.get("status") == "measured"
        wire.object_fields(result, FLOW_FIELDS | ({"cache_speedup_ratio"} if cache else set()))
        wire.require(result["unit"] == "ms" and result["metrics"].keys() >= set(FLOW_METRICS[flow]),
                     f"{flow} lacks its metrics")
        wire.digest(result["input_digest"], f"{flow} inputs")
        if result["status"] == "blocked":
            wire.require(result["runs"] == 0 and all(not metric["samples_ms"] for metric in result["metrics"].values()),
                         f"blocked {flow} carries samples")
            wire.text(result["blocked_reason"], f"{flow} blocked reason")
            continue
        wire.require(result["status"] == "measured" and type(result["runs"]) is int and result["runs"] >= 1
                     and result["blocked_reason"] is None, f"invalid {flow} status")
        for metric in result["metrics"].values():
            wire.require(len(metric["samples_ms"]) == result["runs"] and all(map(_positive, metric["samples_ms"]))
                         and _positive(metric["median_ms"]), f"{flow} samples do not match its runs")
        if cache:
            ratio = result["cache_speedup_ratio"]
            wire.require(len(ratio["samples"]) == result["runs"] and all(map(_positive, ratio["samples"]))
                         and _positive(ratio["median"]), "invalid cache speedup ratio")
    return report


def flow_results(state, now):
    """Each producer flow's metrics from the newest report that measured it, with that report's kit, finish time,
    age and staleness. A flow the newest report blocked keeps its last valid values, labelled as reuse beside the
    block; a blocked flow is never a measured bench, and reuse is never a run."""
    reports, notes = [], []
    for path in sorted((state / "flows").glob("*.json")):
        try:
            name = FLOW_NAME.fullmatch(path.name)
            wire.require(name is not None, "a report is named by its UTC finish time, YYYY-MM-DDTHHMMSSZ.json")
            finished = datetime.strptime(name.group(1), "%Y-%m-%dT%H%M%SZ").replace(tzinfo=timezone.utc)
            reports.append((finished, flow_report(path.read_bytes())))
        except (KeyError, OSError, TypeError, ValueError) as error:
            notes.append(f"- `flows/{path.name}` refused: {_safe(error)}")
    lines = ["| Flow metric | Median | Runs | Measured | Status |", "| --- | ---: | ---: | --- | --- |"]
    for title, _, flow in FLOWS[3:]:
        newest = next((report["flows"][flow] for _, report in reversed(reports) if flow in report["flows"]), None)
        blocked = ("" if newest is None or newest["status"] == "measured"
                   else f"newest run blocked: {_safe(newest['blocked_reason'], 120)}; ")
        found = next(((finished, report) for finished, report in reversed(reports)
                      if report["flows"].get(flow, {}).get("status") == "measured"), None)
        if found is None:
            lines.append(f"| {title} | not measured | – | – | {blocked or 'no producer report recorded; '}"
                         "never counted as a bench |")
            continue
        finished, report = found
        result = report["flows"][flow]
        reused = "last valid, reused; " if result is not newest else ""
        status = (f"{blocked}{reused}{'current' if now - finished <= VALID_FOR else 'stale'}, "
                  f"age {_age(now - finished)}")
        measured = f"kit {report['kit_sha256'][:12]} on {finished:%Y-%m-%d %H:%MZ}"
        values = [(name, f"{metric['median_ms']:g} ms") for name, metric in sorted(result["metrics"].items())]
        if "cache_speedup_ratio" in result:
            values.append(("cache_speedup_ratio", f"{result['cache_speedup_ratio']['median']:g}x"))
        for name, value in values:
            lines.append(f"| `{flow}/{name}` | {value} | {result['runs']} | {measured} | {status} |")
    return "\n".join(lines + ["", _flow_run(state)] + ([""] + notes if notes else []))


FLOW_RUN_OUTCOMES = ("written", "skipped", "busy", "timeout", "failed", "refused")


def _flow_run(state):
    """The nightly flow run's last receipt: a run that wrote nothing says why, so the table's ages are the only
    freshness and a failed producer is never hidden behind older values."""
    path = state / "nightly/flows.json"
    if not path.exists():
        return "Flow producer: no nightly run recorded."
    try:
        run = wire.decode(path.read_bytes())
        wire.require(isinstance(run, dict) and run.get("outcome") in FLOW_RUN_OUTCOMES, "unknown outcome")
        head = wire.digest(run["head"], "flow run head", (40,)) if run.get("head") else None
        line = (f"Flow producer: night {_safe(run['night'], 20)} at HEAD {head[:12] if head else 'unknown'} "
                f"{run['outcome']} at {_safe(run['finished'], 24)}")
        if run["outcome"] == "failed" and run.get("report"):
            return f"{line}: {_safe(run['reason'], 200)}. See `{_safe(run['report'], 60)}`."
        if run["outcome"] == "written":
            return f"{line} as `{_safe(run['report'], 60)}`."
        return f"{line}: {_safe(run['reason'], 200)}; no new report, never counted as a run."
    except (KeyError, TypeError, ValueError) as error:
        return f"Flow producer: `nightly/flows.json` refused: {_safe(error)}"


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
    measured_label = ("Measured this run" if shown and shown.get("outcome") != "complete" and shown.get("measured")
                      else "Measured at last valid")
    lines = [f"| Flow | Families | Admitted | {measured_label} | Failed or stale tonight | Producer |",
             "| --- | --- | ---: | ---: | ---: | --- |"]
    measured = {}
    for row in (shown or {}).get("readings", {}):
        measured[row.split("/", 1)[0]] = measured.get(row.split("/", 1)[0], 0) + 1
    for name, members, elsewhere in FLOWS:
        if not members:
            # Not a nightly family: its own producer's runs are in the flow table, never counted as nightly rows.
            lines.append(f"| {name} | none | not nightly | not nightly | not nightly | flow producer `{elsewhere}` |")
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
