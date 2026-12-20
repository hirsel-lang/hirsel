"""One disposable Fleet node. Only the fixture protocol may write to the SSH stream."""
import base64
import json
import os
from pathlib import Path
import platform
import queue
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import traceback

sys.path.insert(0, str(Path.cwd()))
from fleet_deploy_delivery import (
    KEYS, ObjectServer, SeatHandler, assignment_key, controlling_host, enroll_host,
    external_bucket_env, link_helpers, link_identity, pin_host, process, scratch_xdg,
    seal_writer, staging_catalog, until,
)

HIRSEL = Path("toolchain/hirsel").resolve()
PORT = {"controller": 24310, "worker": 24311}
LOOPBACK = "127.0.0.1"


class Bridge:
    def __init__(self, role):
        self.reader = os.fdopen(os.dup(0), "rb")
        self.wire = os.fdopen(os.dup(1), "wb", buffering=0)
        self.lock = threading.Lock()
        self.commands = queue.Queue()
        self.local = LOOPBACK, PORT[role]
        self.listen = f"{LOOPBACK}:{PORT[role]}"
        self.udp = socket.socket(type=socket.SOCK_DGRAM)
        self.udp.bind((LOOPBACK, next(p for p in PORT.values() if p != PORT[role])))
        self.sent = self.received = 0

    def send(self, *words):
        with self.lock:
            self.wire.write(json.dumps(words).encode() + b"\n")

    def expect(self, kind):
        tag, *words = self.commands.get(timeout=90)
        assert tag == kind
        return words

    def inbound(self):
        for line in self.reader:
            message = json.loads(line)
            if message[0] == "udp":
                self.udp.sendto(base64.b64decode(message[1], validate=True), self.local)
                self.received += 1
            else:
                self.commands.put(message)
        self.commands.put(["eof"])

    def outbound(self):
        while True:
            data, source = self.udp.recvfrom(65535)
            assert source == self.local
            self.send("udp", base64.b64encode(data).decode())
            self.sent += 1


def controller(bridge, work, state, env):
    link_identity(state / "identity", "controller")
    public = assignment_key(state / "identity")
    seal_writer(HIRSEL, state, env)
    fixture = work / "objects.json"
    fixture.write_text("{}")
    bucket = ObjectServer(fixture)
    bucket.RequestHandlerClass = SeatHandler
    bucket.conditions, bucket.controller_reads, bucket.writer_responses = [], [], []
    bucket.uploads = {}

    def fleet(verb):
        raw = subprocess.check_output([HIRSEL, "fleet", verb, "--state", state, "--json"],
                                      env=env, timeout=15)
        return json.loads(raw)["result"]

    command = [HIRSEL, "fleet", "control", "--state", state, "--listen", bridge.listen, "--founder"]
    with bucket, controlling_host(HIRSEL, state, env), \
            process(command, external_bucket_env(env, bucket), state / "fleet.sock") as control:
        bridge.send("invite", fleet("invite")["token"], public)
        for _ in range(3):
            incarnation, = bridge.expect("observe")

            def serving():
                rows = [r for r in fleet("status")["nodes"] if r["node"] == 2]
                return len(rows) == 1 and rows[0]["state"] == "serving" and rows[0]["incarnation"] == incarnation

            until("controller did not observe the worker", serving)
            assert control.poll() is None and bucket.objects and not bucket.denied
            bridge.send("serving", incarnation)
        bridge.expect("stop")


def redeem(state, env, listen, token):
    def secret(*args, data):
        return subprocess.check_output([HIRSEL, "secret", *args], input=data, env=env, timeout=15)

    recovery = secret("recovery-public", data=os.urandom(32)).decode().strip()
    info = secret("init", "--state", state, "--recovery-recipient", recovery, data=b"")
    recipient = dict(word.split("=") for word in info.decode().split())["recipient"]
    helper = HIRSEL.parent / "libexec/hirsel/fleet_redeem"
    with staging_catalog(HIRSEL, state, env, ("--set", "host.max_places=4")):
        reply = subprocess.check_output([helper, listen, recipient], input=token.encode(),
                                        cwd=state, env=env, timeout=15)
    size, = struct.unpack_from("<I", reply)
    delivery = reply[4 + size:]
    assert size and len(delivery) > 1152 and KEYS["expiry"] not in reply
    secret("set", "fleet_bucket", "--encrypted", "--state", state, data=delivery[32:])
    return reply[4:4 + size]


def crash_link(host, pid):
    fd = os.pidfd_open(pid)
    try:
        name = subprocess.check_output(["ps", "-o", "comm=", "-p", str(pid)], timeout=5).strip()
        assert name == b"fleet_link" and pid in link_helpers(host)
        signal.pidfd_send_signal(fd, signal.SIGKILL)
    finally:
        os.close(fd)


def worker(bridge, work, state, env):
    link_identity(state / "fleet", "host")
    token, public = bridge.expect("invite")
    assert token.startswith("hj2_")
    receipt = redeem(state, env, bridge.listen, token)
    pin = work / "context.hdata"
    settings = ("--set", "host.max_places=4", "--set", f"host.fleet.listen={bridge.listen}",
                "--set", "host.bucket.cred=sealed:fleet_bucket")

    def report(host, old=None):
        def replacement():
            helpers = link_helpers(host)
            return helpers if helpers and old not in helpers else None

        (pid,) = until("missing worker link", replacement)
        sent, received = bridge.sent, bridge.received
        until("no bidirectional link traffic", lambda: bridge.sent > sent and bridge.received > received)
        row = json.loads(subprocess.check_output(
            [HIRSEL, "host", "show", "--context", pin, "--json"], env=env, timeout=15))["result"]
        assert row["node"] == "2" and row["fleet_key"] == public and row["bucket"]
        assert host.poll() is None and link_helpers(host) == {pid: row["incarnation"]}
        bridge.send("worker", int(row["incarnation"]), host.pid, pid)
        return pid

    with staging_catalog(HIRSEL, state, env, settings) as host:
        pin_host(state, pin)
        enroll_host(state, receipt)
        pid = report(host)
        bridge.expect("crash")
        crash_link(host, pid)
        pid = report(host, pid)
        bridge.expect("restart")
    with staging_catalog(HIRSEL, state, env, settings) as host:
        report(host, pid)
        bridge.expect("stop")


def main(role):
    os.umask(0o077)
    bridge = Bridge(role)
    with open(os.devnull, "r+b") as null:
        os.dup2(null.fileno(), 0)
        os.dup2(null.fileno(), 1)
        os.dup2(null.fileno(), 2)
    try:
        for target in (bridge.inbound, bridge.outbound):
            threading.Thread(target=target, daemon=True).start()
        boot = Path("/proc/sys/kernel/random/boot_id").read_text().strip()
        bridge.send("boot", boot, platform.system(), platform.release(), platform.machine())
        bridge.expect("begin")
        with tempfile.TemporaryDirectory(dir="/tmp") as directory:
            work = Path(directory)
            state = work / "state"
            state.mkdir(mode=0o700)
            env = dict(os.environ, **scratch_xdg(work / "cache", work / "operator"),
                       XDG_CONFIG_HOME=str(work / "config"), TMPDIR=str(work))
            (controller if role == "controller" else worker)(bridge, work, state, env)
        bridge.send("done", bridge.sent, bridge.received)
    except Exception as error:
        # Never pass CLI output, arguments, or exception messages to the dispatcher.
        bridge.send("failed", type(error).__name__, getattr(error, "returncode", None),
                    [frame.lineno for frame in traceback.extract_tb(error.__traceback__)])
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
