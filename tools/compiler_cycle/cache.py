"""Use the same per-user cache root as hirsel_config_schema::CacheRoot."""

import os
from pathlib import Path

from .errors import Refused
from tools.lib.hashutil import sha256_bytes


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
