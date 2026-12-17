"""External seed verification, closed source manifest hashing, and seed builds."""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import time

from tools.lib.hashutil import sha256_file, sha256_json

from .errors import Refused

ROOT = Path(__file__).resolve().parents[2]
HEX64_RE = re.compile(r"^[0-9a-f]{64}$")
INVENTORY_LINE_RE = re.compile(r"^([0-9a-f]{64})  (.+)$")
ELF_MAGIC = b"\x7fELF"
DEFAULT_BUILD_ROOT_LIMIT = "268435456"


def _load_bootstrap():
    path = ROOT / "tools/self-hosting/bootstrap.py"
    spec = importlib.util.spec_from_file_location("_hirsel_self_hosting_bootstrap", path)
    if spec is None or spec.loader is None:
        raise Refused(f"cannot load canonical bootstrap harness at {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def parse_inventory_file(path: Path) -> dict[str, str]:
    if not path.is_file() or path.is_symlink():
        raise Refused(f"missing or symlinked seed inventory: {path}")
    entries: dict[str, str] = {}
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        m = INVENTORY_LINE_RE.match(line)
        if not m:
            raise Refused(f"malformed inventory line {path}:{lineno}")
        digest, rel = m[1], m[2]
        if rel in entries:
            raise Refused(f"duplicate inventory path {rel!r} in {path}")
        entries[rel] = digest
    if not entries:
        raise Refused(f"empty seed inventory: {path}")
    return entries


def _check_regular_file(path: Path, label: str) -> None:
    if path.is_symlink() or not path.is_file():
        raise Refused(f"{label} must be a regular file: {path}")


def _toolchain_referenced_paths(toolchain_data: dict) -> list[str]:
    referenced: set[str] = set()
    for rt in toolchain_data.get("runtimes", ()):
        if isinstance(rt, dict) and isinstance(rt.get("path"), str):
            referenced.add(rt["path"])
    for mapping_key in ("exec_helpers", "links"):
        mapping = toolchain_data.get(mapping_key, {})
        if isinstance(mapping, dict):
            for rel in mapping.values():
                if isinstance(rel, str):
                    referenced.add(rel)
    return sorted(referenced)


def verify_seed_kit(
    seed_kit: Path,
    *,
    seed_sha256: str | None = None,
    seed_inventory: Path | None = None,
) -> dict:
    """Externally verify the seed binary and kit bindings without trusting self-report."""
    kit_dir = Path(seed_kit).resolve()
    if not kit_dir.is_dir():
        raise Refused(f"seed kit directory does not exist: {kit_dir}")
    if not seed_sha256 and seed_inventory is None:
        raise Refused("seed verification requires --seed-sha256 or --seed-inventory")
    if seed_sha256 is not None and not HEX64_RE.fullmatch(seed_sha256):
        raise Refused("--seed-sha256 must be 64 lowercase hex digits")

    seed_bin = kit_dir / "hirsel"
    _check_regular_file(seed_bin, "seed executable")
    if not os.access(seed_bin, os.X_OK):
        raise Refused(f"seed executable is not executable: {seed_bin}")
    actual_seed_sha = sha256_file(seed_bin)

    inventory: dict[str, str] | None = None
    inventory_sha: str | None = None
    if seed_inventory is not None:
        inv_path = Path(seed_inventory).resolve()
        inventory = parse_inventory_file(inv_path)
        inventory_sha = sha256_file(inv_path)
        expected_from_inv = inventory.get("hirsel")
        if expected_from_inv is None:
            raise Refused(f"seed inventory {inv_path} omits 'hirsel'")
        if actual_seed_sha != expected_from_inv:
            raise Refused(
                f"seed executable digest mismatch against inventory: "
                f"observed {actual_seed_sha}, inventory {expected_from_inv}"
            )
    if seed_sha256 is not None and actual_seed_sha != seed_sha256:
        raise Refused(
            f"seed executable digest mismatch: observed {actual_seed_sha}, expected {seed_sha256}"
        )

    build_meta_path = kit_dir / "hirsel-build.json"
    if build_meta_path.exists():
        _check_regular_file(build_meta_path, "kit build metadata")
        meta = json.loads(build_meta_path.read_text(encoding="utf-8"))
        declared_sha = meta.get("hirsel_sha256")
        if declared_sha is not None and declared_sha != actual_seed_sha:
            raise Refused(
                f"kit build metadata contradicts observed seed binary: "
                f"declared {declared_sha}, observed {actual_seed_sha}"
            )

    verified_files: list[dict] = [
        {"path": "hirsel", "bytes": seed_bin.stat().st_size, "sha256": actual_seed_sha}
    ]
    toolchain_path = kit_dir / "hirsel-core-toolchain.json"
    if toolchain_path.exists():
        _check_regular_file(toolchain_path, "toolchain manifest")
        tc_sha = sha256_file(toolchain_path)
        if inventory is not None:
            inv_tc = inventory.get("hirsel-core-toolchain.json")
            if inv_tc is None or inv_tc != tc_sha:
                raise Refused(
                    f"hirsel-core-toolchain.json mismatch against inventory: "
                    f"observed {tc_sha}, inventory {inv_tc}"
                )
        verified_files.append(
            {"path": "hirsel-core-toolchain.json", "bytes": toolchain_path.stat().st_size, "sha256": tc_sha}
        )
        tc_data = json.loads(toolchain_path.read_text(encoding="utf-8"))
        extra = _toolchain_referenced_paths(tc_data)
        for tool_rel in ("bin/ld.lld", "bin/llvm-ar", "hirsel-worker"):
            if (kit_dir / tool_rel).exists():
                extra.append(tool_rel)
        for rel in sorted(set(extra)):
            file_path = kit_dir / rel
            _check_regular_file(file_path, f"kit file {rel}")
            digest = sha256_file(file_path)
            if inventory is not None:
                expected = inventory.get(rel)
                if expected is None or expected != digest:
                    raise Refused(
                        f"kit file {rel} mismatch against inventory: observed {digest}, inventory {expected}"
                    )
            verified_files.append({"path": rel, "bytes": file_path.stat().st_size, "sha256": digest})
    elif inventory is not None:
        raise Refused(f"seed kit missing hirsel-core-toolchain.json: {kit_dir}")

    kit_manifest_sha = sha256_json(verified_files, compact=True)
    return {
        "kit_dir": str(kit_dir),
        "seed_bin": str(seed_bin),
        "seed_sha256": actual_seed_sha,
        "seed_inventory": str(Path(seed_inventory).resolve()) if seed_inventory else None,
        "seed_inventory_sha256": inventory_sha,
        "kit_manifest_sha256": kit_manifest_sha,
        "verified_file_count": len(verified_files),
    }


def compute_source_manifest(compiler_root: Path) -> dict:
    """Compute the closed logical source input manifest reusing bootstrap.package_units."""
    compiler_root = Path(compiler_root).resolve()
    package_dir = compiler_root / "hirsel-compiler"
    if not package_dir.is_dir():
        raise Refused(f"missing compiler package directory: {package_dir}")

    bootstrap = _load_bootstrap()
    try:
        units = bootstrap.package_units(package_dir)
    except Exception as exc:
        raise Refused(f"source closure failed: {exc}") from None

    seen_logical: set[str] = set()
    entries: list[dict] = []
    manifest_files: set[Path] = set()

    for extra in (compiler_root / "hirsel.hcfg", compiler_root / "hirsel.lock"):
        if extra.is_file():
            manifest_files.add(extra.resolve())

    for src_path, unit_name in units:
        resolved = src_path.resolve()
        try:
            logical = resolved.relative_to(compiler_root).as_posix()
        except ValueError:
            raise Refused(f"source escapes compiler root: {resolved}") from None
        if logical in seen_logical:
            raise Refused(f"duplicate logical source input: {logical}")
        seen_logical.add(logical)
        manifest_files.add((resolved.parent / "hirsel.hcfg").resolve())
        entries.append(
            {
                "role": "source",
                "unit": unit_name,
                "logical_path": logical,
                "bytes": resolved.stat().st_size,
                "sha256": sha256_file(resolved),
            }
        )

    for cfg in sorted(manifest_files):
        if not cfg.is_file():
            raise Refused(f"missing manifest input: {cfg}")
        try:
            logical = cfg.relative_to(compiler_root).as_posix()
        except ValueError:
            raise Refused(f"manifest escapes compiler root: {cfg}") from None
        entries.append(
            {
                "role": "manifest",
                "unit": "",
                "logical_path": logical,
                "bytes": cfg.stat().st_size,
                "sha256": sha256_file(cfg),
            }
        )

    entries.sort(key=lambda item: (item["role"], item["logical_path"], item["unit"]))
    return {
        "package": "hirsel-compiler",
        "unit_count": len(units),
        "entry_count": len(entries),
        "manifest_sha256": sha256_json(entries, compact=True),
        "entries": entries,
    }


def build_candidate(
    seed_info: dict,
    compiler_root: Path,
    output_path: Path,
    seed_tmpdir: Path,
    *,
    runner_cmd: str | None = None,
    root_limit: str = DEFAULT_BUILD_ROOT_LIMIT,
    extra_build_args: tuple[str, ...] = (),
) -> dict:
    """Invoke the verified installed seed's ordinary dev build to build the candidate."""
    compiler_root = Path(compiler_root).resolve()
    seed_bin = Path(seed_info["seed_bin"])
    expected_seed_sha = seed_info["seed_sha256"]

    # Re-verify seed binary immediately before launch.
    if sha256_file(seed_bin) != expected_seed_sha:
        raise Refused(f"seed executable changed before launch: {seed_bin}")

    seed_tmpdir.mkdir(parents=True, exist_ok=True)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    if output_path.exists():
        raise Refused(f"staged output path already exists: {output_path}")

    base_cmd = [
        str(seed_bin),
        "build",
        "hirsel-compiler",
        "--offline",
        "--frozen",
        "--set",
        f"build.root_limit={root_limit}",
        *extra_build_args,
        "-o",
        str(output_path),
    ]
    cmd = [*shlex.split(runner_cmd), *base_cmd] if runner_cmd else base_cmd

    env = dict(os.environ)
    env["TMPDIR"] = str(seed_tmpdir)

    started = time.monotonic_ns()
    proc = subprocess.run(
        cmd,
        cwd=str(compiler_root),
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
    )
    build_ms = (time.monotonic_ns() - started) / 1_000_000.0

    # Verify seed binary stayed immutable across the build invocation.
    after_seed_sha = sha256_file(seed_bin)
    if after_seed_sha != expected_seed_sha:
        raise Refused(
            f"seed executable changed during build: before {expected_seed_sha}, after {after_seed_sha}"
        )

    result = {
        "command": cmd,
        "cwd": str(compiler_root),
        "rc": proc.returncode,
        "build_ms": round(build_ms, 3),
        "stdout": proc.stdout,
        "stderr": proc.stderr,
        "candidate_sha256": None,
        "candidate_bytes": None,
    }
    if proc.returncode != 0:
        return result

    if not output_path.is_file() or output_path.is_symlink():
        raise Refused(f"seed exited 0 without producing regular candidate file: {output_path}")
    size = output_path.stat().st_size
    with output_path.open("rb") as handle:
        magic = handle.read(4)
    if size == 0 or magic != ELF_MAGIC:
        raise Refused(f"seed exited 0 without producing an ELF executable ({size} bytes)")

    output_path.chmod(0o555)
    result["candidate_sha256"] = sha256_file(output_path)
    result["candidate_bytes"] = size
    return result
