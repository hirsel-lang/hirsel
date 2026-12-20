"""Framed stdin/stdout `session v1` client for the self-hosted Hirsel compiler."""

from __future__ import annotations

import array
import fcntl
import json
import os
from pathlib import Path
import platform
import re
import shlex
import socket
import stat
import struct
import subprocess
import tempfile
import threading
import time

from tools.lib.atomic import atomic_write_bytes, atomic_write_json, utc_now
from tools.lib.hashutil import sha256_bytes, sha256_file

from .errors import Refused
from .seed import ROOT, read_sources

BWRAP = Path("/usr/bin/bwrap")
SESSION_HEADER = b"session v1\n"
RESPONSE_RE = re.compile(rb"^response (\d+) (\d+) (\d+)\n$")
MAX_RESPONSE_BYTES = 128 * 1024 * 1024


def _isolation() -> list[str]:
    if not BWRAP.is_file():
        raise Refused(f"bubblewrap unavailable at {BWRAP}")
    cmd = [
        str(BWRAP),
        "--unshare-all",
        "--clearenv",
        "--die-with-parent",
        "--new-session",
        "--tmpfs",
        "/tmp",
        "--chdir",
        "/tmp",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--setenv",
        "LC_ALL",
        "C",
    ]
    for sys_path in ("/usr/lib", "/lib", "/lib64", "/etc/ld.so.cache"):
        if Path(sys_path).exists():
            cmd.extend(["--ro-bind", sys_path, sys_path])
    return cmd


def isolated_command(candidate_path: Path) -> list[str]:
    return [*_isolation(), "--ro-bind", str(candidate_path), "/candidate", "--", "/candidate"]


class SessionClosed(Refused):
    """The process exited before writing any part of the next response."""

    def __init__(self, mode: str, rc: int, stderr: bytes):
        self.rc = rc
        self.stderr = stderr
        super().__init__(f"session v1 closed without response on {mode} (exit {rc}): {stderr[:400]!r}")


def _read_exact(stream, count: int, label: str) -> bytes:
    if count == 0:
        return b""
    buf = bytearray()
    while len(buf) < count:
        chunk = stream.read(count - len(buf))
        if not chunk:
            raise Refused(f"session v1 truncated {label}: expected {count} bytes, got {len(buf)}")
        buf.extend(chunk)
    return bytes(buf)


def encode_response_frame(status: int, meta: dict, body: bytes) -> bytes:
    """Encode a `session v1` response frame (used by protocol tests)."""
    meta_bytes = json.dumps(meta, separators=(",", ":"), sort_keys=True).encode("utf-8")
    head = f"response {status} {len(meta_bytes)} {len(body)}\n".encode("ascii")
    return head + meta_bytes + body


class SessionV1Client:
    """Single stdio-framed `session v1` process without external daemons or fallback."""

    def __init__(self, cmd: list[str], *, cwd: str, env: dict[str, str], timeout_s: int = 120):
        proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        self._attach(proc, timeout_s)

    def _attach(self, proc: subprocess.Popen, timeout_s: int) -> None:
        self._timeout_s = timeout_s
        self._closed = False
        self.timed_out = False
        self._proc = proc
        self.pid = self._proc.pid
        # A hung candidate must not hang the cycle: kill it at the session deadline.
        self._watchdog = threading.Timer(timeout_s, self._expire)
        self._watchdog.daemon = True
        self._watchdog.start()
        assert self._proc.stdin is not None
        assert self._proc.stdout is not None
        assert self._proc.stderr is not None
        # The handshake goes out with the first request, so a process that ends before it
        # (a runner refusing admission) fails that request with its exit status readable.
        self._handshake_sent = False

    @property
    def exit_code(self) -> int | None:
        """The process's exit status once it has ended, else None."""
        return self._proc.poll()

    def _expire(self) -> None:
        if self._proc.poll() is None:
            self.timed_out = True
            self._proc.kill()

    def _abort_and_read_stderr(self) -> str:
        """Stop the candidate and return what it wrote to stderr; never waits on it."""
        self._closed = True
        self._watchdog.cancel()
        if self._proc.poll() is None:
            self._proc.kill()
        for stream in (self._proc.stdin, self._proc.stdout):
            try:
                if stream is not None:
                    stream.close()
            except OSError:
                pass
        err = b""
        if self._proc.stderr is not None:
            err = self._proc.stderr.read()
            self._proc.stderr.close()
        self._proc.wait()
        return err.decode("utf-8", errors="replace")

    def request(self, mode: str, payload: bytes, extra_args: tuple[str, ...] = ()) -> dict:
        if self._closed:
            raise Refused("session v1 client is already closed")
        assert self._proc.stdin is not None
        assert self._proc.stdout is not None

        parts = ["request", mode, str(len(payload)), *extra_args]
        header = (" ".join(parts) + "\n").encode("utf-8")
        started = time.monotonic_ns()
        try:
            if not self._handshake_sent:
                self._handshake_sent = True
                self._proc.stdin.write(SESSION_HEADER)
            self._proc.stdin.write(header)
            if payload:
                self._proc.stdin.write(payload)
            self._proc.stdin.flush()
        except BrokenPipeError as exc:
            stderr = self._abort_and_read_stderr()
            raise Refused(f"session v1 write failed on {mode}: {stderr.strip()!r}") from exc

        line = self._proc.stdout.readline(65536)
        if not line:
            # EOF may precede waitable exit. Keep the watchdog armed while collecting the real status.
            _, stderr = self._proc.communicate()
            self._closed = True
            self._watchdog.cancel()
            if self.timed_out:
                raise Refused(f"session v1 candidate timed out after {self._timeout_s}s on {mode} (pid {self.pid})")
            raise SessionClosed(mode, self._proc.returncode, stderr)
        m = RESPONSE_RE.match(line)
        if not m:
            stderr = self._abort_and_read_stderr()
            raise Refused(f"malformed session v1 response header {line!r} (stderr={stderr.strip()!r})")

        status = int(m[1])
        meta_len = int(m[2])
        body_len = int(m[3])
        if meta_len > MAX_RESPONSE_BYTES or body_len > MAX_RESPONSE_BYTES:
            self._abort_and_read_stderr()
            raise Refused(f"session v1 response exceeds limit: meta={meta_len}, body={body_len}")

        try:
            meta_bytes = _read_exact(self._proc.stdout, meta_len, "metadata")
            body_bytes = _read_exact(self._proc.stdout, body_len, "body")
        except Refused:
            self._abort_and_read_stderr()
            raise
        elapsed_ms = (time.monotonic_ns() - started) / 1_000_000.0

        try:
            meta = json.loads(meta_bytes.decode("utf-8")) if meta_bytes else {}
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            self._abort_and_read_stderr()
            raise Refused(f"invalid session v1 metadata JSON: {exc}") from None
        if not isinstance(meta, dict):
            self._abort_and_read_stderr()
            raise Refused("session v1 metadata must be a JSON object")

        return {
            "status": status,
            "meta": meta,
            "metadata_bytes": meta_len,
            "body": body_bytes,
            "exec_ms": round(elapsed_ms, 3),
            "payload_sha256": sha256_bytes(payload),
            "body_sha256": sha256_bytes(body_bytes),
        }

    def close(self) -> dict:
        if self._closed:
            return {"exit_rc": self._proc.returncode, "stderr": ""}
        self._closed = True
        self._watchdog.cancel()
        assert self._proc.stdin is not None
        try:
            self._proc.stdin.close()
        except OSError:
            pass
        try:
            tail_out = self._proc.stdout.read() if self._proc.stdout else b""
            err = self._proc.stderr.read() if self._proc.stderr else b""
            for stream in (self._proc.stdout, self._proc.stderr):
                if stream is not None:
                    stream.close()
            rc = self._proc.wait(timeout=self._timeout_s)
        except subprocess.TimeoutExpired:
            self._proc.kill()
            self._proc.wait()
            raise Refused(f"session v1 process did not exit cleanly after EOF (pid {self.pid})") from None
        err_text = err.decode("utf-8", errors="replace")
        if tail_out:
            raise Refused(f"session v1 wrote {len(tail_out)} trailing bytes after final response")
        if rc != 0:
            raise Refused(f"session v1 process exited {rc} on EOF: {err_text.strip()!r}")
        return {"exit_rc": rc, "stderr": err_text}

    def abort(self) -> str:
        """Stop the process without waiting for a clean exit; return its stderr."""
        if self._closed:
            return ""
        return self._abort_and_read_stderr()

    def __enter__(self) -> SessionV1Client:
        return self

    def __exit__(self, exc_type, exc, tb) -> None:
        if exc_type is not None:
            self.abort()
        else:
            self.close()


# No program in the ordinary producer, seed or session path is a private checker.
_CHECKER_IMAGE_SHA256: str | None = None


class _CheckerRoot:
    """The controller owns the enclosing private run area and removes it after the last lease."""

    def __init__(self, run_area: Path):
        self._lock = threading.Lock()
        path = tempfile.mkdtemp(dir=run_area)
        self._fd = os.open(path, os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)
        try:
            self._identity = os.fstat(self._fd)
            self._checked()
            fcntl.flock(self._fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BaseException:
            os.close(self._fd)
            raise

    def _checked(self) -> int:
        if self._fd < 0:
            raise Refused("closed private checker root")
        info = os.fstat(self._fd)
        if (not os.path.samestat(info, self._identity) or not stat.S_ISDIR(info.st_mode)
                or info.st_uid != os.geteuid() or stat.S_IMODE(info.st_mode) != 0o700
                or info.st_nlink == 0 or os.get_inheritable(self._fd)):
            raise Refused("invalid private checker root")
        return self._fd

    def _deliver(self, peer: socket.socket) -> None:
        # A concurrent controller close must never recycle the descriptor
        # between fstat and sendmsg.
        with self._lock:
            rights = array.array("i", [self._checked()])
            if peer.sendmsg([b"D"], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, rights)]) != 1:
                raise Refused("short private checker handoff")
        peer.sendall(struct.pack("<QQ", self._identity.st_dev, self._identity.st_ino))

    def __enter__(self) -> _CheckerRoot:
        return self

    def __exit__(self, exc_type, exc, tb) -> None:
        with self._lock:
            fd, self._fd = self._fd, -1
            if fd >= 0:
                os.close(fd)


class _CheckerSession(SessionV1Client):
    """Private entry only. No path, descriptor number or session request selects the root."""

    def __init__(self, image: bytes, root: _CheckerRoot, *, timeout_s: int = 120):
        if _CHECKER_IMAGE_SHA256 is None:
            raise Refused("private checker is unbound")
        if type(image) is not bytes or sha256_bytes(image) != _CHECKER_IMAGE_SHA256:
            raise Refused("private checker differs from its pin")
        if platform.system() != "Linux" or platform.machine() != "x86_64":
            raise Refused("private checker unavailable on this target")
        if type(root) is not _CheckerRoot:
            raise Refused("missing private checker root")
        with root._lock:
            root._checked()
        # Bubblewrap receives only the verified executable bytes. The root
        # stays in the controller until the static entry signals readiness.
        parent, child = socket.socketpair()
        flags = os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING
        with parent, child, os.fdopen(os.memfd_create("checker", flags), "wb") as executable:
            executable.write(image)
            executable.seek(0)
            image_fd = executable.fileno()
            fcntl.fcntl(image_fd, fcntl.F_ADD_SEALS,
                        fcntl.F_SEAL_WRITE | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_SEAL)
            if os.pread(image_fd, len(image) + 1, 0) != image:
                raise Refused("sealed private checker differs from its pin")
            cmd = [*_isolation(), "--perms", "0555", "--ro-bind-data", str(image_fd),
                   "/candidate", "--", "/candidate"]
            proc = subprocess.Popen(cmd, cwd="/", env={}, stdin=child, stdout=subprocess.PIPE,
                                    stderr=subprocess.PIPE, pass_fds=(image_fd,))
            try:
                child.close()
                parent.settimeout(timeout_s)
                if parent.recv(1) != b"R":
                    raise Refused("private checker handoff refused before entry")
                root._deliver(parent)
                if parent.recv(1) != b"A":
                    raise Refused("private checker handoff refused by entry")
                parent.settimeout(None)
                proc.stdin = parent.makefile("wb")
                self._attach(proc, timeout_s)
            except BaseException as exc:
                if proc.poll() is None:
                    proc.kill()
                proc.communicate()
                if isinstance(exc, OSError):
                    raise Refused(f"private checker handoff failed: {exc}") from exc
                raise


LAYOUT_LIMIT = 16 << 20
# The bounded runner stops every local invocation at 300 s; end the session first.
SESSION_LIMIT_S = 295
# Exit statuses of a runner that refused or timed out the producer before it answered.
RUNNER_REFUSALS = (75, 124, 125)


def _check_pin(name: str, digest: str) -> None:
    if not isinstance(digest, str) or not re.fullmatch("[0-9a-f]{64}", digest):
        raise Refused(f"{name} must be 64 lowercase hex digits")


def _verified_compiler(path: Path, expected: str) -> None:
    if path.is_symlink() or not path.is_file():
        raise Refused(f"producer missing or symlinked: {path}")
    if stat.S_IMODE(path.stat().st_mode) & 0o222:
        raise Refused(f"refusing writable producer: {path}")
    if sha256_file(path) != expected:
        raise Refused(f"producer {path} no longer matches {expected}")


def _producer_command(compiler: Path, runner_cmd: str | None) -> list[str]:
    prefix = shlex.split(runner_cmd) if runner_cmd else []
    return [*prefix, *isolated_command(compiler)]


def _standalone_args(kit: tuple[bytes, str], units: list[tuple[str, bytes]],
                     flags: tuple[str, ...] = ()) -> tuple[list[str], bytes]:
    shell, descriptor = kit
    args = ["--shell", str(len(shell)), "--descriptor", descriptor, *flags,
            *(f"{name}:{len(text)}" for name, text in units)]
    return args, shell + b"".join(text for _, text in units)


def _publish(image: bytes, dest: Path) -> dict:
    if not image.startswith(b"\x7fELF"):
        raise Refused("layout did not produce an ELF executable")
    if len(image) > LAYOUT_LIMIT:
        raise Refused(f"layout output of {len(image)} bytes exceeds its {LAYOUT_LIMIT}-byte budget")
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        raise Refused(f"staged output path already exists: {dest}")
    atomic_write_bytes(dest, image, mode=0o555)
    return {"candidate_sha256": sha256_bytes(image), "candidate_bytes": len(image)}


def fresh_layout(
    compiler: Path,
    kit: tuple[bytes, str],
    units: list[tuple[str, bytes]],
    dest: Path,
    *,
    expected_sha256: str,
    runner_cmd: str | None = None,
    flags: tuple[str, ...] = (),
) -> dict:
    """Lay `units` out with a one-shot `compiler standalone`, which starts from no session state."""
    if flags not in ((), ("--grant", "ReadOnlyDir=.")):
        raise Refused("unsupported standalone layout flags")
    args, stdin = _standalone_args(kit, units, flags)
    cmd = [*_producer_command(compiler, runner_cmd), "standalone", *args]
    _verified_compiler(compiler, expected_sha256)
    started = time.monotonic_ns()
    proc = subprocess.run(cmd, input=stdin, capture_output=True)
    _verified_compiler(compiler, expected_sha256)
    result = {
        "rc": proc.returncode,
        "layout_ms": round((time.monotonic_ns() - started) / 1_000_000.0, 3),
        "stderr": proc.stderr.decode("utf-8", errors="replace"),
        "candidate_sha256": None,
        "candidate_bytes": None,
    }
    if proc.returncode != 0:
        return result
    if proc.stderr:
        raise Refused(f"layout exited 0 with stderr {proc.stderr[:200]!r}")
    result.update(_publish(proc.stdout, dest))
    return result


class ProducerSession:
    """One resident `session v1` process of the verified producer, serving `standalone` layouts."""

    def __init__(self, compiler: Path, kit: tuple[bytes, str], expected_sha256: str, *,
                 runner_cmd: str | None = None):
        _verified_compiler(compiler, expected_sha256)
        self.compiler = compiler
        self.sha256 = expected_sha256
        self.kit = kit
        self.requests = 0
        self.causes: list[dict] = []
        cmd = _producer_command(compiler, runner_cmd)
        self._client = SessionV1Client(cmd, cwd=os.getcwd(), env=dict(os.environ), timeout_s=SESSION_LIMIT_S)
        self.pid = self._client.pid

    def lay_out(self, units: list[tuple[str, bytes]], dest: Path, *,
                flags: tuple[str, ...] = ()) -> dict:
        """Lay `units` out on the registered shell; publish `dest` read-only on success."""
        args, payload = _standalone_args(self.kit, units, flags)
        return self._standalone(args, payload, dest)

    def lay_out_package(self, member: str, capture: bytes, std: bytes, kit: tuple[bytes, str], dest: Path, *,
                        flags: tuple[str, ...] = ()) -> dict:
        """Build workspace `member` from its Direct `capture` (and std@1 `std`) on `kit`'s shell."""
        shell, descriptor = kit
        args = ["--package", member, sha256_bytes(capture),
                *(("--std", str(len(std)), sha256_bytes(std)) if std else ()),
                "--shell", str(len(shell)), "--descriptor", descriptor, *flags]
        return self._standalone(args, shell + std + capture, dest)

    def _standalone(self, args: list[str], payload: bytes, dest: Path) -> dict:
        _verified_compiler(self.compiler, self.sha256)
        started = time.monotonic_ns()
        try:
            reply = self._client.request("standalone", payload, tuple(args))
        except Refused as exc:
            code = self._client.exit_code
            if self.requests == 0 and code in RUNNER_REFUSALS:
                return {"rc": code, "layout_ms": round((time.monotonic_ns() - started) / 1_000_000.0, 3),
                        "stderr": str(exc), "candidate_sha256": None, "candidate_bytes": None, "work": None}
            raise
        self.requests += 1
        meta = reply["meta"]
        self.causes = meta.get("causes", [])
        if meta.get("mode") != "standalone" or meta.get("request") != self.requests:
            self._client.abort()
            raise Refused(f"producer reply does not answer standalone request {self.requests}: {meta!r}")
        result = {
            "rc": reply["status"],
            "layout_ms": reply["exec_ms"],
            "stderr": "" if reply["status"] == 0 else reply["body"].decode("utf-8", errors="replace"),
            "candidate_sha256": None,
            "candidate_bytes": None,
            "work": {key: meta.get(key) for key in ("checked", "reused", "relink", "compile", "layout", "retained")},
        }
        if "evidence" in meta:
            result["evidence"] = meta["evidence"]
        if reply["status"] == 0:
            _verified_compiler(self.compiler, self.sha256)
            result.update(_publish(reply["body"], dest))
        return result

    def abort(self) -> None:
        self._client.abort()

    def close(self) -> dict:
        exit_info = self._client.close()
        try:
            _verified_compiler(self.compiler, self.sha256)
        except Refused as exc:
            raise Refused(f"producer {self.compiler} changed while it served layouts") from exc
        return {"pid": self.pid, "requests": self.requests, "exit_rc": exit_info["exit_rc"]}


def _fixed_point(work, previous, expected, kit, units, runner_cmd=None, expected_stages=None):
    stages = {}
    for stage in ("c1", "c2", "c3"):
        dest = work / stage
        result = fresh_layout(previous, kit, units, dest, expected_sha256=expected, runner_cmd=runner_cmd)
        if result["rc"] != 0:
            raise Refused(f"{stage} layout failed (rc {result['rc']}): {result['stderr'][-2000:]}")
        identity = {"input_sha256": expected, "sha256": result["candidate_sha256"],
                    "bytes": result["candidate_bytes"]}
        if expected_stages is not None and expected_stages.get(stage) != identity:
            raise Refused(f"{stage} differs from the declared stage before use")
        stages[stage] = {**identity, "layout_ms": result["layout_ms"]}
        previous, expected = dest, result["candidate_sha256"]

    _verified_compiler(previous, expected)
    if stages["c2"]["sha256"] != expected or (work / "c2").read_bytes() != previous.read_bytes():
        raise Refused(f"no fixpoint: C2 {stages['c2']['sha256']} differs from C3 {expected}")
    return previous, expected, stages


def cached_driver(cache, compiler_root: Path, destination: Path):
    """Materialize the verified Direct fixed point via native `hirsel self-host bootstrap-driver`."""
    from .cache import BuildResult, ComponentSpec, find_hirsel_seed

    compiler_root = Path(compiler_root).resolve()
    root_resolved = ROOT.resolve()
    try:
        comp_rel = compiler_root.relative_to(root_resolved).as_posix()
    except ValueError:
        comp_rel = None

    if comp_rel is not None:
        try:
            seed_bin = find_hirsel_seed(ROOT)
        except Refused:
            seed_bin = None
        if seed_bin is not None:
            tmp_root = root_resolved / "target/hirsel-cache"
            try:
                tmp_root.mkdir(parents=True, exist_ok=True)
                fd, tmp_name = tempfile.mkstemp(prefix=".driver-", dir=tmp_root)
                os.close(fd)
            except OSError:
                tmp_path = None
            else:
                tmp_path = Path(tmp_name)
                tmp_path.unlink(missing_ok=True)
            if tmp_path is not None:
                out_rel = tmp_path.relative_to(root_resolved).as_posix()
                try:
                    proc = subprocess.run(
                        [str(seed_bin), "self-host", "bootstrap-driver",
                         "--cache", "target/hirsel-cache", "--compiler", comp_rel, "--out", out_rel],
                        cwd=root_resolved,
                        capture_output=True,
                        text=True,
                    )
                    if proc.returncode != 0:
                        raise Refused(proc.stderr.strip() or f"hirsel self-host bootstrap-driver failed ({proc.returncode})")
                    doc = json.loads(proc.stdout)
                    # A seed staged before `fixpoint` existed reports only `hit`; its misses did compare.
                    fixpoint = doc.get("fixpoint") or ("reused" if doc.get("hit") else "compared")
                    if fixpoint == "compared" and doc.get("c2_eq_c3") is not True:
                        raise Refused("compared driver receipt lacks C2 == C3")
                    if fixpoint not in ("reused", "compared"):
                        raise Refused(f"driver receipt has unknown fixpoint {fixpoint!r}")
                    data = tmp_path.read_bytes()
                    if sha256_bytes(data) != doc["digest"]:
                        raise Refused("bootstrapped driver digest differs from receipt")
                finally:
                    tmp_path.unlink(missing_ok=True)
                _publish(data, Path(destination))
                return BuildResult(
                    name="hirsel-compiler-fixed-point",
                    scope="",
                    key="",
                    digest=doc["digest"],
                    data=data,
                    hit=fixpoint == "reused",
                    pack_path=root_resolved / doc["pack"],
                    elapsed_ms=float(doc.get("elapsed_ms", 0.0)),
                )

    def snapshot():
        for name in ("hirsel.lock", "hirsel.hcfg"):
            path = compiler_root / name
            if path.is_symlink() or not path.is_file():
                raise Refused(f"missing or symlinked workspace input: {path}")
        return read_sources(compiler_root)

    manifest, units = snapshot()
    spec = ComponentSpec("hirsel-compiler-fixed-point", tuple(units),
                         deps=(("compiler-manifest", manifest["manifest_sha256"]),))

    def unchanged():
        if snapshot() != (manifest, units):
            raise Refused("compiler inputs changed during driver build or reuse")

    def build(seed, resolved, work):
        image, digest, _ = _fixed_point(work, seed["path"], seed["record"]["producer_sha256"], seed["kit"], resolved)
        data = image.read_bytes()
        if sha256_bytes(data) != digest:
            raise Refused("compiler changed after convergence")
        unchanged()
        return data

    result = cache.build_component(spec, builder=build)
    unchanged()
    _publish(result.data, Path(destination))
    return result


def establish_producer(
    state_dir: Path,
    seed: Path,
    compiler_root: Path,
    kit: tuple[bytes, str],
    *,
    seed_sha256: str,
    shell_sha256: str,
    runner_cmd: str | None = None,
    expected_stages: dict | None = None,
) -> dict:
    """Force S -> C1 -> C2 -> C3 on one frozen input. Only C2 and C3 must agree."""
    started = time.monotonic_ns()
    shell, descriptor = kit
    _check_pin("--seed-sha256", seed_sha256)
    _check_pin("--shell-sha256", shell_sha256)
    _check_pin("--descriptor", descriptor)
    if not shell or sha256_bytes(shell) != shell_sha256:
        raise Refused(f"registered shell digest mismatch, expected {shell_sha256}")
    if seed.is_symlink() or not seed.is_file() or not os.access(seed, os.X_OK):
        raise Refused(f"need executable Direct seed {seed_sha256} at {seed}")
    image = seed.read_bytes()
    if sha256_bytes(image) != seed_sha256:
        raise Refused(f"Direct seed digest mismatch at {seed}, expected {seed_sha256}")

    state_dir = Path(state_dir).resolve()
    state_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=state_dir, prefix="producer-") as tmp:
        work = Path(tmp)
        manifest, units = read_sources(compiler_root)
        previous = work / "seed"
        _publish(image, previous)
        previous, expected, stages = _fixed_point(work, previous, seed_sha256, kit, units, runner_cmd, expected_stages)
        record = {
            "version": 2,
            "established_at": utc_now(),
            "producer_sha256": expected,
            "producer_bytes": stages["c3"]["bytes"],
            "shell_sha256": shell_sha256,
            "descriptor": descriptor,
            "seed_sha256": seed_sha256,
            "stages": stages,
            "isolation": "bwrap-unshare-all",
            "baseline_manifest_sha256": manifest["manifest_sha256"],
            "baseline_unit_count": manifest["unit_count"],
            "intervals_ms": {"total_ms": round((time.monotonic_ns() - started) / 1_000_000.0, 3)},
        }
        ready = work / "ready"
        ready.mkdir()
        atomic_write_bytes(ready / "shell", shell, mode=0o444)
        previous.rename(ready / "compiler")
        atomic_write_json(ready / "record.json", record)
        target = state_dir / "producer"
        if target.exists():
            target.rename(work / "old")
        try:
            ready.rename(target)
        except OSError:
            if (work / "old").exists():
                (work / "old").rename(target)
            raise
        return record


def load_producer(state_dir: Path) -> dict:
    """The established producer, its shell and record, after checking both against the record."""
    target = Path(state_dir).resolve() / "producer"
    record_path = target / "record.json"
    if record_path.is_symlink() or not record_path.is_file():
        raise Refused(f"no baseline producer in {Path(state_dir).resolve()}; run `tools/compiler-cycle baseline`")
    try:
        record = json.loads(record_path.read_text(encoding="utf-8"))
        if record["version"] != 2:
            raise Refused("unsupported producer record, establish a Direct baseline")
        _check_pin("descriptor", record["descriptor"])
        digest = record["seed_sha256"]
        _check_pin("seed digest", digest)
        for name in ("c1", "c2", "c3"):
            stage = record["stages"][name]
            if stage["input_sha256"] != digest:
                raise Refused(f"broken producer chain at {name}")
            digest = stage["sha256"]
            _check_pin(name, digest)
        if digest != record["producer_sha256"] or digest != record["stages"]["c2"]["sha256"]:
            raise Refused("producer record has no fixpoint")
    except (KeyError, TypeError, ValueError) as exc:
        raise Refused(f"invalid producer record {record_path}: {exc}") from None
    compiler = target / "compiler"
    shell = target / "shell"
    _verified_compiler(compiler, digest)
    if shell.is_symlink() or not shell.is_file():
        raise Refused(f"registered shell missing or symlinked: {shell}")
    shell_bytes = shell.read_bytes()
    if sha256_bytes(shell_bytes) != record["shell_sha256"]:
        raise Refused(f"registered shell copy {shell} no longer matches {record['shell_sha256']}")
    return {"path": compiler, "kit": (shell_bytes, record["descriptor"]), "record": record}


def open_producer_session(state_dir: Path, *, runner_cmd: str | None = None) -> ProducerSession:
    """Start the established producer of `state_dir` as one resident layout session."""
    producer = load_producer(state_dir)
    return ProducerSession(producer["path"], producer["kit"], producer["record"]["producer_sha256"],
                           runner_cmd=runner_cmd)
