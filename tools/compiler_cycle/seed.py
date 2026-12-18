"""Capture the compiler package in the canonical standalone input order."""

from __future__ import annotations

import importlib.util
from pathlib import Path

from tools.lib.hashutil import sha256_bytes, sha256_file, sha256_json

from .errors import Refused

ROOT = Path(__file__).resolve().parents[2]


def load_bootstrap():
    path = ROOT / "tools/self-hosting/bootstrap.py"
    spec = importlib.util.spec_from_file_location("_hirsel_self_hosting_bootstrap", path)
    if spec is None or spec.loader is None:
        raise Refused(f"cannot load canonical bootstrap harness at {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def read_sources(compiler_root: Path) -> tuple[dict, list[tuple[str, bytes]]]:
    """Hash the same bytes we pass to the compiler."""
    compiler_root = Path(compiler_root).resolve()
    package_dir = compiler_root / "hirsel-compiler"
    if not package_dir.is_dir():
        raise Refused(f"missing compiler package directory: {package_dir}")

    bootstrap = load_bootstrap()
    try:
        units = bootstrap.package_units(package_dir)
    except Exception as exc:
        raise Refused(f"source closure failed: {exc}") from None

    sources = []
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
        data = resolved.read_bytes()
        sources.append((unit_name, data))
        manifest_files.add((resolved.parent / "hirsel.hcfg").resolve())
        entries.append(
            {
                "role": "source",
                "unit": unit_name,
                "logical_path": logical,
                "bytes": len(data),
                "sha256": sha256_bytes(data),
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
    }, sources
