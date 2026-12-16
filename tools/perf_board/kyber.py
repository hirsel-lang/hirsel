"""The kyber section of PERF.md, refusing by default.

`check` is hirsel-benchmarks `tools/kyber.py` at a6fb3240 (and its shared `Verdict`)
ported rule for rule, so the page never reports what the release manifest refuses. The one
change: the deployment's shared_hosts replace the hostnames in source. Keep them in step.

Fail-closed validator for reylosql/kyber live-query results (`hirsel-kyber/results/1`).

The runner in kyber/ (contract: S&R 30970 SPEC.md section 4) writes one results file per run
for one Hirsel subject. This module is the only reader that may turn it into reported rows:
tools/manifest.py and the perf board call `check()`, never the file's own validation_passed.

Evidence tiers never mix:
- hosted: one client host against a hosted endpoint over TLS.
- self_hosted_paired: one client host and a separate server host.
- local_functional: a functional run (the workstation's loopback). Never a timed result; always refused.
Cases are "<tier>/<workload>", so tiers never share a table. Rows carry `pairing` (tier,
topology, client and server hostnames); a public ratio may only join rows with equal pairing.
No peer run exists in this contract yet, so the manifest reports Hirsel rows without ratios.

Refusal scopes: file (schema, pin, tier, subject, environment, harness, verification, raw
archives) or one workload (its rounds, metrics, invariants or a missing archive).
"""
import hashlib
import json
import math
from pathlib import Path
import re

from perf_board import wire

SCHEMA = "hirsel-kyber/results/1"
UPSTREAM_REPO = "https://github.com/reylosql/kyber"
UPSTREAM_COMMIT = "57afb854e19bf804e16a1bd00e59c75474cf68cb"
PUBLIC_TIERS = ("hosted", "self_hosted_paired")
TIERS = (*PUBLIC_TIERS, "local_functional")
SUBJECT = "hirsel"
VERIFIER = "kyber/harness/verify.mjs"
INVARIANTS = ("upstream_commit_pinned", "evidence_tier_valid", "clock_monotonic",
              "final_write_delivered", "zero_extra_snapshots",
              "zero_spurious_unwatched_notifications", "all_table_cells_match_raw_archives")

RATES = ("60", "120", "240", "480", "960", "1920")
WRITER_RATES = ("240", "480", "960", "1920")
CONCURRENCIES = (1, 8, 32, 64)
BANDWIDTH_CELLS = ("demote:20", "demote:100", "demote:1000", "rename:1000")
# workload -> (metric family named by the Lead, minimum rotated rounds as upstream ran them)
WORKLOADS = {
    "leaderboard": ("delivery", 5),
    "rooms": ("join", 5),
    "multiwriter": ("contention", 3),
    "saturation": ("saturation", 3),
    "wire_bandwidth": ("bandwidth", 3),
    "unwatched_overhead": ("overhead", 3),
    "contention": ("contention", 3),
}

HEX40 = re.compile(r"[0-9a-f]{40}")
HEX64 = re.compile(r"[0-9a-f]{64}")


class Verdict:
    def __init__(self):
        self.refusals = []  # (group or None, subject or None, message, case or None)
        self.rows = []
        self.summary = None

    def refuse(self, message, group=None, subject=None, case=None):
        self.refusals.append((group, subject, message, case))

    def refused(self, group, subject, case=None):
        """Whether a refusal covers (group, subject, case). subject None or case None ask only
        about refusals that span every subject or every case."""
        return any(g is None or (g == group and s in (None, subject) and c in (None, case))
                   for g, s, _, c in self.refusals)

    def keep_reportable(self, is_hirsel):
        """Drop rows a refusal withdrew and groups left without a Hirsel row."""
        self.rows = [r for r in self.rows
                     if not self.refused(r["group"], r["subject"], r["case"])]
        hirsel_groups = {r["group"] for r in self.rows if is_hirsel(r["subject"])}
        self.rows = [r for r in self.rows if r["group"] in hirsel_groups]

    @property
    def green(self):
        return not self.refusals and bool(self.rows)

    def as_json(self):
        out = {"green": self.green,
               "refusals": [{"group": g, "case": c, "subject": s, "reason": m}
                            for g, s, m, c in self.refusals],
               "rows": self.rows}
        if self.summary is not None:
            out["summary"] = self.summary
        return out


def _num(value, low=0.0, high=math.inf):
    return (isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and low <= value <= high)


def _count(value):
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _text(value):
    return isinstance(value, str) and bool(value)


def _dist(d, keys=("p50", "p95")):
    return isinstance(d, dict) and all(_num(d.get(k)) for k in keys)


QUANTILES = ("p50", "p95", "p99")


def _delta(d, keys=("p50", "p95")):
    """A signed finite delta between two clients' observations. An observer can see a verified
    result before the writer reads its own reply, so the quantiles may be negative; they must be
    finite and ordered (p50 <= p95 <= p99, a present p99 included)."""
    if not isinstance(d, dict):
        return False
    present = [k for k in QUANTILES if k in keys or k in d]
    values = [d.get(k) for k in present]
    return (all(_num(x, -math.inf) for x in values)
            and all(a <= b for a, b in zip(values, values[1:])))


def _host(h):
    return (isinstance(h, dict) and _text(h.get("hostname")) and _text(h.get("cpu_model"))
            and _count(h.get("cpus")) and h["cpus"] > 0 and _count(h.get("memory_bytes"))
            and h["memory_bytes"] > 0 and _text(h.get("kernel")))


def pairing(doc):
    env = doc.get("environment") or {}
    return (doc.get("evidence_tier"), env.get("topology"),
            (env.get("client_host") or {}).get("hostname"),
            (env.get("server_host") or {}).get("hostname"))


def _raw_ok(entry, read_raw):
    if not isinstance(entry, dict) or not _text(entry.get("path")):
        return False
    path = Path(entry["path"])
    if path.is_absolute() or ".." in path.parts:
        return False
    try:
        payload = read_raw(entry["path"])
    except (OSError, ValueError):
        return False
    return (len(payload) == entry.get("bytes")
            and hashlib.sha256(payload).hexdigest() == entry.get("sha256"))


def _check_file(doc, read_raw, v, shared_hosts):
    if not isinstance(doc, dict) or doc.get("schema") != SCHEMA or doc.get("suite") != "kyber":
        v.refuse(f"schema must be {SCHEMA} with suite kyber")
        return None
    if doc.get("upstream_repo") != UPSTREAM_REPO or doc.get("upstream_commit") != UPSTREAM_COMMIT:
        v.refuse(f"upstream must be {UPSTREAM_REPO} at {UPSTREAM_COMMIT}")
    tier = doc.get("evidence_tier")
    if tier not in TIERS:
        v.refuse(f"evidence_tier {tier!r} is not one of {TIERS}")
        return None
    if tier == "local_functional":
        v.refuse("local_functional is a functional check, never a public timed benchmark")
    if doc.get("public_reportable") is not (tier in PUBLIC_TIERS):
        v.refuse(f"public_reportable must be {tier in PUBLIC_TIERS} for {tier}")
    if not (doc.get("output_verified") is True and doc.get("validation_passed") is True
            and doc.get("refusal_reason") is None):
        v.refuse("the runner did not mark output_verified and validation_passed with no "
                 f"refusal_reason ({doc.get('refusal_reason')})")
    if not _text(doc.get("measured_at")):
        v.refuse("measured_at missing")
    harness = doc.get("harness") or {}
    if not (_text(harness.get("repo")) and HEX40.fullmatch(str(harness.get("commit")))
            and harness.get("dirty") is False):
        v.refuse("harness needs repo, a full commit and dirty false")

    subject = doc.get("subject") or {}
    release = subject.get("release") or {}
    if not (subject.get("name") == SUBJECT and _text(subject.get("version"))
            and HEX40.fullmatch(str(subject.get("hirsel_commit")))
            and HEX64.fullmatch(str(subject.get("hirsel_bin_sha256")))
            and _text(release.get("tag"))
            and release.get("source_commit") == subject.get("hirsel_commit")):
        v.refuse("subject needs name hirsel, version, hirsel_commit, hirsel_bin_sha256 and "
                 "release {tag, source_commit equal to hirsel_commit}")

    env = doc.get("environment") or {}
    client, server = env.get("client_host"), env.get("server_host")
    if not _text(env.get("topology")) or not _host(client) or not _host(server):
        v.refuse("environment needs topology and complete client_host and server_host")
    elif tier in PUBLIC_TIERS:
        names = {client["hostname"], server["hostname"]}
        if env["topology"] == "single-host-loopback" or shared_hosts is None or names & shared_hosts:
            v.refuse(f"{tier} cannot run on a loopback or on a shared host (deployment shared_hosts)")
        if tier == "self_hosted_paired" and client["hostname"] == server["hostname"]:
            v.refuse("self_hosted_paired needs separate client and server hosts")
    clock = env.get("clock") or {}
    if not (_text(clock.get("source")) and clock.get("shared_monotonic") is True
            and clock.get("separate_writer_reader_clients") is True):
        v.refuse("clock must be one shared monotonic clock with separate writer and reader")
    durability = env.get("durability") or {}
    if not (_text(durability.get("storage_backend")) and _text(durability.get("ack_contract"))
            and durability.get("fsync_equivalent") == "on"
            and durability.get("synchronous_commit_equivalent") == "on"):
        v.refuse("durability must state the ack contract with fsync and synchronous commit on")
    network = env.get("network") or {}
    rtt = network.get("tcp_rtt_ms") or {}
    if not (_text(network.get("transport")) and isinstance(network.get("tls"), bool)
            and _count(rtt.get("samples")) and rtt["samples"] > 0 and _dist(rtt)):
        v.refuse("network needs transport, tls and tcp_rtt_ms samples, p50 and p95")
    elif tier == "hosted" and network["tls"] is not True:
        v.refuse("hosted runs go over TLS (upstream)")
    pressure = env.get("backpressure") or {}
    if not (pressure.get("max_pending_default") == 64
            and pressure.get("max_pending_saturation") == 256
            and _text(pressure.get("drop_policy"))):
        v.refuse("backpressure must be upstream's maxPending 64 and 256 with a drop_policy")

    verification = doc.get("verification") or {}
    invariants = verification.get("invariants_checked")
    if not (verification.get("verifier") == VERIFIER and _count(verification.get("cells_checked"))
            and verification["cells_checked"] > 0 and isinstance(invariants, list)
            and set(INVARIANTS) <= set(invariants) and _text(verification.get("verified_at"))):
        v.refuse(f"verification must be {VERIFIER} with cells checked and every invariant "
                 f"{INVARIANTS}")

    archives = {}
    raw = doc.get("raw_archives")
    if not isinstance(raw, list) or not raw:
        v.refuse("no raw_archives")
    elif read_raw is None:
        v.refuse("raw archive digests unchecked")
    else:
        for entry in raw:
            if _raw_ok(entry, read_raw):
                archives.setdefault(entry.get("workload"), []).append(entry["path"])
            else:
                v.refuse(f"raw archive {entry!r} is missing or differs from its digest")
    return tier, archives


def _scheduled(cells, rates):
    return isinstance(cells, dict) and all(
        isinstance(cells.get(r), dict) and _num(cells[r].get("delivered_pct"), 0, 100)
        and _num(cells[r].get("updates_per_sec"))
        and _dist(cells[r].get("from_send_ms"), ("p50",))
        for r in rates)


def _postgres_arms(w, arms, keys):
    """PostgreSQL-only arms are null with a scope note, or measured (a future paired run)."""
    for arm in keys:
        if arm not in arms:
            return False
        if arms[arm] is None:
            if not _text(w.get("postgres_only_scope_note")):
                return False
        elif not isinstance(arms[arm], dict):
            return False
    return True


def _workload_problem(name, w):
    """The first missing metric or broken invariant, or None."""
    if name == "leaderboard":
        iso = w.get("isolated") or {}
        if not (_count(iso.get("writes")) and iso["writes"] > 0
                and iso.get("delivered") == iso["writes"] and iso.get("repeated_snapshots") == 0):
            return "isolated writes must all be delivered with zero repeated snapshots"
        if not all(_dist(iso.get(k)) for k in ("from_send_ms", "write_reply_ms")):
            return "isolated from_send_ms and write_reply_ms need nonnegative p50 and p95"
        if not _delta(iso.get("reply_to_board_ms")):
            return "isolated reply_to_board_ms needs finite, ordered p50 and p95 (signed)"
        if not _scheduled(w.get("scheduled"), RATES):
            return f"scheduled needs rates {RATES} with delivered_pct, updates_per_sec, p50"
        if not _num(w["scheduled"]["60"].get("hz60_intervals_hit_pct"), 0, 100):
            return "scheduled 60 needs hz60_intervals_hit_pct"
        ceilings = w.get("delivery_ceilings") or {}
        if not all(_text(ceilings.get(k)) for k in ("gte_99_pct_rate", "gte_95_pct_rate",
                                                    "gte_50_pct_rate")):
            return "delivery_ceilings needs the 99, 95 and 50 percent rates"
    elif name == "rooms":
        if not (w.get("rooms") == 1000 and _count(w.get("writes")) and w["writes"] > 0):
            return "rooms must be the upstream 1,000 rooms with writes"
        if w.get("extra_snapshots") != 0 or w.get("unaffected_room_spurious_updates") != 0:
            return "extra snapshots or updates to unaffected rooms"
        if not all(_dist(w.get(k), QUANTILES) for k in ("from_send_ms", "write_reply_ms")):
            return "from_send_ms and write_reply_ms need nonnegative p50, p95, p99"
        if not _delta(w.get("reply_to_last_room_ms"), QUANTILES):
            return "reply_to_last_room_ms needs finite, ordered p50, p95, p99 (signed)"
    elif name == "multiwriter":
        if w.get("writers") != 8 or not _scheduled(w.get("scheduled"), WRITER_RATES):
            return f"8 writers with scheduled rates {WRITER_RATES}"
    elif name == "saturation":
        if w.get("max_pending") != 256:
            return "max_pending must be 256"
        for key in ("writers_1", "writers_8"):
            ramp = w.get(key)
            if not isinstance(ramp, dict) or not ramp or not all(
                    isinstance(c, dict) and _num(c.get("delivered_pct"), 0, 100)
                    for c in ramp.values()):
                return f"{key} needs a ramp of rates with delivered_pct"
    elif name == "wire_bandwidth":
        cells = w.get("cells") or {}
        for cell in BANDWIDTH_CELLS:
            c = cells.get(cell)
            if not (isinstance(c, dict) and _count(c.get("writes")) and c["writes"] > 0
                    and _num(c.get("tcp_bytes_per_change")) and c["tcp_bytes_per_change"] > 0
                    and c.get("repeats") == 0 and _num(c.get("from_send_p50_ms"))):
                return f"cell {cell} needs writes, tcp_bytes_per_change, zero repeats and p50"
    elif name == "unwatched_overhead":
        arms = w.get("arms") or {}
        for arm, queries in (("hirsel-idle", 0), ("hirsel-1000", 1000)):
            a = arms.get(arm)
            if not (isinstance(a, dict) and a.get("active_queries") == queries
                    and a.get("spurious_notifications") == 0
                    and all(_num(a.get(k)) for k in ("isolated_p50_ms", "isolated_p95_ms",
                                                     "sustained_writes_per_sec",
                                                     "sustained_p50_ms"))):
                return f"arm {arm} needs {queries} queries, zero spurious notifications, metrics"
        if not _postgres_arms(w, arms, ("pg_plain_replica", "pg_plain_logical")):
            return "PostgreSQL-only arms must be null with a postgres_only_scope_note"
    elif name == "contention":
        if w.get("concurrencies") != list(CONCURRENCIES):
            return f"concurrencies must be {list(CONCURRENCIES)}"
        arms = w.get("arms") or {}
        for arm, queries in (("hirsel-plain", 0), ("hirsel-1000", 1000)):
            a = arms.get(arm)
            if not isinstance(a, dict) or not all(
                    isinstance(a.get(str(c)), dict) and a[str(c)].get("active_queries") == queries
                    and all(_num(a[str(c)].get(k)) for k in ("writes_per_sec", "commit_p50_ms",
                                                             "commit_p95_ms"))
                    for c in CONCURRENCIES):
                return f"arm {arm} needs every concurrency with {queries} queries and metrics"
        if not _postgres_arms(w, arms, ("pg_notify_trigger",)):
            return "PostgreSQL-only arm must be null with a postgres_only_scope_note"
    return None


def check(doc, shared_hosts, read_raw=None):
    """read_raw(path) -> bytes resolves raw archive paths; without it nothing is green."""
    v = Verdict()
    checked = _check_file(doc, read_raw, v, shared_hosts)
    if checked is None:
        return v
    tier, archives = checked
    workloads = doc.get("workloads") if isinstance(doc.get("workloads"), dict) else {}
    for name in workloads:
        if name not in WORKLOADS:
            v.refuse(f"workload {name!r} is not an upstream workload")
    for name, (family, min_rounds) in WORKLOADS.items():
        group = f"{tier}/{name}"
        w = workloads.get(name)
        if not isinstance(w, dict):
            v.refuse(f"{group}: missing", group)
            continue
        if not _count(w.get("rounds")) or w["rounds"] < min_rounds:
            v.refuse(f"{group}: needs at least {min_rounds} rotated rounds", group)
            continue
        if not archives.get(name):
            v.refuse(f"{group}: no checked raw archive", group)
            continue
        problem = _workload_problem(name, w)
        if problem:
            v.refuse(f"{group}: {problem}", group)
            continue
        v.rows.append({"group": group, "case": group, "tier": tier, "workload": name,
                       "family": family, "subject": SUBJECT, "pairing": list(pairing(doc)),
                       "metrics": w})
    v.keep_reportable(lambda sid: sid == SUBJECT)
    return v


TITLES = {"hosted": "Hosted (one client host against a hosted endpoint over TLS)",
          "self_hosted_paired": "Self-hosted paired (dedicated client and server hosts)"}
SHOWN = 10
SCHEDULED = ["Rate", "Delivered", "Updates/s", "From send p50"]
POSTGRES_ONLY = {"unwatched_overhead": ("pg_plain_replica", "pg_plain_logical"), "contention": ("pg_notify_trigger",)}


def _cell(text):
    line = " ".join(str(text).split())
    if len(line) > 240:
        line = line[:240] + "…"
    return line.translate(str.maketrans({"<": "&lt;", ">": "&gt;", "|": "\\|", "`": "\\`"}))


def _ms(value):
    return f"{value:,.2f} ms"


def _delta_ms(value):
    """A signed delta: an observer can see the result before the writer sees its reply."""
    text = f"{value:+,.2f}"
    return f"{'0.00' if text[1:] == '0.00' else text} ms"


def _rate(rate):
    return f"{int(rate):,}/s" if str(rate).isdigit() else _cell(rate)


def _table(header, rows):
    return "\n".join(["| " + " | ".join(header) + " |", "| --- |" + " ---: |" * (len(header) - 1),
                      *("| " + " | ".join(row) + " |" for row in rows)])


def _reasons(reasons, tier):
    lines = [f"- {_cell(reason)}" for reason in reasons[:SHOWN]]
    if len(reasons) > SHOWN:
        lines.append(f"- {len(reasons) - SHOWN} more in `kyber/{tier}.json`")
    return "\n".join(lines)


def _scheduled_table(cells, rates):
    return _table(SCHEDULED, [[_rate(rate), f"{cells[rate]['delivered_pct']:.1f}%",
                               f"{cells[rate]['updates_per_sec']:,.1f}", _ms(cells[rate]["from_send_ms"]["p50"])]
                              for rate in rates])


def _postgres(w, name, columns):
    rows = [[f"`{arm}`", *["PostgreSQL only" if w["arms"][arm] is None else "not compared"] * columns]
            for arm in POSTGRES_ONLY[name]]
    note = w.get("postgres_only_scope_note")
    return rows, (f"\n\n{_cell(note)}" if _text(note) else "")


def _render(name, w):
    """The table of one checked workload. Only fields `check` validated are shown."""
    if name == "leaderboard":
        isolated, ceilings = w["isolated"], w["delivery_ceilings"]
        return (f"One write at a time ({isolated['writes']:,} writes, all delivered): from send p50"
                f" {_ms(isolated['from_send_ms']['p50'])}, p95 {_ms(isolated['from_send_ms']['p95'])} · write reply"
                f" p50 {_ms(isolated['write_reply_ms']['p50'])} · reply to board p50"
                f" {_delta_ms(isolated['reply_to_board_ms']['p50'])} · 60 Hz intervals hit"
                f" {w['scheduled']['60']['hz60_intervals_hit_pct']:.1f}% · delivery ceilings ≥99%"
                f" {_cell(ceilings['gte_99_pct_rate'])}, ≥95% {_cell(ceilings['gte_95_pct_rate'])}, ≥50%"
                f" {_cell(ceilings['gte_50_pct_rate'])}\n\n" + _scheduled_table(w["scheduled"], RATES))
    if name == "rooms":
        return _table(["Rename", "From send p50", "p95", "p99", "Write reply p50", "Reply to last room p50",
                       "Extra snapshots", "Unaffected room updates"],
                      [[f"{w['writes']:,} writes across 1,000 rooms",
                        *(_ms(w["from_send_ms"][p]) for p in ("p50", "p95", "p99")),
                        _ms(w["write_reply_ms"]["p50"]), _delta_ms(w["reply_to_last_room_ms"]["p50"]), "0", "0"]])
    if name == "multiwriter":
        return "8 concurrent writers:\n\n" + _scheduled_table(w["scheduled"], WRITER_RATES)
    if name == "saturation":
        def ramp(cells):
            order = sorted(cells, key=lambda rate: (not str(rate).isdigit(), int(rate) if str(rate).isdigit() else 0,
                                                    str(rate)))
            return _table(["Rate", "Delivered"], [[_rate(rate), f"{cells[rate]['delivered_pct']:.1f}%"]
                                                  for rate in order])
        return (f"1 writer, {w['max_pending']} pending:\n\n{ramp(w['writers_1'])}\n\n"
                f"8 writers, {w['max_pending']} pending:\n\n{ramp(w['writers_8'])}")
    if name == "wire_bandwidth":
        cells = w["cells"]
        return _table(["Cell", "Writes", "TCP bytes/change", "Repeats", "From send p50"],
                      [[f"`{cell}`", f"{cells[cell]['writes']:,}", f"{cells[cell]['tcp_bytes_per_change']:,.1f}", "0",
                        _ms(cells[cell]["from_send_p50_ms"])] for cell in BANDWIDTH_CELLS])
    if name == "unwatched_overhead":
        rows = [[f"`{arm}`", f"{w['arms'][arm]['active_queries']:,}", _ms(w["arms"][arm]["isolated_p50_ms"]),
                 _ms(w["arms"][arm]["isolated_p95_ms"]), f"{w['arms'][arm]['sustained_writes_per_sec']:,.1f}",
                 _ms(w["arms"][arm]["sustained_p50_ms"]), "0"] for arm in ("hirsel-idle", "hirsel-1000")]
        postgres, note = _postgres(w, name, 6)
        return _table(["Arm", "Live queries", "Isolated p50", "Isolated p95", "Sustained writes/s", "Sustained p50",
                       "Spurious"], rows + postgres) + note
    rows = [[f"`{arm}`", *(f"{w['arms'][arm][str(c)]['writes_per_sec']:,.0f}/s, p50"
                           f" {_ms(w['arms'][arm][str(c)]['commit_p50_ms'])}" for c in CONCURRENCIES)]
            for arm in ("hirsel-plain", "hirsel-1000")]
    postgres, note = _postgres(w, name, len(CONCURRENCIES))
    return _table(["Arm", *(f"{c} writer{'s' if c != 1 else ''}" for c in CONCURRENCIES)], rows + postgres) + note


def _tier(state, tier, shared_hosts):
    title = f"### {TITLES[tier]}"
    root = (state / "kyber").resolve()
    try:
        doc = json.loads((root / f"{tier}.json").read_bytes())
    except FileNotFoundError:
        return f"{title}\n\nKyber {tier} · absent · no results at upstream {UPSTREAM_COMMIT[:12]}, so nothing is measured"
    except ValueError:
        doc = None

    def read_raw(path):
        target = (root / path).resolve()
        wire.require(target.is_relative_to(root), "raw path leaves the results directory")
        return target.read_bytes()

    verdict = Verdict()
    try:
        verdict = check(doc, shared_hosts, read_raw)
    except (AttributeError, KeyError, TypeError, ValueError) as error:
        verdict.refuse(f"malformed results: {error}")
    if isinstance(doc, dict) and doc.get("evidence_tier") != tier:
        verdict.refuse(f"kyber/{tier}.json holds evidence tier {doc.get('evidence_tier')!r}")
    whole = [message for group, _, message, _ in verdict.refusals if group is None]
    if whole or not isinstance(doc, dict):
        return (f"{title}\n\nKyber {tier} · refused, not reported · {len(whole)} reason{'s' if len(whole) != 1 else ''}"
                f"\n\n{_reasons(whole, tier)}")
    env, subject, verification = doc["environment"], doc["subject"], doc["verification"]
    client, server, network = env["client_host"], env["server_host"], env["network"]
    rtt = network["tcp_rtt_ms"]
    parts = [title,
             f"Kyber {tier} · {'measured' if verdict.green else 'partly refused'} {_cell(doc['measured_at'])} ·"
             f" Hirsel {_cell(subject['version'])} at {subject['hirsel_commit'][:12]} ·"
             f" {verification['cells_checked']:,} cells checked against the raw archives by `{VERIFIER}`",
             f"Placement · {_cell(env['topology'])} · client {_cell(client['hostname'])} ({_cell(client['cpu_model'])},"
             f" {client['cpus']} CPUs) · server {_cell(server['hostname'])} ({_cell(server['cpu_model'])},"
             f" {server['cpus']} CPUs) · {_cell(network['transport'])}{' over TLS' if network['tls'] else ''}, TCP RTT"
             f" p50 {_ms(rtt['p50'])}, p95 {_ms(rtt['p95'])} over {rtt['samples']:,} samples · durable commits"
             f" ({_cell(env['durability']['storage_backend'])})"]
    rows = {row["workload"]: row for row in verdict.rows}
    for name, (family, _) in WORKLOADS.items():
        if name in rows:
            body = _render(name, rows[name]["metrics"])
        else:
            reasons = [message for group, _, message, _ in verdict.refusals if group == f"{tier}/{name}"]
            body = "Refused, not reported:\n" + _reasons(reasons or ["no checked result"], tier)
        parts.append(f"#### {family}: `{name}`\n\n{body}")
    return "\n\n".join(parts)


def section(state):
    """The Kyber section of PERF.md from `STATE/kyber/<tier>.json` and the raw archives beside them."""
    shared_hosts = wire.shared_hosts(state)
    local = (state / "kyber/local_functional.json").exists()
    return "\n\n".join([
        f"## reylosql/kyber live queries at {UPSTREAM_COMMIT}",
        "Hirsel's own measurements per evidence tier. Hosted and self-hosted paired results never share a table,"
        " and no row compares machines, so Kyber's published numbers from other hosts are not set beside them.",
        *(_tier(state, tier, shared_hosts) for tier in PUBLIC_TIERS),
        "Local functional · " + ("a functional run is on file; " if local else "")
        + "functional runs are never reported as a public timed score"])
