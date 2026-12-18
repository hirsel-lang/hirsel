"""The baseline producer: the self-laid-out compiler that lays out every edited compiler.

The trusted seed builds the baseline compiler once. That compiler lays itself out on the
registered target shell, and the result must lay the same sources out to its own bytes.
Every edit is then laid out by that producer alone, as `standalone` requests to one
resident `session v1` process that reuses unchanged checked bodies, members and layout
windows: no seed, driver or Rust build runs.
"""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import shlex
import shutil
import stat
import subprocess
import sys
import time

from tools.lib.atomic import atomic_write_bytes, atomic_write_json, utc_now
from tools.lib.hashutil import sha256_bytes, sha256_file

from .errors import Refused
from .seed import ROOT, build_seed_compiler, compute_source_manifest, load_bootstrap
from .session import SessionV1Client

# The self-laid-out compiler is about 10 MiB; the Direct source-shell gate allows 16 MiB.
LAYOUT_LIMIT = 16 << 20
# The bounded runner stops every local invocation at 300 s; end the session first.
SESSION_LIMIT_S = 295
# Exit statuses of a runner that refused or timed out the producer before it answered.
RUNNER_REFUSALS = (75, 124, 125)
DIRECT_ENV = (
    "HIRSEL_DIRECT_KIT",
    "HIRSEL_KIT_KERNEL",
    "HIRSEL_KIT_PROVIDER",
    "HIRSEL_KIT_SUPERVISOR",
    "HIRSEL_KIT_LOADER",
    "HIRSEL_KIT_PROVIDER_X86_64",
    "HIRSEL_TARGET_SHELL_X86_64",
)


def compose_registered_shell(work: Path) -> tuple[bytes, str]:
    """Compose the private Direct kit from the registered inputs and read its x86-64 shell back."""
    missing = [name for name in DIRECT_ENV if not os.environ.get(name)]
    if missing:
        raise Refused("the registered shell needs the Direct kit inputs: missing " + ", ".join(missing))
    sys.modules.setdefault("bootstrap", load_bootstrap())
    path = ROOT / "tools/self-hosting/registered_shell.py"
    spec = importlib.util.spec_from_file_location("_hirsel_registered_shell", path)
    if spec is None or spec.loader is None:
        raise Refused(f"cannot load the registered shell composer at {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    try:
        return module.registered_shell(Path(work))
    except (OSError, subprocess.CalledProcessError, KeyError, ValueError) as exc:
        raise Refused(f"registered shell composition failed: {exc}") from None


def compiler_units(compiler_root: Path) -> list[tuple[str, bytes]]:
    """The compiler's units in package order, path dependencies first, as the driver feeds them."""
    package = Path(compiler_root).resolve() / "hirsel-compiler"
    try:
        units = load_bootstrap().package_units(package)
    except Exception as exc:
        raise Refused(f"source closure failed: {exc}") from None
    return [(unit, path.read_bytes()) for path, unit in units]


def _standalone_args(kit: tuple[bytes, str], units: list[tuple[str, bytes]]) -> tuple[list[str], bytes]:
    shell, descriptor = kit
    args = ["--shell", str(len(shell)), "--descriptor", descriptor,
            *(f"{name}:{len(text)}" for name, text in units)]
    return args, shell + b"".join(text for _, text in units)


def _publish(image: bytes, dest: Path) -> dict:
    if not image:
        raise Refused("layout answered with an empty executable")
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
    runner_cmd: str | None = None,
) -> dict:
    """Lay `units` out with a one-shot `compiler standalone`, which starts from no session state."""
    args, stdin = _standalone_args(kit, units)
    cmd = [str(compiler), "standalone", *args]
    if runner_cmd:
        cmd = [*shlex.split(runner_cmd), *cmd]
    started = time.monotonic_ns()
    proc = subprocess.run(cmd, input=stdin, capture_output=True)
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
        if compiler.is_symlink() or not compiler.is_file():
            raise Refused(f"producer missing or symlinked: {compiler}")
        if stat.S_IMODE(compiler.stat().st_mode) & 0o222:
            raise Refused(f"refusing writable producer: {compiler}")
        if sha256_file(compiler) != expected_sha256:
            raise Refused(f"producer {compiler} does not match {expected_sha256} before launch")
        self.compiler = compiler
        self.sha256 = expected_sha256
        self.kit = kit
        self.requests = 0
        self.causes: list[dict] = []
        cmd = [str(compiler)]
        if runner_cmd:
            cmd = [*shlex.split(runner_cmd), *cmd]
        self._client = SessionV1Client(cmd, cwd=os.getcwd(), env=dict(os.environ), timeout_s=SESSION_LIMIT_S)
        self.pid = self._client.pid

    def lay_out(self, units: list[tuple[str, bytes]], dest: Path) -> dict:
        """Lay `units` out on the registered shell; publish `dest` read-only on success."""
        args, payload = _standalone_args(self.kit, units)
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
        if reply["status"] == 0:
            result.update(_publish(reply["body"], dest))
        return result

    def abort(self) -> None:
        self._client.abort()

    def close(self) -> dict:
        exit_info = self._client.close()
        if sha256_file(self.compiler) != self.sha256:
            raise Refused(f"producer {self.compiler} changed while it served layouts")
        return {"pid": self.pid, "requests": self.requests, "exit_rc": exit_info["exit_rc"]}


def establish_producer(
    state_dir: Path,
    seed_info: dict,
    compiler_root: Path,
    kit: tuple[bytes, str],
    *,
    runner_cmd: str | None = None,
) -> dict:
    """Seed-build the baseline compiler, let it lay itself out, and keep the fixpoint as the producer."""
    started = time.monotonic_ns()
    state_dir = Path(state_dir).resolve()
    work = state_dir / "producer.work"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    try:
        manifest = compute_source_manifest(compiler_root)
        units = compiler_units(compiler_root)
        seeded = build_seed_compiler(seed_info, compiler_root, work / "seeded", work / "seed_tmp",
                                     runner_cmd=runner_cmd)
        if seeded["rc"] != 0:
            raise Refused(f"trusted seed could not build the baseline compiler (rc {seeded['rc']}): "
                          f"{seeded['stderr'][-2000:]}")
        first = fresh_layout(work / "seeded", kit, units, work / "first", runner_cmd=runner_cmd)
        if first["rc"] != 0:
            raise Refused(f"seed-built compiler refused to lay out its own sources (rc {first['rc']}): "
                          f"{first['stderr'][-2000:]}")
        again = fresh_layout(work / "first", kit, units, work / "again", runner_cmd=runner_cmd)
        if again["rc"] != 0:
            raise Refused(f"self-laid-out compiler refused its own sources (rc {again['rc']}): "
                          f"{again['stderr'][-2000:]}")
        if again["candidate_sha256"] != first["candidate_sha256"]:
            raise Refused(f"self-laid-out compiler {first['candidate_sha256']} lays its own sources out to "
                          f"{again['candidate_sha256']}; no fixpoint to produce edits with")
        shell, descriptor = kit
        target = state_dir / "producer"
        if target.exists():
            shutil.rmtree(target)
        target.mkdir()
        atomic_write_bytes(target / "shell", shell, mode=0o444)
        (work / "first").rename(target / "compiler")
        record = {
            "version": 1,
            "established_at": utc_now(),
            "producer_sha256": first["candidate_sha256"],
            "producer_bytes": first["candidate_bytes"],
            "shell_sha256": sha256_bytes(shell),
            "descriptor": descriptor,
            "seed_sha256": seed_info["seed_sha256"],
            "kit_manifest_sha256": seed_info["kit_manifest_sha256"],
            "seeded_sha256": seeded["candidate_sha256"],
            "baseline_manifest_sha256": manifest["manifest_sha256"],
            "baseline_unit_count": manifest["unit_count"],
            "intervals_ms": {
                "seed_build_ms": seeded["build_ms"],
                "seeded_layout_ms": first["layout_ms"],
                "fixpoint_layout_ms": again["layout_ms"],
                "total_ms": round((time.monotonic_ns() - started) / 1_000_000.0, 3),
            },
        }
        atomic_write_json(target / "record.json", record)
        return record
    finally:
        shutil.rmtree(work, ignore_errors=True)


def load_producer(state_dir: Path) -> dict:
    """The established producer, its shell and record, after checking both against the record."""
    target = Path(state_dir).resolve() / "producer"
    record_path = target / "record.json"
    if not record_path.is_file():
        raise Refused(f"no baseline producer in {Path(state_dir).resolve()}; run `tools/compiler-cycle baseline`")
    record = json.loads(record_path.read_text(encoding="utf-8"))
    compiler = target / "compiler"
    shell = target / "shell"
    for path in (compiler, shell):
        if path.is_symlink() or not path.is_file():
            raise Refused(f"baseline producer file missing or symlinked: {path}")
    if stat.S_IMODE(compiler.stat().st_mode) & 0o222:
        raise Refused(f"refusing writable baseline producer: {compiler}")
    if sha256_file(compiler) != record["producer_sha256"]:
        raise Refused(f"baseline producer {compiler} no longer matches {record['producer_sha256']}")
    shell_bytes = shell.read_bytes()
    if sha256_bytes(shell_bytes) != record["shell_sha256"]:
        raise Refused(f"registered shell copy {shell} no longer matches {record['shell_sha256']}")
    return {"path": compiler, "kit": (shell_bytes, record["descriptor"]), "record": record}


def open_producer_session(state_dir: Path, *, runner_cmd: str | None = None) -> ProducerSession:
    """Start the established producer of `state_dir` as one resident layout session."""
    producer = load_producer(state_dir)
    return ProducerSession(producer["path"], producer["kit"], producer["record"]["producer_sha256"],
                           runner_cmd=runner_cmd)
