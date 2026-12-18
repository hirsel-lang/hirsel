"""Check actual placement and limits inside the measurement scope before perf starts."""

import os
from pathlib import Path
import sys


def main():
    cpus = os.sched_getaffinity(0)
    physical = {
        Path(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list").read_text()
        for cpu in cpus
    }
    if cpus != {16, 17, 18, 19} or len(physical) != 4:
        raise SystemExit(f"expected four physical CPUs 16-19, got {cpus}, {physical}")
    group = next(line[4:] for line in Path("/proc/self/cgroup").read_text().splitlines()
                 if line.startswith("0::/"))
    scope = Path("/sys/fs/cgroup") / group
    for name, cap in (("memory.max", 2 << 30), ("memory.swap.max", 0)):
        if (scope / name).read_text().strip() != str(cap):
            raise SystemExit(f"expected {name}={cap}")
    os.execvp(sys.argv[1], sys.argv[1:])


if __name__ == "__main__":
    main()
