"""The validated result contract for vx-lang/SpeedTest results (`hirsel-speedtest/results/1`).

This file is shared byte for byte by hirsel-benchmarks `tools/speedtest_contract.py` (the release
manifest and the runner's qualification) and Hirsel `tools/perf_board/speedtest_contract.py` (the
performance board). Both test suites run the same fixture suite through it. Change both copies in
one step. A consumer supplies only its host policy and its rendering.

The runner writes one results file per run. Consumers use the rows and statistics `check()`
recomputes from verified raw samples, never the file's own `qualified` flag, refusal list,
medians or ratios. A file the runner marked unqualified still yields whatever can be verified.

Refusal scopes (a refusal is always recorded, so a partial file is never green):
- file: wrong schema, upstream pin, profile, harness, rounds, selection or missing isolation
  evidence, a host the consumer never times on, or subjects measured on another host.
- group: rust (the baseline every row is compared with) is missing or unverified, or the
  group's rounds are out of their declared order. Nothing in that group is reported.
- task: the task is missing, its input or oracle differs from upstream, or rust failed it.
  That task's rows are withheld; the group's other tasks stay reportable.
- subject: a Hirsel backend or another external peer is unavailable or failed a check, for one
  task or for every task. Only its own rows are withheld. Without verified vx output for a task,
  every row of that task has ratio_vs_vx null; a declared vx ratio there is refused.

Direct scores (summary["groups"][group]["scores"]) exist only for a Hirsel backend whose rows
cover all tasks of the group (10 benchmarks_game, 7 benchlang). The geomean against vx exists
only when vx is verified for all of them too.

Fastest-peer view (summary["fastest_peer"], Benchmarks Game only). For each task and each Hirsel
backend separately, H is that backend's median and P the lowest median of the eight external
entries in EXTERNAL. A task carries a claim only when all eight external entries and H are
verified in this file. Missing peers, invalid outputs, unmatched or misordered rounds and mixed
machines suppress the claim; the task still shows the fastest verified entry, marked partial.
Each claim has a 95% interval for H/P from BOOTSTRAP resamples of whole measured rounds (the
same rounds for every subject, the fastest peer reselected in each resample) and a
classification against EQUIVALENCE_BAND: win when the interval lies below it, loss when above,
tie when inside, otherwise inconclusive. The median rank stays separate from the class. The
score exp(mean(log(H/P))) exists only with claims on all ten tasks in a run that selected the
complete suite. A receipt from before the eight-entry field (rust and vx only) stays valid for
its direct rows and is always partial here.

Trends: summary["trend"]["competition"] digests everything that defines the comparison (host,
pinned CPUs, round design, every external entry's toolchain, flags and runtime). A series is
continuous only within one competition id; a new id is a measurement break. Each backend point
also names its compiler commit.

Oracles: Benchmarks Game outputs are the sha256 values of upstream
suites/benchmarksgame/expected.json at the pinned commit. mandelbrot is `exact: false` there:
bg.py (lines 9-11) says the site checks it only at n=200 and that correct programs differ from
C at n=16000 where rounding decides. So mandelbrot needs the exact upstream n=200 output
(mandelbrot/200_out) and, at n=16000, a valid P4 PBM of the exact size whose sha256 and
bytes_different_from_c (against the C gcc-6 reference) are recorded and agree, under an audit
bound. benchLANG has no expected file upstream; its checksums come from the pinned
suites/benchlang/rust/bench.rs.
"""
import hashlib
import json
import math
import random
import re
import statistics

SCHEMA = "hirsel-speedtest/results/1"
UPSTREAM = {"repo": "https://github.com/vx-lang/SpeedTest",
            "commit": "4daebb56d36606e16f4969b088f144f420bd98e6"}
MIN_ROUNDS = 3
GAME, BENCH = "benchmarks_game", "benchlang"
BASELINE = "rust"
VX = "vx"
CONTROLS = (BASELINE, VX)
HIRSEL_PREFIX = "hirsel-"
# The eight external entries of the Benchmarks Game, keyed as upstream bg.py names them.
EXTERNAL = ("c", "c-clang", "cpp", "java", "ocaml", "python", "rust", "vx")
NAMES = {"c": "C (gcc)", "c-clang": "C (clang)", "cpp": "C++ (g++)", "java": "Java", "ocaml": "OCaml",
         "python": "Python", "rust": "Rust", "vx": "Vx", "hirsel-llvm": "Hirsel LLVM",
         "hirsel-cranelift": "Hirsel Cranelift"}
# Subjects whose toolchain commit identifies the build: the others report a distribution version.
COMMITTED = (BASELINE, VX)
GROUP_CPUS = {GAME: 4, BENCH: 1}
ORDERS = ("alternating", "rotated")
STAT_TOLERANCE_MS = 0.001
RATIO_TOLERANCE = 1e-3
# Predeclared before any measurement: practical equivalence for H/P and the interval method.
EQUIVALENCE_BAND = (0.99, 1.01)
BOOTSTRAP = {"resamples": 2000, "level": 0.95, "seed": 20261219}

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
    GAME: {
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
    BENCH: {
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

    def reason(self, group, subject, case):
        """The first refusal message that withholds (group, subject, case), or None."""
        return next((m for g, s, m, c in self.refusals
                     if g is None or (g == group and s in (None, subject) and c in (None, case))),
                    None)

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
    (a Hirsel backend, another external entry) fails only its own rows."""
    return None if sid == BASELINE else sid


def groups_of(sid):
    """The groups a subject runs in: the six added external entries run the Benchmarks Game only;
    benchLANG compares Hirsel with rust and vx alone."""
    return (GAME,) if sid in EXTERNAL and sid not in CONTROLS else (GAME, BENCH)


def hirsel_releases(doc):
    """{subject id: release} of the Hirsel subjects, for the manifest's release filter."""
    subjects = doc.get("subjects") if isinstance(doc, dict) else None
    return {s["id"]: s.get("release") or {} for s in subjects or []
            if isinstance(s, dict) and str(s.get("id", "")).startswith(HIRSEL_PREFIX)}


def is_partial(doc):
    """Whether the runner recorded a targeted selection, which never yields a complete score."""
    selection = doc.get("selection") if isinstance(doc, dict) else None
    return isinstance(selection, dict) and selection.get("kind") == "partial"


def _check_file(doc, v, host_refusal):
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
    else:
        refusal = host_refusal(hostname)
        if refusal:
            v.refuse(f"host {hostname} never times this suite ({refusal})")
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
    if rounds.get("order") not in ORDERS:
        v.refuse("rounds.order must be 'alternating' (upstream: forward, then reversed) or "
                 "'rotated'")
    if not _is_int(rounds.get("measured")) or rounds["measured"] < MIN_ROUNDS:
        v.refuse(f"rounds.measured must be an integer >= {MIN_ROUNDS}")
    if not _is_int(rounds.get("warmup")) or rounds["warmup"] < 0:
        v.refuse("rounds.warmup must be a non-negative integer")
    if rounds.get("stopping_rule", "fixed") != "fixed":
        v.refuse("rounds.stopping_rule must be 'fixed': only a predeclared round count keeps "
                 "the interval honest")
    selection = doc.get("selection", {"kind": "complete"})
    if not isinstance(selection, dict) or selection.get("kind") not in ("complete", "partial"):
        v.refuse("selection.kind must be 'complete' or 'partial'")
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
        if not sid.startswith(HIRSEL_PREFIX) and sid not in EXTERNAL:
            v.refuse(f"subject {sid!r} is neither a Hirsel backend nor an external entry")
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
            for group in groups_of(sid):
                v.refuse(f"{sid} unavailable: {reason}", group, _scope(sid))
            continue
        if s.get("hostname") != hostname:
            v.refuse(f"{sid} was measured on {s.get('hostname')!r}, not {hostname!r}; compared "
                     "subjects never mix hosts")
        problems = []
        if not isinstance(s.get("version"), str) or not s["version"]:
            problems.append("version")
        if (sid in COMMITTED or sid.startswith(HIRSEL_PREFIX)) and (
                not isinstance(s.get("commit"), str) or not s["commit"]):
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
            for group in groups_of(sid):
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


def _costs(result, samples):
    """Peak RSS from the samples, the program's own artifact bytes and its shared runtime bytes
    (interpreter, JVM image or dynamic libraries), each None when the file does not record it."""
    rss = [s.get("max_rss_kb") for s in samples]
    shared = result.get("shared_runtime_bytes")
    return {"max_rss_kb": max(rss) if rss and all(_is_int(x) and x > 0 for x in rss) else None,
            "artifact_bytes": result["binary_bytes"] if _is_int(result.get("binary_bytes")) else None,
            "shared_runtime_bytes": shared if _is_int(shared) and shared >= 0 else None}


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
    return samples, dict(stats, **_costs(result, samples))


def _check_order(group, units, measured, order, v):
    """units: {(task, subject): {round: seq}}. One process is one seq: a single binary that runs
    several workloads (upstream benchLANG) reports one seq for all of them, and a program per
    workload reports one seq each. Within a round the processes ("slots", sorted by seq) must run
    in round 1's order when the round is odd and in reverse when it is even ('alternating'), or
    in a cyclic rotation of round 1's order ('rotated'). Each round must finish before the next
    starts, so every round is a complete matched round."""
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
        if order == "rotated":
            if len(slots) != len(base) or not any(slots == base[k:] + base[:k]
                                                  for k in range(len(base))):
                v.refuse(f"{group}: round {r} is not a rotation of the order of round 1", group)
                return
        elif slots != (base if r % 2 else list(reversed(base))):
            v.refuse(f"{group}: round {r} does not alternate the order of round 1", group)
            return


def geomean(values):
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
                "geomean_ratio_vs_rust": geomean([r["ratio_vs_rust"] for r in rows.values()]),
                "geomean_ratio_vs_vx": (geomean([r["ratio_vs_vx"] for r in rows.values()])
                                        if vx_complete else None)}
        summary["groups"][group] = {
            "tasks_total": len(specs),
            "tasks_reported": len({r["task"] for r in v.rows if r["group"] == group
                                   and r["subject"].startswith(HIRSEL_PREFIX)}),
            "scores": scores, "incomplete": incomplete}
    return summary


def _resamples(case, measured):
    """BOOTSTRAP['resamples'] lists of round indexes drawn with replacement. Seeded by the
    predeclared seed and the task alone, so every consumer and both backends draw the same
    rounds, and every subject in a resample keeps the rounds it shared with the others."""
    seed = hashlib.sha256(f"{BOOTSTRAP['seed']}:{case}".encode()).digest()
    rng = random.Random(int.from_bytes(seed[:8], "big"))
    return [[int(rng.random() * measured) for _ in range(measured)]
            for _ in range(BOOTSTRAP["resamples"])]


def _interval(hirsel, peers, resamples):
    """The central BOOTSTRAP['level'] interval of H/P over whole-round resamples, choosing the
    fastest peer again in each resample. Percentiles are order statistics: with B resamples the
    bounds are the floor(0.025 B)-th and the (ceil(0.975 B) - 1)-th of the sorted ratios."""
    ratios = []
    for picks in resamples:
        h = statistics.median([hirsel["samples_ms"][i] for i in picks])
        p = min(statistics.median([peer["samples_ms"][i] for i in picks]) for peer in peers)
        ratios.append(h / p)
    ratios.sort()
    tail = (1 - BOOTSTRAP["level"]) / 2
    return ratios[math.floor(tail * len(ratios))], ratios[math.ceil((1 - tail) * len(ratios)) - 1]


def classify(low, high):
    lower, upper = EQUIVALENCE_BAND
    if high < lower:
        return "win"
    if low > upper:
        return "loss"
    if lower <= low and high <= upper:
        return "tie"
    return "inconclusive"


def _missing_peer(v, subjects, peer, case):
    name = NAMES[peer]
    if peer not in subjects:
        return f"{name} not in this receipt"
    if subjects[peer].get("available") is not True:
        return f"{name} unavailable: {subjects[peer].get('missing_reason')}"
    return f"{name} withheld: {v.reason(GAME, peer, case) or 'no verified result'}"


def _fastest_task(v, rows, subjects, tid, sid, resamples):
    case = f"{GAME}/{tid}"
    hirsel = rows.get((tid, sid))
    if hirsel is None:
        reason = (f"{NAMES.get(sid, sid)} unavailable: {subjects[sid].get('missing_reason')}"
                  if subjects[sid].get("available") is not True
                  else v.reason(GAME, sid, case) or "no verified result")
        return {"claim": False, "reasons": [reason]}
    peers = {p: rows[(tid, p)] for p in EXTERNAL if (tid, p) in rows}
    reasons = [_missing_peer(v, subjects, p, case) for p in EXTERNAL if p not in peers]
    if not peers:
        return {"claim": False, "reasons": reasons}
    best = min(peers, key=lambda p: (peers[p]["median_ms"], EXTERNAL.index(p)))
    h, p = hirsel["median_ms"], peers[best]["median_ms"]
    ratio = h / p
    entry = {
        "claim": not reasons, "reasons": reasons, "peer": best,
        "peers_verified": [x for x in EXTERNAL if x in peers],
        "hirsel_ms": h, "peer_ms": p, "ratio": ratio, "percent": 100 * (ratio - 1),
        "direction": "less time" if ratio < 1 else "more time" if ratio > 1 else "same time",
        "median_rank": 1 + sum(row["median_ms"] < h for row in peers.values()),
        "field": 1 + len(peers),
        "hirsel_costs": {k: hirsel[k] for k in ("max_rss_kb", "artifact_bytes",
                                                "shared_runtime_bytes")},
        "peer_costs": {k: peers[best][k] for k in ("max_rss_kb", "artifact_bytes",
                                                   "shared_runtime_bytes")},
        "ratio_vs_rust": hirsel["ratio_vs_rust"], "ratio_vs_vx": hirsel["ratio_vs_vx"],
        "ci95": None, "classification": None}
    if entry["claim"]:
        low, high = _interval(hirsel, list(peers.values()), resamples)
        entry.update(ci95=[low, high], classification=classify(low, high))
    return entry


def _fastest_peer(v, subjects, doc, measured):
    rows = {(r["task"], r["subject"]): r for r in v.rows if r["group"] == GAME}
    partial = is_partial(doc)
    view = {"band": list(EQUIVALENCE_BAND), "bootstrap": dict(BOOTSTRAP), "external": list(EXTERNAL),
            "selection": "partial" if partial else "complete", "backends": {}}
    resamples = {tid: _resamples(f"{GAME}/{tid}", measured) for tid in TASKS[GAME]}
    for sid in sorted(s for s in subjects if s.startswith(HIRSEL_PREFIX)):
        tasks = {tid: _fastest_task(v, rows, subjects, tid, sid, resamples[tid])
                 for tid in TASKS[GAME]}
        claims = [tid for tid, entry in tasks.items() if entry["claim"]]
        refusals = []
        if partial:
            refusals.append("targeted partial run: it never replaces a complete score")
        if len(claims) != len(TASKS[GAME]):
            refusals.append(f"{len(claims)} of {len(TASKS[GAME])} tasks carry a complete "
                            "fastest-peer claim")
        view["backends"][sid] = {
            "tasks": tasks, "claims": len(claims), "score_refusals": refusals,
            "score": None if refusals else geomean([tasks[t]["ratio"] for t in claims])}
    complete = any(b["score"] is not None for b in view["backends"].values())
    view["status"] = "complete" if complete else "partial"
    return view


def competition(doc):
    """The id of the comparison this file belongs to. Timings are comparable across files only
    within one id; anything else is a measurement break."""
    host = doc.get("host") or {}
    rounds = doc.get("rounds") or {}
    subjects = {s.get("id"): s for s in doc.get("subjects") or [] if isinstance(s, dict)}
    key = {"upstream": UPSTREAM["commit"],
           "host": {k: host.get(k) for k in ("hostname", "cpu_model", "cpus", "memory_bytes",
                                             "kernel", "arch", "governor", "pinned_cpus")},
           "rounds": {k: rounds.get(k) for k in ("warmup", "measured", "order", "stopping_rule")},
           "external": {p: {k: subjects[p].get(k) for k in (
               "available", "version", "commit", "binary_sha256", "flags", "flags_by_group",
               "flags_by_task", "runtime_sha256", "runtime_options")}
               for p in EXTERNAL if p in subjects}}
    return hashlib.sha256(json.dumps(key, sort_keys=True).encode()).hexdigest()[:16]


def _trend(doc, subjects, view):
    return {"competition": competition(doc),
            "external": [p for p in EXTERNAL if p in subjects],
            "backends": {sid: {"backend": sid, "compiler_commit": subjects[sid].get("commit"),
                               "release": (subjects[sid].get("release") or {}).get("tag"),
                               "fastest_peer_score": view["backends"][sid]["score"]}
                         for sid in view["backends"]}}


def check(doc, host_refusal):
    """host_refusal(hostname) is the consumer's policy: the reason it never times on that host,
    or None."""
    v = Verdict()
    if not _check_file(doc, v, host_refusal):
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
    available = [sid for sid, s in subjects.items() if s.get("available") is True]
    for group, specs in TASKS.items():
        measured_ids = [sid for sid in available if group in groups_of(sid)]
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
                             for key, (samples, _) in verified.items()}, measured,
                     rounds.get("order"), v)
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
                for peer in CONTROLS:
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
    for row in v.rows:  # a control row withheld after the ratios were computed takes its ratio
        for peer in CONTROLS:
            if (row["case"], peer) not in shown:
                row[f"ratio_vs_{peer}"] = None
    v.summary = _summary(v, subjects)
    v.summary["fastest_peer"] = _fastest_peer(v, subjects, doc, measured)
    v.summary["trend"] = _trend(doc, subjects, v.summary["fastest_peer"])
    return v
