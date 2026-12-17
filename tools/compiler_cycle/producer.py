"""The baseline producer: the self-laid-out compiler that lays out every edited compiler.

The trusted seed builds the baseline compiler once. That compiler lays itself out on the
registered target shell, and the result must lay the same sources out to its own bytes.
Every edit is then laid out by that producer alone: no seed, driver or Rust build runs.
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

# The self-laid-out compiler is about 10 MiB; the Direct source-shell gate allows 16 MiB.
LAYOUT_LIMIT = 16 << 20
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


def layout(
    producer: Path,
    kit: tuple[bytes, str],
    units: list[tuple[str, bytes]],
    dest: Path,
    *,
    runner_cmd: str | None = None,
) -> dict:
    """Lay `units` out on the registered shell with `producer`; publish `dest` read-only on success."""
    shell, descriptor = kit
    cmd = [str(producer), "standalone", "--shell", str(len(shell)), "--descriptor", descriptor,
           *(f"{name}:{len(text)}" for name, text in units)]
    if runner_cmd:
        cmd = [*shlex.split(runner_cmd), *cmd]
    started = time.monotonic_ns()
    proc = subprocess.run(cmd, input=shell + b"".join(text for _, text in units), capture_output=True)
    result = {
        "rc": proc.returncode,
        "layout_ms": round((time.monotonic_ns() - started) / 1_000_000.0, 3),
        "stderr": proc.stderr.decode("utf-8", errors="replace"),
        "candidate_sha256": None,
        "candidate_bytes": None,
    }
    if proc.returncode != 0:
        return result
    if proc.stderr or not proc.stdout:
        raise Refused(f"layout exited 0 with {len(proc.stdout)} output bytes and stderr {proc.stderr[:200]!r}")
    if len(proc.stdout) > LAYOUT_LIMIT:
        raise Refused(f"layout output of {len(proc.stdout)} bytes exceeds its {LAYOUT_LIMIT}-byte budget")
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        raise Refused(f"staged output path already exists: {dest}")
    atomic_write_bytes(dest, proc.stdout, mode=0o555)
    result["candidate_sha256"] = sha256_bytes(proc.stdout)
    result["candidate_bytes"] = len(proc.stdout)
    return result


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
        first = layout(work / "seeded", kit, units, work / "first", runner_cmd=runner_cmd)
        if first["rc"] != 0:
            raise Refused(f"seed-built compiler refused to lay out its own sources (rc {first['rc']}): "
                          f"{first['stderr'][-2000:]}")
        again = layout(work / "first", kit, units, work / "again", runner_cmd=runner_cmd)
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
