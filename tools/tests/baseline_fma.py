"""Cold and fresh-process FMA checks with only the declared development inputs."""

import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
PIN = "3685f6163f7978fb9b6a201104e9f34c860457c85d600f9a41c17f5c4f7e27eb"
# Observe the real compiler and writer. No executable can be looked up on PATH.
RUN = """
import os, runpy, sys
def audit(event, args):
    if event == "subprocess.Popen":
        exe = os.fsdecode(args[0])
        if exe not in ("/usr/bin/bwrap", "/usr/bin/llvm-nm"):
            raise AssertionError(exe)
        if exe == "/usr/bin/bwrap":
            print("layout" if "standalone" in args[1] else "writer", file=sys.stderr)
sys.addaudithook(audit)
runpy.run_module("tools.compiler_cycle." + sys.argv.pop(1), run_name="__main__")
"""


def stamp(path):
    stat = path.stat()
    return stat.st_ino, stat.st_mtime_ns, hashlib.sha256(path.read_bytes()).hexdigest()


def exercise(work, inputs):
    test = unittest.TestCase()
    for pattern in ("compiler/hirsel.hcfg", "compiler/hirsel.lock", "compiler/hirsel-compiler/*.hirsel",
                    "compiler/hirsel-compiler/hirsel.hcfg", "compiler/hirsel-source/*.hirsel",
                    "compiler/hirsel-source/hirsel.hcfg", "tools/compiler_cycle/*.py", "tools/lib/*.py",
                    "tools/self-hosting/bootstrap*.py", "tools/self-hosting/empty_shell_laws.py",
                    "tools/self-hosting/baseline_fma.hirsel",
                    "tools/self-hosting/fma_leaf.hirsel"):
        for src in ROOT.glob(pattern):
            dest = work / src.relative_to(ROOT)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dest)

    def invoke(module, *args):
        return subprocess.run([sys.executable, "-BS", "-c", RUN, module, *args], cwd=work, text=True,
                              capture_output=True, env={"PATH": "", "HOME": str(work), "TMPDIR": str(work),
                                                        "HIRSEL_CACHE_DIR": str(work / "cache")})

    def check(label, expected, calls):
        result = invoke("baseline_fma")
        lines = result.stderr.splitlines()
        test.assertEqual([x for x in lines if x in ("layout", "writer")], calls, lines)
        if expected in ("built", "reused"):
            test.assertEqual(result.returncode, 0, lines)
            test.assertIn("baseline fma: " + expected, lines)
            test.assertEqual(result.stdout.strip(), str(obj))
            test.assertEqual(stamp(obj)[2], PIN)
        else:
            test.assertNotEqual(result.returncode, 0)
            test.assertEqual(result.stdout, "")
            test.assertIn(expected, result.stderr)
        print(label, expected, len(calls), flush=True)

    installed = invoke("development", "--inputs", str(inputs))
    test.assertEqual(installed.returncode, 0, installed.stderr)
    state = Path(installed.stdout.strip())
    compiler = state / "producer/compiler"
    before = stamp(compiler)
    obj = work / "cache/baseline-fma" / PIN / "baseline-fma.o"
    receipt = obj.with_suffix(".inputs")
    both = ["layout", "writer"]
    check("cold", "built", both)
    original, first = stamp(obj), stamp(receipt)
    check("warm", "reused", [])
    main = work / "compiler/hirsel-compiler/main.hirsel"
    main.write_bytes(main.read_bytes() + b"\n// Unused CLI entry.\n")
    check("unrelated", "reused", [])
    test.assertEqual(stamp(receipt), first)
    source = work / "tools/self-hosting/fma_leaf.hirsel"
    source.write_bytes(source.read_bytes() + b"\n// Current entry.\n")
    check("leaf edit", "built", both)
    test.assertNotEqual(stamp(receipt)[2], first[2])
    test.assertEqual(stamp(obj), original)
    test.assertEqual(stamp(compiler), before)
    check("edited warm", "reused", [])
    saved = source.read_bytes()
    source.unlink()
    check("absent source", "fma_leaf.hirsel", [])
    source.write_bytes(saved.replace(b"native.baseline_fma()", b"native.missing()"))
    check("bad source", "fused leaf compiler", ["layout"])
    source.write_bytes(saved)
    absent_input = "expected a read-only regular development input"
    for path, missing, changed in (
        (compiler, absent_input, "no longer matches"),
        (state / "producer/shell", absent_input, "no longer matches"),
        (state / "producer/record.json", absent_input, "differs from independent pin"),
        (obj, "incomplete", "differs from the verified pin"),
    ):
        backup = path.with_suffix(".saved")
        path.rename(backup)
        check("absent " + path.name, missing, [])
        path.write_bytes(backup.read_bytes() + b"!")
        path.chmod(0o500)
        check("altered " + path.name, changed, [])
        backup.replace(path)
    check("restored", "reused", [])
    test.assertEqual(stamp(obj), original)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp), args.inputs.resolve())
