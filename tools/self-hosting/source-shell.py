#!/usr/bin/env python3
"""Build the Hirsel compiler once and exercise registered Direct entries."""
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path("tools/self-hosting").resolve()))
import bootstrap


def worker_reference(driver, work):
    root = work / "workers"
    wrapper = root / "worker-shell"
    wrapper.mkdir(parents=True)
    (root / "hirsel.hcfg").write_text(
        'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-registry-check", "hirsel-guest-eval", "worker-shell"])\n')
    for package in ("hirsel-source", "hirsel-registry-check", "hirsel-guest-eval"):
        shutil.copytree(Path("compiler") / package, root / package)
    source = Path("tools/self-hosting/worker-shell")
    shutil.copyfile(source / "package.hcfg", wrapper / "hirsel.hcfg")
    shutil.copyfile(source / "main.hirsel", wrapper / "main.hirsel")
    subprocess.run([driver, "build", wrapper, "-o", work / "reference-workers"],
                   env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)


def check_workers(work):
    def observe(frame, expected, *args):
        for program in (work / "reference-workers", work / "published-workers/item-0"):
            result = subprocess.run([program, *args], input=frame, capture_output=True)
            if (result.returncode, result.stdout, result.stderr) != (0, expected, b""):
                raise SystemExit(f"{program.name} {args} for {frame[:80]!r}: expected {expected!r}, got {result}")

    def words(*values):
        return struct.pack(f"<{len(values)}Q", *values)

    def fields(*values):
        return b"".join(words(len(value)) + value for value in values)

    head = fields(b"a", b"fixture.test/head@1", b"1.2.3", b"0.6.0")
    closure = words(1) + head + words(0, 0)
    observe(words(0, 0) + fields(b"a") + closure,
            b'\x00"bindings":[],"header":{"charge":"charge-v1","identity":"fixture.test/head@1",'
            b'"min_hirsel":"0.6.0","version":"1.2.3"}')
    observe(words(0, 0) + fields(b"b") + closure, b"\x01missing root sha256:b")

    reply = (b'{"authority":{"carried":{},"reached":{},"verdict":"pure"},'
             b'"bindings":[],"interface":{},"root":"abc"}')
    facts = fields(b"abc", b'"bindings":[]', b"{}") + words(0) + fields(b"[]") + words(0)
    observe(words(1, len(reply), 0) + facts, b"\x00" + reply)
    observe(words(1, len(reply) - 1, 0) + facts, b"\x02")
    for why in (b"", "é猫😀".encode(), b"x" * 4097):
        observe(words(1, 0, 1) + fields(why), b"\x01" + why)
    observe(words(4, 5, 8, 2, 48, 100, 0, 0, 0, 0, 6), b"\x03head content length 6 exceeds 5 bytes")
    observe(words(9, 5, 8, 2, 48, 100, 5, 0), struct.pack("<BIQ", 0, 4, 100))

    export = fields(b"a/b", b"go")
    adapter = b"pub fn run(input: Bytes) -> Bytes {\n    std.guest.adapt(a.b.go, input)\n}\n"
    observe(words(0) + export + words(1, 0, 0) + fields(b"std@1") + words(1),
            bytes(4) + fields(adapter), "submission")
    signature = words(1) + export + words(1, 1)
    observe(signature + bytes(64), bytes(4), "submission")
    observe(signature + bytes(63) + b"\x01",
            struct.pack("<I", 1) + fields(b"PACK-14", b"export a/b.go must be a public callable with the pinned signature"),
            "submission")
    observe(words(5, 17, 512, 2) + b"x", b"", "submission")

    message = "猫".encode()
    row = b"\x01" + fields(b"R", b"p") + b"\x01" + words(1, 2, 3, 4) + fields(message) + bytes(18)
    encoded = b"\x01\0\0\0R\x01\0\0\0p" + words(1, 2, 3, 4) + struct.pack("<I", 3) + message + bytes(10)
    limit = 12 + len(encoded)
    observe(words(3, limit, 2) + row * 2, struct.pack("<QI", 1, 1) + encoded, "submission")
    observe(words(3, limit - 1, 2) + row * 2, struct.pack("<QI", 2, 0), "submission")


def run():
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        compiler = work / "compiler"
        driver = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).resolve() / "hirsel"
        subprocess.run([driver, "build", "compiler/hirsel-compiler",
                        "--set", "build.root_limit=268435456", "-o", compiler],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        reference = work / "reference-reader"
        subprocess.run([driver, "build", "compiler/hirsel-read-source", "-o", reference],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        # The pin tool is a standalone package outside the compiler workspace membership.
        pin = work / "hirsel-pin-source"
        pin.mkdir()
        for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel"):
            shutil.copyfile(Path("compiler/hirsel-pin-source") / name, pin / name)
        subprocess.run([driver, "build", pin, "-o", work / "reference-pin"],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        worker_reference(driver, work)
        inputs = bootstrap.freeze_input(Path("compiler/hirsel-compiler"), work)
        with open(inputs["stream"], "rb") as source, (work / "compiler.o").open("wb") as output:
            subprocess.run([compiler, "native-object", *inputs["units"]],
                           stdin=source, stdout=output, check=True)
        harness = Path(os.environ["HIRSEL_SHELL_HARNESS"]).resolve()
        result = subprocess.run(
            [harness, "--ignored", "--exact",
             "native_kit::installed::laws::source_map_program_runs_through_registered_shell",
             "native_kit::installed::laws::source_capabilities_run_through_registered_shell",
             "native_kit::installed::laws::source_process_runs_through_registered_shell",
             "native_kit::installed::laws::self_compiled_compiler_runs_through_registered_shell"],
            cwd="crates/hirsel-cli-launcher", check=True, text=True, stdout=subprocess.PIPE,
            env=dict(os.environ, HIRSEL_DIRECT_COMPILER=str(compiler), HIRSEL_SELF_COMPILE=str(work)))
        print(result.stdout)
        if "test result: ok. 4 passed;" not in result.stdout:
            raise SystemExit("registered Direct program coverage incomplete")
        check_workers(work)


if __name__ == "__main__":
    run()
