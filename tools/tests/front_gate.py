#!/usr/bin/env python3
"""Run the pinned hirsel-lang/front package, control socket and SIGHUP laws.

The signal path is driven through the installed `hirsel`. `direct` builds a stand-in `hirsel.ai/front@1/main/main` that reserves SIGHUP as
its `reload_wake` input and checks coalescing, the queued marker, listener and
executable identity, and that `--check-config` and an unreserved entry keep
ordinary SIGHUP delivery. `hup` reloads the same Front as the package laws with
`kill -HUP <MainPID>` only. Every reload attempt opens `state/reload.json` once;
the law makes that path a FIFO and holds its write end, so an attempt that has
opened it stays in progress until the manifest is written and the end is closed.
Policies, epochs, status codes and refusal lines all come from the inputs
written here. front's own tests/native_reload.py leaves this path to these laws.
"""
from contextlib import contextmanager
import ctypes
import hashlib
import io
import os
from pathlib import Path
import queue
import re
import signal
import socket
import subprocess
import sys
import tarfile
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[2]
ARCHIVE = Path(__file__).with_name("fixtures") / "front.tar.gz"
RUNTIME_PATCH = ARCHIVE.with_name("front-runtime.patch")
REVISION = "305a725e3ce11032b3fb71f4f109cb7f8691bb2f"
SHA256 = "a99704cb3f7f6eb3260c62c272e364d1d369aea32c773263414c969bd40069da"


def input_path(name):
    return (ROOT / os.environ[name]).resolve()


@contextmanager
def front_source(parent=None):
    data = ARCHIVE.read_bytes()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError(f"{ARCHIVE} does not match the pinned SHA-256")
    with tempfile.TemporaryDirectory(prefix="front-source-", dir=parent) as directory:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            if archive.pax_headers.get("comment") != REVISION:
                raise ValueError(f"{ARCHIVE} is not a git archive of hirsel-lang/front@{REVISION}")
            archive.extractall(directory, filter="data")
        subprocess.run(["git", "apply", "--no-index", RUNTIME_PATCH], cwd=directory, check=True)
        yield Path(directory)


def laws(hirsel):
    with front_source() as front:
        run = subprocess.run(
            [hirsel, "test", "--all", ".", "--frozen", "--package-store", "vendor",
             "--grant", "Clock", "--grant", "Tasks", "--grant", "Fs", "--grant", "Net",
             "--rerun", "--test-timeout", "300"],
            cwd=front, capture_output=True, text=True)
    sys.stdout.write(run.stdout + run.stderr)
    summary = re.search(r"^test result: (\d+) passed, (\d+) failed", run.stdout, re.M)
    assert run.returncode == 0 and summary and int(summary[1]) > 0 and summary[2] == "0", \
        f"hirsel test hirsel.ai/front@1 exited {run.returncode}"


def native(hirsel):
    with tempfile.TemporaryDirectory(prefix="front-gate-") as scratch, front_source(scratch) as front:
        subprocess.run([sys.executable, front / "tests/native_reload.py", hirsel,
                        Path(scratch) / "hirsel-front"], cwd=scratch, env={**os.environ, "TMPDIR": scratch}, check=True)


ENTRY = "hirsel.ai/front@1/main/main"
SOURCE = "Host: front.example\r\nCF-Connecting-IP: 192.0.2.1\r\n"
WAIT = 30

DIRECT_FRONT = """
fn gate(mut listener: UnixListener) waits {
    let peer = result.unwrap(host.accept_unix(mut listener, Never))
    let _ = take peer
}

fn wake(input: Stdin, marker: u8) waits {
    let mut record: Bytes = list.with_capacity(128)
    assert(result.unwrap(stdin.read(input, mut record, Never)) == 128)
    assert(record[44] == marker)
    assert(record[0] == 1u8 && record[1] == 0u8 && record[2] == 0u8 && record[3] == 0u8)
}

pub fn main(reload_wake: Stdin, life: Process, net: Net, out: Stdout) -> Result[(), Exit] waits {
    let mut ctl = result.unwrap(host.listen_unix(net, "control", "reload.sock", 4))
    let mut origin = result.unwrap(host.listen_unix(net, "origin", "front.sock", 4))
    let (take v4, a) = result.unwrap(host.listen(net, Addr(ip: V4(127, 0, 0, 1), port: 0), 4))
    let (take v6, b) = result.unwrap(host.listen(net, Addr(ip: V6(0, 0, 0, 0, 0, 0, 0, 1), port: 0), 4))
    result.unwrap(stdout.write(out, "ready \\(a.port) \\(b.port)\\n"))
    gate(mut ctl)
    wake(reload_wake, 1)
    result.unwrap(stdout.write(out, "first\\n"))
    gate(mut origin)
    wake(reload_wake, 2)
    result.unwrap(stdout.write(out, "second\\n"))
    let mut stops = host.stops(life)
    wake(reload_wake, 3)
    result.unwrap(stdout.write(out, "third\\n"))
    let Terminate = host.next_stop(mut stops) else { return Error(Exit(status: 4)) }
    let _ = take v4
    let _ = take v6
    Ok(())
}
"""

DIRECT_MANIFEST = """pkg_v1.Package(
    name: "hirsel.ai/front",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(module: Some("main"), grants: None)),
)
"""


def ordinary_delivery():
    """Ignored dispositions and blocked signals survive exec, so start each child
    with ordinary delivery: only the generated entry may reserve SIGHUP."""
    for number in (signal.SIGHUP, signal.SIGTERM):
        signal.signal(number, signal.SIG_DFL)
    signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGHUP, signal.SIGTERM})


def proc(pid, name):
    return Path("/proc") / str(pid) / name


def hup_pending(pid):
    for line in proc(pid, "status").read_text().splitlines():
        if line.startswith("ShdPnd:"):
            return int(line.split(":", 1)[1].strip(), 16) & (1 << (signal.SIGHUP - 1)) != 0
    raise AssertionError(f"no ShdPnd in /proc/{pid}/status")


def listeners(pid):
    listening = set()
    for table in ("net/tcp", "net/tcp6", "net/unix"):
        unix = table == "net/unix"
        # An abstract socket's name is any bytes, and the table lists the whole host's.
        for line in proc(pid, table).read_bytes().decode(errors="replace").split("\n")[1:-1]:
            row = line.split()
            if row[3] == ("00010000" if unix else "0A"):
                listening.add(f"socket:[{row[6 if unix else 9]}]")
    bound = {}
    for fd in proc(pid, "fd").iterdir():
        try:
            target = os.readlink(fd)
        except OSError:
            continue
        if target in listening:
            bound[fd.name] = target
    return bound


def identity(path):
    st = os.stat(path)
    return st.st_dev, st.st_ino


def connect_unix(path):
    """Connect through the directory's descriptor: socket paths may exceed sun_path."""
    sock = socket.socket(socket.AF_UNIX)
    directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        sock.connect(f"/proc/self/fd/{directory}/{path.name}")
    except BaseException:
        sock.close()
        raise
    finally:
        os.close(directory)
    return sock


def kill(child, number):
    assert child.poll() is None, child.returncode
    os.kill(child.pid, number)


def build(hirsel, package, image, grants, *extra, cwd=None):
    command = [hirsel, "build", package, "--entry", ENTRY, "--output", image]
    for grant in grants:
        command += ["--grant", grant]
    # `--dir` binds the next Dir parameter after the granted ReadOnlyDirs, so it comes last.
    command += extra
    built = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
    assert built.returncode == 0, built.stderr
    return image


class Service:
    def __init__(self, image, arg):
        ours, theirs = socket.socketpair()
        ours.settimeout(WAIT)
        self.child = subprocess.Popen([image, arg], stdin=subprocess.DEVNULL, stdout=theirs.fileno(),
                                      preexec_fn=ordinary_delivery)
        theirs.close()
        self.out = ours.makefile("r")

    def close(self):
        if self.child.poll() is None:
            self.child.kill()
            self.child.wait()

    def line(self):
        line = self.out.readline()
        assert line, "Front exited"
        return line.rstrip()

    def wait(self):
        line = self.out.readline()
        assert line == "", line
        return self.child.wait()

    def marked_hup(self, marker):
        # Linux retains the siginfo of the first pending standard signal.
        libc = ctypes.CDLL(None, use_errno=True)
        libc.sigqueue.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_void_p]
        assert libc.sigqueue(self.child.pid, signal.SIGHUP, marker) == 0, ctypes.get_errno()


def direct(hirsel, scratch):
    control, origin = scratch / "control", scratch / "origin"
    control.mkdir(mode=0o700)
    origin.mkdir()
    control_socket = control / "reload.sock"
    public_socket = origin / "front.sock"
    grants = ["Process", "Stdin", "Stdout",
              f"Net=UnixRoot control {control};UnixListen control reload.sock;"
              f"UnixRoot origin {origin};UnixListen origin front.sock;"
              "Listen 127.0.0.1/32 0-65535;Listen ::1/128 0-65535"]

    def product(name, source):
        package = scratch / name
        package.mkdir()
        (package / "hirsel.hdata").write_text(DIRECT_MANIFEST)
        (package / "main.hirsel").write_text(source)
        return build(hirsel, package, scratch / f"{name}-front", grants, cwd=scratch)

    image = product("reserved", DIRECT_FRONT)
    service = Service(image, "--serve")
    try:
        ports = service.line().split()
        assert ports[0] == "ready", ports
        addresses = [("127.0.0.1", int(ports[1])), ("::1", int(ports[2]))]

        def ids():
            return [identity(control_socket), identity(public_socket)]

        bound = ids()
        sockets = listeners(service.child.pid)
        assert len(sockets) == 4, sockets
        executable = identity(proc(service.child.pid, "exe"))
        assert executable == identity(image)

        service.marked_hup(1)
        for _ in range(8):
            kill(service.child, signal.SIGHUP)
        assert hup_pending(service.child.pid)
        connect_unix(control_socket).close()
        assert service.line() == "first"
        assert not hup_pending(service.child.pid)

        service.marked_hup(2)
        for _ in range(3):
            kill(service.child, signal.SIGHUP)
        assert hup_pending(service.child.pid)
        connect_unix(public_socket).close()
        assert service.line() == "second"
        assert not hup_pending(service.child.pid)
        assert ids() == bound
        assert listeners(service.child.pid) == sockets
        assert identity(proc(service.child.pid, "exe")) == executable
        for address in addresses:
            socket.create_connection(address, timeout=WAIT).close()

        service.marked_hup(3)
        assert service.line() == "third"
        kill(service.child, signal.SIGHUP)
        assert hup_pending(service.child.pid)
        kill(service.child, signal.SIGTERM)
        assert service.wait() == 0
    finally:
        service.close()

    def ordinary_hup(image, arg):
        public_socket.unlink()
        control_socket.unlink()
        ordinary = Service(image, arg)
        try:
            assert ordinary.line().startswith("ready ")
            kill(ordinary.child, signal.SIGHUP)
            assert ordinary.wait() == -signal.SIGHUP
        finally:
            ordinary.close()

    ordinary_hup(image, "--check-config")
    ordinary_hup(product("unreserved", DIRECT_FRONT.replace("reload_wake", "user_input")), "--serve")


def settings(port, upstream, path, cap, endpoint, slow_max):
    return f"""front_v1.Config(
    host: "front.example",
    intakes: [
        ("origin", Intake(listener: Unix(grant: "tunnel", path: "origin.sock", backlog: 8),
            source: RestrictedConnector(field: "cf-connecting-ip", pending_heads: 2),
            authority: ExactHost("front.example"), table: "public",
            limits: Limits(sockets: 8, per_source: 8, body_max: 64, body_ms: 1500,
                handler_ms: 2000, handler_bytes: 262144))),
        ("ready", Intake(listener: TcpPair(port: {port}, backlog: 8), source: TransportPeer,
            authority: AnyAuthority, table: "private",
            limits: Limits(sockets: 4, per_source: 4, body_max: 64, body_ms: 1500,
                handler_ms: 2000, handler_bytes: 262144))),
    ],
    queries: [], admission: Admission(clients_max: 8,
        clients: [("fast", Bucket(interval_ns: 1000000, burst: 64))],
        classes: [("slow", Class(client: "fast", active: Some({slow_max})))]),
    transforms: [], cache: CachePolicy(private_request_fields: [], private_upstream_fields: [],
        overrides: []),
    files: [
        ("payload", SmallFile(dir: "front-config", path: "{path}", cap: 64, media: "text/plain")),
        ("ready", SmallFile(dir: "front-config", path: "ready.txt", cap: 64, media: "text/plain")),
    ],
    upstreams: [
        ("old", Upstream(port: {upstream}, authority: "old.example")),
        ("next", Upstream(port: {upstream}, authority: "next.example")),
    ],
    assets: [("static", AssetMount(dir: "registry-assets", mount: "/static"))],
    forwarding: Forwarding(strip: []),
    route_defaults: RouteDefaults(methods: [Get, Head], request_body_max: 0,
        deadline_ms: 2000, cache: NoStore),
    routes: [
        ("ready", Route(table: "private", paths: [Exact("/ready")], action: File("ready"))),
        ("payload", Route(table: "public", paths: [Exact("/payload")], action: File("payload"))),
        ("static", Route(table: "public", paths: [Pattern("/static/{{path...}}")],
            action: Assets("static"), cache: Some(AssetValidators))),
        ("relay", Route(table: "public", paths: [Exact("/relay")], methods: Some([Post]),
            action: Proxy(upstream: "{endpoint}", failure: Gateway), cookie: Some(Strip),
            request_body_max: Some({cap}), response_body_max: Some(64))),
        ("slow", Route(table: "public", paths: [Exact("/slow")], admission: Some("slow"),
            action: Proxy(upstream: "{endpoint}", failure: Gateway), response_body_max: Some(64))),
        ("reference", Route(table: "public", paths: [Exact("/reference")],
            action: Proxy(upstream: "next", failure: Gateway), response_body_max: Some(64))),
    ],
)
"""


def manifest(expected, digest):
    return f'{{"expected": "{expected}", "digest": "{digest}", "rollback": false}}'


class Http:
    def __init__(self, sock):
        sock.settimeout(WAIT)
        self.stream = sock
        self.incoming = sock.makefile("rb")

    @classmethod
    def unix(cls, path):
        return cls(connect_unix(path))

    @classmethod
    def tcp(cls, host, port):
        return cls(socket.create_connection((host, port), timeout=WAIT))

    def close(self):
        self.incoming.close()
        self.stream.close()

    def send(self, head):
        self.stream.sendall(head.encode())

    def response_head(self):
        status = int(self.incoming.readline().split()[1])
        length = 0
        while True:
            name, colon, value = self.incoming.readline().decode().rstrip("\r\n").partition(":")
            if not colon:
                return status, length
            if name.lower() == "content-length":
                length = int(value.strip())

    def response(self):
        status, length = self.response_head()
        return status, self.read_bytes(length if status >= 200 else 0)

    def read_bytes(self, length):
        data = self.incoming.read(length)
        assert len(data) == length, data
        return data

    def get(self, path, source):
        self.send(f"GET {path} HTTP/1.1\r\n{source}\r\n")
        return self.response()

    def upload(self, length):
        self.send(f"POST /relay HTTP/1.1\r\n{SOURCE}Content-Length: {length}\r\nExpect: 100-continue\r\n\r\n")
        return self.response()


class Upstream:
    """Echoes `host:body` and records it; `/slow` sends its prefix, then waits on a gate."""

    def __init__(self):
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.port = self.listener.getsockname()[1]
        self.transfers = []
        self.lock = threading.Lock()
        self.gates = queue.Queue()
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self):
        while True:
            stream, _ = self.listener.accept()
            threading.Thread(target=self.serve, args=(stream,), daemon=True).start()

    def serve(self, out):
        incoming = out.makefile("rb")
        try:
            while True:
                line = incoming.readline()
                if not line:
                    return
                slow = line.startswith(b"GET /slow ")
                host, length = "", 0
                while True:
                    line = incoming.readline()
                    if not line:
                        return
                    name, colon, value = line.decode().rstrip("\r\n").partition(":")
                    if not colon:
                        break
                    if name.lower() == "host":
                        host = value.strip()
                    elif name.lower() == "content-length":
                        length = int(value.strip())
                body = incoming.read(length)
                if len(body) != length:
                    return
                if slow:
                    prefix, gate = f"{host}:", threading.Event()
                    self.gates.put(gate)
                    out.sendall(f"HTTP/1.1 200 OK\r\nContent-Length: {len(prefix) + 4}\r\n\r\n{prefix}".encode())
                    gate.wait(WAIT)
                    out.sendall(b"tail")
                    continue
                payload = f"{host}:{body.decode()}"
                with self.lock:
                    self.transfers.append(payload)
                out.sendall(f"HTTP/1.1 200 OK\r\nContent-Length: {len(payload)}\r\n\r\n{payload}".encode())
        except OSError:
            return
        finally:
            incoming.close()
            out.close()


class Front:
    def __init__(self, image, work, state):
        self.child = subprocess.Popen([image, "--serve"], cwd=work, stdin=subprocess.DEVNULL,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                                      preexec_fn=ordinary_delivery)
        self.state = state
        self.errors = queue.Queue()
        self.lines = []
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        for line in self.child.stderr:
            line = line.rstrip("\n")
            if line.startswith("error "):
                self.errors.put(line)
            self.lines.append(line)

    def close(self):
        if self.child.poll() is None:
            self.child.kill()
            self.child.wait()

    def refusal(self):
        try:
            return self.errors.get(timeout=WAIT)
        except queue.Empty:
            raise AssertionError("no refusal reported") from None

    def hold(self):
        path = self.state / "reload.json"
        path.unlink(missing_ok=True)
        os.mkfifo(path, 0o600)
        # Held before the signal: Front's open does not wait for a writer, its read does.
        writer = os.fdopen(os.open(path, os.O_RDWR), "wb", buffering=0)
        kill(self.child, signal.SIGHUP)
        deadline = time.monotonic() + WAIT
        while time.monotonic() < deadline:
            for fd in proc(self.child.pid, "fd").iterdir():
                try:
                    if os.path.samestat(os.stat(fd), os.fstat(writer.fileno())):
                        return writer
                except FileNotFoundError:
                    continue
            time.sleep(0.002)
        writer.close()
        raise AssertionError("no attempt opened reload.json")

    def attempt(self, body):
        with self.hold() as writer:
            writer.write(body.encode())

    def committed(self):
        return (self.state / "committed.front").read_bytes()


def hup(hirsel, package, work):
    config, state, tunnel, control, assets = (work / name for name in ("config", "state", "tunnel", "control",
                                                                       "assets"))
    for directory in (config, state, tunnel, control, assets):
        directory.mkdir(mode=0o700)
    with socket.create_server(("127.0.0.1", 0)) as probe:
        port = probe.getsockname()[1]
    upstream = Upstream()
    old = settings(port, upstream.port, "one.txt", 1, "old", 2)
    new = settings(port, upstream.port, "two.txt", 2, "next", 1)
    (config / "baseline.hdata").write_text(old)
    for name, body in (("one.txt", "old\n"), ("two.txt", "new\n"), ("ready.txt", "ready\n")):
        (config / name).write_text(body)
    (assets / "asset.txt").write_text("static asset\n")

    def bundle(data):
        digest = hashlib.sha256(data).hexdigest()
        (state / f"bundle-{digest}.hdata").write_bytes(data)
        return digest

    old_digest, new_digest = bundle(old.encode()), bundle(new.encode())
    invalid = bundle(b"not an HDATA document")
    moved = bundle(new.replace('"origin.sock"', '"moved.sock"').encode())
    mismatched = "0" * 64
    (state / f"bundle-{mismatched}.hdata").write_text(new)

    net = (f"UnixRoot tunnel {tunnel};UnixListen tunnel origin.sock;"
           f"UnixRoot control {control};UnixListen control reload.sock;"
           f"Listen ::/0 {port}-{port};Listen 0.0.0.0/0 {port}-{port};"
           f"Connect 127.0.0.1/32 {upstream.port}-{upstream.port}")
    image = build(hirsel, package, work / "hirsel-front",
                  ["Clock", "Tasks", "Process", "Stdin", "Stdout", "Stderr", f"ReadOnlyDir={config}",
                   f"ReadOnlyDir={assets}", f"Net={net}"],
                  "--frozen", "--package-store", package / "vendor", "--set", "build.root_limit=134217728",
                  "--dir", state, cwd=work)

    front = Front(image, work, state)
    opened = []

    def http_unix(path):
        conn = Http.unix(path)
        opened.append(conn)
        return conn

    try:
        origin = tunnel / "origin.sock"
        control_socket = control / "reload.sock"
        deadline = time.monotonic() + WAIT
        while True:
            if front.child.poll() is not None:
                front.reader.join(WAIT)
                raise AssertionError(f"Front exited {front.child.returncode}: {front.lines}")
            assert time.monotonic() < deadline, f"Front did not become ready: {front.lines}"
            try:
                keep = http_unix(origin)
            except OSError:
                time.sleep(0.02)
                continue
            assert keep.get("/payload", SOURCE) == (200, b"old\n")
            break

        def readiness():
            for host in ("127.0.0.1", "::1"):
                http = Http.tcp(host, port)
                try:
                    assert http.get("/ready", "Host: ready\r\n") == (200, b"ready\n")
                finally:
                    http.close()

        readiness()
        pid = front.child.pid
        bound = listeners(pid)
        assert len(bound) == 4, bound

        def sockets():
            return [identity(origin), identity(control_socket)]

        inodes = sockets()
        executable = identity(proc(pid, "exe"))
        bootstrap = front.committed()

        def open_slow(expected_host):
            conn = http_unix(origin)
            conn.send(f"GET /slow HTTP/1.1\r\n{SOURCE}\r\n")
            status, length = conn.response_head()
            assert status == 200, status
            prefix = f"{expected_host}:".encode()
            assert length == len(prefix) + 4, length
            assert conn.read_bytes(len(prefix)) == prefix
            return conn, upstream.gates.get(timeout=WAIT)

        held = http_unix(origin)
        assert held.upload(1)[0] == 100
        slow1, gate1 = open_slow("old.example")
        slow2, gate2 = open_slow("old.example")
        front.attempt(manifest(1, new_digest))
        front.attempt("{}")
        assert front.refusal() == "error invalid reload manifest"
        assert keep.get("/payload", SOURCE) == (200, b"new\n")
        published = front.committed()
        assert published != bootstrap
        assert keep.get("/slow", SOURCE)[0] == 503
        gate1.set()
        assert slow1.read_bytes(4) == b"tail"
        slow1.close()
        time.sleep(0.03)
        assert keep.get("/slow", SOURCE)[0] == 503
        gate2.set()
        assert slow2.read_bytes(4) == b"tail"
        slow2.close()
        deadline = time.monotonic() + WAIT
        while True:
            conn = http_unix(origin)
            conn.send(f"GET /slow HTTP/1.1\r\n{SOURCE}\r\n")
            status, length = conn.response_head()
            if status == 200:
                prefix = b"next.example:"
                assert length == len(prefix) + 4, length
                assert conn.read_bytes(len(prefix)) == prefix
                slow3, gate3 = conn, upstream.gates.get(timeout=WAIT)
                break
            assert status == 503, status
            assert time.monotonic() < deadline, "epoch 2 slow credit never returned"
            time.sleep(0.02)
        assert keep.get("/slow", SOURCE)[0] == 503
        gate3.set()
        assert slow3.read_bytes(4) == b"tail"
        slow3.close()
        held.stream.sendall(b"x")
        assert held.response() == (200, b"old.example:x")
        admitted = http_unix(origin)
        assert admitted.upload(2)[0] == 100
        admitted.stream.sendall(b"xy")
        assert admitted.response() == (200, b"next.example:xy")
        with upstream.lock:
            assert upstream.transfers == ["old.example:x", "next.example:xy"], upstream.transfers
        readiness()

        # Each refusal consumes its wake and leaves the record and policy as they were.
        # The server can still hold epoch 1 for a moment after the client has read the last
        # response byte, so the first attempt to reach reclaim may report it as draining;
        # retry those (each is one more reported error) until epoch 1 has been reclaimed.
        draining = 0
        for body, refused in ((manifest(1, old_digest), "error stale epoch, current is 2"),
                              (manifest(2, mismatched), "error bundle digest mismatch"),
                              (manifest(2, invalid), "error "),
                              (manifest(2, moved), "error listener")):
            deadline = time.monotonic() + WAIT
            while True:
                front.attempt(body)
                line = front.refusal()
                if line != "error epoch 1 still draining":
                    break
                draining += 1
                assert time.monotonic() < deadline, "epoch 1 never finished draining"
                time.sleep(0.02)
            assert line.startswith(refused), line
            assert "draining" not in line, line
            assert front.committed() == published
            assert keep.get("/payload", SOURCE) == (200, b"new\n")
        front.attempt(manifest(2, old_digest))
        front.attempt("{}")
        assert front.refusal() == "error invalid reload manifest"
        assert keep.get("/payload", SOURCE) == (200, b"old\n")
        assert front.committed() != published
        rb1, rbg1 = open_slow("old.example")
        rb2, rbg2 = open_slow("old.example")
        assert keep.get("/slow", SOURCE)[0] == 503
        rbg1.set()
        assert rb1.read_bytes(4) == b"tail"
        rbg2.set()
        assert rb2.read_bytes(4) == b"tail"
        rb1.close()
        rb2.close()

        writer = front.hold()
        for _ in range(5):
            kill(front.child, signal.SIGHUP)
        assert hup_pending(pid)
        pending = state / "reload.pending"
        pending.write_text(manifest(2, new_digest))
        pending.rename(state / "reload.json")
        with writer:
            writer.write(b"{}")
        assert front.refusal() == "error invalid reload manifest"
        assert front.refusal() == "error stale epoch, current is 3"
        front.attempt(" " * 2048)
        assert front.refusal() == "error could not read bounded reload input"
        assert not hup_pending(pid)
        assert keep.get("/payload", SOURCE) == (200, b"old\n")

        assert front.child.pid == pid
        assert listeners(pid) == bound
        assert sockets() == inodes
        assert identity(proc(pid, "exe")) == executable
        readiness()
        for conn in (keep, held, admitted):
            conn.close()

        kill(front.child, signal.SIGTERM)
        status = front.child.wait(timeout=WAIT)
        front.reader.join(WAIT)
        assert status == 0, (status, front.lines)
        errors = [line for line in front.lines if line.startswith("error ")]
        assert len(errors) == 9 + draining, front.lines
    finally:
        front.close()
        for conn in opened:
            conn.close()


def signal_path(hirsel):
    with tempfile.TemporaryDirectory(prefix="front-signal-") as scratch:
        scratch = Path(scratch)
        (scratch / "direct").mkdir()
        (scratch / "hup").mkdir()
        direct(hirsel, scratch / "direct")
        with front_source(scratch / "hup") as front:
            hup(hirsel, front, scratch / "hup")


def main():
    install = input_path("HIRSEL_PLACE_TEST_INSTALL")
    hirsel = install / "hirsel"
    laws(hirsel)
    native(hirsel)
    signal_path(hirsel)
    print(f"hirsel-lang/front@{REVISION} with {RUNTIME_PATCH.name} passed")


if __name__ == "__main__":
    main()
