"""Focused native laws for `hirsel check --watch` and `hirsel test --watch`."""

import json
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
import cli_dev_loop
from tools.compiler_cycle.cache import staged_hirsel

CLEAN_ENV = {"PATH": "/usr/bin:/bin", "LC_ALL": "C"}

SINGLE_MANIFEST = (
    'pkg_v1.Package(\n'
    '    name: "local/demo",\n'
    '    version: "1.0.0",\n'
    '    min_hirsel: "0.6.0",\n'
    '    charge: ChargeV1,\n'
    '    sources: [("main.hirsel", "main")],\n'
    '    dependencies: [],\n'
    '    program: Some(Program(module: Some("main"), grants: Some([]))),\n'
    ')\n'
)

SINGLE_MANIFEST_TWO_FILES = (
    'pkg_v1.Package(\n'
    '    name: "local/demo",\n'
    '    version: "1.0.0",\n'
    '    min_hirsel: "0.6.0",\n'
    '    charge: ChargeV1,\n'
    '    sources: [("main.hirsel", "main"), ("extra.hirsel", "extra")],\n'
    '    dependencies: [],\n'
    '    program: Some(Program(module: Some("main"), grants: Some([]))),\n'
    ')\n'
)

SINGLE_LOCK = (
    '// hirsel.lock: written by hirsel; do not edit.\n'
    'pkg_v1.Lock(\n'
    '    packages: [\n'
    '        ("local/demo@1", LockRow(\n'
    '            kind: Member(\n'
    '                version: "1.0.0",\n'
    '                dir: ".",\n'
    '            ),\n'
    '            edges: [],\n'
    '        )),\n'
    '    ],\n'
    ')\n'
)


def _run(exe, args, *, cwd, timeout=30):
    return subprocess.run(
        [str(exe), *args],
        cwd=str(cwd),
        env=CLEAN_ENV,
        capture_output=True,
        timeout=timeout,
    )


def _read_line_timeout(fd, buf, timeout=20.0):
    deadline = time.monotonic() + timeout
    while True:
        nl = buf.find(b"\n")
        if nl != -1:
            line = bytes(buf[:nl])
            del buf[: nl + 1]
            return line
        rem = deadline - time.monotonic()
        if rem <= 0:
            raise TimeoutError(f"timed out waiting for line; buffered={bytes(buf)!r}")
        ready, _, _ = select.select([fd], [], [], min(rem, 0.05))
        if ready:
            chunk = os.read(fd, 65536)
            if not chunk:
                raise EOFError(f"EOF before newline; buffered={bytes(buf)!r}")
            buf.extend(chunk)


def _assert_no_output(fd, buf, duration=0.35):
    deadline = time.monotonic() + duration
    while time.monotonic() < deadline:
        if buf:
            raise AssertionError(f"unexpected extra output: {bytes(buf)!r}")
        rem = deadline - time.monotonic()
        ready, _, _ = select.select([fd], [], [], min(rem, 0.05))
        if ready:
            chunk = os.read(fd, 65536)
            if chunk:
                buf.extend(chunk)
                raise AssertionError(f"unexpected extra output during quiet window: {bytes(buf)!r}")
            return


def _stop_and_expect_130(proc, sig=signal.SIGINT):
    proc.send_signal(sig)
    rc = proc.wait(timeout=10)
    assert rc == 130, f"expected exit 130 on signal {sig}, got {rc} (stderr={proc.stderr.read()!r})"


def test_disallowed_flags(exe):
    with tempfile.TemporaryDirectory(prefix="hirsel-watch-flags-") as td:
        d = Path(td)
        needle = "--watch requires a local check or test of the current sources"
        cases = [
            ["check", "--watch", "--show-settings"],
            ["test", "--watch", "--show-settings"],
            ["test", "--watch", "--remote", "http://127.0.0.1:1"],
            ["test", "--watch", "--since", "HEAD"],
            ["check", "--watch", "--against", "HEAD"],
            ["test", "--watch", "--tape", "tape.bin"],
        ]
        for args in cases:
            r = _run(exe, args, cwd=d)
            assert r.returncode == 2, (args, r.returncode, r.stderr)
            assert needle in r.stderr.decode("utf-8"), (args, r.stderr)

            rj = _run(exe, [*args, "--json"], cwd=d)
            assert rj.returncode == 2, (args, rj.returncode, rj.stdout, rj.stderr)
            env = json.loads(rj.stdout.decode("utf-8"))
            assert env["v"] == 2 and env["exit"] == 2 and env["exit_class"] == "invalid", env
            assert needle in env["error"]["message"], env


def test_check_watch_json_session_and_lexed_layout(exe):
    with tempfile.TemporaryDirectory(prefix="hirsel-watch-check-") as td:
        d = Path(td)
        (d / "hirsel.hcfg").write_text(SINGLE_MANIFEST, encoding="utf-8")
        (d / "hirsel.lock").write_text(SINGLE_LOCK, encoding="utf-8")
        main_src = d / "main.hirsel"
        main_src.write_text(
            "fn helper(x: i64) -> i64 {\n    x + 1\n}\n\npub fn main() -> Result[(), Exit] {\n    let _ = helper(41)\n    Ok(())\n}\n",
            encoding="utf-8",
        )

        proc = subprocess.Popen(
            [str(exe), "check", "--watch", "--json"],
            cwd=str(d),
            env=CLEAN_ENV,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            fd = proc.stdout.fileno()
            buf = bytearray()

            # 1. Initial check envelope.
            e1 = json.loads(_read_line_timeout(fd, buf).decode("utf-8"))
            assert e1["v"] == 2 and e1["command"] == "check" and e1["exit"] == 0, e1
            assert e1["result"]["accepted"] is True and e1["result"]["files"] == 1, e1
            assert e1["result"]["checked_definitions"] == 2, e1

            # 2. Trailing comment + trailing spaces preserving every token's line & column -> skipped!
            main_src.write_text(
                "fn helper(x: i64) -> i64 {   \n    x + 1 // trailing comment\n}\n\npub fn main() -> Result[(), Exit] {\n    let _ = helper(41)\n    Ok(())\n}\n",
                encoding="utf-8",
            )
            _assert_no_output(fd, buf, duration=0.35)

            # 3. Semantic error -> triggers rerun and emits refusal envelope.
            main_src.write_text(
                "fn helper(x: i64) -> i64 {\n    true\n}\n\npub fn main() -> Result[(), Exit] {\n    let _ = helper(41)\n    Ok(())\n}\n",
                encoding="utf-8",
            )
            e2 = json.loads(_read_line_timeout(fd, buf).decode("utf-8"))
            assert e2["v"] == 2 and e2["exit"] == 1 and e2["result"]["accepted"] is False, e2
            assert e2["error"]["code"] == "check_refused", e2

            # 4. Fix error -> warm check.Session recovers cleanly.
            main_src.write_text(
                "fn helper(x: i64) -> i64 {\n    x + 2\n}\n\npub fn main() -> Result[(), Exit] {\n    let _ = helper(40)\n    Ok(())\n}\n",
                encoding="utf-8",
            )
            e3 = json.loads(_read_line_timeout(fd, buf).decode("utf-8"))
            assert e3["v"] == 2 and e3["exit"] == 0 and e3["result"]["accepted"] is True, e3

            # 5. Add a new source file + manifest entry -> triggers rerun and sees 2 files.
            (d / "extra.hirsel").write_text("pub fn bonus() -> i64 {\n    7\n}\n", encoding="utf-8")
            (d / "hirsel.hcfg").write_text(SINGLE_MANIFEST_TWO_FILES, encoding="utf-8")
            e4 = json.loads(_read_line_timeout(fd, buf).decode("utf-8"))
            assert e4["v"] == 2 and e4["exit"] == 0 and e4["result"]["files"] == 2, e4
            assert e4["result"]["checked_definitions"] == 3, e4

            _stop_and_expect_130(proc, signal.SIGINT)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def test_workspace_check_watch_text(exe):
    with tempfile.TemporaryDirectory(prefix="hirsel-watch-ws-") as td:
        d = Path(td)
        cli_dev_loop.write(d, cli_dev_loop.workspace())
        lib_src = d / "lib" / "lib.hirsel"
        original = lib_src.read_text(encoding="utf-8")

        proc = subprocess.Popen(
            [str(exe), "check", "--watch"],
            cwd=str(d),
            env=CLEAN_ENV,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            fd = proc.stdout.fileno()
            buf = bytearray()
            lines1 = [_read_line_timeout(fd, buf).decode("utf-8") for _ in range(4)]
            assert lines1[0] == "== app" and "accepted:" in lines1[1], lines1
            assert lines1[2] == "== lib" and "accepted:" in lines1[3], lines1

            lib_src.write_text(original.replace("186u8", "187u8"), encoding="utf-8")
            lines2 = [_read_line_timeout(fd, buf).decode("utf-8") for _ in range(4)]
            assert lines2[0] == "== app" and "accepted:" in lines2[1], lines2
            assert lines2[2] == "== lib" and "accepted:" in lines2[3], lines2

            _stop_and_expect_130(proc, signal.SIGTERM)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def test_test_watch_json_rerun(exe):
    with tempfile.TemporaryDirectory(prefix="hirsel-watch-test-") as td:
        d = Path(td)
        cli_dev_loop.write(d, cli_dev_loop.workspace())
        laws = d / "app" / "tests" / "laws.hirsel"
        failing = laws.read_text(encoding="utf-8")

        proc = subprocess.Popen(
            [str(exe), "test", "app", "--watch", "--json"],
            cwd=str(d),
            env=CLEAN_ENV,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            fd = proc.stdout.fileno()
            buf = bytearray()

            # 1. Initial run has 1 pass + 1 fail -> exit 1.
            e1 = json.loads(_read_line_timeout(fd, buf).decode("utf-8"))
            assert e1["v"] == 2 and e1["command"] == "test" and e1["exit"] == 1, e1
            assert e1["result"]["passed"] is False, e1

            # 2. Trailing comment only -> skipped.
            laws.write_text(failing.replace("Ok(())", "Ok(()) // trailing"), encoding="utf-8")
            _assert_no_output(fd, buf, duration=0.35)

            # 3. Fix failing test -> reruns and passes!
            laws.write_text(failing.replace("== 0u8", "> 0u8"), encoding="utf-8")
            e2 = json.loads(_read_line_timeout(fd, buf).decode("utf-8"))
            assert e2["v"] == 2 and e2["command"] == "test" and e2["exit"] == 0, e2
            assert e2["result"]["passed"] is True, e2

            _stop_and_expect_130(proc, signal.SIGINT)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def test_test_watch_cancels_in_flight_run(exe):
    with tempfile.TemporaryDirectory(prefix="hirsel-watch-cancel-") as td:
        d = Path(td)
        cli_dev_loop.write(d, cli_dev_loop.workspace())
        laws = d / "app" / "tests" / "laws.hirsel"
        slow = (
            "@test\n"
            "fn slow_fail() -> Result[(), ()] {\n"
            "    let mut acc: u64 = 0\n"
            "    let mut i: u64 = 0\n"
            "    while i < 4000000000u64 {\n"
            "        acc = acc ^ i\n"
            "        i += 1\n"
            "    }\n"
            "    assert(acc == 123456789u64)\n"
            "    Ok(())\n"
            "}\n"
        )
        fast_pass = (
            "@test\n"
            "fn slow_fail() -> Result[(), ()] {\n"
            "    assert(1u64 == 1u64)\n"
            "    Ok(())\n"
            "}\n"
        )
        laws.write_text(slow, encoding="utf-8")

        proc = subprocess.Popen(
            [str(exe), "test", "app", "--watch", "--json"],
            cwd=str(d),
            env=CLEAN_ENV,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            fd = proc.stdout.fileno()
            buf = bytearray()
            # Give the first cycle ~250ms to start executing the slow test, then replace it.
            time.sleep(0.25)
            laws.write_text(fast_pass, encoding="utf-8")
            env = json.loads(_read_line_timeout(fd, buf, timeout=15.0).decode("utf-8"))
            assert env["v"] == 2 and env["command"] == "test" and env["exit"] == 0, env
            assert env["result"]["passed"] is True, env
            _stop_and_expect_130(proc, signal.SIGINT)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def main():
    staged = staged_hirsel()
    test_disallowed_flags(staged)
    test_check_watch_json_session_and_lexed_layout(staged)
    test_workspace_check_watch_text(staged)
    test_test_watch_json_rerun(staged)
    test_test_watch_cancels_in_flight_run(staged)
    print("watch_laws: OK (standalone staged native hirsel)")


if __name__ == "__main__":
    main()
