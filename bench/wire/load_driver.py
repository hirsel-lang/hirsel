#!/usr/bin/env python3
"""Host-side driver for the Hirsel wire-load binary.

Translates --wants PATH to --wants-hex, routes `run` and `echo` through
bench/sampling/launch.py:wire (for /proc/self/stat ticks), and collects
/proc/<pid> memory snapshots at the MEM_PHASE barriers for memory modes.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def _proc_field(text, name):
    for line in text.splitlines():
        if line.startswith(name):
            return int(line[len(name):].split()[0])
    raise RuntimeError(f"missing process metric {name}")


def _memory_snapshot(out, name, pid):
    output = Path(out) / name
    output.mkdir(parents=True, exist_ok=True)
    proc = Path(f"/proc/{pid}")
    for fname in ("smaps", "smaps_rollup", "status"):
        shutil.copyfile(proc / fname, output / fname)
    sockets = set()
    for entry in (proc / "fd").iterdir():
        try:
            target = os.readlink(entry)
        except FileNotFoundError:
            continue
        if target.startswith("socket:["):
            sockets.add(target)
    return sockets


def _session_sockets_closed(seeded_idle, held, after_close, expected):
    present = held - seeded_idle
    return len(present), len(present) == expected and all(s not in after_close for s in present)


def _rewrite_args(args):
    out = []
    server_pid = None
    snapshots = None
    i = 0
    while i < len(args):
        tok = str(args[i])
        if tok == "--wants":
            wants_path = Path(args[i + 1])
            out += ["--wants-hex", wants_path.read_bytes().hex()]
            i += 2
        elif tok == "--server-pid":
            server_pid = int(args[i + 1])
            i += 2
        elif tok == "--server-snapshots":
            snapshots = Path(args[i + 1])
            i += 2
        else:
            out.append(tok)
            i += 1
    return out, server_pid, snapshots


def run_wire_load(loader, mode, args, *, prefix=(), env=None, text=True):
    """Run Hirsel wire-load and return a subprocess.CompletedProcess."""
    forwarded, server_pid, snapshots = _rewrite_args(list(args))
    cmd = [*map(str, prefix), str(loader), mode, *forwarded]
    if mode in ("run", "echo"):
        sampling_dir = str(ROOT / "bench/sampling")
        if sampling_dir not in sys.path:
            sys.path.insert(0, sampling_dir)
        import launch
        try:
            raw_out = launch.wire(cmd, mode=mode, env=env, capture_stdout=True)
            rc, raw_err = 0, b""
        except subprocess.CalledProcessError as exc:
            rc = exc.returncode
            raw_out = exc.output or b""
            raw_err = exc.stderr or b""
        if text:
            return subprocess.CompletedProcess(cmd, rc, raw_out.decode("utf-8", "replace"),
                                               raw_err.decode("utf-8", "replace"))
        return subprocess.CompletedProcess(cmd, rc, raw_out, raw_err)

    if mode in ("memory-subscribed", "memory-unsubscribed"):
        if server_pid is None:
            raise ValueError("memory measurement needs --server-pid")
        proc = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        idle_sockets = live_sockets = after_sockets = None
        proc_metrics = None
        err_lines = []
        while True:
            line = proc.stderr.readline()
            if not line:
                break
            if line.startswith(b"MEM_PHASE "):
                phase = line[len(b"MEM_PHASE "):].strip().decode()
                if phase == "seeded-idle":
                    if snapshots is not None:
                        time.sleep(0.5)
                        idle_sockets = _memory_snapshot(snapshots, "seeded-idle", server_pid)
                elif phase == "held":
                    pdir = Path(f"/proc/{server_pid}")
                    status = (pdir / "status").read_text()
                    smaps = (pdir / "smaps_rollup").read_text()
                    proc_metrics = {
                        "server_rss_bytes": _proc_field(smaps, "Rss:") * 1024,
                        "server_virtual_bytes": _proc_field(status, "VmSize:") * 1024,
                        "server_peak_rss_bytes": _proc_field(status, "VmHWM:") * 1024,
                        "server_threads": _proc_field(status, "Threads:"),
                    }
                    if snapshots is not None:
                        live_sockets = _memory_snapshot(snapshots, "held", server_pid)
                elif phase == "after-close":
                    if snapshots is not None:
                        after_sockets = _memory_snapshot(snapshots, "after-close", server_pid)
                try:
                    proc.stdin.write(b"\n")
                    proc.stdin.flush()
                except BrokenPipeError:
                    pass
            else:
                err_lines.append(line)
        if proc.stdin is not None:
            proc.stdin.close()
            proc.stdin = None
        raw_out, rest_err = proc.communicate()
        raw_err = b"".join(err_lines) + rest_err
        rc = proc.returncode
        if raw_out.strip() and proc_metrics is not None:
            doc = json.loads(raw_out.decode("utf-8", "replace"))
            doc.update(proc_metrics)
            if snapshots is not None and idle_sockets is not None and live_sockets is not None and after_sockets is not None:
                doc["socket_counts"] = {
                    "seeded_idle": len(idle_sockets),
                    "held": len(live_sockets),
                    "after_close": len(after_sockets),
                }
                held_n, drained = _session_sockets_closed(
                    idle_sockets, live_sockets, after_sockets, doc["requested_connections"],
                )
                doc["held_session_sockets"] = held_n
                doc["drained"] = drained
                if not drained:
                    doc["complete"] = False
            if doc.get("complete") is not True and rc == 0:
                rc = 1
            raw_out = (json.dumps(doc) + "\n").encode()
        if text:
            return subprocess.CompletedProcess(cmd, rc, raw_out.decode("utf-8", "replace"),
                                               raw_err.decode("utf-8", "replace"))
        return subprocess.CompletedProcess(cmd, rc, raw_out, raw_err)

    return subprocess.run(cmd, env=env, capture_output=True, text=text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--loader", type=Path, required=True)
    parser.add_argument("mode")
    parser.add_argument("rest", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    res = run_wire_load(args.loader, args.mode, args.rest, text=False)
    sys.stdout.buffer.write(res.stdout)
    sys.stderr.buffer.write(res.stderr)
    return res.returncode


if __name__ == "__main__":
    raise SystemExit(main())
