#!/usr/bin/env python3
"""The staged toolchain captures HPROF v1 by attach and run, and every reader accepts the capture."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

SPIN = "local/app@1/main/spin"
MANIFEST = """pkg_v1.Package(
    name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(grants: Some([Stdout]))),
)
"""
PROGRAM = """pub fn main(out: Stdout) -> Result[(), WriteError] waits {
    let n = spin(200000000)
    stdout.write(out, if n == 7 { "seven\\n" } else { "done\\n" })
}

pub fn spin(n: u64) -> u64 {
    let mut acc: u64 = 0
    let mut i: u64 = 0
    while i < n {
        acc = (acc + i * 3) % 1000003
        i = i + 1
    }
    acc
}
"""
ALLOC_PROGRAM = """pub fn main(out: Stdout) -> Result[(), WriteError] waits {
    let mut total: u64 = 0
    for i in 0u64 .. 200u64 {
        let mut xs: List[u64] = list.with_capacity(65536u64 + i)
        list.push(mut xs, i)
        total = total + list.len(xs)
    }
    stdout.write(out, if total == 7 { "seven\\n" } else { "done\\n" })
}
"""
READERS = (["summary"], ["tail"], ["schema"], ["stages"], ["units"], ["losses"], ["top"],
           ["timeline"], ["annotate", SPIN], ["callers", SPIN], ["callees", SPIN])


def prof(hirsel, work, env, *args):
    return subprocess.run([hirsel, "prof", *map(str, args)], cwd=work, env=env,
                          capture_output=True, text=True)


def query(hirsel, work, env, command, profile, *rest):
    p = prof(hirsel, work, env, command, profile, *rest, "--json")
    assert p.returncode == 0, f"prof {command}: {p.stderr}"
    return json.loads(p.stdout)


def attach(hirsel, work, env):
    workload = """
import select
import sys
print('ready', flush=True)
while not select.select([sys.stdin], [], [], 0)[0]:
    pass
"""
    profile = work / "attach.hprof"
    with subprocess.Popen([sys.executable, "-c", workload], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as child:
        try:
            assert child.stdout.readline() == b"ready\n"
            p = prof(hirsel, work, env, "attach", child.pid, "--duration", "0.5",
                     "--pmu", "cpu-clock", "--out", profile)
            assert p.returncode == 0, p.stderr
        finally:
            child.stdin.close()
    summary = query(hirsel, work, env, "summary", profile)["result"]["result"]
    samples = sum(row["sample_count"] for row in summary["hotspots"].get("cpu-clock", []))
    assert samples > 0, f"no CPU samples from attached process {child.pid}"


def run(hirsel, work, env):
    app = work / "app"
    app.mkdir()
    (app / "hirsel.hcfg").write_text(MANIFEST)
    (app / "main.hirsel").write_text(PROGRAM)
    profile = work / "run.hprof"
    p = prof(hirsel, app, env, "run", ".", "--out", profile)
    assert p.returncode == 0 and p.stdout == "done\n", p.stdout + p.stderr
    assert profile.read_bytes().startswith(b"HPROF\0\0\x01")

    for command, *rest in READERS:
        report = query(hirsel, work, env, command, profile, *rest)
        assert report.get("exit_class", "ok") == "ok", (command, report)
    refused = prof(hirsel, work, env, "peak-mem", profile)
    assert refused.returncode == 2 and "no memory capture" in refused.stderr, refused.stderr

    # The program spends its time in one loop, so that function holds most leaf samples.
    rows = query(hirsel, work, env, "top", profile, "--limit", "1000")["result"]["result"]["rows"]
    total = sum(row["self_total"] for row in rows)
    assert rows[0]["function"] == SPIN and rows[0]["self_total"] * 10 > total * 9, rows

    # The supervisor only drains perf rings while the target burns a whole CPU.
    quality = query(hirsel, work, env, "summary", profile)["result"]["quality"]
    assert 0 <= quality["profiler_cpu_pct"] < 25, quality

    # A capture compared with itself has no changed functions.
    same = query(hirsel, work, env, "diff", profile, profile)["result"]["result"]
    assert all(row["delta"] == 0 for row in same["rows"]), same["rows"]

    html = work / "run.html"
    p = prof(hirsel, work, env, "view", profile, "-o", html)
    assert p.returncode == 0 and html.stat().st_size > 0, p.stderr
    pprof = work / "run.pb"
    p = prof(hirsel, work, env, "export", profile, "--format", "pprof", "--out", pprof)
    assert p.returncode == 0 and SPIN.encode() in pprof.read_bytes(), p.stderr

    # Folded stacks ending in the loop carry the loop's whole self cost.
    folded = work / "run.folded"
    p = prof(hirsel, work, env, "export", profile, "--format", "folded", "--out", folded)
    assert p.returncode == 0, p.stderr
    stacks = [line.rsplit(" ", 1) for line in folded.read_text().splitlines()]
    leaf = sum(int(weight) for stack, weight in stacks if stack.split(";")[-1] == SPIN)
    assert leaf == rows[0]["self_total"], (leaf, rows[0])


def mem_rate(hirsel, work, env):
    app = work / "alloc"
    app.mkdir()
    (app / "hirsel.hcfg").write_text(MANIFEST)
    (app / "main.hirsel").write_text(ALLOC_PROGRAM)
    profile = work / "mem.hprof"
    refused = prof(hirsel, app, env, "run", ".", "--set", "host.prof.mem_rate=1", "--out", profile)
    assert refused.returncode != 0 and "host.prof.mem_rate" in refused.stderr, refused.stderr
    p = prof(hirsel, app, env, "run", ".", "--mem", "--set", "host.prof.mem_rate=1", "--out", profile)
    assert p.returncode == 0 and p.stdout == "done\n", p.stdout + p.stderr
    report = query(hirsel, work, env, "peak-mem", profile, "--limit", "1000")["result"]
    assert report["quality"]["host.prof.mem_rate"] == 1, report["quality"]
    # A rate of one includes every allocation with probability one, so each
    # estimate is the observed traffic itself.
    table = report["result"]["allocations"]
    rows = [dict(zip(table["columns"], row)) for row in table["rows"]]
    assert rows, table
    for row in rows:
        assert row["estimated_count"] == row["observed_count"], row
        assert row["estimated_bytes"] == row["observed_bytes"], row


def main():
    hirsel = Path(os.environ["HIRSEL_TOOLCHAIN_BUNDLE"]).resolve() / "hirsel"
    with tempfile.TemporaryDirectory(prefix="prof-toolchain-") as tmp:
        work = Path(tmp)
        env = dict(os.environ, HIRSEL_JOBS=os.environ.get("HIRSEL_JOBS", "2"))
        attach(hirsel, work, env)
        run(hirsel, work, env)
        mem_rate(hirsel, work, env)
    print("prof toolchain: attach, run and sampled-memory captures read by every query and export")


if __name__ == "__main__":
    main()
