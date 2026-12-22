"""Framed stdin/stdout `session v1` client for the self-hosted Hirsel compiler."""

from __future__ import annotations

from dataclasses import dataclass
import json
from pathlib import Path
import re
import stat
import subprocess
import tempfile
import threading
import time

from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes, sha256_file

from .errors import Refused
from .cache import ROOT, find_hirsel_seed, _native_tasks_shell, _read_regular_nofollow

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


class SessionV1Client:
    """Single stdio-framed `session v1` process without external daemons or fallback."""

    def __init__(self, compiler: Path, timeout_s: int):
        proc = subprocess.Popen(
            isolated_command(compiler),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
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
        self._handshake_sent = False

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
            raise Refused(f"session closed on {mode} (exit {self._proc.returncode}): {stderr[:400]!r}")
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
            "body": body_bytes,
            "exec_ms": round(elapsed_ms, 3),
        }

    def close(self) -> None:
        if self._closed:
            return
        self._closed = True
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
        finally:
            self._watchdog.cancel()
        err_text = err.decode("utf-8", errors="replace")
        if tail_out:
            raise Refused(f"session v1 wrote {len(tail_out)} trailing bytes after final response")
        if rc != 0:
            raise Refused(f"session v1 process exited {rc} on EOF: {err_text.strip()!r}")

    def abort(self) -> str:
        """Stop the process without waiting for a clean exit; return its stderr."""
        if self._closed:
            return ""
        return self._abort_and_read_stderr()


LAYOUT_LIMIT = 16 << 20
# The bounded runner stops every local invocation at 300 s; end the session first.
SESSION_LIMIT_S = 295


def _verified_compiler(path: Path, expected: str) -> None:
    if path.is_symlink() or not path.is_file():
        raise Refused(f"producer missing or symlinked: {path}")
    if stat.S_IMODE(path.stat().st_mode) & 0o222:
        raise Refused(f"refusing writable producer: {path}")
    if sha256_file(path) != expected:
        raise Refused(f"producer {path} no longer matches {expected}")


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
    return {"candidate_sha256": sha256_bytes(image)}


def fresh_layout(
    compiler: Path,
    kit: tuple[bytes, str],
    units: list[tuple[str, bytes]],
    dest: Path,
    *,
    expected_sha256: str,
) -> dict:
    """Compile the native witness replay without resident state."""
    args, stdin = _standalone_args(kit, units)
    cmd = [*isolated_command(compiler), "standalone", *args]
    _verified_compiler(compiler, expected_sha256)
    proc = subprocess.run(cmd, input=stdin, capture_output=True)
    _verified_compiler(compiler, expected_sha256)
    if proc.returncode:
        return {"rc": proc.returncode, "stderr": proc.stderr.decode("utf-8", errors="replace")}
    if proc.stderr:
        raise Refused(f"layout exited 0 with stderr {proc.stderr[:200]!r}")
    _publish(proc.stdout, dest)
    return {"rc": 0}


class ProducerSession:
    """One resident `session v1` process of the verified producer, serving `standalone` layouts."""

    def __init__(self, compiler: Path, kit: tuple[bytes, str], expected_sha256: str):
        _verified_compiler(compiler, expected_sha256)
        self.compiler = compiler
        self.sha256 = expected_sha256
        self.kit = kit
        self.requests = 0
        self._client = SessionV1Client(compiler, SESSION_LIMIT_S)

    def lay_out(self, units: list[tuple[str, bytes]], dest: Path, *,
                flags: tuple[str, ...] = ()) -> dict:
        """Lay `units` out on the registered shell; publish `dest` read-only on success."""
        args, payload = _standalone_args(self.kit, units, flags)
        return self._standalone(args, payload, dest)

    def lay_out_package(self, member: str, capture: bytes, std: bytes, kit: tuple[bytes, str], dest: Path, *,
                        flags: tuple[str, ...] = ()) -> dict:
        """Build workspace `member` from its native `capture` (and std@1 `std`) on `kit`'s shell."""
        shell, descriptor = kit
        args = ["--package", member, sha256_bytes(capture),
                *(("--std", str(len(std)), sha256_bytes(std)) if std else ()),
                "--shell", str(len(shell)), "--descriptor", descriptor, *flags]
        return self._standalone(args, shell + std + capture, dest)

    def _standalone(self, args: list[str], payload: bytes, dest: Path) -> dict:
        _verified_compiler(self.compiler, self.sha256)
        reply = self._client.request("standalone", payload, tuple(args))
        self.requests += 1
        meta = reply["meta"]
        if meta.get("mode") != "standalone" or meta.get("request") != self.requests:
            self._client.abort()
            raise Refused(f"producer reply does not answer standalone request {self.requests}: {meta!r}")
        result = {
            "rc": reply["status"],
            "layout_ms": reply["exec_ms"],
            "stderr": "" if reply["status"] == 0 else reply["body"].decode("utf-8", errors="replace"),
            "candidate_sha256": None,
        }
        if "evidence" in meta:
            result["evidence"] = meta["evidence"]
        if reply["status"] == 0:
            _verified_compiler(self.compiler, self.sha256)
            result.update(_publish(reply["body"], dest))
        return result

    def abort(self) -> None:
        self._client.abort()

    def close(self) -> None:
        self._client.close()
        _verified_compiler(self.compiler, self.sha256)


@dataclass(frozen=True)
class Driver:
    path: Path
    digest: str
    kit: tuple[bytes, str]
    fixpoint: str


def _descriptor(compiler: Path, shell: bytes) -> str:
    proc = subprocess.run([*isolated_command(compiler), "shell-descriptor"], input=shell, capture_output=True)
    if proc.returncode or proc.stderr or len(proc.stdout) != 32:
        raise Refused(f"compiler refused the staged shell (rc {proc.returncode}): {proc.stderr[:200]!r}")
    return proc.stdout.hex()


def bootstrap_driver(work: Path, *, fresh: bool = False) -> Driver:
    """Let the native bootstrap own the compiler snapshot, cache and convergence check."""
    seed = find_hirsel_seed().resolve()
    tools = seed.parent / "toolchain"
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix=".driver-") as tmp:
        out = Path(tmp) / "driver"
        cmd = [seed, "self-host", "bootstrap-driver", "--out", out.relative_to(ROOT)]
        if fresh:
            cmd.append("--fresh")
        proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(proc.stderr.strip() or f"native bootstrap failed ({proc.returncode})")
        receipt = json.loads(proc.stdout)
        image = _read_regular_nofollow(out, max_bytes=LAYOUT_LIMIT)
    digest = sha256_bytes(image)
    if digest != receipt["digest"] or len(image) != receipt["bytes"]:
        raise Refused("bootstrapped driver differs from its receipt")
    fixpoint = receipt["fixpoint"]
    if fixpoint == "compared":
        if (receipt.get("c2_eq_c3") is not True or receipt.get("c2_digest") != digest
                or receipt.get("c3_digest") != digest):
            raise Refused("the driver receipt does not establish C2 == C3")
    elif fresh or fixpoint != "reused":
        raise Refused(f"unexpected bootstrap result: {fixpoint}")
    compiler = work / "driver"
    _publish(image, compiler)
    shell = _read_regular_nofollow(tools / "shell", max_bytes=64 << 20)
    descriptor = _descriptor(compiler, shell)
    if descriptor.encode() != _read_regular_nofollow(tools / "descriptor", max_bytes=64):
        raise Refused("shell descriptor differs from the installed kit")
    return Driver(compiler, digest, (shell, descriptor), fixpoint)


def tasks_kit(compiler: Path) -> tuple[bytes, str]:
    shell = _native_tasks_shell(ROOT, find_hirsel_seed().resolve().parent)
    if shell is None:
        raise Refused("package requires Tasks but no staged Tasks shell was found")
    return shell, _descriptor(compiler, shell)
