"""Use the same per-user cache root as hirsel_config_schema::CacheRoot."""

import json
import os
from pathlib import Path
import shutil
import subprocess

from .errors import Refused
from tools.lib.hashutil import sha256_bytes

ROOT = Path(__file__).resolve().parents[2]
UNAVAILABLE = 69
SELF_HOST_STAGE_CMD = "hirsel self-host stage --cache target/hirsel-cache --out target/self-host-stage"


def cache_root() -> Path:
    if "HIRSEL_CACHE_DIR" in os.environ:
        root = Path(os.environ["HIRSEL_CACHE_DIR"])
        if not root.is_absolute():
            raise Refused("HIRSEL_CACHE_DIR must be absolute")
        return root
    base = Path(os.environ.get("XDG_CACHE_HOME", ""))
    if not base.is_absolute():
        home = Path(os.environ.get("HOME", ""))
        if not home.is_absolute():
            raise Refused("Hirsel's user cache needs an absolute HIRSEL_CACHE_DIR, XDG_CACHE_HOME or HOME")
        base = home / ".cache"
    return base / "hirsel"


def staged_hirsel_dir(root: Path = ROOT) -> Path:
    return root / "target/self-host-stage"


def staged_hirsel(dest: Path | None = None, *, root: Path = ROOT) -> Path:
    return (staged_hirsel_dir(root) if dest is None else dest) / "hirsel"


def _has_self_host_seed(binary: Path) -> bool:
    return (
        binary.is_file()
        and os.access(binary, os.X_OK)
        and (binary.parent / "toolchain/launcher-shell").is_file()
    )


def find_hirsel_seed(root: Path = ROOT) -> Path:
    env_bin = os.environ.get("HIRSEL_BIN")
    if env_bin:
        cand = Path(env_bin)
        if _has_self_host_seed(cand):
            return cand
    for cand in (staged_hirsel(root=root), cache_root() / "self-host/hirsel"):
        if _has_self_host_seed(cand):
            return cand
    dev_cli = cache_root() / "development-cli"
    if dev_cli.is_dir():
        cands = [d / "hirsel" for d in dev_cli.iterdir() if d.is_dir() and _has_self_host_seed(d / "hirsel")]
        if cands:
            cands.sort(key=lambda p: p.stat().st_mtime, reverse=True)
            return cands[0]
    on_path = shutil.which("hirsel")
    if on_path and _has_self_host_seed(Path(on_path).resolve()):
        return Path(on_path).resolve()
    raise Refused("no standalone self-hosting hirsel seed found (set HIRSEL_BIN or install ~/.cache/hirsel/self-host/hirsel)")


def stage_hirsel(
    dest: Path | None = None,
    *,
    root: Path = ROOT,
    cache_rel: str = "target/hirsel-cache",
    refresh_units: bool = True,
) -> dict:
    """Stage standalone `hirsel` and its sibling `toolchain/` via native `hirsel self-host stage`."""
    target = staged_hirsel_dir(root) if dest is None else dest
    try:
        out_rel = str(target.resolve().relative_to(root.resolve()))
    except ValueError as exc:
        raise Refused(f"staging destination {target} must lie inside checkout {root}") from exc
    seed = find_hirsel_seed(root)
    cmd = [str(seed), "self-host", "stage", "--cache", cache_rel, "--out", out_rel]
    if not refresh_units:
        cmd.append("--no-refresh-units")
    proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")
    doc = json.loads(proc.stdout)
    doc["hit"] = bool(doc.get("launcher_hit"))
    return doc


def ensure_staged_hirsel(dest: Path | None = None, *, root: Path = ROOT, refresh_units: bool = True) -> Path:
    target = staged_hirsel_dir(root) if dest is None else dest
    stage_hirsel(target, root=root, refresh_units=refresh_units)
    return target / "hirsel"


def fma_object(digest: str) -> Path:
    if len(digest) != 64 or not all(c in "0123456789abcdef" for c in digest):
        raise Refused("invalid baseline FMA pin")
    path = cache_root() / "baseline-fma" / digest / "baseline-fma.o"
    if path.parent.is_symlink() or path.parent.parent.is_symlink():
        raise Refused("symlinked baseline FMA cache directory")
    return path


def read_fma(digest: str) -> bytes:
    path = fma_object(digest)
    if path.is_symlink() or not path.is_file() or path.stat().st_mode & 0o222:
        raise Refused(f"missing, writable or symlinked baseline FMA input: {path}")
    data = path.read_bytes()
    if sha256_bytes(data) != digest:
        raise Refused("baseline FMA object differs from the verified pin")
    return data
