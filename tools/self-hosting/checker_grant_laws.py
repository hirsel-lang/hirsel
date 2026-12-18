"""Private Linux x86-64 synthetic grant law.

Supply DECLARED_STATE PRODUCER_PIN COMPILER_ROOT FIXTURE_PIN. The last pin
identifies a separately built static test image. Nothing here binds a product
checker, passes a directory to the compiler, or authorizes cached answers.
"""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))

from tools.compiler_cycle import declared, producer, seed, session
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_bytes


def build(state, pin, compiler_root, work):
    p = declared.open_declared(state, pin, compiler_root, work)
    manifest, units = seed.read_sources(compiler_root)
    if manifest["manifest_sha256"] != p["record"]["baseline_manifest_sha256"]:
        raise Refused("compiler sources changed during grant law")
    driver = work / "builder"
    result = producer.fresh_layout(
        p["path"], p["kit"],
        [(name, src) for name, src in units if name != "main"]
        + [("main", (HERE / "checker-grant-leaf.hirsel").read_bytes())],
        driver, expected_sha256=p["record"]["producer_sha256"],
    )
    if result["rc"]:
        raise Refused(result["stderr"])
    source = (HERE.parent / "compiler_cycle/hirsel-build-cache/checker_grant.hirsel").read_bytes()
    command = session.isolated_command(driver)
    # A pointer to a different resource layout cannot serve this call.
    wrong = source.replace(b"owner: u64,", b"owner: u32,").replace(b"effective_uid: u64,", b"effective_uid: u32,")
    refused = subprocess.run(command, input=wrong, capture_output=True)
    if refused.returncode != 68 or refused.stdout:
        raise Refused("the builder did not refuse the wrong grant ABI")
    leaf = subprocess.run(command, input=source, capture_output=True, check=True).stdout
    (work / "leaf.bin").write_bytes(leaf)
    objects = []
    for path in (HERE / "checker-x86_64.s", HERE / "checker-stat-x86_64.s",
                 HERE / "checker-files-x86_64.s", HERE / "checker-grant-x86_64.s",
                 HERE.parent / "tests/checker-grant-probe-x86_64.s"):
        obj = work / (path.stem + ".o")
        subprocess.run(["as", "--64", "-I", HERE.parents[1] / "crates/hirsel-core-layout/src/stack", "-o", obj, path], check=True)
        objects.append(obj)
    subprocess.run(["as", "--64", "-o", "leaf.o"], cwd=work, check=True, input=b"""
.section .text.hirsel,"ax",@progbits
.globl checker_matches_root
.hidden checker_matches_root
checker_matches_root:
.incbin "leaf.bin"
.section .note.GNU-stack,"",@progbits
""")
    subprocess.run(["ld", "-static", "-z", "noexecstack", "-o", "grant", *objects, "leaf.o"],
                   cwd=work, check=True)
    return (work / "grant").read_bytes()


def exercise(image, expected):
    test = unittest.TestCase()
    test.assertEqual(sha256_bytes(image), expected)
    with tempfile.TemporaryDirectory() as tmp, patch.object(session, "_CHECKER_IMAGE_SHA256", expected):
        area = Path(tmp)
        with session._CheckerRoot(area) as held:
            path, = area.iterdir()
            marker = path / "candidate"
            marker.touch(mode=0o600)
            marker.write_bytes(b"X")
            with test.assertRaisesRegex(Refused, "pin"):
                session._CheckerSession(image + b"x", held)
            for turn in range(2):
                with session._CheckerSession(image, held) as client:
                    reply = client.request("check", b"")
                    test.assertEqual((reply["status"], reply["body"]), (65, b""))
                if turn == 0:
                    path.rename(area / "moved")
                    path.mkdir(mode=0o700)
            test.assertEqual(list(path.iterdir()), [])
            moved = area / "moved"
            with session._CheckerSession(image, held) as client:
                moved.chmod(0o755)
                with test.assertRaises(session.SessionClosed) as error:
                    client.request("check", b"")
                test.assertEqual(error.exception.rc, 103)
            moved.chmod(0o700)
            (moved / "candidate").rename(path / "candidate")
            (moved / "candidate").symlink_to(path / "candidate")
            with session._CheckerSession(image, held) as client:
                with test.assertRaises(session.SessionClosed) as error:
                    client.request("check", b"")
                test.assertEqual(error.exception.rc, 103)
            test.assertEqual(marker.read_bytes(), b"X")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        fixture = build(Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3]), Path(tmp))
    exercise(fixture, sys.argv[4])
    print("synthetic checker grant passed", sha256_bytes(fixture))
