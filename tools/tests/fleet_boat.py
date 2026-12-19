#!/usr/bin/env python3
"""Opt-in FLT-10 process recovery across two Boat kernels.

Run tools/tests/fleet_boat.py --kit /path/to/installed/toolchain. Each run
spends two Boat starts. Guest UDP stays on loopback. A private stdio relay
carries datagrams and the one-use synthetic invitation without logging them.
The controller's fixture bucket and worker's local catalog survive both faults.
This checks membership, not Place delivery, guest loss or direct inter-VM UDP.
"""
import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import queue
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from uuid import UUID

ROOT = Path(__file__).resolve().parents[2]
# The installed `hirsel-perf boat dispatch` stages bundles below its data root and launches there.
DATA = Path.home() / ".local/share/hirsel-perf-native"
DISPATCHER = DATA / "bin/hirsel-perf"
NATIVE_EXEC = "--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,hirsel,elf-census"
HELPERS = {"controller": ("fleet_control", "fleet_ask"), "worker": ("fleet_link", "fleet_redeem")}
SOURCES = ("core/tools/operator_fixture.py", "core/tools/scratch_xdg.py",
           "tools/tests/_support/harness.py", "tools/tests/store_object_server.py",
           "tools/tests/fleet_deploy_delivery.py", "tools/tests/fleet_boat_guest.py")
TTL = 300


def stage(bundle, kit, role):
    def copy(source, target):
        if not source.is_file() or source.is_symlink():
            raise ValueError(f"expected a regular file at {source}")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(source, target)

    for path in SOURCES:
        copy(ROOT / path, bundle / path)
    for path in ("hirsel", "hirsel-core-toolchain.json"):
        copy(kit / path, bundle / "toolchain" / path)
    for name in ("pack_host", "supervisor", *HELPERS[role]):
        path = Path("libexec/hirsel") / name
        copy(kit / path, bundle / "toolchain" / path)


def ssh():
    # The dispatcher captures controller output. Route SSH directly to the private
    # socket before exec so no guest bytes reach that log, even on failure.
    with socket.socket(socket.AF_UNIX) as wire:
        wire.connect(os.environ["FLEET_BOAT_SOCKET"])
        os.dup2(wire.fileno(), 0)
        os.dup2(wire.fileno(), 1)
        with open(os.devnull, "wb") as null:
            os.dup2(null.fileno(), 2)
        os.execvp("boat", sys.argv[1:])


def distinct_boot_ids(boots):
    ids = {UUID(value) for value in boots}
    if len(ids) != 2 or any(uid.version != 4 for uid in ids):
        raise ValueError("expected two distinct Linux boot IDs")


def exercise(peers):
    events = queue.Queue(maxsize=1024)
    closed = set()

    def read(role, peer):
        try:
            with peer.makefile("rb") as stream:
                for line in stream:
                    events.put((role, json.loads(line)))
        finally:
            events.put((role, ["eof"]))

    for role, peer in peers.items():
        threading.Thread(target=read, args=(role, peer), daemon=True).start()

    def send(role, *message):
        peers[role].sendall(json.dumps(message).encode() + b"\n")

    def expect(roles, tag):
        results = {}
        deadline = time.monotonic() + 90
        while len(results) != len(roles):
            role, (kind, *data) = events.get(timeout=max(0, deadline - time.monotonic()))
            if kind == "udp":
                other = "worker" if role == "controller" else "controller"
                if other not in closed:
                    send(other, kind, *data)
            elif kind == "eof" and role in closed:
                continue
            elif kind == "failed":
                failure, code, lines = data
                assert re.fullmatch(r"\w+", failure) and (code is None or type(code) is int)
                assert all(type(line) is int for line in lines)
                raise RuntimeError(f"{role} {failure} exit={code} lines={lines}")
            else:
                if kind != tag or role not in roles or role in results:
                    raise RuntimeError(f"unexpected {role} event while waiting for {tag}")
                results[role] = data
                if kind == "done":
                    closed.add(role)
        return results

    boots = expect(peers, "boot")
    distinct_boot_ids(row[0] for row in boots.values())
    for role, (boot, system, release, arch) in boots.items():
        assert system == "Linux" and arch == "x86_64" and re.fullmatch(r"[\w.+-]+", release)
        print(f"{role} Boat VM boot={UUID(boot)} {system} {release} {arch}", flush=True)
        send(role, "begin")
    invite = expect(["controller"], "invite")["controller"]
    send("worker", "invite", *invite)
    for phase in ("enrolled", "link-replaced", "launcher-restarted"):
        incarnation, launcher, link = expect(["worker"], "worker")["worker"]
        assert all(type(n) is int and n > 0 for n in (incarnation, launcher, link))
        if phase == "enrolled":
            first, original, links = incarnation, launcher, set()
        assert link not in links
        links.add(link)
        if phase == "launcher-restarted":
            assert launcher != original and incarnation == first + 1
        else:
            assert launcher == original and incarnation == first
        send("controller", "observe", incarnation)
        assert expect(["controller"], "serving")["controller"] == [incarnation]
        print(f"{phase} launcher={launcher} link={link} controller node=2 serving incarnation={incarnation}",
              flush=True)
        if phase != "launcher-restarted":
            send("worker", "crash" if phase == "enrolled" else "restart")
    for role in peers:
        send(role, "stop")
    for role, (sent, received) in expect(peers, "done").items():
        assert type(sent) is type(received) is int and min(sent, received) > 0
        print(f"{role} loopback UDP over stdio sent={sent} received={received}", flush=True)


def run(kit, work):
    jobs = {}
    for role in HELPERS:
        stage(work / role, kit, role)
        job = dict(lane=f"fleet-{role}", bundle=role, seconds=180, controller=str(Path(__file__).resolve()),
                   command=f"exec timeout -k 5 180 python3 tools/tests/fleet_boat_guest.py {role}")
        manifest = work / f"{role}.json"
        manifest.write_text(json.dumps([job]))
        jobs[role] = [DISPATCHER, NATIVE_EXEC, "boat", "dispatch", manifest.relative_to(DATA),
                      "--ttl", str(TTL), "--batch-seconds", "180"]

    children = {}
    try:
        with ExitStack() as stack:
            listeners = {}
            for role, command in jobs.items():
                listener = stack.enter_context(socket.socket(socket.AF_UNIX))
                path = str(work / f"{role}.sock")
                listener.bind(path)
                listener.listen(1)
                listener.settimeout(1)
                listeners[role] = listener
                children[role] = subprocess.Popen(command, cwd=DATA, env=dict(os.environ, FLEET_BOAT_SOCKET=path))
            peers = {}
            deadline = time.monotonic() + TTL
            for role, listener in listeners.items():
                while time.monotonic() < deadline and all(child.poll() is None for child in children.values()):
                    try:
                        peers[role] = stack.enter_context(listener.accept()[0])
                        break
                    except TimeoutError:
                        continue
                else:
                    raise RuntimeError(f"{role} could not start")
            try:
                exercise(peers)
            finally:
                for peer in peers.values():
                    peer.shutdown(socket.SHUT_RDWR)
    finally:
        deadline = time.monotonic() + TTL + 30
        for child in children.values():
            child.wait(timeout=max(0, deadline - time.monotonic()))
    if any(child.returncode for child in children.values()):
        raise RuntimeError("guest execution or dispatcher cleanup failed")


if __name__ == "__main__":
    if not __debug__:
        sys.exit("assertions required")
    if sys.argv[1:4] == ["boat", "--no-update", "ssh"]:
        ssh()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit", required=True, type=Path)
    with tempfile.TemporaryDirectory(prefix="fleet-boat-", dir=DATA) as tmp:
        run(parser.parse_args().kit.resolve(), Path(tmp))
    print("Both Fleet guests passed and hirsel-perf requested both deletions")
