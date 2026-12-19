"""Exercise Direct stdin.try_read on Linux x86-64 and AArch64 under QEMU."""
import fcntl
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.compiler_cycle import session as producer
from tools.compiler_cycle.cache import ComponentSpec, NativeBuildCache, ensure_empty_shell


def exercise(command, fd, expected):
    flags = fcntl.fcntl(fd, fcntl.F_GETFL)
    assert not flags & os.O_NONBLOCK
    # Keep our copy of the same open file description to observe any flag changes.
    run = subprocess.run(command, stdin=fd, capture_output=True, env={}, timeout=5)
    assert fcntl.fcntl(fd, fcntl.F_GETFL) == flags
    assert (run.returncode, run.stdout, run.stderr) == (0, expected, b""), run


def cases(command):
    for data, closed, expected in (
        (b"", False, b"idleidleidle"),
        (b"xy", False, b"+xyidleidle"),
        (b"", True, b"eofeofeof"),
        (b"abcde", True, b"+abc+deeof"),
    ):
        reader, writer = os.pipe()
        try:
            if data:
                assert os.write(writer, data) == len(data)
            if closed:
                os.close(writer)
                writer = None
            exercise(command, reader, expected)
        finally:
            os.close(reader)
            if writer is not None:
                os.close(writer)
    # A directory polls ready but read returns EISDIR, never EOF.
    directory = os.open(".", os.O_DIRECTORY)
    try:
        exercise(command, directory, b"dirdirdir")
    finally:
        os.close(directory)


def run(cache, work, target, prefix, driver, digest):
    info = ensure_empty_shell(target=target)
    shell = info["shell"].read_bytes()
    receipt = info["receipt"]
    assert sha256(shell).hexdigest() == receipt["image_sha256"]
    descriptor = receipt["descriptor_digest"]
    spec = ComponentSpec("stdin-try-read-law", (("main", Path(__file__).with_name("stdin-try-read.hirsel")),),
                         target=target, deps=(("driver", digest), ("shell", receipt["image_sha256"]),
                                              ("descriptor", descriptor)))

    def build(seed, resolved, tmp):
        image = tmp / "law"
        result = producer.fresh_layout(driver, (shell, descriptor), resolved, image, expected_sha256=digest)
        if result["rc"]:
            raise AssertionError(result["stderr"])
        return image.read_bytes()

    image = work / target
    built = cache.build_component(spec, materialize=image, builder=build)
    assert built.data[18:20] == (b"\xb7\x00" if prefix else b"\x3e\x00")
    cases([*prefix, image])
    print(target, built.digest, "idle, data, EOF, buffered hangup, EISDIR and unchanged flags passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        work = Path(tmp)
        driver = work / "driver"
        built = producer.cached_driver(cache, ROOT / "compiler", driver)
        print("C2=C3", built.digest, len(built.data), flush=True)
        run(cache, work, "x86_64-unknown-linux-gnu", [], driver, built.digest)
        arm = ["qemu-aarch64-static", "-L", os.environ.get("HIRSEL_AARCH64_SYSROOT", "/usr/aarch64-linux-gnu")]
        run(cache, work, "aarch64-unknown-linux-gnu", arm, driver, built.digest)
