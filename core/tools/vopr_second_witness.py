"""Record and replay a Runner witness with the compiler."""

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


def replayed(command, work):
    completed = subprocess.run(command, cwd=work, capture_output=True, text=True)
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


def sealed(compiler, tape, transcript, work):
    """Replay `tape` from its retained image and compare what it prints with the recorded run."""
    outputs = work / f"{tape.stem}.replayed"
    result = replayed([compiler, "tape", "replay", tape, "--outputs", outputs.name], work)
    if result["status"] == "clean" and (outputs / "stdout").read_bytes() != transcript:
        result["status"] = "failed"
    return result


def changed(compiler, tape, package, flags, work):
    return replayed([compiler, "tape", "replay", tape, "--candidate", package, *flags], work)


def check(compiler, work):
    package, flags = prepare(compiler, work)
    tape = work / "call.tape"
    inputs = [*flags, "--set", "build.root_limit=1073741824"]
    recorded = subprocess.run([
        compiler, "run", package, *inputs, "--record", tape,
        "--grant", "Clock", "--grant", "Stdout",
    ], cwd=work, stdout=subprocess.PIPE, check=True)
    if recorded.stdout != (42).to_bytes(8, "little"):
        raise ValueError("the recorded call did not return 42")
    result = sealed(compiler, tape, recorded.stdout, work)
    source = work / package / FIXTURE
    source.write_text(source.read_text().replace("WITNESS_ADD: u64 = 1u64",
                                                 "WITNESS_ADD: u64 = 2u64"))
    control = changed(compiler, tape, package, flags, work)
    result["diagnose_control"] = control
    if (control["status"] != "different" or "replay: revision differs" not in control["verdicts"]
            or not any(line.startswith("replay: Diverged(Arg)") for line in control["verdicts"])):
        result["status"] = "failed"
    return result


def runner_events(compiler, work):
    package, flags = prepare(compiler, work, events=True)
    candidate = work / package / "runner-event-publication-law.hirsel"
    inputs = [*flags, "--set", "build.root_limit=1073741824"]
    original = candidate.read_text()
    command = [compiler, "run", package, *inputs, "--grant", "Clock",
               "--grant", "Tasks", "--grant", "Stdout"]
    tape = work / "events.tape"
    repeat_tape = work / "repeat.tape"

    def record(path):
        run = subprocess.run([*command, "--record", path], cwd=work, capture_output=True)
        if run.returncode or b"record: truncated" in run.stderr:
            raise ValueError("recording failed: " + run.stderr.decode(errors="replace"))
        if run.stdout[-8:] != (651).to_bytes(8, "little") or len(run.stdout) <= 8:
            raise ValueError("missing Runner transcript or timed-out disconnect row")
        return run.stdout

    transcript = record(tape)
    if record(repeat_tape) != transcript:
        raise ValueError("fixed-seed Runner transcripts differ")
    replays = {
        recording.name: sealed(compiler, recording, transcript, work)
        for recording in (tape, repeat_tape)
    }
    result = dict(replays[tape.name])
    result["replays"] = replays
    if any(outcome["status"] != "clean" for outcome in replays.values()):
        result["status"] = "failed"
        return result
    result["transcript_bytes"] = len(transcript)

    def write_site(call):
        if original.count(call) != 1:
            raise ValueError(f"missing unique {call}")
        line = original[:original.index(call)].count("\n") + 1
        return re.escape(f"{candidate.name}:{line}:")

    # The first write carries the packets and events, the second the rows the hooks left.
    for name, old, new, site in [
        ("payload", "WITNESS_PAYLOAD: u8 = 65u8", "WITNESS_PAYLOAD: u8 = 66u8",
         write_site("stdout.write_bytes(out, delivered)")),
        ("close_reason", "WITNESS_TIMEOUT: CloseCause = TimedOut", "WITNESS_TIMEOUT: CloseCause = PeerLost",
         write_site("stdout.write_bytes(out, rows)")),
    ]:
        if original.count(old) != 1:
            raise ValueError(f"missing unique {name} control")
        candidate.write_text(original.replace(old, new))
        control = changed(compiler, tape, package, flags, work)
        result[name] = control
        if control["exit"] != 1 or "replay: revision differs" not in control["verdicts"] or not any(
                line.startswith("replay: Diverged(Arg) at ") and re.search(site, line)
                for line in control["verdicts"]):
            result["status"] = "failed"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--runner-events", action="store_true")
    args = parser.parse_args()
    try:
        law = runner_events if args.runner_events else check
        result = law(args.compiler.resolve(), args.work.resolve())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        result = {"status": "failed", "reason": str(error)}
        print(f"second witness: {error}", file=sys.stderr)
    args.receipt.write_text(json.dumps(result) + "\n")
    return int(result["status"] in ("different", "failed"))


if __name__ == "__main__":
    sys.exit(main())
