"""Record and replay a Runner witness with Direct."""

import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

from contract_exec import lock_runner, runner_workspace

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = "tape_replay_fixture.hirsel"


def prepare(compiler, work, *, events=False):
    runner = runner_workspace(ROOT, compiler, work)
    path = runner / "hirsel.hdata"
    production, tests = path.read_text().split("    tests: Some(Tests(", 1)
    if events:
        dependencies, sources = tests.split("        sources: [", 1)
        extra = sources.split("\n        ],", 1)[0]
        bindings = dependencies.split("dependencies: Some([", 1)[1].split("\n        ]),", 1)[0]
        production = production.replace("    dependencies: [", "    dependencies: [" + bindings, 1)
        entry = "runner_event_witness"
    else:
        shutil.copyfile(ROOT / "core/tools" / FIXTURE, runner / FIXTURE)
        extra = f'("{FIXTURE}", "runner"),'
        entry = "witness_fixture"
    production = production.replace("    sources: [", "    sources: [" + extra, 1)
    path.write_text(production + f'    program: Some(Program(module: Some("runner"), function: Some("{entry}"))),\n)\n')
    return runner.relative_to(work), lock_runner(ROOT, compiler, runner)


def replay(compiler, package, inputs, tape, work, *, diagnose=False):
    flags = ["--diagnose"] if diagnose else []
    completed = subprocess.run([
        compiler, "tape", "replay", package, *inputs,
        "--tape", tape, "--backend", "direct",
        *flags,
    ], cwd=work, capture_output=True, text=True)
    verdicts = [line for line in completed.stderr.splitlines() if line.startswith("replay: ")]
    outcomes = [line for line in verdicts if " at " in line]
    if completed.returncode == 0:
        status = "clean"
    elif completed.returncode != 1 or not outcomes:
        status = "failed"
    elif all(line.startswith(("replay: Diverged(Schedule)", "replay: Truncated")) for line in outcomes):
        status = "inconclusive"
    else:
        status = "different"
    return {"status": status, "exit": completed.returncode, "verdicts": verdicts,
            "stderr": completed.stderr}


def check(compiler, runtime, work):
    package, flags = prepare(compiler, work)
    tape = work / "call.tape"
    inputs = [*flags, "--runtime", runtime, "--set", "build.root_limit=1073741824"]
    recorded = subprocess.run([
        compiler, "run", package, *inputs, "--backend", "direct", "--record", tape,
        "--grant", "Clock", "--grant", "Random", "--grant", "Stdout",
    ], cwd=work, stdout=subprocess.PIPE, check=True)
    if recorded.stdout != (42).to_bytes(8, "little"):
        raise ValueError("the recorded call did not return 42")
    result = replay(compiler, package, inputs, tape, work)
    source = work / package / FIXTURE
    source.write_text(source.read_text().replace("WITNESS_ADD: u64 = 1u64",
                                                 "WITNESS_ADD: u64 = 2u64"))
    control = replay(compiler, package, inputs, tape, work, diagnose=True)
    result["diagnose_control"] = control
    if (control["status"] != "different" or "replay: revision differs" not in control["verdicts"]
            or not any(line.startswith("replay: Diverged(Arg)") for line in control["verdicts"])):
        result["status"] = "failed"
    return result


def runner_events(compiler, runtime, work):
    package, flags = prepare(compiler, work, events=True)
    candidate = work / package / "runner-event-publication-law.hirsel"
    inputs = [*flags, "--runtime", runtime, "--set", "build.root_limit=1073741824"]
    original = candidate.read_text()
    command = [compiler, "run", package, *inputs, "--backend", "direct", "--grant", "Stdout",
               "--grant", "Stderr", "--grant", "Tasks"]
    tape = work / "events.tape"
    repeat_tape = work / "repeat.tape"

    def record(path):
        run = subprocess.run([*command, "--record", path], cwd=work, capture_output=True)
        if run.returncode or b"record: truncated" in run.stderr:
            raise ValueError("recording failed: " + run.stderr.decode(errors="replace"))
        if run.stdout[:8] != (651).to_bytes(8, "little") or len(run.stdout) <= 8:
            raise ValueError("missing timed-out disconnect row or Runner transcript")
        sequence = [line for line in run.stderr.decode(errors="replace").splitlines()
                    if line.startswith(("runner event witness: ", 'data: {"version":'))]
        if len(sequence) != 3:
            raise ValueError(f"missing Runner event sequence: {sequence}")
        return run.stdout, sequence

    transcript, sequence = record(tape)
    if record(repeat_tape) != (transcript, sequence):
        raise ValueError("fixed-seed Runner transcripts differ")
    for line in sequence:
        print(line, flush=True)
    replays = {
        recording.name: replay(compiler, package, inputs, recording, work)
        for recording in (tape, repeat_tape)
    }
    result = dict(replays[tape.name])
    result["replays"] = replays
    if any(outcome["status"] != "clean" for outcome in replays.values()):
        result["status"] = "failed"
        return result
    result["transcript_bytes"] = len(transcript)
    result["sequence"] = sequence
    hook_write = "stdout.write_bytes(out, encoded_u64(int.widen(timed_row)))"
    hook_line = original[:original.index(hook_write)].count("\n") + 1
    # The Front shares the witness Unit, so its CONN_SEND (165) observes
    # the changed event before the timeout row reaches stdout.
    front_send = (
        r"\[event \d+: frame OP; expected task=(\d+) op=165 object=(\d+) args=redacted; "
        r"observed task=\1 op=165 object=\2 args=redacted\]$"
    )
    for name, old, new, site in [
        ("payload", "WITNESS_PAYLOAD: u8 = 65u8", "WITNESS_PAYLOAD: u8 = 66u8", front_send),
        ("close_reason", "WITNESS_TIMEOUT: CloseCause = TimedOut", "WITNESS_TIMEOUT: CloseCause = PeerLost",
         re.escape(f"{candidate.name}:{hook_line}:")),
    ]:
        if original.count(old) != 1:
            raise ValueError(f"missing unique {name} control")
        candidate.write_text(original.replace(old, new))
        control = replay(compiler, package, inputs, tape, work, diagnose=True)
        result[name] = control
        if control["exit"] != 1 or "replay: revision differs" not in control["verdicts"] or not any(
                line.startswith("replay: Diverged(Arg) at ") and re.search(site, line)
                for line in control["verdicts"]):
            result["status"] = "failed"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--runner-events", action="store_true")
    args = parser.parse_args()
    try:
        law = runner_events if args.runner_events else check
        result = law(args.compiler.resolve(), args.runtime.resolve(), args.work.resolve())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        result = {"status": "failed", "reason": str(error)}
        print(f"second witness: {error}", file=sys.stderr)
    args.receipt.write_text(json.dumps(result) + "\n")
    return int(result["status"] in ("different", "failed"))


if __name__ == "__main__":
    sys.exit(main())
