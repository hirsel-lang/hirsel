"""Observe the executor and the Store a deployed Place actually uses."""

import os
from pathlib import Path
import signal


def store_holders(procs, store):
    """The processes holding a descriptor inside Store directory `store`."""
    holders = set()
    for pid, _ in procs:
        try:
            fds = list(Path(f"/proc/{pid}/fd").iterdir())
        except (FileNotFoundError, PermissionError):
            continue
        for fd in fds:
            try:
                target = os.readlink(fd)
            except OSError:
                continue
            if target == str(store) or target.startswith(f"{store}/"):
                holders.add(pid)
    return holders


def descendants(root_pid):
    found, queue = [], [str(root_pid)]
    while queue:
        pid = queue.pop()
        try:
            children = set()
            for thread in Path(f"/proc/{pid}/task").iterdir():
                try:
                    children.update((thread / "children").read_text().split())
                except FileNotFoundError:
                    pass
            argv = Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
        except FileNotFoundError:
            continue
        queue.extend(children)
        if pid != str(root_pid):
            found.append((int(pid), [a.decode(errors="replace") for a in argv]))
    return found


def fence_store_owner(root_pid, store, digest):
    procs = descendants(root_pid)
    holders = store_holders(procs, store)
    targets = [pid for pid, argv in procs if pid in holders and argv and Path(argv[0]).name == digest]
    assert len(targets) == 1, (targets, holders)
    pid = targets[0]
    pidfd = os.pidfd_open(pid)
    try:
        # Recheck the executable on the pinned process before injecting reply loss.
        assert Path(f"/proc/{pid}/comm").read_text().strip() == digest[:15]
        assert Path(os.readlink(f"/proc/{pid}/exe")).name == digest
        signal.pidfd_send_signal(pidfd, signal.SIGKILL)
    finally:
        os.close(pidfd)
