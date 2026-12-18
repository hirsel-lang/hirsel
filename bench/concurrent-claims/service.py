"""Bracket the Hirsel service epoch with the Linux process CPU clock."""

import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time


def marker(channel, expected):
    # SO_PASSCRED identifies the writer through taskset, perf and time.
    credentials = struct.Struct("iII")
    data, control, flags, _ = channel.recvmsg(64, socket.CMSG_SPACE(credentials.size))
    if (data != expected or flags & socket.MSG_CTRUNC or len(control) != 1
            or control[0][:2] != (socket.SOL_SOCKET, socket.SCM_CREDENTIALS)):
        raise ValueError(f"expected service gate {expected!r}, got {data!r}")
    pid, uid, _ = credentials.unpack(control[0][2])
    if pid <= 0 or uid != os.getuid():
        raise ValueError("invalid service gate sender")
    return pid


def gated(command, binary, *, env=None):
    reader, writer = socket.socketpair()
    with reader, writer, tempfile.TemporaryFile() as errors:
        reader.setsockopt(socket.SOL_SOCKET, socket.SO_PASSCRED, 1)
        with subprocess.Popen(command, env=env, stdin=subprocess.PIPE, stdout=writer, stderr=errors) as child:
            writer.close()
            try:
                pid = marker(reader, b"READY\n")
                if not Path(f"/proc/{pid}/exe").samefile(binary):
                    raise ValueError("unexpected service executable")
                # Linux MAKE_PROCESS_CPUCLOCK(pid, CPUCLOCK_SCHED) sums all threads.
                clock = (~pid << 3) | 2
                start = time.monotonic_ns()
                before = time.clock_gettime_ns(clock)
                child.stdin.write(b"\x01")
                child.stdin.flush()
                sender = marker(reader, b"DONE\n")
                after = time.clock_gettime_ns(clock)
                finish = time.monotonic_ns()
                if sender != pid:
                    raise ValueError("service gate sender changed")
                child.stdin.write(b"\x02")
                child.stdin.close()
                with reader.makefile("rb") as stream:
                    stdout = stream.read().decode()
            except (ValueError, OSError) as exc:
                child.stdin.close()
                reader.close()
                child.wait()
                errors.seek(0)
                raise ValueError(f"{exc}\n{errors.read().decode(errors='replace')[-3000:]}") from exc
        errors.seek(0)
        result = subprocess.CompletedProcess(command, child.returncode, stdout, errors.read().decode())
        return result, dict(pid=pid, start_ns=start, finish_ns=finish, before_ns=before, after_ns=after)


def service_cost(row, gate, cpus):
    names = {"pid", "start_ns", "finish_ns", "before_ns", "after_ns"}
    if (not isinstance(gate, dict) or gate.keys() != names
            or any(type(v) is not int or not 0 < v < 1 << 64 for v in gate.values())):
        raise ValueError("missing or invalid service counters")
    wall = gate["finish_ns"] - gate["start_ns"]
    cpu = gate["after_ns"] - gate["before_ns"]
    if wall < row["span_ns"] or not 0 < cpu <= cpus * wall:
        raise ValueError("invalid service CPU or elapsed time")
    if "process_duration_ns" in row:
        # GNU time truncates each of user and system CPU to centiseconds.
        if wall > row["process_duration_ns"] or cpu > (row["process_cpu_total_s"] + 0.02) * 1e9:
            raise ValueError("service counters exceed whole process")
    return dict(service_gate=gate, service_wall_ns=wall, service_cpu_ns=cpu,
                service_cpu_us_per_win=cpu / (1000 * row["first_wins"]))
