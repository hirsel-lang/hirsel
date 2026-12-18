"""Build or reopen the checked x86-64-v2 FMA object in Hirsel's development cache."""

import argparse
from pathlib import Path
import subprocess
import sys

from .build_cache import ComponentSpec, NativeBuildCache
from .cache import fma_object, read_fma
from .errors import Refused
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes, sha256_file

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


def emit(producer, leaf, work):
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
    if leaf != leaf_sources():
        raise Refused("fused leaf sources changed during generation")
    return run.stdout


def build():
    spec = ComponentSpec(
        name="baseline-fma.x86-64-v2.sysv",
        units=tuple(leaf_sources()),
        deps=(("approved-object", SHA256),),
    )
    with NativeBuildCache.open() as cache:
        result = cache.build_component(spec, builder=emit)
    if result.digest != SHA256:
        raise Refused("baseline FMA object differs from the verified pin")
    if spec.units != tuple(leaf_sources()):
        raise Refused("fused leaf sources changed during lookup")

    # The Rust input is a materialization only. Never infer reuse from its
    # presence or replace it when an edited writer emits the same pinned bytes.
    path = fma_object(SHA256)
    if not path.exists() and not path.is_symlink():
        atomic_write_bytes(path, result.data, mode=0o444)
    read_fma(SHA256)
    return path, "reused" if result.hit else "built"


if __name__ == "__main__":
    argparse.ArgumentParser(description=__doc__).parse_args()
    try:
        output, action = build()
        print(f"baseline fma: {action}", file=sys.stderr)
        print(output)
    except (OSError, Refused, subprocess.CalledProcessError) as exc:
        sys.exit(f"baseline fma: {exc}")
