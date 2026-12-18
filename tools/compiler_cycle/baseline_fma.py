"""Produce the closed x86-64-v2 FMA object outside Buck and pin the Rust input."""

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

from .cache import cache_root
from .errors import Refused
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes

ROOT = Path(__file__).resolve().parents[2]
TOOLCHAINS = ROOT / "tools/buck2/toolchains"
OBJECT = "baseline-fma.o"


def pin():
    digest = (TOOLCHAINS / "baseline-fma.sha256").read_text().strip()
    if len(digest) != 64 or not all(c in "0123456789abcdef" for c in digest):
        raise Refused("invalid baseline FMA pin")
    return digest


def cached(digest):
    return cache_root() / "baseline-fma" / digest / OBJECT


def publish(path, data, digest):
    if sha256_bytes(data) != digest:
        raise Refused("baseline FMA object differs from the verified pin")
    atomic_write_bytes(path, data, mode=0o444)


def stage():
    """Copy only verified bytes into the checkout. Unrelated targets need no object."""
    dest = TOOLCHAINS / OBJECT
    digest = pin()
    if dest.is_symlink():
        raise Refused("symlinked baseline FMA object")
    if dest.is_file() and sha256_bytes(dest.read_bytes()) == digest:
        return
    source = cached(digest)
    if source.is_symlink():
        raise Refused("symlinked baseline FMA cache entry")
    if source.is_file():
        publish(dest, source.read_bytes(), digest)


def leaf_sources():
    from .seed import read_sources

    _, units = read_sources(ROOT / "compiler")
    sources = ROOT / "tools/self-hosting"
    leaf = [(name, text) for name, text in units if name != "main"]
    leaf.append(("native", (sources / "baseline_fma.hirsel").read_bytes()))
    leaf.append(("main", (sources / "fma_leaf.hirsel").read_bytes()))
    return leaf


def emit(work):
    from .development import open_development
    from .producer import fresh_layout
    from .session import isolated_command

    producer = open_development(work)
    # The producer's fixed source manifest and the leaf's current inputs are distinct.
    leaf = leaf_sources()
    writer = work / "writer"
    result = fresh_layout(producer["path"], producer["kit"], leaf, writer,
                          expected_sha256=producer["record"]["producer_sha256"])
    if result["rc"]:
        raise Refused(f"fused leaf compiler: {result['stderr']}")
    run = subprocess.run(isolated_command(writer), input=b"", capture_output=True)
    if run.returncode or run.stderr:
        raise Refused(f"fused leaf writer exited {run.returncode}: {run.stderr!r}")
    obj = work / OBJECT
    obj.write_bytes(run.stdout)
    symbols = subprocess.check_output(["/usr/bin/llvm-nm", "--format=posix", obj], text=True)
    if sorted(line.split()[:2] for line in symbols.splitlines()) != [["fma", "T"], ["fmaf", "T"]]:
        raise Refused(f"unexpected fused leaf symbol table: {symbols}")
    if leaf != leaf_sources():
        raise Refused("fused leaf sources changed during generation")
    return run.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--install", type=Path, help="import an already produced object with the exact pin")
    args = parser.parse_args()
    digest = pin()
    if args.install is not None:
        data = args.install.read_bytes()
    else:
        with tempfile.TemporaryDirectory() as tmp:
            data = emit(Path(tmp))
    path = cached(digest)
    publish(path, data, digest)
    print(path)


if __name__ == "__main__":
    try:
        main()
    except (OSError, Refused, subprocess.CalledProcessError) as exc:
        sys.exit(f"baseline fma: {exc}")
