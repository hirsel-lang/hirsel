"""The speedtest section of PERF.md, refusing by default.

`check` is the shared SpeedTest result contract (speedtest_contract.py, identical to
hirsel-benchmarks tools/speedtest_contract.py) with this deployment's host policy: the
deployment's shared_hosts never time the suite. Everything on the page comes from the verdict.
"""
import json

from perf_board import speedtest_contract as contract
from perf_board import wire
from perf_board.speedtest_contract import (EXPECTED_FIELD, EXTERNAL, GAME, HIRSEL_PREFIX, INPUTS,  # noqa: F401
                                           OUTPUT_FIELD, TASKS, UPSTREAM, Verdict)

PEERS = contract.CONTROLS


def check(doc, shared_hosts, read_raw=None):
    """read_raw is accepted for the manifest's common call and unused: the per-sample output
    digests are SpeedTest's evidence, since its outputs (up to 1 GB) are not committed."""
    del read_raw
    return contract.check(doc, lambda host: "deployment shared_hosts"
                          if shared_hosts is None or host in shared_hosts else None)


TITLES = {"benchmarks_game": "Primary: Benchmarks Game (10 tasks)", "benchlang": "Separate: benchLANG (7 tasks)"}
COLUMNS = ("hirsel-llvm", "hirsel-cranelift", "rust", "vx")
NAMES = contract.NAMES
RATIOS = [(sid, peer) for sid in COLUMNS if sid.startswith(HIRSEL_PREFIX) for peer in PEERS]
SHOWN = 10
BAR_CELLS, BAR_STEP = 10, 5  # each cell of the half bar is 5 percentage points


def _cell(text):
    line = " ".join(str(text).split())
    if len(line) > 240:
        line = line[:240] + "…"
    return line.translate(str.maketrans({"<": "&lt;", ">": "&gt;", "|": "\\|", "`": "\\`"}))


def _reasons(reasons):
    lines = [f"- {_cell(reason)}" for reason in reasons[:SHOWN]]
    if len(reasons) > SHOWN:
        lines.append(f"- {len(reasons) - SHOWN} more in `speedtest/results.json`")
    return "\n".join(lines)


def _name(sid):
    return NAMES.get(sid, _cell(sid))


def _ratio_label(sid, peer):
    return f"{NAMES[sid].removeprefix('Hirsel ')} / {NAMES[peer]}"


def _table(group, state, rows=(), subjects=None):
    """One group's table. `state` fills every cell when nothing in the group is reportable."""
    head = ["| Task | " + " | ".join(NAMES[sid] for sid in COLUMNS) + " | "
            + " | ".join(_ratio_label(sid, peer) for sid, peer in RATIOS) + " |",
            "| --- |" + " ---: |" * (len(COLUMNS) + len(RATIOS))]
    found = {(row["task"], row["subject"]): row for row in rows}
    lines = []
    for task in TASKS[group]:
        label = f"`{task}` †" if TASKS[group][task][2] == "pbm" else f"`{task}`"
        if subjects is None:
            cells = [state] * (len(COLUMNS) + len(RATIOS))
        else:
            cells = []
            for sid in COLUMNS:
                row = found.get((task, sid))
                cells.append(f"{row['median_ms']:,.1f} ms" if row else "missing" if sid not in subjects else
                             "unavailable" if subjects[sid].get("available") is not True else "withheld")
            for sid, peer in RATIOS:
                ratio = found.get((task, sid), {}).get(f"ratio_vs_{peer}")
                cells.append(f"{ratio:.2f}x" if ratio is not None else "n/a")
        lines.append(f"| {label} | " + " | ".join(cells) + " |")
    return "\n".join(head + lines)


def _scores(group, summary):
    entry = summary["groups"][group]
    total, parts = entry["tasks_total"], []
    for sid in COLUMNS:
        if not sid.startswith(HIRSEL_PREFIX):
            continue
        score = entry["scores"].get(sid)
        done = total - len(entry["incomplete"].get(sid, TASKS[group]))
        for peer in PEERS:
            if score is None:
                parts.append(f"{_ratio_label(sid, peer)} withheld ({done} of {total} tasks)")
            elif score[f"geomean_ratio_vs_{peer}"] is None:
                parts.append(f"{_ratio_label(sid, peer)} withheld ({NAMES[peer]} not verified on every task)")
            else:
                parts.append(f"{_ratio_label(sid, peer)} {score[f'geomean_ratio_vs_{peer}']:.2f}x")
    return (f"Suite score (geometric mean over all {total} tasks; per-task rows above are partial results"
            " until then) · " + " · ".join(parts))


def _group(group, verdict, subjects):
    title = f"### {TITLES[group]}"
    refused = [message for g, s, message, c in verdict.refusals if g == group and s is None and c is None]
    rows = [row for row in verdict.rows if row["group"] == group]
    if refused or not rows:
        reasons = refused or [message for g, _, message, _ in verdict.refusals if g == group] or [
            "no Hirsel result passed"]
        return f"{title}\n\nRefused, not reported:\n{_reasons(reasons)}\n\n" + _table(group, "refused")
    parts = [title, _table(group, None, rows, subjects)]
    pbm = [row for row in rows if "bytes_different_from_c" in row]
    if pbm:
        parts.append(f"† mandelbrot is checked {_cell(pbm[0]['small_check'])}. At n=16000:"
                     f" {_cell(pbm[0]['rounding_caveat']).rstrip('.')}. Bytes that differ from the C (gcc) output: "
                     + ", ".join(f"{_name(row['subject'])} {row['bytes_different_from_c']:,}"
                                 for row in sorted(pbm, key=lambda row: (row["subject"] not in COLUMNS,
                                                                         COLUMNS.index(row["subject"])
                                                                         if row["subject"] in COLUMNS else 0))) + ".")
    parts.append(_scores(group, verdict.summary))
    withheld = [message for g, _, message, _ in verdict.refusals if g == group]
    if withheld:
        parts.append(f"Withheld:\n{_reasons(withheld)}")
    return "\n\n".join(parts)


def _bar(percent):
    """A zero-centred bar for 100 (H/P - 1): cells left of the axis are less time than the
    fastest peer, cells right of it more. A ◀ or ▶ end cell marks a bar past 50%."""
    cells = min(BAR_CELLS, round(abs(percent) / BAR_STEP))
    left, right = ["·"] * BAR_CELLS, ["·"] * BAR_CELLS
    if percent < 0:
        left[BAR_CELLS - cells:] = ["█"] * cells
        if abs(percent) > BAR_CELLS * BAR_STEP:
            left[0] = "◀"
    elif percent > 0:
        right[:cells] = ["█"] * cells
        if percent > BAR_CELLS * BAR_STEP:
            right[-1] = "▶"
    return f"`{''.join(left)}│{''.join(right)}`"


def _bytes(value):
    if value is None:
        return "n/a"
    for unit, size in (("GiB", 2**30), ("MiB", 2**20), ("KiB", 2**10)):
        if value >= size:
            return f"{value / size:,.1f} {unit}"
    return f"{value} B"


def _pair(entry, key, scale=1):
    values = [entry[side][key] for side in ("hirsel_costs", "peer_costs")]
    return " / ".join(_bytes(v * scale if v is not None else None) for v in values)


def _fastest_row(task, entry):
    label = f"`{task}`"
    if "peer" not in entry:
        return f"| {label} | " + " | ".join(["withheld"] * 13) + " |"
    percent = entry["percent"]
    change = "same time" if entry["ratio"] == 1 else f"{abs(percent):.1f}% {entry['direction']}"
    ci = (f"{entry['ci95'][0]:.3f}–{entry['ci95'][1]:.3f}" if entry["ci95"] else "n/a")
    klass = entry["classification"] or "partial"
    controls = [f"{entry[f'ratio_vs_{peer}']:.2f}x" if entry[f"ratio_vs_{peer}"] is not None else "n/a"
                for peer in PEERS]
    return (f"| {label} | {NAMES[entry['peer']]} | {entry['peer_ms']:,.1f} ms | {entry['hirsel_ms']:,.1f} ms | "
            f"{_bar(percent)} {change} | {entry['ratio']:.3f}x | {ci} | {klass} | "
            f"{entry['median_rank']} of {entry['field']} | {_pair(entry, 'max_rss_kb', 1024)} | "
            f"{_pair(entry, 'artifact_bytes')} | {_pair(entry, 'shared_runtime_bytes')} | " + " | ".join(controls) + " |")


def _fastest(verdict, doc):
    """The fastest external program per task, for each Hirsel backend separately."""
    view, trend = verdict.summary["fastest_peer"], verdict.summary["trend"]
    low, high = view["band"]
    peers = ", ".join(NAMES[p] for p in EXTERNAL[:-1]) + f" and {NAMES[EXTERNAL[-1]]}"
    parts = [f"### Fastest external program per task ({view['status']})",
             f"For each Hirsel backend H is its median and P the lowest median of {peers} on the same host and"
             f" rounds. The bar shows 100 × (H/P − 1). The class compares the {view['bootstrap']['level']:.0%}"
             f" interval of H/P over {view['bootstrap']['resamples']:,} resamples of whole measured rounds, with the"
             f" fastest peer chosen again in each, against the predeclared {low:.2f}–{high:.2f} band: win below, loss"
             " above, tie inside, otherwise inconclusive. Rank is by raw median. Shared runtime counts the"
             " interpreter, JVM image or dynamic libraries each program loads, apart from its own artifact."]
    if view["selection"] == "partial":
        parts.append("Targeted partial run: these tasks never replace a complete score.")
    external = len(trend["external"])
    if external < len(EXTERNAL):
        parts.append(f"Partial view: this receipt records {external} of {len(EXTERNAL)} external entries"
                     f" ({', '.join(NAMES[p] for p in trend['external']) or 'none'}), so no task carries a"
                     " fastest-peer claim and no score is shown.")
    head = ["| Task | Fastest peer | P | H | H vs P | H/P | 95% CI | Class | Rank | Peak RSS H / P"
            " | Artifact H / P | Shared runtime H / P | H / Rust | H / Vx |",
            "| --- | --- |" + " ---: |" * 2 + " --- |" + " ---: |" * 2 + " --- |" + " ---: |" * 6]
    for sid, backend in view["backends"].items():
        point = trend["backends"][sid]
        commit = (point["compiler_commit"] or "unknown")[:12]
        lines = [f"#### {_name(sid)}",
                 "\n".join(head + [_fastest_row(task, entry) for task, entry in backend["tasks"].items()])]
        if backend["score"] is not None:
            lines.append(f"Fastest-peer score (geometric mean of H/P over all {len(TASKS[GAME])} tasks) ·"
                         f" {backend['score']:.3f}x")
        else:
            lines.append("Fastest-peer score withheld: " + "; ".join(_cell(r) for r in backend["score_refusals"]))
        gaps = sorted({reason for entry in backend["tasks"].values() for reason in entry["reasons"]})
        if gaps:
            lines.append(f"Coverage gaps ({len(TASKS[GAME]) - backend['claims']} of {len(TASKS[GAME])} tasks"
                         f" without a claim):\n{_reasons(gaps)}")
        lines.append(f"Trend tag · {_name(sid)} · compiler {_cell(commit)}"
                     f"{' (' + _cell(point['release']) + ')' if point['release'] else ''} · competition"
                     f" {trend['competition']} · measured {_cell(doc['measured_at'])}. Scores compare only within one"
                     " competition; a new competition id is a measurement break.")
        parts.append("\n\n".join(lines))
    return "\n\n".join(parts)


def section(state):
    """The SpeedTest section of PERF.md from `STATE/speedtest/results.json`."""
    pin = UPSTREAM["commit"]
    title = f"## vx-lang SpeedTest at {pin}"
    try:
        doc = json.loads((state / "speedtest/results.json").read_bytes())
    except ValueError:
        doc = None
    except FileNotFoundError:
        return "\n\n".join([title, f"SpeedTest · absent · no results at upstream {pin[:12]}, so nothing is measured",
                            *(f"### {TITLES[group]}\n\n{_table(group, 'unmeasured')}" for group in TASKS)])
    verdict = Verdict()
    try:
        verdict = check(doc, wire.shared_hosts(state))
    except (AttributeError, KeyError, TypeError, ValueError) as error:
        verdict.refuse(f"malformed results: {error}")
    whole = [message for g, _, message, _ in verdict.refusals if g is None]
    if whole or not isinstance(doc, dict):
        count = len(whole)
        return "\n\n".join([title, f"SpeedTest · refused, not reported · {count} reason{'s' if count != 1 else ''}",
                            _reasons(whole),
                            *(f"### {TITLES[group]}\n\n{_table(group, 'refused')}" for group in TASKS)])

    host, rounds = doc["host"], doc["rounds"]
    subjects = {subject["id"]: subject for subject in doc["subjects"]}
    order = [*COLUMNS, *(p for p in EXTERNAL if p not in COLUMNS)]
    described = [f"{_name(sid)} {_cell(subjects[sid]['version'])}" if subjects[sid].get("available") is True
                 else f"{_name(sid)} unavailable ({_cell(subjects[sid].get('missing_reason'))})"
                 for sid in sorted(subjects, key=lambda sid: (sid not in order, order.index(sid)
                                                              if sid in order else 0, sid))]
    described += [f"{NAMES[peer]} missing" for peer in PEERS if peer not in subjects]
    selection = "targeted partial selection" if contract.is_partial(doc) else "full profile"
    parts = [title,
             f"SpeedTest · {'measured' if verdict.green else 'partly refused'} {_cell(doc['measured_at'])} ·"
             f" {selection} · {rounds['measured']} {_cell(rounds['order'])} rounds after {rounds['warmup']} warmup ·"
             " every reported output checked against the pinned oracle",
             f"Host · {_cell(host['hostname'])} · {_cell(host['cpu_model'])} · {host['cpus']} CPUs ·"
             f" {host['memory_bytes'] / 2**30:,.1f} GiB · {_cell(host['kernel'])} {_cell(host['arch'])} · isolated,"
             " executor drained, pinned CPUs, one host for every subject",
             "Subjects · " + " · ".join(described),
             "Cells are median wall time; a ratio is Hirsel / peer, above 1 is slower than the peer. A ratio is"
             " shown only against a peer result that passed with checked output."]
    parts += [_group(group, verdict, subjects) for group in TASKS]
    parts.insert(len(parts) - 1, _fastest(verdict, doc))
    return "\n\n".join(parts)
