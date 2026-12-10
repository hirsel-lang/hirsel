#!/usr/bin/env python3
"""The staged toolchain's public CLI can attach to a running process."""

import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile


def main():
    toolchain = Path(os.environ["HIRSEL_TOOLCHAIN_BUNDLE"]).resolve()
    workload = """
import select
import sys
print('ready', flush=True)
while not select.select([sys.stdin], [], [], 0)[0]:
    pass
"""
    with tempfile.TemporaryDirectory(prefix="prof-toolchain-") as work:
        profile = Path(work) / "attach.hprof"
        with subprocess.Popen([sys.executable, "-c", workload], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as child:
            try:
                assert child.stdout.readline() == b"ready\n"
                subprocess.run([toolchain / "hirsel", "prof", "attach", str(child.pid),
                                "--duration", "0.5", "--pmu", "cpu-clock", "--out", profile],
                               cwd=work, check=True)
            finally:
                child.stdin.close()
        with sqlite3.connect(f"{profile.as_uri()}?mode=ro", uri=True) as db:
            [(samples,)] = db.execute("""
                SELECT count(*) FROM cpu_sample JOIN thread ON thread.id = cpu_sample.thread_id
                WHERE thread.pid = ? AND cpu_sample.event = 'cpu-clock'
            """, (child.pid,)).fetchall()
            assert samples > 0, f"no CPU samples from attached process {child.pid}"


if __name__ == "__main__":
    main()
