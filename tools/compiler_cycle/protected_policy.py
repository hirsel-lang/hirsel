"""Reproduce the protected-call tables. Pass --write to replace both projections."""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from .build_cache import ComponentSpec, NativeBuildCache
from .development import check_image, open_development
from .errors import Refused
from .session import isolated_command
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_file

ROOT = Path(__file__).resolve().parents[2]
POLICY = ROOT / "tools/self-hosting/protected_policy.hirsel"
DATA = ROOT / "crates/hirsel-core-net/src/secret_grant/protected"


def project(work):
    producer = open_development(work)
    source = POLICY.read_bytes()
    path = work / "policy"
    spec = ComponentSpec("protected-policy.v1", (("main", source),))
    with NativeBuildCache.open() as cache:
        writer = cache.build_component(spec, producer=producer, materialize=path)
    check_image(producer["kit"], path, "protected policy")
    if sha256_file(path) != writer.digest:
        raise Refused("protected policy writer changed")
    result = subprocess.run(isolated_command(path), input=b"", capture_output=True)
    if result.returncode or result.stderr:
        raise Refused(f"policy laws failed: {result.returncode} {result.stderr!r}")
    if sha256_file(path) != writer.digest or source != POLICY.read_bytes():
        raise Refused("policy inputs changed during projection")
    print("reused" if writer.hit else "built", writer.digest)
    forms, masks = result.stdout.split(b"\n[")
    return {"forms.json": forms + b"\n", "derived.json": b"[" + masks}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        tables = project(Path(work))
    for name, data in tables.items():
        dest = DATA / name
        rows = json.loads(data)
        if args.write:
            atomic_write_bytes(dest, data)
        elif dest.read_bytes() != data:
            raise Refused(f"stale {name}, regenerate with --write")
        print(f"{name}: {len(rows)} rows")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, Refused) as exc:
        sys.exit(f"protected policy: {exc}")
