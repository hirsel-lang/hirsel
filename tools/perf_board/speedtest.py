"""The speedtest section of PERF.md, refusing by default.

`check` is hirsel-benchmarks `tools/speedtest.py` at 30891496 (and its shared `Verdict`)
ported rule for rule, so the page never reports what the release manifest refuses. The one
change: the deployment's shared_hosts replace the hostnames in source. Keep them in step.

Fail-closed validator for vx-lang/SpeedTest results (`hirsel-speedtest/results/1`).

The runner in speedtest/ writes one results file per run. This module is the only reader that
may turn that file into reported numbers: tools/manifest.py and the perf board call `check()`
and use the rows and statistics it recomputes, never the file's own `qualified` flag, refusal
list, medians or ratios. The runner marks a file unqualified whenever anything failed; that
does not withhold the parts this module can verify on its own.

Refusal scopes (a refusal is always recorded, so a partial file is never green):
- file: wrong schema, upstream pin, profile, harness, rounds, or missing isolation evidence,
  a reserved host, or subjects measured on another host. Nothing is reported.
- group: rust (the baseline every row is compared with) is missing or unverified, or the
  group's rounds are out of alternating order. Nothing in that group is reported.
- task: the task is missing, its input or oracle differs from upstream, or rust failed it.
  That task's rows are withheld; the group's other tasks stay reportable.
- subject: a Hirsel backend or vx is unavailable or failed a check, for one task or for every
  task. Only its own rows are withheld. Without verified vx output for a task, every row of
  that task has ratio_vs_vx null; a declared vx ratio there is refused as a fake ranking.

Complete-suite scores (verdict.summary["groups"][group]["scores"]) exist only for a subject
whose rows cover all tasks of the group (10 benchmarks_game, 7 benchlang). Its geomean against
vx exists only when vx is verified for all of them too. Per-task rows are partial results.

Oracles: Benchmarks Game outputs are the sha256 values of upstream
suites/benchmarksgame/expected.json at the pinned commit. mandelbrot is `exact: false` there:
bg.py (lines 9-11) says the site checks it only at n=200 and that correct programs differ from
C at n=16000 where rounding decides. So mandelbrot needs the exact upstream n=200 output
(mandelbrot/200_out) and, at n=16000, a valid P4 PBM of the exact size whose sha256 and
bytes_different_from_c (against the C gcc-6 reference) are recorded and agree, under an audit
bound. benchLANG has no expected file upstream; its checksums come from the pinned
suites/benchlang/rust/bench.rs.
"""
import json
import math
import re
import statistics

from perf_board import wire

SCHEMA = "hirsel-speedtest/results/1"
UPSTREAM = {"repo": "https://github.com/vx-lang/SpeedTest",
            "commit": "4daebb56d36606e16f4969b088f144f420bd98e6"}
MIN_ROUNDS = 3
BASELINE = "rust"
VX = "vx"
PEERS = (BASELINE, VX)
HIRSEL_PREFIX = "hirsel-"
GROUP_CPUS = {"benchmarks_game": 4, "benchlang": 1}
STAT_TOLERANCE_MS = 0.001
RATIO_TOLERANCE = 1e-3

INPUTS = {
    "fasta 5000000": "97197f5957a12f8a859ba7edff6d97994daa18afacd77db21fa68c6f2e447e38",
    "fasta 25000000": "3fcf4f78104c8a65ef210fe1d469f4e473456c791225f2f1f9114f4986aa09fa",
    "fasta 100000001": "6ff5be01f1b609244a9b4ff7b266e20841b7dd24cfe70a99f5ca515a6a5c199b",
}

# expected.json outputs.mandelbrot (exact false, made_by mandelbrot/c/mandelbrot.gcc-6.c) and the
# sha256 of suites/benchmarksgame/mandelbrot/200_out, the site's n=200 output.
PBM = {
    "header": "P4\n16000 16000\n",
    "output_bytes": 32000015,
    "reference": "c",
    "reference_sha256": "609262469ee6a0262ccd03932e557f745c9e7b997ad17835a02a0232a64807be",
    "small_check": {"args": ["200"], "stdin": None,
                    "expected_sha256":
                        "97610473750700638fc63d13cfa49d339b67c18e7f26b3f9c9acb61e746472d5"},
}
# Ours, not upstream's: rounding flips isolated boundary pixels, so a program whose n=16000
# image differs from C in more than 0.1% of its bytes is refused as wrong, not rounded.
PBM_MAX_BYTES_DIFFERENT = PBM["output_bytes"] // 1000

# group -> task id -> (args, stdin, validation_mode, expected output)
TASKS = {
    "benchmarks_game": {
        "binarytrees": (["21"], None, "sha256",
                        "341de11a51feab3d8122b4b5d6a68b038a2d14434aa9bc2372f39300bf5f48e1"),
        "fannkuchredux": (["12"], None, "sha256",
                          "4265a65135c506a68d90d6474003fb9030b7ee244a06c046bd89b3932a28ce20"),
        "fasta": (["25000000"], None, "sha256",
                  "3fcf4f78104c8a65ef210fe1d469f4e473456c791225f2f1f9114f4986aa09fa"),
        "knucleotide": (["0"], "fasta 25000000", "sha256",
                        "f8c042fe770dda8f870b967605ea40ca2e353f2bdf92e89a327209dd31d445c7"),
        "mandelbrot": (["16000"], None, "pbm", PBM["reference_sha256"]),
        "nbody": (["50000000"], None, "sha256",
                  "3e6c9ef9d26cfe312a4cd8e1b81b3f671b88fbce84de543e8c23c206a942504d"),
        "pidigits": (["10000"], None, "sha256",
                     "bdfa7b6c756d96492f472f97aee9cc139bee954d271eacedfd7ace5d2875f06c"),
        "regexredux": (["0"], "fasta 5000000", "sha256",
                       "a37e6da1d43b332d5c0f4fc25b76090e9095d4c97c25f1a7186385e87706e4af"),
        "revcomp": (["0"], "fasta 100000001", "sha256",
                    "015394eb6cf5459ffa64ba22e0211e342be1e0a3d46166212329736a96eca51f"),
        "spectralnorm": (["5500"], None, "sha256",
                         "f9d5b5e3eb7657cf1bbba4cc856651864df9cd9fd9a6be9b9bc5fcbb67150deb"),
    },
    "benchlang": {
        # args are the workload sizes upstream compiles in as constants (bench.rs), so a
        # program that takes them as arguments states them and a tiny run cannot pass.
        "primes": (["8000000"], None, "checksum", 539777),
        "fib": (["43"], None, "checksum", 433494437),
        "mandelbrot": (["2048"], None, "checksum", 199372603),
        "binarytrees": (["20", "16"], None, "checksum", 20767730538911),
        "knucleotide": (["3000000"], None, "checksum", 3705544958542),
        "text": (["2000", "4096"], None, "checksum", 79249098331),
        "dispatch": (["64000000"], None, "checksum", 11139141693),
    },
}
OUTPUT_FIELD = {"sha256": "output_sha256", "checksum": "checksum", "pbm": "output_sha256"}
EXPECTED_FIELD = {"sha256": "expected_sha256", "checksum": "expected_checksum",
                  "pbm": "reference_sha256"}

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


def _is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def _is_ms(value):
    return (isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and value > 0)


def _close(declared, actual, tolerance):
    return _is_ms(declared) and abs(declared - actual) <= tolerance


def _scope(sid):
    """rust is every row's baseline, so its failure takes the whole scope; any other subject
    (a Hirsel backend, vx) fails only its own rows."""
    return None if sid == BASELINE else sid


def _check_file(doc, v, shared_hosts):
    if not isinstance(doc, dict) or doc.get("schema") != SCHEMA:
        v.refuse(f"schema must be {SCHEMA}")
        return False
    if doc.get("upstream") != UPSTREAM:
        v.refuse(f"upstream must be exactly {UPSTREAM}")
    if doc.get("profile") != "full":
        v.refuse(f"profile {doc.get('profile')!r} is not a timed run; only 'full' is reported")
    harness = doc.get("harness") or {}
    if not (isinstance(harness.get("repo"), str) and HEX40.fullmatch(str(harness.get("commit")))
            and harness.get("dirty") is False):
        v.refuse("harness needs repo, a full commit and dirty false")
    host = doc.get("host") or {}
    hostname = host.get("hostname")
    if not isinstance(hostname, str) or not hostname:
        v.refuse("host.hostname missing")
    elif shared_hosts is None or hostname in shared_hosts:
        v.refuse(f"host {hostname} never times this suite (deployment shared_hosts)")
    if host.get("isolated") is not True:
        v.refuse("host.isolated must be true: no isolation evidence for the timed window")
    if host.get("kiln_executor_drained") is not True:
        v.refuse("host.kiln_executor_drained must be true for the timed window")
    load = host.get("load1_before")
    if not isinstance(load, (int, float)) or isinstance(load, bool) or not 0 <= load < 1:
        v.refuse(f"load1_before {load!r} must be below 1 before the first timed run")
    for key in ("cpu_model", "kernel", "arch"):
        if not isinstance(host.get(key), str) or not host.get(key):
            v.refuse(f"host.{key} missing")
    for key in ("cpus", "memory_bytes"):
        if not _is_int(host.get(key)) or host.get(key) <= 0:
            v.refuse(f"host.{key} missing")
    online = range(host["cpus"]) if _is_int(host.get("cpus")) else range(0)
    pinned = host.get("pinned_cpus") or {}
    for group, count in GROUP_CPUS.items():
        cpus = pinned.get(group)
        if (not isinstance(cpus, list) or len(cpus) != count or len(set(cpus)) != count
                or not all(_is_int(c) and c in online for c in cpus)):
            v.refuse(f"host.pinned_cpus.{group} must list {count} distinct online CPUs "
                     "(upstream taskset)")
    rounds = doc.get("rounds") or {}
    if rounds.get("order") != "alternating":
        v.refuse("rounds.order must be 'alternating' (upstream: forward, then reversed)")
    if not _is_int(rounds.get("measured")) or rounds["measured"] < MIN_ROUNDS:
        v.refuse(f"rounds.measured must be an integer >= {MIN_ROUNDS}")
    if not _is_int(rounds.get("warmup")) or rounds["warmup"] < 0:
        v.refuse("rounds.warmup must be a non-negative integer")
    if not isinstance(doc.get("measured_at"), str) or not doc["measured_at"]:
        v.refuse("measured_at missing")
    return True


def _subjects(doc, v):
    subjects = {}
    for s in doc.get("subjects") or []:
        sid = s.get("id") if isinstance(s, dict) else None
        if not isinstance(sid, str) or sid in subjects:
            v.refuse(f"subject id {sid!r} missing or duplicated")
            continue
        subjects[sid] = s
    if not any(s.startswith(HIRSEL_PREFIX) for s in subjects):
        v.refuse("no Hirsel subject")
    hostname = (doc.get("host") or {}).get("hostname")
    for sid, s in subjects.items():
        if s.get("available") is not True:
            reason = s.get("missing_reason")
            if not isinstance(reason, str) or not reason:
                v.refuse(f"{sid} is unavailable without a missing_reason")
            for group in TASKS:
                v.refuse(f"{sid} unavailable: {reason}", group, _scope(sid))
            continue
        if s.get("hostname") != hostname:
            v.refuse(f"{sid} was measured on {s.get('hostname')!r}, not {hostname!r}; compared "
                     "subjects never mix hosts")
        problems = []
        if not isinstance(s.get("version"), str) or not s["version"]:
            problems.append("version")
        if not isinstance(s.get("commit"), str) or not s["commit"]:
            problems.append("commit")
        if not HEX64.fullmatch(str(s.get("binary_sha256"))):
            problems.append("binary_sha256")
        if not isinstance(s.get("flags"), list):
            problems.append("flags")
        if sid.startswith(HIRSEL_PREFIX):
            release = s.get("release") or {}
            if (not isinstance(release.get("tag"), str) or not release["tag"]
                    or not HEX40.fullmatch(str(release.get("source_commit")))
                    or s.get("commit") != release.get("source_commit")):
                problems.append("release (tag and source_commit equal to commit)")
        if problems:
            for group in TASKS:
                v.refuse(f"{sid} lacks {', '.join(problems)}", group, _scope(sid))
    if BASELINE not in subjects:
        for group in TASKS:
            v.refuse(f"baseline peer {BASELINE} missing", group)
    if VX not in subjects:
        for group in TASKS:
            v.refuse(f"{VX} missing from subjects; record it with available false and a "
                     "missing_reason", group, VX)
    return subjects


def _check_task(group, tid, task, v):
    """Whether the task states upstream's input and oracle. Refuses the task otherwise."""
    args, stdin, mode, expected = TASKS[group][tid]
    case = f"{group}/{tid}"
    spec = {"args": args, "stdin": stdin}
    if task.get("input_spec") != spec:
        v.refuse(f"{case}: input_spec {task.get('input_spec')} is not {spec}", group, case=case)
        return False
    if task.get("input_sha256") != (INPUTS[stdin] if stdin else None):
        v.refuse(f"{case}: input_sha256 does not match the canonical input", group, case=case)
        return False
    if (task.get("validation_mode") != mode or task.get(EXPECTED_FIELD[mode]) != expected
            or task.get("tolerance") is not None):
        v.refuse(f"{case}: validation must be {mode} against the pinned oracle with no "
                 "tolerance", group, case=case)
        return False
    if mode == "pbm":
        caveat = task.get("rounding_caveat")
        if (task.get("small_check") != PBM["small_check"] or task.get("pbm_header") != PBM["header"]
                or task.get("output_bytes") != PBM["output_bytes"]
                or task.get("reference") != PBM["reference"]
                or not isinstance(caveat, str) or not caveat):
            v.refuse(f"{case}: needs upstream's exact n=200 check, the P4 16000x16000 header and "
                     "size, the C reference and a rounding_caveat", group, case=case)
            return False
    return True


def _check_output(mode, expected, result, samples):
    """The reason this result's output is not verified against the oracle, or None."""
    field = OUTPUT_FIELD[mode]
    if result.get("output_verified") is not True:
        return "output not verified"
    if mode != "pbm":
        if result.get(field) != expected:
            return "output does not match the pinned oracle"
        for sample in samples:
            if sample.get(field) != expected:
                return f"round {sample.get('round')} output does not match the pinned oracle"
        return None
    if result.get("small_output_sha256") != PBM["small_check"]["expected_sha256"]:
        return "n=200 output does not match upstream 200_out exactly"
    if result.get("pbm_header") != PBM["header"] or result.get("output_bytes") != PBM["output_bytes"]:
        return f"n=16000 output is not a P4 PBM of {PBM['output_bytes']} bytes"
    digest, different = result.get("output_sha256"), result.get("bytes_different_from_c")
    if not HEX64.fullmatch(str(digest)) or not _is_int(different) or different < 0:
        return "n=16000 output lacks output_sha256 or bytes_different_from_c: unaudited"
    if (different == 0) != (digest == PBM["reference_sha256"]):
        return (f"bytes_different_from_c {different} contradicts output_sha256 against the C "
                "reference")
    if different > PBM_MAX_BYTES_DIFFERENT:
        return (f"{different} bytes differ from C, above the {PBM_MAX_BYTES_DIFFERENT}-byte "
                "rounding bound")
    for sample in samples:
        if (sample.get("output_sha256") != digest
                or sample.get("bytes_different_from_c") != different):
            return f"round {sample.get('round')} gave another n=16000 output"
    return None


def _check_result(group, tid, mode, expected, sid, result, measured, v):
    """Returns (samples, stats), or None after recording a refusal."""
    case = f"{group}/{tid}"
    where = f"{case} {sid}"

    def refuse(message):
        v.refuse(f"{where}: {message}", group, _scope(sid), case)

    if not isinstance(result, dict):
        refuse("no result")
        return None
    if result.get("status") != "pass":
        refuse(f"status {result.get('status')!r} ({result.get('refusal_reason')})")
        return None
    if not HEX64.fullmatch(str(result.get("binary_sha256"))):
        refuse("binary_sha256 missing")
        return None
    samples = result.get("samples")
    if not isinstance(samples, list) or len(samples) != measured:
        refuse(f"needs exactly {measured} measured samples")
        return None
    if not all(isinstance(s, dict) and _is_int(s.get("round")) and _is_int(s.get("seq"))
               and _is_ms(s.get("ms")) for s in samples):
        refuse("sample needs integer round and seq and positive ms")
        return None
    problem = _check_output(mode, expected, result, samples)
    if problem:
        refuse(problem)
        return None
    rounds = sorted(s["round"] for s in samples)
    if rounds != list(range(1, measured + 1)):
        refuse(f"rounds {rounds} are not 1..{measured} once each")
        return None
    ms = sorted(s["ms"] for s in samples)
    stats = {"median_ms": statistics.median(ms), "min_ms": ms[0], "max_ms": ms[-1]}
    for key, actual in stats.items():
        if not _close(result.get(key), actual, STAT_TOLERANCE_MS):
            refuse(f"{key} {result.get(key)!r} differs from its samples ({actual})")
            return None
    return samples, stats


def _check_order(group, units, measured, v):
    """units: {(task, subject): {round: seq}}. One process is one seq: a single binary that runs
    several workloads (upstream benchLANG) reports one seq for all of them, and a program per
    workload reports one seq each. Within a round the processes ("slots", sorted by seq) must run
    in round 1's order when the round is odd and in reverse when it is even, and each round must
    finish before the next starts."""
    by_round = {}
    for unit, rounds in units.items():
        for r, seq in rounds.items():
            by_round.setdefault(r, {}).setdefault(seq, set()).add(unit)
    if sorted(by_round) != list(range(1, measured + 1)):
        v.refuse(f"{group}: round set is incomplete", group)
        return
    base = None
    previous_last = None
    for r in range(1, measured + 1):
        seqs = sorted(by_round[r])
        slots = [frozenset(by_round[r][seq]) for seq in seqs]
        if any(len({sid for _, sid in slot}) != 1 for slot in slots):
            v.refuse(f"{group}: round {r} gives one seq to two subjects", group)
            return
        if previous_last is not None and seqs[0] <= previous_last:
            v.refuse(f"{group}: round {r} overlaps round {r - 1}", group)
            return
        previous_last = seqs[-1]
        base = slots if base is None else base
        if slots != (base if r % 2 else list(reversed(base))):
            v.refuse(f"{group}: round {r} does not alternate the order of round 1", group)
            return


def _geomean(values):
    return math.exp(sum(math.log(x) for x in values) / len(values))


def _summary(v, subjects):
    vx = subjects.get(VX) or {}
    summary = {"peers": {VX: {"available": vx.get("available") is True,
                              "missing_reason": vx.get("missing_reason")
                              if vx.get("available") is not True else None}},
               "groups": {}}
    for group, specs in TASKS.items():
        by_subject = {}
        for row in v.rows:
            if row["group"] == group:
                by_subject.setdefault(row["subject"], {})[row["task"]] = row
        scores, incomplete = {}, {}
        for sid in sorted(s for s in subjects if s.startswith(HIRSEL_PREFIX)):
            rows = by_subject.get(sid, {})
            missing = sorted(set(specs) - set(rows))
            if missing:
                incomplete[sid] = missing
                continue
            vx_complete = set(by_subject.get(VX, {})) == set(specs)
            scores[sid] = {
                "tasks": len(specs),
                "geomean_ratio_vs_rust": _geomean([r["ratio_vs_rust"] for r in rows.values()]),
                "geomean_ratio_vs_vx": (_geomean([r["ratio_vs_vx"] for r in rows.values()])
                                        if vx_complete else None)}
        summary["groups"][group] = {
            "tasks_total": len(specs),
            "tasks_reported": len({r["task"] for r in v.rows if r["group"] == group
                                   and r["subject"].startswith(HIRSEL_PREFIX)}),
            "scores": scores, "incomplete": incomplete}
    return summary


def check(doc, shared_hosts, read_raw=None):
    """read_raw is accepted for the manifest's common call and unused: the per-sample output
    digests are SpeedTest's evidence, since its outputs (up to 1 GB) are not committed."""
    del read_raw
    v = Verdict()
    if not _check_file(doc, v, shared_hosts):
        return v
    subjects = _subjects(doc, v)
    rounds = doc.get("rounds") or {}
    measured = rounds.get("measured") if _is_int(rounds.get("measured")) else 0
    tasks = {}
    for task in doc.get("tasks") or []:
        key = (task.get("group"), task.get("id")) if isinstance(task, dict) else (None, None)
        if key in tasks:
            v.refuse(f"task {key} duplicated")
        tasks[key] = task
    for key in tasks:
        if key[0] not in TASKS or key[1] not in TASKS[key[0]]:
            v.refuse(f"task {key} is not an upstream task")
    measured_ids = [sid for sid, s in subjects.items() if s.get("available") is True]
    for group, specs in TASKS.items():
        verified = {}  # (tid, sid) -> (samples, stats)
        for tid, (_, _, mode, expected) in specs.items():
            case = f"{group}/{tid}"
            task = tasks.get((group, tid))
            if task is None:
                v.refuse(f"{case} missing", group, case=case)
                continue
            if not _check_task(group, tid, task, v):
                continue
            results = task.get("results") if isinstance(task.get("results"), dict) else {}
            for sid in measured_ids:
                checked = _check_result(group, tid, mode, expected, sid, results.get(sid),
                                        measured, v)
                if checked:
                    verified[(tid, sid)] = checked
        if v.refused(group, None):
            continue
        _check_order(group, {key: {s["round"]: s["seq"] for s in samples}
                             for key, (samples, _) in verified.items()}, measured, v)
        if v.refused(group, None):
            continue
        for tid in specs:
            case = f"{group}/{tid}"
            if v.refused(group, None, case):
                continue
            medians = {sid: verified[(tid, sid)][1]["median_ms"] for sid in measured_ids
                       if (tid, sid) in verified and not v.refused(group, sid, case)}
            for sid in measured_ids:
                if sid not in medians:
                    continue
                samples, stats = verified[(tid, sid)]
                task = tasks[(group, tid)]
                result = task["results"][sid]
                row = {"group": group, "case": case, "task": tid, "subject": sid, **stats,
                       "samples_ms": [s["ms"] for s in sorted(samples, key=lambda s: s["round"])]}
                if task["validation_mode"] == "pbm":
                    row.update(output_sha256=result["output_sha256"],
                               bytes_different_from_c=result["bytes_different_from_c"],
                               small_check="n=200 exact against upstream 200_out",
                               rounding_caveat=task["rounding_caveat"])
                for peer in PEERS:
                    declared = result.get(f"ratio_vs_{peer}")
                    if peer not in medians:
                        if declared is not None:
                            v.refuse(f"{case} {sid}: ratio_vs_{peer} {declared!r} declared "
                                     f"without verified {peer} output for this task", group,
                                     _scope(sid), case)
                        row[f"ratio_vs_{peer}"] = None
                        continue
                    ratio = medians[sid] / medians[peer]
                    if declared is not None and not (
                            isinstance(declared, (int, float)) and not isinstance(declared, bool)
                            and abs(declared - ratio) <= RATIO_TOLERANCE * ratio):
                        v.refuse(f"{case} {sid}: ratio_vs_{peer} {declared!r} differs from the "
                                 f"medians ({ratio:.6f})", group, _scope(sid), case)
                    row[f"ratio_vs_{peer}"] = ratio
                v.rows.append(row)
    v.keep_reportable(lambda sid: sid.startswith(HIRSEL_PREFIX))
    shown = {(r["case"], r["subject"]) for r in v.rows}
    for row in v.rows:  # a peer row withheld after the ratios were computed takes its ratio
        for peer in PEERS:
            if (row["case"], peer) not in shown:
                row[f"ratio_vs_{peer}"] = None
    v.summary = _summary(v, subjects)
    return v


TITLES = {"benchmarks_game": "Primary: Benchmarks Game (10 tasks)", "benchlang": "Separate: benchLANG (7 tasks)"}
COLUMNS = ("hirsel-llvm", "hirsel-cranelift", "rust", "vx")
NAMES = {"hirsel-llvm": "Hirsel LLVM", "hirsel-cranelift": "Hirsel Cranelift", "rust": "Rust", "vx": "Vx"}
RATIOS = [(sid, peer) for sid in COLUMNS if sid.startswith(HIRSEL_PREFIX) for peer in PEERS]
SHOWN = 10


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
    described = [f"{_name(sid)} {_cell(subjects[sid]['version'])}" if subjects[sid].get("available") is True
                 else f"{_name(sid)} unavailable ({_cell(subjects[sid].get('missing_reason'))})"
                 for sid in sorted(subjects, key=lambda sid: (sid not in COLUMNS, COLUMNS.index(sid)
                                                              if sid in COLUMNS else 0, sid))]
    described += [f"{NAMES[peer]} missing" for peer in PEERS if peer not in subjects]
    parts = [title,
             f"SpeedTest · {'measured' if verdict.green else 'partly refused'} {_cell(doc['measured_at'])} · full"
             f" profile · {rounds['measured']} alternating rounds after {rounds['warmup']} warmup · every reported"
             " output checked against the pinned oracle",
             f"Host · {_cell(host['hostname'])} · {_cell(host['cpu_model'])} · {host['cpus']} CPUs ·"
             f" {host['memory_bytes'] / 2**30:,.1f} GiB · {_cell(host['kernel'])} {_cell(host['arch'])} · isolated,"
             " executor drained, pinned CPUs, one host for every subject",
             "Subjects · " + " · ".join(described),
             "Cells are median wall time; a ratio is Hirsel / peer, above 1 is slower than the peer. A ratio is"
             " shown only against a peer result that passed with checked output."]
    parts += [_group(group, verdict, subjects) for group in TASKS]
    return "\n\n".join(parts)
