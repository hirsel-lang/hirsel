"""End-to-end and refusal-law proof for `tools/self-hosting/cli_dev_control.hirsel`.

Builds the dev control client without Rust or Buck in three configurations:
1. `standalone` on the Buck-free Linux x86-64 empty shell (`DT_NEEDED == [libc.so.6]`,
   zero `hirsel_core_*` symbols) with `--grant UnixClient=/run/hirsel --grant Clock`.
2. `native-object` linked with `tools/tests/dev-control-host.c`,
   `tools/self-hosting/git-credential-x86_64.s`, and
   `tools/self-hosting/checker-stat-x86_64.s` so ownership and `(dev, ino)`
   socket-path derivation run through the real `live_metadata` implementation.
3. `standalone` on the empty shell calling `cli_dev_control.run` directly through
   its `scoped fn(Dir, mut Bytes) -> Result[Metadata, IoError] waits` API.

Usage:
    TMPDIR=/dev/shm/hirsel-9896 python3 -B tools/self-hosting/cli_dev_control_laws.py
"""

from __future__ import annotations

import argparse
import ctypes
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))

from registered_shell import standalone
from tools.compiler_cycle import session as producer
from tools.compiler_cycle.cache import NativeBuildCache, cache_root, ensure_empty_shell

BWRAP = Path("/usr/bin/bwrap")
DBUS_SOCKET = Path("/run/dbus/system_bus_socket")
CLIENT_SRC = ROOT / "tools/self-hosting/cli_dev_control.hirsel"
CLIENT_MAIN_SRC = ROOT / "tools/self-hosting/cli_dev_control_main.hirsel"
STD_SHA256 = ROOT / "core/std/sha256.hirsel"
STD_HEX = ROOT / "core/std/hex.hirsel"
HOST_C = ROOT / "tools/tests/dev-control-host.c"
LIVE_META_S = ROOT / "tools/self-hosting/git-credential-x86_64.s"
STAT_S = ROOT / "tools/self-hosting/checker-stat-x86_64.s"
GRANT_RUNTIME = "/run/hirsel"
MESSAGE_BYTES = 8192

MAIN_OBSERVED_WRAPPER = b"""
pub fn main(argv: Args, input: Stdin, out: Stdout, err: Stderr, client: UnixClient, clk: Clock) -> Result[(), Exit] waits {
    cli_dev_control.main_observed(argv, input, out, err, client, clk)
}
"""

MAIN_SCOPED_WRAPPER = b"""
fn write_out(out: Stdout, err: Stderr, res: cli_dev_control.Output) -> Result[(), Exit] waits {
    if !string.is_empty(res.out) {
        stdout.write(out, res.out) ?=> |_| Exit(status: 74)
    }
    if !string.is_empty(res.err) {
        stderr.write(err, res.err) ?=> |_| Exit(status: 74)
    }
    if res.status == 0 {
        return Ok(())
    }
    Error(Exit(status: int.widen(res.status)))
}

fn parse_u64(s: String) -> u64 noalloc {
    let b = string.as_bytes(s)
    let mut v: u64 = 0
    for i in 0u64 .. list.len(b) {
        v = v * 10u64 + int.widen(b[i] - b'0')
    }
    v
}

pub fn main(argv: Args, out: Stdout, err: Stderr, project: Dir, client: UnixClient, clk: Clock) -> Result[(), Exit] waits {
    let Some(dev_s) = args.get(argv, 0) else { return Error(Exit(status: 64)) }
    let Some(ino_s) = args.get(argv, 1) else { return Error(Exit(status: 64)) }
    let Some(state_mode_s) = args.get(argv, 2) else { return Error(Exit(status: 64)) }
    let Some(path_s) = args.get(argv, 3) else { return Error(Exit(status: 64)) }
    let Some(cmd) = args.get(argv, 4) else { return Error(Exit(status: 64)) }
    let dev = parse_u64(dev_s)
    let ino = parse_u64(ino_s)
    let state_mode: u32 = int.narrow(parse_u64(state_mode_s))
    let mut calls: u64 = 0
    let res = cli_dev_control.run(client, clk, project, clone(cmd), None, true, scoped fn(_d: Dir, mut buf: Bytes) -> Result[cli_dev_control.Metadata, IoError] waits {
        calls += 1
        assert(list.len(buf) == 0)
        if calls == 1 {
            list.append(mut buf, string.as_bytes(path_s))
            Ok(cli_dev_control.Metadata(owned_by_caller: true, mode: 493u32, device: dev, inode: ino))
        } else {
            list.append(mut buf, string.as_bytes(path_s))
            list.append(mut buf, b"/.hirsel-dev")
            Ok(cli_dev_control.Metadata(owned_by_caller: true, mode: state_mode, device: dev, inode: ino + 1))
        }
    })
    write_out(out, err, res)
}
"""


def expected_socket_name(canonical: bytes, dev: int, ino: int) -> str:
    digest = sha256(canonical).hexdigest()[:16]
    return f"dev-{dev:x}-{ino:x}-{digest}.sock"


def pack_frame(
    *,
    flags: int,
    proj: tuple[int, int, int, int] = (0, 0, 0, 0),
    proj_err: int = 0,
    state: tuple[int, int, int, int] = (0, 0, 0, 0),
    state_err: int = 0,
    runtime: tuple[int, int, int, int] = (0, 0, 0, 0),
    runtime_err: int = 0,
    canonical: bytes = b"",
) -> bytes:
    header = struct.pack(
        "<8sQQQQQQQQQQQQQQQQQ",
        b"HDCDEV01",
        flags,
        *proj,
        proj_err,
        *state,
        state_err,
        *runtime,
        runtime_err,
        len(canonical),
    )
    return header + canonical


class UnixServer:
    def __init__(self, path: Path, handler):
        self.path = path
        self.handler = handler
        self.seen: list[tuple[bytes, bool]] = []
        self.lock = threading.Lock()
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        if path.exists():
            path.unlink()
        self.sock.bind(str(path))
        self.sock.listen(16)
        self.sock.settimeout(0.2)
        self.stop_event = threading.Event()
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    def _run(self) -> None:
        while not self.stop_event.is_set():
            try:
                conn, _ = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            try:
                conn.settimeout(1.0)
                buf = bytearray()
                got_eof = False
                while True:
                    chunk = conn.recv(4096)
                    if not chunk:
                        got_eof = True
                        break
                    buf.extend(chunk)
                    if len(buf) > 65536:
                        break
                req = bytes(buf)
                with self.lock:
                    idx = len(self.seen)
                    self.seen.append((req, got_eof))
                reply = self.handler(req, idx)
                if reply is not None:
                    try:
                        conn.sendall(reply)
                    except (BrokenPipeError, ConnectionResetError):
                        pass
            finally:
                conn.close()

    def count(self) -> int:
        with self.lock:
            return len(self.seen)

    def requests(self) -> list[tuple[bytes, bool]]:
        with self.lock:
            return list(self.seen)

    def close(self) -> None:
        self.stop_event.set()
        try:
            self.sock.close()
        except OSError:
            pass
        self.thread.join(timeout=2.0)
        if self.path.exists():
            self.path.unlink()

    def __enter__(self) -> UnixServer:
        return self

    def __exit__(self, *exc) -> None:
        self.close()


def bwrap_base(binary: Path, runtime_dir: Path, extra_binds: list[str] | None = None, *, chdir: str = "/tmp") -> list[str]:
    # Each call is synchronous. Collect orphaned namespace helpers from
    # earlier calls before they exhaust the bounded runner's process limit.
    try:
        while os.waitpid(-1, os.WNOHANG)[0]:
            pass
    except ChildProcessError:
        pass
    cmd = [
        str(BWRAP),
        "--unshare-all",
        "--clearenv",
        "--die-with-parent",
        "--new-session",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--chdir",
        chdir,
        "--setenv",
        "LC_ALL",
        "C",
    ]
    for sys_path in ("/usr/lib", "/lib", "/lib64", "/etc/ld.so.cache"):
        if Path(sys_path).exists():
            cmd.extend(["--ro-bind", sys_path, sys_path])
    cmd.extend(["--bind", str(runtime_dir), GRANT_RUNTIME])
    if extra_binds:
        cmd.extend(extra_binds)
    cmd.extend(["--ro-bind", str(binary), "/candidate", "--", "/candidate"])
    return cmd


def verify_empty_elf(binary: Path) -> None:
    dyn = subprocess.check_output(["readelf", "-dW", str(binary)], text=True)
    needed = []
    for line in dyn.splitlines():
        if "(NEEDED)" in line:
            start = line.find("[")
            end = line.find("]", start + 1)
            needed.append(line[start + 1 : end])
    if needed != ["libc.so.6"]:
        raise SystemExit(f"{binary}: expected DT_NEEDED == ['libc.so.6'], got {needed}")
    syms = subprocess.check_output(["readelf", "-sW", str(binary)], text=True)
    for line in syms.splitlines():
        if "hirsel_core_" in line:
            raise SystemExit(f"{binary}: unexpected hirsel_core_* symbol: {line.strip()}")
    raw = binary.read_bytes()
    home = os.environ.get("HOME", "")
    if home and home != "/" and home.encode() in raw:
        raise SystemExit(f"{binary}: leaked user HOME path {home!r} into binary")


def build_native_object(compiler: Path, units: list[tuple[str, bytes]], grants: list[str], dest: Path) -> Path:
    res = subprocess.run(
        [str(compiler), "native-object", *grants, *(f"{name}:{len(data)}" for name, data in units)],
        input=b"".join(data for _, data in units),
        capture_output=True,
    )
    if res.returncode or res.stderr or not res.stdout:
        raise SystemExit(f"native-object failed ({res.returncode}): {res.stderr.decode('utf-8', 'replace')}")
    dest.write_bytes(res.stdout)
    return dest


def parse_json_envelope(stdout: bytes) -> dict:
    try:
        return json.loads(stdout.decode("utf-8"))
    except Exception as exc:
        raise SystemExit(f"invalid JSON envelope {stdout!r}: {exc}") from exc


def assert_envelope_ok(res: subprocess.CompletedProcess, cmd: str, outcome_kind: str) -> dict:
    if res.returncode != 0 or res.stderr != b"":
        raise SystemExit(f"{cmd}: expected ok, got rc={res.returncode} out={res.stdout!r} err={res.stderr!r}")
    env = parse_json_envelope(res.stdout)
    assert env["v"] == 2, env
    assert env["command"] == cmd, env
    assert env["contract"] == "wait", env
    assert env["exit"] == 0, env
    assert env["exit_class"] == "ok", env
    assert env["outcome"] == {"kind": outcome_kind, "effect": "committed"}, env
    assert env["diagnostics"] == [], env
    assert env["error"] is None, env
    assert env["next"] == [], env
    assert env["target"]["kind"] == "dev", env
    return env


def assert_envelope_err(res: subprocess.CompletedProcess, cmd: str, exit_code: int, code: str, exit_class: str, *, field: str | None = None) -> dict:
    if res.returncode != exit_code or res.stderr != b"":
        raise SystemExit(
            f"{cmd}: expected rc={exit_code} code={code}, got rc={res.returncode} out={res.stdout!r} err={res.stderr!r}"
        )
    env = parse_json_envelope(res.stdout)
    assert env["v"] == 2, env
    assert env["command"] == cmd, env
    assert env["exit"] == exit_code, env
    assert env["exit_class"] == exit_class, env
    assert env["error"]["code"] == code, env
    assert env["error"]["exit_class"] == exit_class, env
    assert len(env["diagnostics"]) == 1 and env["diagnostics"][0]["code"] == code, env
    if field is not None:
        assert env["error"].get("field") == field, env
    return env


def check_six_commands(run_fn, runtime_dir: Path, sock_leaf: str, label: str, *, include_stop_timeout: bool = True) -> None:
    sock_path = runtime_dir / sock_leaf

    def link_handler(req: bytes, _idx: int) -> bytes:
        return json.dumps({"address": "127.0.0.1:41234", "state": req.decode()}).encode()

    with UnixServer(sock_path, link_handler) as srv:
        for direction in ("in", "out", "both"):
            res = run_fn(["--json", "dev link hold", direction])
            env = assert_envelope_ok(res, "dev link hold", "Link")
            assert env["result"]["state"] == f"link hold {direction}", env
        res = run_fn(["--json", "dev link open"])
        assert_envelope_ok(res, "dev link open", "Link")
        res = run_fn(["--json", "dev link cut"])
        assert_envelope_ok(res, "dev link cut", "Link")
        # Text mode check
        res_txt = run_fn(["dev link open"])
        assert res_txt.returncode == 0 and res_txt.stderr == b"", res_txt
        assert res_txt.stdout.startswith(b"dev link open Link (effect committed, exit 0)\n"), res_txt.stdout
        assert srv.requests() == [
            (b"link hold in", True),
            (b"link hold out", True),
            (b"link hold both", True),
            (b"link open", True),
            (b"link cut", True),
            (b"link open", True),
        ], srv.requests()

    # Invalid direction
    res = run_fn(["--json", "dev link hold", "side"])
    assert_envelope_err(res, "dev link hold", 2, "invalid_input", "invalid", field="direction")

    # Missing --link (address: null or absent)
    for payload in (b'{"address":null}', b'{}'):
        with UnixServer(sock_path, lambda _req, _idx, p=payload: p):
            res = run_fn(["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 75, "unavailable", "blocked")

    # dev stop polling loop: stop -> status(same) -> status(same) -> status(new)
    stop_replies = [
        b'{"session":"s-42","stopping":true}',
        b'{"session":"s-42","stopping":true}',
        b'{"session":"s-42","stopping":true}',
        b'{"session":"s-43","stopping":false}',
    ]
    with UnixServer(sock_path, lambda _req, idx: stop_replies[min(idx, len(stop_replies) - 1)]) as srv:
        res = run_fn(["--json", "dev stop"])
        env = assert_envelope_ok(res, "dev stop", "Stopped")
        assert env["result"]["session"] == "s-42", env
        assert [r for r, eof in srv.requests() if eof] == [b"stop", b"status", b"status", b"status"], srv.requests()

    # dev stop timeout
    if include_stop_timeout:
        with UnixServer(sock_path, lambda _req, _idx: b'{"session":"stuck"}'):
            res = run_fn(["--json", "--stop-timeout-ms", "180", "dev stop"])
            assert_envelope_err(res, "dev stop", 75, "deadline", "blocked")

    # dev checkpoint & restore
    def ckpt_handler(req: bytes, _idx: int) -> bytes:
        verb, name = req.decode().split(" ", 1)
        return json.dumps({"name": name, "verb": verb, "copied": "reflink", "ms": 1.25}).encode()

    with UnixServer(sock_path, ckpt_handler) as srv:
        res = run_fn(["--json", "dev checkpoint", "snap1"])
        env = assert_envelope_ok(res, "dev checkpoint", "Checkpointed")
        assert env["result"]["name"] == "snap1", env
        res = run_fn(["--json", "dev restore", "snap1"])
        env = assert_envelope_ok(res, "dev restore", "Restored")
        assert env["result"]["name"] == "snap1", env
        res_txt = run_fn(["dev restore", "snap1"])
        assert res_txt.returncode == 0 and b"dev restore Restored (effect committed, exit 0)" in res_txt.stdout, res_txt
        assert srv.requests() == [
            (b"checkpoint snap1", True),
            (b"restore snap1", True),
            (b"restore snap1", True),
        ], srv.requests()

    # Missing checkpoint name
    for cmd in ("dev checkpoint", "dev restore"):
        res = run_fn(["--json", cmd])
        assert_envelope_err(res, cmd, 2, "invalid_input", "invalid", field="name")

    # Checkpoint refusal codes
    cases = [
        ("UnknownCheckpoint", 1, "unknown_checkpoint", "negative"),
        ("InvalidName", 1, "invalid_name", "negative"),
        ("NoStore", 1, "no_store", "negative"),
        ("Busy", 75, "busy", "blocked"),
        ("Stopping", 75, "stopping", "blocked"),
        ("Pending", 75, "pending", "blocked"),
        ("NotServing", 75, "not_serving", "blocked"),
        ("Shared", 1, "failed", "negative"),
    ]
    for wire_code, exit_code, env_code, exit_class in cases:
        payload = json.dumps({"refused": wire_code, "detail": f"detail {wire_code}"}).encode()
        with UnixServer(sock_path, lambda _req, _idx, p=payload: p):
            res = run_fn(["--json", "dev checkpoint", "snap1"])
            assert_envelope_err(res, "dev checkpoint", exit_code, env_code, exit_class)

    # No live session
    res = run_fn(["--json", "dev link open"])
    assert_envelope_err(res, "dev link open", 75, "unavailable", "blocked")
    print(f"[ok] {label}: all 6 commands + refusals (json & text)", flush=True)


def check_security_laws(run_fn, runtime_dir: Path, sock_leaf: str, project_dir: Path, st, label: str, *, include_expect_socket: bool = True) -> None:
    sock_path = runtime_dir / sock_leaf

    # 1. Wrong peer UID refused (/run/dbus/system_bus_socket, uid 0 != caller euid)
    if not DBUS_SOCKET.is_socket():
        raise SystemExit(f"expected root-owned AF_UNIX socket at {DBUS_SOCKET} for peer-UID refusal law")
    dbus_target = runtime_dir / sock_leaf
    dbus_target.touch()
    try:
        res = run_fn(
            ["--json", "dev link open"],
            extra_binds=["--ro-bind", str(DBUS_SOCKET), f"{GRANT_RUNTIME}/{sock_leaf}"],
        )
        assert_envelope_err(res, "dev link open", 1, "denied", "negative")
        res_txt = run_fn(
            ["dev link open"],
            extra_binds=["--ro-bind", str(DBUS_SOCKET), f"{GRANT_RUNTIME}/{sock_leaf}"],
        )
        assert res_txt.returncode == 1 and res_txt.stderr.startswith(b"hirsel: denied:"), res_txt
    finally:
        if dbus_target.exists():
            dbus_target.unlink()

    # 2. Bounded reply: exact 8192 allowed, 8193 & 16384 refused, invalid JSON refused, empty -> unavailable
    prefix = b'{"address":"127.0.0.1:9","pad":"'
    suffix = b'"}'
    exact = prefix + b"a" * (MESSAGE_BYTES - len(prefix) - len(suffix)) + suffix
    assert len(exact) == MESSAGE_BYTES
    with UnixServer(sock_path, lambda _req, _idx: exact):
        res = run_fn(["--json", "dev link open"])
        assert_envelope_ok(res, "dev link open", "Link")
    for oversize in (MESSAGE_BYTES + 1, MESSAGE_BYTES * 2):
        with UnixServer(sock_path, lambda _req, _idx, n=oversize: b"{" + b"x" * (n - 1)):
            res = run_fn(["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 1, "frame_too_large", "negative")
    with UnixServer(sock_path, lambda _req, _idx: b'{"broken'):
        res = run_fn(["--json", "dev link open"])
        assert_envelope_err(res, "dev link open", 1, "invalid_reply", "negative")
    with UnixServer(sock_path, lambda _req, _idx: b""):
        res = run_fn(["--json", "dev link open"])
        assert_envelope_err(res, "dev link open", 75, "unavailable", "blocked")

    # 3. Wrong (dev, ino) or wrong canonical digest socket path is never connected to
    canonical = os.fsencode(os.path.realpath(project_dir))
    wrong_leaves = [
        expected_socket_name(canonical, st.st_dev, st.st_ino + 1),
        expected_socket_name(canonical, st.st_dev + 1, st.st_ino),
        f"dev-{st.st_dev:x}-{st.st_ino:x}-0000000000000000.sock",
    ]
    for leaf in wrong_leaves:
        assert leaf != sock_leaf
        with UnixServer(runtime_dir / leaf, lambda _req, _idx: b'{"address":"127.0.0.1:1"}') as wrong_srv:
            res = run_fn(["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 75, "unavailable", "blocked")
            assert wrong_srv.count() == 0, f"client connected to wrong socket {leaf}"
    if include_expect_socket:
        res = run_fn(["--json", "--expect-socket", wrong_leaves[0], "dev link open"])
        assert_envelope_err(res, "dev link open", 1, "denied", "negative")
    print(f"[ok] {label}: peer UID, bounded reply, wrong (dev, ino) refusal laws", flush=True)


def check_live_metadata_laws(host_bin: Path, work: Path, runtime_dir: Path, project_dir: Path, sock_leaf: str) -> None:
    def run_host(host_flags: list[str], cli_args: list[str], *, rt: Path = runtime_dir) -> subprocess.CompletedProcess:
        cmd = bwrap_base(host_bin, rt, extra_binds=["--ro-bind", str(work), str(work)])
        return subprocess.run([*cmd, *host_flags, "--", *cli_args], capture_output=True, timeout=15)

    state_dir = project_dir / ".hirsel-dev"
    sock_path = runtime_dir / sock_leaf
    with UnixServer(sock_path, lambda _req, _idx: b'{"address":"127.0.0.1:7"}') as srv:
        # Private 0o700 .hirsel-dev succeeds
        state_dir.mkdir(mode=0o700)
        os.chmod(state_dir, 0o700)
        res = run_host(["--project", str(project_dir), "--runtime", str(runtime_dir)], ["--json", "dev link open"])
        assert_envelope_ok(res, "dev link open", "Link")
        assert srv.count() == 1

        # Group- and world-accessible .hirsel-dev refused (never connects!)
        for bad_mode in (0o750, 0o755, 0o701, 0o710, 0o770, 0o777):
            os.chmod(state_dir, bad_mode)
            res = run_host(["--project", str(project_dir)], ["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 1, "denied", "negative")
        os.chmod(state_dir, 0o700)

        # Non-owner .hirsel-dev (injected via __wrap_checker_stat) refused
        res = run_host(["--project", str(project_dir), "--inject-other-owner-state"], ["--json", "dev link open"])
        assert_envelope_err(res, "dev link open", 1, "denied", "negative")

        # Symlinked .hirsel-dev refused (ELOOP)
        other = work / "other-state"
        other.mkdir(mode=0o700)
        state_dir.rmdir()
        os.symlink(other, state_dir)
        res = run_host(["--project", str(project_dir)], ["--json", "dev link open"])
        assert_envelope_err(res, "dev link open", 1, "denied", "negative")
        state_dir.unlink()

        # Regular file .hirsel-dev refused (ENOTDIR)
        state_dir.write_bytes(b"not a dir")
        res = run_host(["--project", str(project_dir)], ["--json", "dev link open"])
        assert_envelope_err(res, "dev link open", 1, "denied", "negative")
        state_dir.unlink()
        state_dir.mkdir(mode=0o700)
        os.chmod(state_dir, 0o700)

        # World-accessible runtime dir refused
        os.chmod(runtime_dir, 0o755)
        try:
            res = run_host(["--project", str(project_dir), "--runtime", str(runtime_dir)], ["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 1, "denied", "negative")
        finally:
            os.chmod(runtime_dir, 0o700)

        # Non-live run mode refused by live_metadata (-EACCES)
        for bad_run in (0, 2, 3, 99):
            res = run_host(["--project", str(project_dir), "--inject-run", str(bad_run)], ["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 1, "denied", "negative")

        # TOCTOU (dev, ino) mismatch on live_metadata second checker_stat (-ESTALE)
        for flag in ("--inject-wrong-dev", "--inject-wrong-ino"):
            res = run_host(["--project", str(project_dir), flag], ["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 1, "denied", "negative")

        assert srv.count() == 1, f"refused calls must never dial the socket, got {srv.count()}"

        # Symlinked project directory resolves to canonical path via live_metadata
        alias = work / "project-alias"
        os.symlink(project_dir, alias)
        res = run_host(["--project", str(alias)], ["--json", "dev link open"])
        env = assert_envelope_ok(res, "dev link open", "Link")
        assert env["target"]["directory"] == os.path.realpath(project_dir), env
        assert srv.count() == 2

    state_dir.rmdir()
    print("[ok] live_metadata (native-object): owner-only, mode, symlink, non-live, ESTALE, canonical alias", flush=True)


def check_scoped_run_api(scoped_bin: Path, runtime_dir: Path, project_dir: Path, st, sock_leaf: str) -> None:
    canonical = os.path.realpath(project_dir)
    state_dir = project_dir / ".hirsel-dev"
    state_dir.mkdir(mode=0o700)
    os.chmod(state_dir, 0o700)
    sock_path = runtime_dir / sock_leaf
    try:
        with UnixServer(sock_path, lambda _req, _idx: b'{"address":"127.0.0.1:8"}') as srv:
            cmd = bwrap_base(scoped_bin, runtime_dir, extra_binds=["--ro-bind", str(project_dir), "/project"])
            res = subprocess.run(
                [*cmd, str(st.st_dev), str(st.st_ino), str(0o700), canonical, "dev link open"],
                capture_output=True,
                timeout=15,
            )
            assert_envelope_ok(res, "dev link open", "Link")
            assert srv.count() == 1

            res_bad = subprocess.run(
                [*cmd, str(st.st_dev), str(st.st_ino), str(0o755), canonical, "dev link open"],
                capture_output=True,
                timeout=15,
            )
            assert_envelope_err(res_bad, "dev link open", 1, "denied", "negative")
            assert srv.count() == 1
    finally:
        state_dir.rmdir()
    print("[ok] standalone scoped fn `cli_dev_control.run` API", flush=True)


def check_standalone_live_metadata(live_bin: Path, work: Path, runtime_dir: Path, project_dir: Path, st, sock_leaf: str) -> None:
    def run_live(cli_args: list[str], extra_binds: list[str] | None = None, *, cwd: Path = project_dir) -> subprocess.CompletedProcess:
        binds = ["--ro-bind", str(work), str(work), *(extra_binds or [])]
        cmd = bwrap_base(live_bin, runtime_dir, extra_binds=binds, chdir=str(cwd))
        return subprocess.run([*cmd, *cli_args], input=b"", capture_output=True, timeout=15)

    state_dir = project_dir / ".hirsel-dev"
    sock_path = runtime_dir / sock_leaf
    with UnixServer(sock_path, lambda _req, _idx: b'{"address":"127.0.0.1:11"}') as srv:
        state_dir.mkdir(mode=0o700)
        os.chmod(state_dir, 0o700)
        res = run_live(["--json", "dev link open"])
        env = assert_envelope_ok(res, "dev link open", "Link")
        assert env["target"]["directory"] == os.path.realpath(project_dir), env
        assert srv.count() == 1

        for bad_mode in (0o750, 0o755, 0o701, 0o777):
            os.chmod(state_dir, bad_mode)
            res = run_live(["--json", "dev link open"])
            assert_envelope_err(res, "dev link open", 1, "denied", "negative")
        os.chmod(state_dir, 0o700)

        other = work / "live-other-state"
        other.mkdir(mode=0o700)
        state_dir.rmdir()
        os.symlink(other, state_dir)
        res = run_live(["--json", "dev link open"])
        assert res.returncode != 0, res
        state_dir.unlink()

        state_dir.write_bytes(b"not a dir")
        res = run_live(["--json", "dev link open"])
        assert res.returncode != 0, res
        state_dir.unlink()

        assert srv.count() == 1, f"refused standalone live_metadata calls must not dial, got {srv.count()}"

        alias = work / "live-project-alias"
        os.symlink(project_dir, alias)
        res = run_live(["--json", "dev link open"], cwd=alias)
        env = assert_envelope_ok(res, "dev link open", "Link")
        assert env["target"]["directory"] == os.path.realpath(project_dir), env
        assert srv.count() == 2

    check_security_laws(run_live, runtime_dir, sock_leaf, project_dir, st, "standalone-live", include_expect_socket=False)
    check_six_commands(run_live, runtime_dir, sock_leaf, "standalone-live", include_stop_timeout=False)
    print("[ok] standalone host.live_metadata (cli_dev_control_main.hirsel): full empty-shell proof", flush=True)


def resolve_compiler(work: Path, explicit: Path | None) -> Path:
    if explicit is not None:
        return explicit.resolve()
    cache_dir = cache_root() / "native-build-cache"
    with NativeBuildCache.open(cache_dir) as cache:
        dest = work / "driver"
        built = producer.cached_driver(cache, ROOT / "compiler", dest)
        print("driver", "hit" if built.hit else "built", built.digest, len(built.data), flush=True)
        return dest


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--compiler", type=Path, default=None, help="reuse an existing compiled Hirsel driver")
    args = parser.parse_args()

    # Linux PR_SET_CHILD_SUBREAPER makes orphaned bwrap helpers ours.
    if ctypes.CDLL(None, use_errno=True).prctl(36, 1, 0, 0, 0) != 0:
        raise OSError(ctypes.get_errno(), "cannot adopt sandbox descendants")
    shell_info = ensure_empty_shell()
    shell_path: Path = shell_info["shell"]
    receipt = shell_info["receipt"]
    shell_bytes = shell_path.read_bytes()
    descriptor = receipt["descriptor_digest"]
    kit = (shell_bytes, descriptor)
    print(
        "empty-shell",
        "cached" if shell_info["cached"] else "built",
        receipt["image_sha256"],
        descriptor,
        flush=True,
    )

    with tempfile.TemporaryDirectory(prefix="dev-control-laws-") as tmp:
        work = Path(tmp)
        os.chmod(work, 0o755)
        compiler = resolve_compiler(work, args.compiler)

        shared_units = [
            ("std.sha256", STD_SHA256.read_bytes()),
            ("std.hex", STD_HEX.read_bytes()),
            ("cli_dev_control", CLIENT_SRC.read_bytes()),
        ]
        grants = ["--grant", f"UnixClient={GRANT_RUNTIME}", "--grant", "Clock"]

        # 1. Standalone on Buck-free empty shell
        standalone_bin = standalone(
            str(compiler),
            kit,
            [*shared_units, ("main", MAIN_OBSERVED_WRAPPER)],
            grants,
            work / "dev-control-standalone",
            4 << 20,
        )
        verify_empty_elf(standalone_bin)
        print(f"standalone {standalone_bin.stat().st_size} B verified (DT_NEEDED=[libc.so.6], no hirsel_core_*)", flush=True)

        # 2. native-object + dev-control-host.c + live_metadata assembly
        obj = build_native_object(compiler, [*shared_units, ("main", MAIN_OBSERVED_WRAPPER)], grants, work / "dev-control.o")
        renamed = work / "dev-control-renamed.o"
        subprocess.run(
            ["llvm-objcopy", "--redefine-sym", "main=hirsel_dev_control_main", str(obj), str(renamed)],
            check=True,
        )
        host_bin = work / "dev-control-host"
        subprocess.run(
            [
                "cc",
                "-O2",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-DHAVE_HIRSEL_MAIN",
                "-Wl,-z,noexecstack",
                "-Wl,--wrap=checker_stat",
                str(HOST_C),
                str(LIVE_META_S),
                str(STAT_S),
                str(renamed),
                "-o",
                str(host_bin),
            ],
            check=True,
        )
        print(f"native-object host {host_bin.stat().st_size} B linked", flush=True)

        # 3. Standalone final entry using real `host.live_metadata` (6005fdf1)
        live_grants = ["--grant", "ReadOnlyDir=.", *grants]
        live_units = [*shared_units, ("main", CLIENT_MAIN_SRC.read_bytes())]
        live_bin = standalone(
            str(compiler),
            kit,
            live_units,
            live_grants,
            work / "dev-control-live",
            4 << 20,
        )
        verify_empty_elf(live_bin)
        print(f"standalone-live {live_bin.stat().st_size} B verified (DT_NEEDED=[libc.so.6], no hirsel_core_*)", flush=True)

        # Confirm native-object refuses host.live_metadata
        refused_obj = subprocess.run(
            [str(compiler), "native-object", *live_grants, *(f"{name}:{len(data)}" for name, data in live_units)],
            input=b"".join(data for _, data in live_units),
            capture_output=True,
        )
        if refused_obj.returncode not in (65, 70) or b"live_metadata requires the untaped empty shell" not in refused_obj.stderr:
            raise SystemExit(f"expected native-object to refuse live_metadata, got {refused_obj.returncode} {refused_obj.stderr!r}")

        # 4. Standalone scoped fn `run(...)` API proof
        scoped_bin = standalone(
            str(compiler),
            kit,
            [*shared_units, ("main", MAIN_SCOPED_WRAPPER)],
            ["--dir", "/project", *grants],
            work / "dev-control-scoped",
            4 << 20,
        )
        verify_empty_elf(scoped_bin)

        # Prepare test project & runtime directories
        project_dir = work / "project"
        project_dir.mkdir(mode=0o755)
        os.chmod(project_dir, 0o755)
        runtime_dir = work / "runtime"
        runtime_dir.mkdir(mode=0o700)
        os.chmod(runtime_dir, 0o700)
        st = os.stat(project_dir)
        canonical = os.fsencode(os.path.realpath(project_dir))
        sock_leaf = expected_socket_name(canonical, st.st_dev, st.st_ino)
        print(f"socket_leaf={sock_leaf}", flush=True)

        def run_native_host(cli_args: list[str], extra_binds: list[str] | None = None) -> subprocess.CompletedProcess:
            binds = ["--ro-bind", str(work), str(work), *(extra_binds or [])]
            cmd = bwrap_base(host_bin, runtime_dir, extra_binds=binds)
            return subprocess.run(
                [*cmd, "--project", str(project_dir), "--runtime", str(runtime_dir), "--", *cli_args],
                capture_output=True,
                timeout=15,
            )

        # Obtain a real live_metadata frame via --probe-only for the standalone binary
        probe_cmd = bwrap_base(host_bin, runtime_dir, extra_binds=["--ro-bind", str(work), str(work)])
        probe = subprocess.run(
            [*probe_cmd, "--project", str(project_dir), "--runtime", str(runtime_dir), "--probe-only"],
            capture_output=True,
            timeout=15,
        )
        assert probe.returncode == 0 and probe.stdout.startswith(b"HDCDEV01"), (probe.returncode, probe.stderr)

        def run_standalone(cli_args: list[str], extra_binds: list[str] | None = None, frame: bytes = probe.stdout) -> subprocess.CompletedProcess:
            cmd = bwrap_base(standalone_bin, runtime_dir, extra_binds=extra_binds)
            return subprocess.run([*cmd, *cli_args], input=frame, capture_output=True, timeout=15)

        check_standalone_live_metadata(live_bin, work, runtime_dir, project_dir, st, sock_leaf)
        check_live_metadata_laws(host_bin, work, runtime_dir, project_dir, sock_leaf)
        check_security_laws(run_native_host, runtime_dir, sock_leaf, project_dir, st, "native-object")
        check_six_commands(run_native_host, runtime_dir, sock_leaf, "native-object")
        check_security_laws(run_standalone, runtime_dir, sock_leaf, project_dir, st, "standalone")
        check_six_commands(run_standalone, runtime_dir, sock_leaf, "standalone")
        check_scoped_run_api(scoped_bin, runtime_dir, project_dir, st, sock_leaf)

        # Verify standalone also refuses bad state_dir/runtime_dir frames directly
        bad_frame = pack_frame(
            flags=1,
            proj=(1, 0o755, st.st_dev, st.st_ino),
            state=(1, 0o755, st.st_dev, st.st_ino + 1),
            canonical=canonical,
        )
        res_bad = run_standalone(["--json", "dev link open"], frame=bad_frame)
        assert_envelope_err(res_bad, "dev link open", 1, "denied", "negative")

        # Verify frame magic/length tampering refused
        res_trunc = run_standalone(["--json", "dev link open"], frame=b"HDCDEV01short")
        assert_envelope_err(res_trunc, "dev link open", 2, "invalid_input", "invalid", field="frame")

    print("ALL DEV CONTROL LAWS PASSED", flush=True)


if __name__ == "__main__":
    main()
