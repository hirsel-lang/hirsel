"""Durable atomic file writes, directory fsyncs, and canonical JSON helpers."""

import json
import os
from pathlib import Path
import tempfile


def sync_dir(path) -> None:
    """Fsync a directory so atomic renames or links inside it are durable."""
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def atomic_write_bytes(path, data: bytes, *, mode: int) -> None:
    """Write `data` to a sibling temp file, fsync, replace `path`, and fsync its directory."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fchmod(stream.fileno(), mode)
            os.fsync(stream.fileno())
        os.replace(temporary, path)
        sync_dir(path.parent)
    finally:
        Path(temporary).unlink(missing_ok=True)


def canonical_json(value) -> bytes:
    """Deterministic compact UTF-8 JSON bytes (no NaN/Infinity)."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode("utf-8")
