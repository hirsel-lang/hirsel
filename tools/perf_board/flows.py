"""The nightly run's flow producer: one bounded run of tools/perf_producers/run_flows.py per night on the installed
kit the night already built, published to STATE/flows/ by atomic rename under its UTC finish time.

Every attempt leaves a receipt in STATE/nightly/flows.json that the board shows beside the flow table, so a
skipped, refused, timed-out or failed run is visible and never looks like a fresh report."""

from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import signal
import subprocess
import sys

from lib.atomic import atomic_write_json, sync_dir
from perf_board import render

ROOT = Path(__file__).resolve().parents[2]
PRODUCER = ROOT / "tools/perf_producers/run_flows.py"
RUNS = 3
# Too little time for even one first Place build: record a skip rather than a certain timeout.
MIN_SECONDS = 5 * 60
# Newest reports kept; an older report survives while it is some flow's newest measurement.
KEPT = 14


def installed_kit(store, head):
    """HEAD's installed toolchain: the release toolchain the night's cross-place kit carries."""
    return store / head / "cross-place/kit/toolchain"


@contextmanager
def single_flight(root):
    """Yields True while this process holds the flow lock, False when another run holds it."""
    root.mkdir(parents=True, exist_ok=True)
    with (root / "flows.lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            yield False
            return
        yield True


def _produce(command, seconds, log):
    """Runs the producer in its own session; on timeout the whole group (dev servers, compilers) is killed."""
    with log.open("wb") as stream:
        proc = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=stream, stderr=stream,
                                start_new_session=True)
        try:
            return proc.wait(timeout=seconds)
        except BaseException:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait()
            raise


def _tail(log):
    lines = log.read_text(errors="replace").splitlines() if log.exists() else []
    return " ".join(lines[-1].split())[:300] if lines else "no output"


def refresh(state, kit, clock, *, night, head, seconds, command=None):
    """One flow run against `kit`, published as STATE/flows/<UTC finish>.json. Returns the receipt."""
    root = state / "nightly"
    started = clock.now()
    receipt = {"night": night, "head": head, "kit": str(kit), "started": f"{started:%Y-%m-%dT%H:%M:%SZ}",
               "finished": None, "outcome": None, "reason": None, "report": None}
    with single_flight(root) as held:
        if not held:
            receipt.update(outcome="busy", reason="another flow run holds the flow lock")
            return _record(root, receipt, clock)
        if not (kit / "hirsel").is_file():
            receipt.update(outcome="skipped", reason=f"no installed kit for HEAD {head[:12]}")
            return _record(root, receipt, clock)
        if seconds < MIN_SECONDS:
            receipt.update(outcome="skipped", reason=f"{int(seconds)} s left before the prep deadline")
            return _record(root, receipt, clock)
        run = root / "flows-run"
        run.mkdir(parents=True, exist_ok=True)
        for leftover in run.iterdir():
            leftover.unlink()
        out = run / "report.json"
        command = command or [sys.executable, str(PRODUCER)]
        try:
            status = _produce([*command, "--kit", str(kit), "--flows", "all", "--runs", str(RUNS),
                               "--out", str(out)], seconds, run / "producer.log")
        except subprocess.TimeoutExpired:
            receipt.update(outcome="timeout", reason=f"no report within {int(seconds)} s")
            return _record(root, receipt, clock)
        except OSError as error:
            receipt.update(outcome="failed", reason=str(error)[:300])
            return _record(root, receipt, clock)
        if status not in (0, 3) or not out.is_file():
            receipt.update(outcome="failed", reason=f"exit {status}: {_tail(run / 'producer.log')}")
            return _record(root, receipt, clock)
        try:
            rows = render.flow_report(out.read_bytes())["flows"]
            missing = sorted(render.FLOW_METRICS.keys() - rows.keys())
            blocked = [f"{name}: {row['blocked_reason']}" for name, row in rows.items() if row["status"] == "blocked"]
            if missing:
                raise ValueError(f"missing nightly flows: {missing}")
            if status and not blocked:
                raise ValueError(f"exit {status} without a blocked flow")
        except (KeyError, TypeError, ValueError) as error:
            receipt.update(outcome="refused", reason=str(error)[:300])
            return _record(root, receipt, clock)
        finished = clock.now()
        flows = state / "flows"
        flows.mkdir(exist_ok=True)
        target = flows / f"{finished:%Y-%m-%dT%H%M%SZ}.json"
        if target.exists():
            receipt.update(outcome="failed", reason=f"flows/{target.name} already exists")
            return _record(root, receipt, clock)
        os.replace(out, target)
        sync_dir(flows)
        receipt.update(outcome="failed" if blocked else "written", report=f"flows/{target.name}",
                       reason="; ".join(blocked) if blocked else None)
        prune(flows)
        return _record(root, receipt, clock)


def _record(root, receipt, clock):
    receipt["finished"] = f"{clock.now():%Y-%m-%dT%H:%M:%SZ}"
    atomic_write_json(root / "flows.json", receipt)
    return receipt


def prune(flows):
    """Keeps the KEPT newest reports and, for every flow, the newest report that measured it, so a flow newer
    reports block or omit keeps its last valid values. Touches only files named as reports."""
    named = sorted(path for path in flows.glob("*.json") if render.FLOW_NAME.fullmatch(path.name))
    keep = set(named[-KEPT:])
    measured = set()
    for path in reversed(named):
        try:
            report = render.flow_report(path.read_bytes())
        except (KeyError, OSError, TypeError, ValueError):
            continue
        fresh = {flow for flow, result in report["flows"].items() if result["status"] == "measured"} - measured
        if fresh:
            keep.add(path)
            measured |= fresh
    for path in named:
        if path not in keep:
            path.unlink()
    sync_dir(flows)

