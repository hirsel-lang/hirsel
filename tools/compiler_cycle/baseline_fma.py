"""Build or reopen the checked x86-64-v2 FMA object in Hirsel's development cache."""

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

from .cache import fma_object, read_fma
from .errors import Refused
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes, sha256_file, sha256_json

ROOT = Path(__file__).resolve().parents[2]
OBJECT = "baseline-fma.o"
SHA256 = "3685f6163f7978fb9b6a201104e9f34c860457c85d600f9a41c17f5c4f7e27eb"


def leaf_sources():
    from .seed import read_sources

    _, units = read_sources(ROOT / "compiler")
    sources = ROOT / "tools/self-hosting"
    leaf = [(name, text) for name, text in units if name != "main"]
    leaf.append(("native", (sources / "baseline_fma.hirsel").read_bytes()))
    leaf.append(("main", (sources / "fma_leaf.hirsel").read_bytes()))
    return leaf


def emit(work, producer, leaf):
    from .development import check_image
    from .producer import fresh_layout
    from .session import isolated_command

    writer = work / "writer"
    result = fresh_layout(producer["path"], producer["kit"], leaf, writer,
                          expected_sha256=producer["record"]["producer_sha256"])
    if result["rc"]:
        raise Refused(f"fused leaf compiler: {result['stderr']}")
    check_image(producer["kit"], writer, "fused leaf writer")
    if sha256_file(writer) != result["candidate_sha256"]:
        raise Refused("fused leaf writer changed")
    run = subprocess.run(isolated_command(writer), input=b"", capture_output=True)
    if run.returncode or run.stderr:
        raise Refused(f"fused leaf writer exited {run.returncode}: {run.stderr!r}")
    if sha256_bytes(run.stdout) != SHA256:
        raise Refused("baseline FMA object differs from the verified pin")
    obj = work / OBJECT
    obj.write_bytes(run.stdout)
    symbols = subprocess.check_output(["/usr/bin/llvm-nm", "--format=posix", obj], text=True)
    if sorted(line.split()[:2] for line in symbols.splitlines()) != [["fma", "T"], ["fmaf", "T"]]:
        raise Refused(f"unexpected fused leaf symbol table: {symbols}")
    return run.stdout


def build(work):
    from .development import PIN, open_development

    producer = open_development(work)
    leaf = leaf_sources()
    # Commit to the exact ordered layout request. The declared pin binds the
    # compiler, its stages, shell and descriptor. The replaced CLI main is absent.
    key = sha256_json(["hirsel.baseline-fma.x86-64-v2.sysv.v1", PIN, SHA256,
                       [(name, sha256_bytes(data)) for name, data in leaf]], compact=True)
    path = fma_object(SHA256)
    receipt = path.with_suffix(".inputs")
    present = path.exists() or path.is_symlink()
    if present:
        read_fma(SHA256)
    if receipt.is_symlink():
        raise Refused("symlinked baseline FMA inputs")
    if receipt.exists():
        if not present or not receipt.is_file() or receipt.stat().st_mode & 0o222:
            raise Refused("incomplete or writable baseline FMA entry")
        previous = receipt.read_bytes()
        if len(previous) != 64 or previous.strip(b"0123456789abcdef"):
            raise Refused("invalid baseline FMA input digest")
        if previous == key.encode("ascii"):
            return path, "reused"
    data = emit(work, producer, leaf)
    if leaf != leaf_sources():
        raise Refused("fused leaf sources changed during generation")
    # There is only one output for this pin. Revalidating an edited writer
    # must not touch the object if its output is identical.
    if not present:
        atomic_write_bytes(path, data, mode=0o444)
    read_fma(SHA256)
    atomic_write_bytes(receipt, key.encode("ascii"), mode=0o444)
    return path, "built"


if __name__ == "__main__":
    argparse.ArgumentParser(description=__doc__).parse_args()
    try:
        with tempfile.TemporaryDirectory() as tmp:
            output, action = build(Path(tmp))
            print(f"baseline fma: {action}", file=sys.stderr)
            print(output)
    except (OSError, Refused, subprocess.CalledProcessError) as exc:
        sys.exit(f"baseline fma: {exc}")
