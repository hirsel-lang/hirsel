"""Private Linux profiler lifetime objects from the pinned Direct producer."""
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
TARGETS = ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu")


def sources():
    _, units = read_sources(ROOT / "compiler")
    kernel = [data for name, data in units if name == "kernel"]
    other = [(name, data) for name, data in units if name not in ("main", "kernel")]
    other.append(("native", (HERE / "prof_target_native.hirsel").read_bytes()))
    policy = (ROOT / "compiler/hirsel-compiler/kernel_profiler.hirsel").read_bytes()
    body = (HERE / "prof_target.hirsel").read_bytes()
    owner = b"const PROF_OWNER: String =\n" + b"".join(
        b"    #|" + line + b"\n" for line in (policy + b"\n" + body).split(b"\n"))
    kernel.extend([owner, (HERE / "prof_target_writer.hirsel").read_bytes()])
    return (*other, ("kernel", b"\n".join(kernel)))


def build(cache, work, triple):
    if triple not in TARGETS:
        raise Refused("unsupported profiler target")
    producer = open_development(work)
    units = sources()
    program = work / "prof-writer"
    writer = cache.build_component(ComponentSpec("prof-target.writer.v1", units),
                                   producer=producer, materialize=program)

    check_image(producer["kit"], program, "profiler writer")

    def emit(_producer, _resolved, _work):
        if sha256_file(program) != writer.digest:
            raise Refused("profiler writer changed")
        run = subprocess.run(isolated_command(program), input=triple.encode(), capture_output=True, env={})
        if run.returncode or run.stderr or not run.stdout:
            raise Refused(f"profiler target refused ({run.returncode}) {run.stderr!r}")
        return run.stdout

    spec = ComponentSpec("prof-target.objects.v1", (("target", triple.encode()),),
                         deps=(("writer", writer.digest),), target=triple)
    result = cache.build_component(spec, producer=producer, builder=emit)
    linked = link(cache, producer, triple, result)
    if sources() != units or sha256_file(program) != writer.digest:
        raise Refused("profiler inputs changed")
    return linked


def unpack(data, directory):
    paths = []
    at = 0
    while at < len(data):
        length = int.from_bytes(data[at:at + 8], "little")
        at += 8
        if length < 64 or length > len(data) - at or data[at:at + 4] != b"\x7fELF":
            raise Refused("invalid profiler object")
        path = directory / f"prof-{len(paths)}.o"
        with path.open("xb") as out:
            out.write(data[at:at + length])
        paths.append(path)
        at += length
    return paths


CLANG = Path("/usr/bin/clang")
COPY = Path("/usr/bin/llvm-objcopy")
NM = Path("/usr/bin/llvm-nm")
EXPORTS = ("hirsel_kernel_prof_open", "hirsel_kernel_prof_ready", "hirsel_kernel_prof_close")
IMPORTS = {"hs_pidfd_open", "__errno_location", "open", "openat", "read", "close", "statx", "fstatfs", "poll"}


def audit(path):
    listing = subprocess.check_output([NM, "-g", "--format=posix", path], text=True)
    symbols = [tuple(row.split()[:2]) for row in listing.splitlines()]
    expected = [(name, "T") for name in EXPORTS] + [(name, "U") for name in IMPORTS]
    if sorted(symbols) != sorted(expected):
        raise Refused(f"unexpected profiler boundary {symbols}")


def link(cache, producer, triple, objects):
    # Preprocess before lookup to bind the actual target headers. Only the
    # fixed OS observations and calling convention require a native assembler.
    linker = Path("/usr/bin") / (triple.replace("-unknown", "") + "-ld")
    flags = (f"--target={triple}", "-O2", "-fvisibility=hidden", "-fPIC", "-Wall", "-Wextra", "-Werror")

    def inputs():
        tools = tuple((tool.name, sha256_file(tool)) for tool in (CLANG, COPY, NM, linker))
        units = []
        for source, lang in (("prof_observe_linux.c", "c"), ("prof_target_abi.S", "assembler-with-cpp")):
            data = subprocess.check_output([CLANG, *flags, "-E", "-P", "-x", lang, "-"],
                                           input=(HERE / source).read_bytes(), env={})
            units.append((source, data))
        return tools, tuple(units)

    def combine(_producer, resolved, directory):
        parts = unpack(objects.data, directory)
        for (name, data), lang in zip(resolved, ("cpp-output", "assembler"), strict=True):
            obj = directory / (name + ".o")
            options = flags if lang == "cpp-output" else (flags[0],)
            subprocess.run([CLANG, *options, "-c", "-x", lang, "-", "-o", obj], input=data, check=True, env={})
            parts.append(obj)
        combined = directory / "combined.o"
        output = directory / "profile.o"
        subprocess.run([linker, "-r", *parts, "-o", combined], check=True)
        subprocess.run([COPY, *("--keep-global-symbol=" + name for name in EXPORTS),
                        combined, output], check=True)
        audit(output)
        return output.read_bytes()

    tools, units = inputs()
    spec = ComponentSpec("prof-target.link.v1", units, flags=flags, target=triple,
                         deps=(("policy", objects.digest), *tools))
    result = cache.build_component(spec, producer=producer, builder=combine)
    if inputs() != (tools, units):
        raise Refused("profiler link inputs changed")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=TARGETS)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
            result = build(cache, Path(tmp), args.target)
            with args.output.open("xb") as out:
                out.write(result.data)
            print(result.digest, result.hit)
    except (OSError, Refused, subprocess.CalledProcessError) as error:
        sys.exit(f"profiler target refused: {error}")
