"""Framed stdin/stdout `session v1` client for the self-hosted Hirsel compiler."""

from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import threading
import time

from tools.lib.hashutil import sha256_bytes

from .errors import Refused

BWRAP = Path("/usr/bin/bwrap")
SESSION_HEADER = b"session v1\n"
RESPONSE_RE = re.compile(rb"^response (\d+) (\d+) (\d+)\n$")
MAX_RESPONSE_BYTES = 128 * 1024 * 1024


def isolated_command(candidate_path: Path) -> list[str]:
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
    cmd.extend(["--ro-bind", str(candidate_path), "/candidate", "--", "/candidate"])
    return cmd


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
        self._timeout_s = timeout_s
        self._closed = False
        self.timed_out = False
        self._proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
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
