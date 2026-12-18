"""Link the five libc allocation counters into measurement executables."""

import argparse
from pathlib import Path
import shlex
import shutil
import struct
import subprocess

HERE = Path(__file__).resolve().parent
COUNT_ENV = "HIRSEL_BENCH_C_ALLOC"
APIS = ("malloc", "calloc", "realloc", "aligned_alloc", "posix_memalign")


def link_flags(directory):
    support = directory / "soak_allocator.o"
    subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-O2", "-fPIC", "-c",
                    HERE / "soak_allocator.c", "-o", support], check=True)
    return [str(support), *(f"-Wl,--wrap={api}" for api in APIS)]


def clang_driver(directory, cc, flags):
    wrapper = directory / "allocations-clang"
    wrapper.write_text("#!/bin/sh\nexec " + shlex.quote(str(cc)) + ' "$@" '
                       + shlex.join(flags) + "\n")
    wrapper.chmod(0o755)
    return wrapper


def go_link_flags(flags):
    return ["-ldflags", f'-linkmode=external -extldflags "{shlex.join(flags)}"']


def read_count(path):
    try:
        count, = struct.unpack("=Q", path.read_bytes())
    except (OSError, struct.error) as error:
        raise RuntimeError(f"libc allocation counter did not publish a count at {path}") from error
    return count


def main():
    parser = argparse.ArgumentParser(description="Build the Rust object transfer allocation executable")
    parser.add_argument("output", type=Path)
    parser.add_argument("--rust-control", type=Path, required=True,
                        help="offline extraction of the frozen Rust peers (see README.md)")
    args = parser.parse_args()
    from build import cargo
    from controls import stage

    directory = args.output.resolve()
    directory.mkdir(parents=True, exist_ok=True)
    binary = "objstore-ceiling"
    crate = stage(args.rust_control.resolve(), "objstore", directory / "rust")
    result = cargo(crate, (binary,), link=link_flags(directory))
    destination = directory / binary
    shutil.copy2(result[binary], destination)
    print(destination)


if __name__ == "__main__":
    main()
