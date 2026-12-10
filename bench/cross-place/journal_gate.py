"""Hold a write to the law holder's active Directory journal while its link stays live."""
from contextlib import contextmanager, ExitStack
import os
from pathlib import Path
import re
import socket
import subprocess


class JournalGate:
    def __init__(self, control, mount, upper, armed):
        self.control = control
        self.mount = mount
        self.upper = upper
        self.armed = armed

    def arm(self, holder):
        journals = set()
        for fd in Path(f"/proc/{holder}/fd").iterdir():
            try:
                path = fd.readlink()
                flags = int(next(line.split()[1] for line in
                                 Path(f"/proc/{holder}/fdinfo/{fd.name}").read_text().splitlines()
                                 if line.startswith("flags:")), 8)
            except FileNotFoundError:
                continue
            if (path.is_relative_to(self.mount) and re.fullmatch(r"j-[0-9]+", path.name)
                    and flags & os.O_ACCMODE != os.O_RDONLY):
                journals.add(path)
        journal, = journals
        self.armed.symlink_to(self.upper / journal.relative_to(self.mount))

    def wait(self):
        if self.control.recv(1) != b"W":
            raise RuntimeError("the journal did not reach its write gate")

    def release(self):
        self.control.sendall(b"R")


@contextmanager
def gated_groups(work, mount):
    from fleet_deploy_delivery import process, until

    upper, lower, overlay, armed = (work / name for name in ("upper", "lower", "overlay", "armed"))
    for directory in (upper, lower, overlay, mount):
        directory.mkdir(mode=0o700)
    library = work / "journal_gate.so"
    subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-fPIC", "-shared",
                    Path(__file__).with_suffix(".c"), "-o", library], check=True)
    with ExitStack() as stack:
        ctl, worker = socket.socketpair()
        stack.enter_context(ctl)
        stack.enter_context(worker)
        ctl.settimeout(8)
        env = os.environ | {"LD_PRELOAD": str(library), "HIRSEL_LAW_JOURNAL": str(armed),
                            "HIRSEL_LAW_GATE_FD": str(worker.fileno())}
        daemon = stack.enter_context(process(["fuse-overlayfs", "-f", "-o",
                                              f"lowerdir={lower},upperdir={upper},workdir={overlay}",
                                              mount], env, pass_fds=(worker.fileno(),)))
        until("the law filesystem did not mount", lambda: os.path.ismount(mount) or daemon.poll() is not None, 5)
        if not os.path.ismount(mount):
            raise RuntimeError("fuse-overlayfs exited before mounting the law filesystem")
        # A reaped launcher can still have a closing Store descriptor. Detach
        # this private mount before the context terminates and reaps its daemon.
        stack.callback(subprocess.run, ["fusermount3", "-u", "-z", mount], check=True)
        worker.close()
        yield JournalGate(ctl, mount, upper, armed)
