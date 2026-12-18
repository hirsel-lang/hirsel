"""A declared Direct development producer. No installed CLI or runtime dependency."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
if __name__ == "__main__":
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import establish_producer, load_producer
from tools.compiler_cycle.seed import read_sources
from tools.lib.atomic import canonical_json
from tools.lib.hashutil import sha256_bytes, sha256_file


def binding(record: dict) -> bytes:
    """Keep the observed stage chain, excluding the clock readings from its identity."""
    stable = {k: v for k, v in record.items() if k not in ("established_at", "intervals_ms")}
    stable["stages"] = {
        label: {k: v for k, v in stage.items() if k != "layout_ms"}
        for label, stage in record["stages"].items()
    }
    return canonical_json(stable) + b"\n"


def _read(path: Path) -> bytes:
    if path.is_symlink() or not path.is_file():
        raise Refused(f"missing or symlinked producer input: {path}")
    return path.read_bytes()


def _lock(data: bytes, pin: str, compiler_root: Path) -> dict:
    if sha256_bytes(data) != pin:
        raise Refused("producer record differs from independent pin")
    try:
        record = json.loads(data)
        if record["version"] != 2 or record["isolation"] != "bwrap-unshare-all" or binding(record) != data:
            raise Refused("invalid declared producer binding")
        manifest, _ = read_sources(compiler_root)
        if (record["baseline_manifest_sha256"] != manifest["manifest_sha256"]
                or record["baseline_unit_count"] != manifest["unit_count"]):
            raise Refused("compiled source manifest has changed")
        return record
    except (AttributeError, ValueError, TypeError, KeyError) as error:
        raise Refused(f"invalid declared producer binding: {error}") from None


def open_declared(state: Path, pin: str, compiler_root: Path, work: Path) -> dict:
    """Verify a fresh private snapshot before every use, including a Buck cache hit."""
    source = state / "producer"
    if source.is_symlink():
        raise Refused("symlinked producer directory")
    data = _read(source / "record.json")
    record = _lock(data, pin, compiler_root)
    dest = work / "producer"
    dest.mkdir()
    (dest / "record.json").write_bytes(data)
    for name in ("compiler", "shell"):
        path = dest / name
        path.write_bytes(_read(source / name))
        path.chmod(0o555 if name == "compiler" else 0o444)
    loaded = load_producer(work)
    if record.get("producer_bytes") != loaded["path"].stat().st_size:
        raise Refused("producer size differs from binding")
    return loaded


def establish_declared(output: Path, compiler_root: Path, seed: Path, shell: Path, lock: Path, pin: str):
    data = _read(lock)
    record = _lock(data, pin, compiler_root)
    if seed.is_symlink() or not seed.is_file() or sha256_file(seed) != record["seed_sha256"]:
        raise Refused("Direct seed differs from binding")
    shell_bytes = _read(shell)
    if sha256_bytes(shell_bytes) != record["shell_sha256"]:
        raise Refused("registered shell differs from binding")
    if not isinstance(record.get("stages"), dict):
        raise Refused("missing declared producer stages")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        stage = Path(tmp) / "stage"
        observed = establish_producer(
            stage, seed, compiler_root, (shell_bytes, record["descriptor"]),
            seed_sha256=record["seed_sha256"], shell_sha256=record["shell_sha256"],
            expected_stages=record["stages"],
        )
        if binding(observed) != data:
            raise Refused("observed Direct stages differ from binding")
        if (_read(lock) != data or _read(shell) != shell_bytes
                or seed.is_symlink() or sha256_file(seed) != record["seed_sha256"]):
            raise Refused("declared input changed during bootstrap")
        _lock(data, pin, compiler_root)
        (stage / "producer/record.json").write_bytes(binding(observed))
        load_producer(stage)
        stage.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--seed", type=Path)
    parser.add_argument("--shell", type=Path)
    parser.add_argument("--lock", type=Path)
    parser.add_argument("--lock-sha256")
    args = parser.parse_args()
    if not all((args.seed, args.shell, args.lock, args.lock_sha256)):
        raise Refused("no declared Direct development producer binding")
    establish_declared(args.output, ROOT / "compiler", args.seed, args.shell, args.lock, args.lock_sha256)


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, Refused) as exc:
        sys.exit(f"direct producer: {exc}")
