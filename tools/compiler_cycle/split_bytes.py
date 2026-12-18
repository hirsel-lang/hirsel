"""Emit private split-byte archives with the shared development producer."""

from pathlib import Path
import subprocess
import sys
import tempfile

from .cache import cache_root
from .development import check_image, open_development
from .errors import Refused
from .producer import fresh_layout
from .seed import read_sources
from .session import isolated_command
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
SOURCES = ROOT / "tools/self-hosting"
TARGETS = ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
           "aarch64-apple-darwin", "aarch64-apple-ios", "aarch64-apple-ios-sim")
OPS = ("split_key", "split_tail", "split_payer", "split_free")


def sources():
    manifest, units = read_sources(ROOT / "compiler")
    entry = (SOURCES / "kernel_split.hirsel").read_bytes()
    kernel = [data for name, data in units if name == "kernel"]
    dependencies = [(name, data) for name, data in units if name not in ("main", "kernel")]
    return manifest["manifest_sha256"], [*dependencies, ("kernel", b"\n".join([*kernel, entry]))]


def writer(work, units):
    producer = open_development(work)
    path = work / "writer"
    result = fresh_layout(producer["path"], producer["kit"], units, path,
                          expected_sha256=producer["record"]["producer_sha256"])
    if result["rc"]:
        raise Refused(f"split layout: {result['stderr']}")
    check_image(producer["kit"], path, "split writer")
    return path, result["candidate_sha256"]


def archive(directory, target, program, pin):
    directory.mkdir()
    objects = []
    apple = "-apple-" in target
    for op in OPS:
        if sha256_file(program) != pin:
            raise Refused("split writer changed")
        run = subprocess.run(isolated_command(program), input=f"{op} {target}".encode(), capture_output=True)
        if run.returncode or run.stderr or sha256_file(program) != pin:
            raise Refused(f"split writer refused {op} for {target}: {run.returncode} {run.stderr!r}")
        obj = directory / f"{op}.o"
        obj.write_bytes(run.stdout)
        name = ("_" if apple else "") + "hirsel_kernel_" + op
        symbols = subprocess.check_output(["/usr/bin/llvm-nm", "--format=posix", obj], text=True)
        if [line.split()[:2] for line in symbols.splitlines()] != [[name, "T"]]:
            raise Refused(f"unexpected split symbols for {target}: {symbols}")
        objects.append(obj)
    output = directory / "libhirsel_split_bytes.a"
    subprocess.run(["/usr/bin/llvm-ar", "rcsD", output, *objects], check=True)
    return output.read_bytes()


def emit(work):
    manifest, units = sources()
    program, pin = writer(work, units)
    archives = {target: archive(work / target, target, program, pin) for target in TARGETS}
    if sources() != (manifest, units):
        raise Refused("split sources changed during generation")
    for target, data in archives.items():
        path = cache_root() / "split-bytes" / target / sha256_bytes(data) / "libhirsel_split_bytes.a"
        atomic_write_bytes(path, data, mode=0o444)
        print(path)


if __name__ == "__main__":
    try:
        with tempfile.TemporaryDirectory() as tmp:
            emit(Path(tmp))
    except (OSError, ValueError, Refused, subprocess.CalledProcessError) as error:
        sys.exit(f"split bytes: {error}")
