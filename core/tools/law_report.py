from collections import Counter
from dataclasses import dataclass, field
from enum import StrEnum
from heapq import nlargest
import json
import math


TIMING_ORDER = (
    "pass_cache", "codegen", "link", "emit", "pre_emit", "unit_objects", "std_side", "settle",
    "test_staging", "assemble", "compile_check", "refusal_cases", "images", "discovery",
    "test_planning", "request_setup", "test_preparation", "body", "worker_startup",
    "worker_preparation", "worker_cleanup", "worker_process", "reporting", "scheduler",
)
STORE_OUTCOMES = ("hit", "miss", "error", "write")
SLOWEST_LOOKUPS = 32
TASK_EVENTS = ("started", "cache_hit", "cached", "executed", "checked", "stopped", "not_run")


class TestRefusal(ValueError):
    """The CLI refused the request before it could report any test rows."""

    def __init__(self, row):
        self.exit_code = row["exit"]
        self.error = row["error"]
        self.diagnostics = row.get("diagnostics", [])
        super().__init__(f"{self.error.get('code')}: {self.error.get('message')}")


def check_test_refusal(row):
    if (isinstance(row, dict) and row.get("v") == 2 and row.get("command") == "test"
            and type(row.get("exit")) is int and row["exit"] != 0
            and isinstance(row.get("error"), dict)
            and not (isinstance(row.get("result"), dict) and row["result"].get("tests"))):
        raise TestRefusal(row)


class Source(StrEnum):
    """Where a row's verdict came from: `source` on the `hirsel test --json` row."""
    EXECUTED = "executed"
    CACHED = "cached"
    CHECKED = "checked"  # a refusal case: compiled and compared, no body


class Terminal(StrEnum):
    """How one `result.tests` row ended, in `Summary::from_rows` precedence order.

    STOPPED refines Summary's `failed` bucket: the native launch stopped before the
    body ran (`source: executed`, `wall_ms: null`), so it carries no body evidence.
    """
    NOT_RUN = "not_run"
    TIMED_OUT = "timed_out"
    INCOMPLETE = "incomplete"
    STOPPED = "stopped"
    FAILED = "failed"
    CACHED = "cached"
    PASSED = "passed"

    @property
    def summary(self):
        return "failed" if self is Terminal.STOPPED else self.value

    @property
    def fails_run(self):
        """The run exits 1 (`finish.rs`: failed, timed_out or incomplete)."""
        return self.summary in ("failed", "timed_out", "incomplete")


@dataclass(frozen=True)
class Verdict:
    terminal: Terminal
    source: Source | None
    row: dict

    @property
    def definition(self):
        return self.row["definition"]

    @property
    def ran_body(self):
        """A body ran to a verdict in this invocation."""
        return self.source is Source.EXECUTED and self.terminal in (Terminal.PASSED, Terminal.FAILED)

    def describe(self):
        failure = self.row.get("failure")
        if isinstance(failure, dict):
            summary = ": ".join(str(failure[key]) for key in ("kind", "detail") if failure.get(key))
            summary = summary or json.dumps(failure, sort_keys=True)
            if failure.get("site"):
                summary = f"{summary} at {failure['site']}"
        elif failure:
            summary = str(failure)
        else:
            summary = "; ".join(str(item) for item in self.row.get("failures") or ())
        return f"{self.definition} ({summary})" if summary else self.definition


def verdict(row):
    """Classify one `result.tests` row exactly as `Summary::from_rows` buckets it."""
    if not isinstance(row, dict) or not isinstance(row.get("definition"), str):
        raise ValueError("test row without a definition")
    if row.get("not_run") is True:
        if row.get("passed") is not False or "source" in row:
            raise ValueError(f"not_run row {row['definition']} has a verdict")
        return Verdict(Terminal.NOT_RUN, None, row)
    try:
        source = Source(row.get("source"))
    except ValueError:
        raise ValueError(f"test row {row['definition']} has source {row.get('source')!r}") from None
    passed = row.get("passed")
    if type(passed) is not bool:
        raise ValueError(f"test row {row['definition']} has passed {passed!r}")
    elapsed = row.get("wall_ms")
    if row.get("timed_out") is True:
        terminal = Terminal.TIMED_OUT
    elif row.get("incomplete") is True:
        terminal = Terminal.INCOMPLETE
    elif source is Source.EXECUTED and elapsed is None:
        if passed:
            raise ValueError(f"executed pass {row['definition']} has no wall time")
        terminal = Terminal.STOPPED
    elif not passed:
        terminal = Terminal.FAILED
    elif source is Source.CACHED:
        terminal = Terminal.CACHED
    else:
        terminal = Terminal.PASSED
    if source is Source.EXECUTED and elapsed is not None and (
            type(elapsed) not in (int, float) or not 0 <= elapsed < math.inf):
        raise ValueError(f"test row {row['definition']} has wall_ms {elapsed!r}")
    return Verdict(terminal, source, row)


def verdicts(result):
    """The typed verdicts of a v2 `hirsel test --json` `result`."""
    if not isinstance(result, dict) or not isinstance(result.get("tests"), list):
        raise ValueError("test result without a tests array")
    return [verdict(row) for row in result["tests"]]


@dataclass
class Evidence:
    # Preserve file order. Timestamps from different workers can tie, and the
    # final tests array is in selection order, not completion order.
    records: list = field(default_factory=list)
    scheduled: dict | None = None
    phases: list = field(default_factory=list)
    open_phases: list = field(default_factory=list)
    torn: bool = False
    exit_code: int | None = None
    report: dict = field(default_factory=dict)
    tests: list = field(default_factory=list)

    def label(self, row):
        task = row.get("task")
        selector = (self.scheduled or {}).get(task)
        if selector is None:
            subject = f" {row['subject']}" if "subject" in row else ""
            return f"pid={row['pid']}{subject}"
        parts = [f"#{task}", selector["definition"]]
        for key in ("member", "seed", "engine"):
            if selector.get(key) is not None:
                parts.append(f"{key}={selector[key]}")
        return " ".join(parts)

    def progress(self):
        count = "unknown" if self.scheduled is None else len(self.scheduled)
        events = Counter(row["event"] for row in self.records if "event" in row)
        bodies = sum(row.get("begin") == "body" for row in self.records)
        completed = Counter(row["phase"] for row in self.phases)
        fields = [f"scheduled={count}", *(f"{name}={events[name]}" for name in TASK_EVENTS),
                  f"worker_startup={completed['worker_startup']}", f"body_started={bodies}",
                  f"body_finished={completed['body']}"]
        if self.phases:
            fields.append(f"last completed phase={self.phases[-1]['phase']}")
        last = next((row for row in reversed(self.records) if "event" in row), None)
        if last:
            fields.append(f"last task event={last['event']} ({self.label(last)})")
        if self.torn:
            fields.append("torn tail")
        fields.extend(f"open {row['begin']} ({self.label(row)})" for row in self.open_phases)
        return " · ".join(fields)


def read_test_report(path):
    evidence = Evidence()
    pending = {}
    workers = {}
    with path.open("rb") as stream:
        for number, line in enumerate(stream, 1):
            if not line.endswith(b"\n"):
                evidence.torn = True
                evidence.report, evidence.tests = {}, []
                break
            row = json.loads(line)
            if not isinstance(row, dict):
                raise ValueError(f"invalid record at {path}:{number}")
            envelope = (row.get("v") == 2 and isinstance(row.get("result"), dict)
                        and isinstance(row["result"].get("tests"), list))
            if evidence.report and (envelope or "phase" not in row or "begin" in row):
                raise ValueError(f"data after final envelope at {path}:{number}")
            check_test_refusal(row)
            if envelope:
                if row.get("command", "test") != "test" or ("exit" in row and type(row["exit"]) is not int):
                    raise ValueError(f"invalid test envelope at {path}:{number}")
                evidence.exit_code = row.get("exit")
                try:
                    if row["result"].get("mode") != "list":
                        evidence.tests = verdicts(row["result"])
                except ValueError as error:
                    raise ValueError(f"{error} at {path}:{number}") from None
                evidence.report = row["result"]
                continue
            evidence.records.append(row)
            if "scheduled" in row:
                if (type(row.get("first")) is not int or not isinstance(row["scheduled"], list)
                        or not all(isinstance(item, dict) and isinstance(item.get("definition"), str)
                                   for item in row["scheduled"])):
                    raise ValueError(f"invalid selection at {path}:{number}")
                if evidence.scheduled is None:
                    evidence.scheduled = {}
                for task, selector in enumerate(row["scheduled"], row["first"]):
                    if task in evidence.scheduled:
                        raise ValueError(f"duplicate scheduled task at {path}:{number}")
                    evidence.scheduled[task] = selector
            elif row.get("event") in TASK_EVENTS:
                if type(row.get("task")) is not int or row["task"] not in (evidence.scheduled or {}):
                    raise ValueError(f"unknown task at {path}:{number}")
            elif (name := row.get("begin", row.get("phase"))) in TIMING_ORDER:
                if not all(type(row.get(field)) is int for field in ("pid", "start_ns")) or (
                        "begin" not in row and (type(row.get("end_ns")) is not int
                                                or row["end_ns"] < row["start_ns"])):
                    raise ValueError(f"invalid phase at {path}:{number}")
                if name == "worker_process" and "begin" in row:
                    workers[row.get("span")] = row.get("task")
                if "worker" in row:
                    # A worker row names the worker_process span that launched it. A span that
                    # never started or already ended leaves the row without a task to report.
                    if row["worker"] not in workers:
                        raise ValueError(f"dangling worker span at {path}:{number}")
                    if workers[row["worker"]] is not None:
                        row["task"] = workers[row["worker"]]
                key = (name, row["pid"], row["start_ns"], row.get("span"), row.get("worker"))
                if "begin" in row:
                    if key in pending:
                        raise ValueError(f"duplicate phase start at {path}:{number}")
                    pending[key] = row
                else:
                    # Phases that enclose the report, such as test_planning, may end after it.
                    if pending.pop(key, None) is None and evidence.report:
                        raise ValueError(f"data after final envelope at {path}:{number}")
                    evidence.phases.append(row)
                    if name == "worker_process":
                        workers.pop(row.get("span"), None)
            else:
                raise ValueError(f"unknown test report record at {path}:{number}: {line[:500]!r}")
    evidence.open_phases = list(pending.values())
    return evidence


def phase_wall(phases):
    edges = []
    for row in phases:
        phase = row["phase"]
        edges.append((row["start_ns"], phase, 1))
        edges.append((row["end_ns"], phase, -1))
    wall = dict.fromkeys(TIMING_ORDER, 0)
    active = Counter()
    previous = 0
    for stamp, phase, delta in sorted(edges):
        if stamp > previous and active:
            owner = next(name for name in TIMING_ORDER if name in active)
            wall[owner] += stamp - previous
        active[phase] += delta
        if not active[phase]:
            del active[phase]
        previous = stamp
    return wall


def store_by_phase(phases):
    totals = {}
    for row in phases:
        if "store" not in row:
            continue
        store = row["store"]
        phase = totals.setdefault(row["phase"], {
            outcome: Counter() for outcome in STORE_OUTCOMES
        } | {"slowest": []})
        for outcome in STORE_OUTCOMES:
            phase[outcome].update(store[outcome])
        phase["slowest"] = nlargest(
            SLOWEST_LOOKUPS, phase["slowest"] + store["slowest"],
            key=lambda sample: (sample["elapsed_ns"], sample["start_ns"]),
        )
    return totals


def render_timing(evidence, wall_ns):
    report, phases = evidence.report, evidence.phases
    worker_elapsed = sum(row.row.get("wall_ms") or 0 for row in evidence.tests if row.source is Source.EXECUTED)
    if report and not phases and not evidence.open_phases:
        print(f"  elapsed {wall_ns / 1e9:.3f}s · test rows {worker_elapsed / 1000:.3f}s", flush=True)
        return
    durations = phase_wall(phases)
    counts = Counter(row["phase"] for row in phases)
    total = sum(durations.values())
    parts = [f"{phase}={duration / 1e9:.3f}s" for phase, duration in durations.items() if counts[phase]]
    body_elapsed = sum(row["end_ns"] - row["start_ns"] for row in phases if row["phase"] == "body")
    print(f"  phases (exclusive wall): {', '.join(parts)}", flush=True)
    store = {outcome: Counter() for outcome in STORE_OUTCOMES}
    for totals in store_by_phase(phases).values():
        for outcome in STORE_OUTCOMES:
            store[outcome].update(totals[outcome])
    work = ", ".join(f"{label}={store[outcome]['count']} "
                     f"({store[outcome]['elapsed_ns'] / 1e9:.3f}s)"
                     for outcome, label in zip(STORE_OUTCOMES, ("hits", "misses", "errors", "writes")))
    print(f"  measured {total / 1e9:.3f}s of {wall_ns / 1e9:.3f}s elapsed"
          f" · store work: {work} · completed bodies {body_elapsed / 1e9:.3f}s"
          f" · test rows {worker_elapsed / 1000:.3f}s", flush=True)
    if not report or evidence.open_phases:
        print(f"  progress: {evidence.progress()}", flush=True)
