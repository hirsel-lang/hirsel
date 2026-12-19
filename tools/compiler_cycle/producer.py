"""Build a fixed-point producer from a pinned Direct executable and registered shell."""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shlex
import stat
import subprocess
import tempfile
import time

from tools.lib.atomic import atomic_write_bytes, atomic_write_json, utc_now
from tools.lib.hashutil import sha256_bytes, sha256_file

from .errors import Refused
from .seed import read_sources
from .session import SessionV1Client, isolated_command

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


def _command(compiler: Path, runner_cmd: str | None) -> list[str]:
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
    cmd = [*_command(compiler, runner_cmd), "standalone", *args]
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
    """One resident `session v1` process of the verified producer, serving `standalone` layouts.

    The process keeps the checked bodies, compiled members and link of its last answer and
    reuses whatever an edit left unchanged. Every answer is still verified against the shell
    by the producer and published only on success; a refusal leaves the last good candidate.
    """

    def __init__(self, compiler: Path, kit: tuple[bytes, str], expected_sha256: str, *,
                 runner_cmd: str | None = None):
        _verified_compiler(compiler, expected_sha256)
        self.compiler = compiler
        self.sha256 = expected_sha256
        self.kit = kit
        self.requests = 0
        self.causes: list[dict] = []
        cmd = _command(compiler, runner_cmd)
        self._client = SessionV1Client(cmd, cwd=os.getcwd(), env=dict(os.environ), timeout_s=SESSION_LIMIT_S)
        self.pid = self._client.pid

    def lay_out(self, units: list[tuple[str, bytes]], dest: Path, *,
                flags: tuple[str, ...] = ()) -> dict:
        """Lay `units` out on the registered shell; publish `dest` read-only on success."""
        _verified_compiler(self.compiler, self.sha256)
        args, payload = _standalone_args(self.kit, units, flags)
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
    """Materialize the verified Direct fixed point, keyed by its ordered sources and manifests."""
    from .build_cache import ComponentSpec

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
    _publish(result.data, destination)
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
    """Force S → C1 → C2 → C3 on one frozen input. Only C2 and C3 must agree."""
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
