"""Emit private split-byte archives with the shared development producer."""

from pathlib import Path
import subprocess
import sys
import tempfile

from .build_cache import ComponentSpec, NativeBuildCache
from .cache import cache_root
from .development import check_image, open_development
from .errors import Refused
from .seed import read_sources
from .session import isolated_command
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_file

ROOT = Path(__file__).resolve().parents[2]
SOURCES = ROOT / "tools/self-hosting"
TARGETS = ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
           "aarch64-apple-darwin", "aarch64-apple-ios", "aarch64-apple-ios-sim")
OPS = ("split_key", "split_tail", "split_payer", "split_free")
AR = Path("/usr/bin/llvm-ar")
NM = Path("/usr/bin/llvm-nm")


def sources():
    manifest, units = read_sources(ROOT / "compiler")
    entry = (SOURCES / "kernel_split.hirsel").read_bytes()
    kernel = [data for name, data in units if name == "kernel"]
    dependencies = [(name, data) for name, data in units if name not in ("main", "kernel")]
    return manifest["manifest_sha256"], [*dependencies, ("kernel", b"\n".join([*kernel, entry]))]


def tool_digests():
    return (("llvm-ar", sha256_file(AR)), ("llvm-nm", sha256_file(NM)))


def archive(directory, target, program, pin, requests):
    objects = []
    apple = "-apple-" in target
    for op, request in requests:
        if sha256_file(program) != pin:
            raise Refused("split writer changed")
        run = subprocess.run(isolated_command(program), input=request, capture_output=True)
        if run.returncode or run.stderr or sha256_file(program) != pin:
            raise Refused(f"split writer refused {op} for {target}: {run.returncode} {run.stderr!r}")
        obj = directory / f"{op}.o"
        obj.write_bytes(run.stdout)
        name = ("_" if apple else "") + "hirsel_kernel_" + op
        symbols = subprocess.check_output([NM, "--format=posix", obj], text=True)
        if [line.split()[:2] for line in symbols.splitlines()] != [[name, "T"]]:
            raise Refused(f"unexpected split symbols for {target}: {symbols}")
        objects.append(obj)
    output = directory / "libhirsel_split_bytes.a"
    subprocess.run([AR, "rcsD", output, *objects], check=True)
    return output.read_bytes()


def build(cache, work):
    producer = open_development(work)
    manifest, units = sources()
    identities = tool_digests()
    program = work / "writer"
    writer = cache.build_component(ComponentSpec("split-bytes.writer.v1", tuple(units)),
                                   producer=producer, materialize=program)
    check_image(producer["kit"], program, "split writer")
    # Bind the actual writer output. A source change that produces the same
    # writer must leave every target archive reusable.
    deps = (("writer", writer.digest), *identities)
    archives = {}
    for target in TARGETS:
        requests = tuple((op, f"{op} {target}".encode()) for op in OPS)
        spec = ComponentSpec("split-bytes.archive.v1", requests, flags=("rcsD",), deps=deps, target=target)

        def assemble(_producer, resolved, directory, triple=target):
            return archive(directory, triple, program, writer.digest, resolved)

        archives[target] = cache.build_component(spec, producer=producer, builder=assemble)
    if sources() != (manifest, units) or tool_digests() != identities or sha256_file(program) != writer.digest:
        raise Refused("split sources changed during generation")
    return writer, archives


def materialize(archives):
    """Keep immutable link inputs stable. Only the native cache supplies build hits."""
    outputs = {}
    for target, result in archives.items():
        path = cache_root() / "split-bytes" / target / result.digest / "libhirsel_split_bytes.a"
        if path.is_symlink() or (path.exists() and (
                not path.is_file() or path.stat().st_mode & 0o222 or sha256_file(path) != result.digest)):
            raise Refused(f"invalid materialized split archive for {target}")
        outputs[path] = result.data
    for path, data in outputs.items():
        if not path.exists():
            atomic_write_bytes(path, data, mode=0o444)
    return list(outputs)


def emit(work):
    with NativeBuildCache.open() as cache:
        _, archives = build(cache, work)
    for path in materialize(archives):
        print(path)


if __name__ == "__main__":
    try:
        with tempfile.TemporaryDirectory() as tmp:
            emit(Path(tmp))
    except (OSError, ValueError, Refused, subprocess.CalledProcessError) as error:
        sys.exit(f"split bytes: {error}")
