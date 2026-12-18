"""Build the private Direct Git scoped callback. No standalone grant or provider key."""

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

from .build_cache import ComponentSpec, NativeBuildCache
from .development import check_image, open_development
from .errors import Refused
from .seed import read_sources
from .session import isolated_command
from tools.lib.hashutil import sha256_file

ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "tools/self-hosting"
TARGET = "x86_64-unknown-linux-gnu"


def sources():
    manifest, units = read_sources(ROOT / "compiler")
    # Keep private lowering and its one relocation out of the product compiler.
    lower = [data for name, data in units if name == "lower"]
    kernel = [data for name, data in units if name == "kernel"]
    other = [(name, data) for name, data in units if name not in ("lower", "kernel", "main")]
    lower.append((HERE / "git-inspector-lower.hirsel").read_bytes())
    entry = (HERE / "git-inspector.hirsel").read_bytes()
    custody = (ROOT / "core/net_client/git_custody.hirsel").read_bytes()
    # Check the consumer's declaration and scoped parameter against the
    # compiler-owned projection. Never compile arbitrary source as this role.
    projection = b"\n".join(line.partition(b"#|")[2] for line in entry.splitlines() if b"#|" in line)
    record, _, body = projection.partition(b"\n\n")
    parameter, = (line for line in body.splitlines() if b"inspect: scoped fn" in line)
    if not record or custody.count(record + b"\n") != 1:
        raise Refused("Git custody inspector contract changed")
    for name in (b"read_credential_file", b"open_bearer_file", b"open_basic_file"):
        signature = custody.partition(b"fn " + name + b"(\n")[2].partition(b"\n)")[0]
        if parameter not in signature.splitlines():
            raise Refused("Git custody callback changed")
    kernel.append(entry)
    return manifest["manifest_sha256"], (*other, ("lower", b"\n".join(lower)), ("kernel", b"\n".join(kernel)))


def build(cache, work, destination, *, target=TARGET, probe=None):
    if target != TARGET:
        raise Refused("Git inspector requires the Linux x86-64 Direct host")
    producer = open_development(work)
    manifest, units = sources()
    program = work / "git-inspector-writer"
    writer = cache.build_component(ComponentSpec("git-inspector.writer.v1", units),
                                   producer=producer, materialize=program)
    check_image(producer["kit"], program, "Git inspector writer")

    def emit(_producer, resolved, _work):
        if sha256_file(program) != writer.digest:
            raise Refused("Git inspector writer changed")
        run = subprocess.run(isolated_command(program), input=resolved[0][1], capture_output=True, env={})
        if run.returncode or run.stderr or not run.stdout.startswith(b"\x7fELF"):
            raise Refused(f"Git inspector refused ({run.returncode}): {run.stderr!r}")
        return run.stdout

    def generate(request):
        spec = ComponentSpec("git-inspector.object.v1", (("request", request),),
                             deps=(("writer", writer.digest),), target=target)
        return cache.build_component(spec, producer=producer, builder=emit)

    result = generate(b"")
    if probe is not None:
        caller = generate(b"P")
    if sources() != (manifest, units) or sha256_file(program) != writer.digest:
        raise Refused("Git inspector inputs changed")
    with destination.open("xb") as out:
        out.write(result.data)
    if probe is not None:
        with probe.open("xb") as out:
            out.write(caller.data)
    return writer, result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--probe", type=Path, help="emit the checked test caller separately")
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
            writer, result = build(cache, Path(tmp), args.destination, probe=args.probe)
        print(writer.digest, writer.hit, result.digest, result.hit)
    except (OSError, Refused, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Git inspector: {error}")
