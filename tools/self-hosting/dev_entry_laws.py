"""Standalone native `<staged>/hirsel` serves a clean project and the checkout itself from one
staged launcher, while `dev_entry` stays fresh across its own outputs and refuses missing,
stale or changed staging. Usage: dev_entry_laws.py."""

from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]
import check_build_json_laws
import cli_args_differential
import cli_dev_loop
import config_export_cli_laws
import dev_entry
import package_store_cli_laws
from tools.compiler_cycle.errors import Refused

# A tuple of std.json readers matches in place under the frozen std@1, as under the projected std.json.
JSON_EQ = b"""
pub fn json_eq(a: std.json.Json, b: std.json.Json) -> bool {
    match (a, b) {
        (Null, Null) => true,
        (Str(x), Str(y)) => text.as_string(x) == text.as_string(y),
        _ => false,
    }
}
"""


def entry(cwd, env=None):
    binary = dev_entry.staged_binary()

    def invoke(*args, data=b""):
        r = subprocess.run([binary, *args], input=data, cwd=cwd, env=env, capture_output=True,
                           timeout=240)
        print(args, r.returncode, r.stdout[:160], r.stderr[:240], flush=True)
        return r.returncode, r.stdout, r.stderr
    return invoke


def refused_staging(staged: Path, words: str, *, check_executable: bool = False) -> None:
    try:
        image = dev_entry.launcher_image(staged)
        if check_executable:
            fd = dev_entry.verified_executable(staged, image)
            os.close(fd)
    except Refused as exc:
        assert words in str(exc), (words, str(exc))
    else:
        raise AssertionError(f"expected staging refusal containing {words!r}")


def isolated_objects(writes):
    common = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=ROOT,
                            check=True, capture_output=True).stdout.decode().strip()
    return {**os.environ, "GIT_OBJECT_DIRECTORY": str(writes), "GIT_ALTERNATE_OBJECT_DIRECTORIES": f"{common}/objects"}


@contextmanager
def changed(path, data):
    saved = path.read_bytes() if path.exists() else None
    try:
        if data is None:
            path.unlink()
        else:
            path.write_bytes(data)
        yield
    finally:
        if saved is None:
            path.unlink(missing_ok=True)
        else:
            path.write_bytes(saved)


STAMP_MARKER = b"HIRSEL-REL-TAG\x00\x01"
TARGET = "x86_64-unknown-linux-gnu"


def stamp_binary(raw: bytes, text: str) -> bytes:
    encoded = text.encode("utf-8")
    assert len(encoded) < 128
    assert raw.count(STAMP_MARKER) == 1
    at = raw.index(STAMP_MARKER) + len(STAMP_MARKER)
    assert raw[at:at + 128] == bytes(128)
    slot = encoded + bytes(128 - len(encoded))
    return raw[:at] + slot + raw[at + 128:]


def write_stamped(path: Path, raw: bytes, stamp: str = "") -> Path:
    data = stamp_binary(raw, stamp) if stamp else raw
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.chmod(0o600)
    path.write_bytes(data)
    path.chmod(0o500)
    return path


def run_elf(binary: Path, toolchain: Path, args: list[str], cwd: Path, data: bytes = b"") -> tuple[int, bytes, bytes]:
    fd = os.open(toolchain, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        if fd != 3:
            saved = os.dup(3) if _fd_open(3) else None
            os.dup2(fd, 3)
            os.close(fd)
            fd = 3
        else:
            saved = None
        os.set_inheritable(3, True)
        try:
            r = subprocess.run([binary, *args], input=data, cwd=cwd, env={}, pass_fds=(3,),
                               capture_output=True, timeout=120)
            return r.returncode, r.stdout, r.stderr
        finally:
            if saved is not None:
                os.dup2(saved, 3)
                os.close(saved)
                fd = -1
    finally:
        if fd >= 0:
            os.close(fd)


def _fd_open(fd: int) -> bool:
    try:
        os.fstat(fd)
        return True
    except OSError:
        return False


def registration_doc(runtimes: list[dict]) -> dict:
    targets = [
        ("x86_64-unknown-linux-gnu", "Linux", "X86_64"),
        ("aarch64-unknown-linux-gnu", "Linux", "Aarch64"),
        ("aarch64-apple-darwin", "Macos", "Aarch64"),
        ("aarch64-apple-ios", "Ios", "Aarch64"),
        ("aarch64-apple-ios-sim", "Ios", "Aarch64"),
        ("wasm32-unknown-unknown", "Freestanding", "Wasm32"),
    ]
    source_targets = [dict(triple=triple, os=os_, arch=arch,
                           layout="form-wasm32-v1" if arch == "Wasm32" else "form-le64-v1")
                      for triple, os_, arch in targets]
    return dict(version=12, platform={}, prepared={}, source_targets=source_targets,
                products={}, runtimes=runtimes, exec_helpers={}, links={})


def check_version_and_generation(staged: Path, invoke, project: Path) -> None:
    raw = (staged / "hirsel").read_bytes()
    toolchain = staged / "toolchain"
    status, out, err = invoke("--version")
    assert status == 0 and err == b"", (status, out, err)
    lines = out.decode().splitlines()
    assert len(lines) == 3 and lines[0] == "hirsel 0.0.0-dev" and lines[2] == "docs https://hirsel.ai", lines
    assert lines[1].startswith("compiler ") and len(lines[1].split()[1]) == 64, lines
    compiler_line = lines[1] + "\ndocs https://hirsel.ai\n"

    # Tampered or wrong-mode staged launcher binary must be refused by staging verification.
    staged_bin = staged / "hirsel"
    staged_bin.chmod(0o700)
    refused_staging(staged, "image is invalid", check_executable=True)
    staged_bin.chmod(0o600)
    with changed(staged_bin, raw[:-1] + bytes([raw[-1] ^ 1])):
        staged_bin.chmod(0o500)
        refused_staging(staged, "image changed", check_executable=True)
        staged_bin.chmod(0o600)
    staged_bin.chmod(0o500)
    assert invoke("--version") == (0, out, b"")

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        # Standalone stamps, bad stamp, literal "hirsel (deleted)", and anonymous memfd refusal.
        standalone = write_stamped(root / "solo/hirsel", raw, "1.2.3-rc+7")
        assert run_elf(standalone, toolchain, ["--version"], root) == (
            0, f"hirsel 1.2.3-rc+7\n{compiler_line}".encode(), b"")
        bad_solo = write_stamped(root / "bad-solo/hirsel", raw, "bad")
        assert run_elf(bad_solo, toolchain, ["--version"], root) == (
            2, b"", b"hirsel: invalid embedded Hirsel release version\n")
        named_deleted = write_stamped(root / "named/hirsel (deleted)", raw, "1.0.0")
        assert run_elf(named_deleted, toolchain, ["--version"], root) == (
            0, f"hirsel 1.0.0\n{compiler_line}".encode(), b"")
        anon = os.memfd_create("hirsel")
        try:
            view = memoryview(raw)
            while view:
                view = view[os.write(anon, view):]
            tfd = os.open(toolchain, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                r = subprocess.run(
                    [sys.executable, "-c",
                     "import os, sys; tc=int(sys.argv[1]); ex=os.dup(int(sys.argv[2])); "
                     "os.dup2(tc, 3) if tc != 3 else None; os.set_inheritable(3, True); "
                     "os.execve(ex, ['hirsel', '--version'], {})",
                     str(tfd), str(anon)],
                    cwd=root, pass_fds=(tfd, anon), capture_output=True, timeout=60)
                assert (r.returncode, r.stdout, r.stderr) == (
                    2, b"", b"hirsel: compiler was launched from an anonymous file with no install prefix\n"), r
            finally:
                os.close(tfd)
        finally:
            os.close(anon)

        # Installed prefix (bin/ and libexec/hirsel/), scrambled runtime ordering, stamps,
        # registration-before-stamp error order, and zero discovery on non-ShowVersion invocations.
        prefix = root / "prefix"
        scrambled = [
            dict(target=TARGET, observation="observed", record=False, embedded=False,
                 path=f"runtime/{TARGET}/{'05' * 32}/libhirsel_core_rt.a"),
            dict(target=TARGET, observation="none", record=True, embedded=False,
                 path=f"runtime/{TARGET}/{'03' * 32}/libhirsel_core_rt.a"),
            dict(target=TARGET, observation="none", record=False, embedded=False,
                 path=f"runtime/{TARGET}/{'01' * 32}/libhirsel_core_rt.a"),
            dict(target=TARGET, observation="prof", record=True, embedded=False,
                 path=f"runtime/{TARGET}/{'04' * 32}/libhirsel_core_rt.a"),
            dict(target="aarch64-apple-ios", observation="none", record=False, embedded=True,
                 path=f"runtime/aarch64-apple-ios/{'02' * 32}/libhirsel_core_rt.a"),
            dict(target="aarch64-unknown-linux-gnu", observation="none", record=False, embedded=False,
                 path=f"runtime/aarch64-unknown-linux-gnu/{'00' * 32}/libhirsel_core_rt.a"),
        ]
        expected_rows = (
            f"runtime aarch64-unknown-linux-gnu {'00' * 32}\n"
            f"runtime {TARGET} {'01' * 32}\n"
            f"embed runtime aarch64-apple-ios {'02' * 32}\n"
            f"recording runtime {TARGET} {'03' * 32}\n"
            f"profiling recording runtime {TARGET} {'04' * 32}\n"
            f"charge observation runtime {TARGET} {'05' * 32}\n"
        )
        prefix.mkdir()
        reg_path = prefix / "hirsel-core-toolchain.json"
        rec_path = prefix / "hirsel-build.json"
        reg_path.write_text(json.dumps(registration_doc(scrambled)))
        bin_exe = write_stamped(prefix / "bin/hirsel", raw)
        libexec_exe = write_stamped(prefix / "libexec/hirsel/hirsel", raw)
        for exe in (bin_exe, libexec_exe):
            assert run_elf(exe, toolchain, ["--version"], root) == (
                0, f"hirsel 0.0.0-dev\n{compiler_line}{expected_rows}".encode(), b"")
        write_stamped(bin_exe, raw, "1.2.3")
        assert run_elf(bin_exe, toolchain, ["--version"], root) == (
            2, b"", f"hirsel: {rec_path}: No such file or directory (os error 2)\n".encode())
        rec_path.write_text('{"version":"1.0.0"}')
        assert run_elf(bin_exe, toolchain, ["--version"], root) == (
            2, b"", f"hirsel: embedded Hirsel version 1.2.3 differs from {rec_path} version 1.0.0\n".encode())
        write_stamped(bin_exe, raw, "1.0.0")
        assert run_elf(bin_exe, toolchain, ["--version"], root) == (
            0, f"hirsel 1.0.0\n{compiler_line}{expected_rows}".encode(), b"")
        write_stamped(bin_exe, raw)
        rec_path.write_text('{"version":"v1.0.0"}')
        assert run_elf(bin_exe, toolchain, ["--version"], root) == (
            2, b"", f"hirsel: {rec_path} does not stamp a version MAJOR.MINOR.PATCH[-PRE][+BUILD]\n".encode())

        # Registration error before stamp error, and zero discovery on non-ShowVersion invocations.
        local_reg = bin_exe.parent / "hirsel-core-toolchain.json"
        local_reg.write_text('{"version":11}')
        write_stamped(bin_exe, raw, "bad")
        assert run_elf(bin_exe, toolchain, ["--version"], root) == (
            2, b"",
            f"hirsel: unsupported core toolchain registration version 11 in {local_reg}; "
            f"reinstall the toolchain in a fresh prefix\n".encode())
        local_reg.write_text(json.dumps(registration_doc(scrambled) | dict(source_targets=[])))
        assert run_elf(bin_exe, toolchain, ["--version"], root) == (
            2, b"", b"hirsel: installed source target table differs from the compiler\n")
        for args, want_rc, needle in (
            (["--version", "x"], 2, b"--version takes no arguments"),
            (["--json", "--version"], 2, b'"message":"--version takes no arguments"'),
            (["--version", "--json"], 2, b'"message":"--version takes no arguments"'),
            (["--help"], 0, b"Usage:"),
            (["help"], 0, b"Usage:"),
            (["version"], 1, b"installed source target table differs from the compiler"),
            (["version", "--json"], 1, b'"code":"integrity_failure"'),
            (["explain", "index"], 0, b"#"),
        ):
            st, o, e = run_elf(bin_exe, toolchain, args, root)
            assert st == want_rc and needle in (o + e), (args, st, o[:160], e[:160])

        # Managed generation admission, lease held through dispatch & inherited by child,
        # busy refusal, and stale/foreign/unowned refusals before dispatch.
        home = root / "home"
        home.mkdir(mode=0o700)
        state = home / ".install"
        state.mkdir(mode=0o700)
        tag = "v1.2.3"
        archive = "ab" * 32
        install_id = "12" * 16
        gen_dir = home / "toolchains" / tag / TARGET / archive
        gen_exe = write_stamped(gen_dir / "hirsel", raw, "1.2.3")
        (gen_dir / "hirsel-core-toolchain.json").write_text(json.dumps(registration_doc([scrambled[2]])))
        (gen_dir / "hirsel-build.json").write_text('{"version":"1.2.3"}')
        owner_path = state / "owner.json"
        hist_path = state / f"generation-{hashlib.sha256(tag.encode()).hexdigest()}.json"
        receipt_path = gen_dir / "install-receipt.json"
        lease_path = state / f"lease-{archive}"
        owner_doc = dict(v=2, install_id=install_id)
        hist_doc = dict(tag=tag, archive=archive, record="34" * 32, inventory="56" * 32, compiler_leases=True)
        receipt_doc = dict(v=1, product="hirsel", install_id=install_id, method="standalone",
                           installed_by="hirsel toolchain", version="1.2.3", target=TARGET,
                           archive_sha256=archive, prefix=str(home),
                           path=dict(policy="no-modify", status="skipped"))
        for p, doc in ((owner_path, owner_doc), (hist_path, hist_doc), (receipt_path, receipt_doc)):
            p.write_text(json.dumps(doc))
            p.chmod(0o600)
        lease_path.touch(mode=0o400)
        one_row = f"runtime {TARGET} {'01' * 32}\n"
        assert run_elf(gen_exe, toolchain, ["--version"], root) == (
            0, f"hirsel 1.2.3\n{compiler_line}{one_row}".encode(), b"")

        # Hold lease across real dispatched child (`run app` waiting on stdin), then release on exit.
        wait_proj = root / "wait-proj"
        cli_dev_loop.write(wait_proj, {
            "hirsel.hcfg": (
                b'pkg_v1.Package(\n    name: "local/waiter",\n    version: "1.0.0",\n    min_hirsel: "0.6.0",\n'
                b'    charge: ChargeV1,\n    sources: [("main.hirsel", "main")],\n    dependencies: [],\n'
                b'    program: Some(Program(module: Some("main"), grants: Some([Stdin, Stdout]))),\n)\n'
            ),
            "hirsel.lock": (
                b'// hirsel.lock: written by hirsel; do not edit.\npkg_v1.Lock(\n    packages: [\n'
                b'        ("local/waiter@1", LockRow(\n            kind: Member(\n'
                b'                version: "1.0.0",\n                dir: ".",\n            ),\n'
                b'            edges: [],\n        )),\n    ],\n)\n'
            ),
            "main.hirsel": (
                b'pub fn main(input: Stdin, out: Stdout) -> Result[(), Exit] waits {\n'
                b'    stdout.write(out, "ready\\n") ?=> |_| Exit(status: 74)\n'
                b'    let mut buf: Bytes = list.with_capacity(1)\n'
                b'    let _ = stdin.read(input, mut buf, Never)\n'
                b'    Ok(())\n}\n'
            ),
        })
        tfd = os.open(toolchain, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            proc = subprocess.Popen(
                [sys.executable, "-c",
                 "import os, sys; tc=int(sys.argv[1]); "
                 "os.dup2(tc, 3) if tc != 3 else None; os.set_inheritable(3, True); "
                 "os.execve(sys.argv[2], ['hirsel', 'run'], {})",
                 str(tfd), str(gen_exe)],
                cwd=wait_proj, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                pass_fds=(tfd,))
            line = proc.stdout.readline()
            assert line == b"ready\n", (line, proc.stderr.read(), proc.poll())
            with lease_path.open("rb") as probe:
                try:
                    fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    pass
                else:
                    raise AssertionError("generation lease was not held during dispatched child")
            out_b, err_b = proc.communicate(b"!", timeout=60)
            assert (proc.returncode, out_b, err_b) == (0, b"", b""), (proc.returncode, out_b, err_b)
            with lease_path.open("rb") as probe:
                fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                fcntl.flock(probe, fcntl.LOCK_UN)
        finally:
            os.close(tfd)

        # Busy collector lock refused before dispatch (both --version and help).
        with lease_path.open("rb") as collector:
            fcntl.flock(collector, fcntl.LOCK_EX)
            for args in (["--version"], ["help"]):
                assert run_elf(gen_exe, toolchain, args, root) == (
                    75, b"", b"hirsel: busy: generation is being collected\n")

        # Stale/foreign/invalid generation refusals before dispatch.
        wrong_arch = write_stamped(home / "toolchains" / tag / TARGET / ("cd" * 32) / "hirsel", raw, "1.2.3")
        assert run_elf(wrong_arch, toolchain, ["--version"], root) == (
            1, b"", b"hirsel: integrity_failure: physical compiler differs from generation history\n")
        bad_tag = write_stamped(home / "toolchains/v1.2.3-01" / TARGET / archive / "hirsel", raw, "1.2.3")
        assert run_elf(bad_tag, toolchain, ["--version"], root) == (
            2, b"", b"hirsel: invalid_input: invalid generation tag\n")
        receipt_path.write_text(json.dumps(receipt_doc | dict(install_id="78" * 16)))
        assert run_elf(gen_exe, toolchain, ["--version"], root) == (
            1, b"", b"hirsel: integrity_failure: installer receipt does not bind this installation, generation and host\n")
        receipt_path.write_text(json.dumps(receipt_doc))
        state.chmod(0o720)
        try:
            assert run_elf(gen_exe, toolchain, ["--version"], root) == (
                1, b"", b"hirsel: unowned_prefix: .install has an unexpected owner or is group/world writable\n")
        finally:
            state.chmod(0o700)
    print("hirsel --version: dev, installed order, stamps, malformed, zero-discovery and generation lease passed",
          flush=True)


def main():
    staged = dev_entry.staged_dir()
    first = dev_entry.stage()
    again = dev_entry.stage()
    assert again["hit"] and again["digest"] == first["digest"], (first, again)
    print("staged", first["digest"], "restaged from the authenticated cache", flush=True)

    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp) / "project"
        cli_dev_loop.write(project, cli_dev_loop.workspace())
        invoke = entry(project)
        check_version_and_generation(staged, invoke, project)
        assert invoke("explain", "index") == (0, (ROOT / "docs/index.md").read_bytes(), b"")
        status, out, err = invoke("check", "app")
        assert status == 0 and out.startswith(b"accepted: ") and err == b"", (status, out, err)
        lib = project / cli_dev_loop.LIB
        with changed(lib, lib.read_bytes() + JSON_EQ):
            status, out, err = invoke("check", "app")
            assert status == 0 and out.startswith(b"accepted: ") and err == b"", (status, out, err)
        with changed(lib, lib.read_bytes() + JSON_EQ.replace(b"(a, b)", b"(take a, b)")):
            status, out, err = invoke("check", "app")
            assert status == 1 and b"cannot move out of a scoped reader" in err, (status, out, err)
        assert invoke("build", "app", "-o", "program") == (0, b"", b"")
        assert (project / "program").stat().st_mode & 0o777 == 0o700
        assert subprocess.run([project / "program"], cwd=project, env={}).returncode == 41
        assert invoke("run", "app") == (41, b"", b"")
        listed = b"local/app@1/laws/fail_answer\nlocal/app@1/laws/pass_answer\n"
        assert invoke("test", "app", "--list") == (0, listed, b"")
        status, out, err = invoke("test", "app", "--list", "--json")
        assert status == 0 and err == b"", (status, out, err)
        listed_doc = json.loads(out)
        assert listed_doc["v"] == 2 and listed_doc["command"] == "test" and listed_doc["contract"] == "read"
        assert [row["definition"] for row in listed_doc["result"]["tests"]] == [
            "local/app@1/laws/fail_answer",
            "local/app@1/laws/pass_answer",
        ]
        status, out, err = invoke("test", "app")
        assert status == 1 and err == b"" and b"1 passed, 1 failed" in out, (status, out, err)
        status, out, err = invoke("test", "app", "--json")
        assert status == 1 and err == b"", (status, out, err)
        fail_doc = json.loads(out)
        assert fail_doc["v"] == 2 and fail_doc["exit"] == 1 and fail_doc["error"]["code"] == "test_failed"
        assert fail_doc["result"]["passed"] is False and fail_doc["result"]["summary"]["passed"] == 1
        assert fail_doc["result"]["summary"]["failed"] == 1 and len(fail_doc["diagnostics"]) == 1
        status, out, err = invoke("test", "app", "--exact", "local/app@1/laws/pass_answer", "--json")
        assert status == 0 and err == b"", (status, out, err)
        pass_doc = json.loads(out)
        assert pass_doc["v"] == 2 and pass_doc["exit"] == 0 and pass_doc["error"] is None
        assert pass_doc["result"]["passed"] is True and pass_doc["result"]["tests"][0]["source"] == "executed"
        status, out, err = invoke("test", "lib", "--json")
        assert status == 2 and err == b"", (status, out, err)
        empty_doc = json.loads(out)
        assert empty_doc["v"] == 2 and empty_doc["exit"] == 2 and empty_doc["error"]["code"] == "no_tests"
        # Multi-member workspace check works for bare and '.', while single-package commands refuse '.'.
        ws_bare = invoke("check")
        assert ws_bare[0] == 0 and b"== app\n" in ws_bare[1] and b"== lib\n" in ws_bare[1], ws_bare
        assert invoke("check", ".") == ws_bare
        for bad in (("build",), ("build", "."), ("test", "--list"), ("test", ".", "--list"), ("run", ".")):
            st, out, err = invoke(*bad)
            assert st == 1 and out == b"" and b"missing selected member" in err, (bad, st, out, err)
        for esc in (("check", ".."), ("build", "../app"), ("test", "/tmp", "--list"), ("check", "a/../app")):
            st, out, err = invoke(*esc)
            assert st == 1 and out == b"" and b"escapes the workspace" in err, (esc, st, out, err)
        st, out, err = invoke("test", "..", "--json")
        assert st == 1 and err == b"" and json.loads(out)["error"]["code"] == "invalid_input", (st, out, err)
        # Enclosing-workspace discovery (packages.md §3) and verified Published(Store) CLI laws.
        package_store_cli_laws.verify_enclosing_and_store(dev_entry.staged_binary(), entry, project, Path(tmp))

        # Empty workspace must refuse rather than returning zero-work success.
        empty_ws = Path(tmp) / "empty-ws"
        cli_dev_loop.write(empty_ws, {
            "hirsel.hcfg": b"pkg_v1.Workspace(members: [])\n",
            "hirsel.lock": b"// hirsel.lock: written by hirsel; do not edit.\npkg_v1.Lock(\n    packages: [\n    ],\n)\n",
        })
        empty_invoke = entry(empty_ws)
        for cmd in (("check",), ("check", "."), ("check", "--workspace")):
            st, out, err = empty_invoke(*cmd)
            assert st == 1 and out == b"" and b"missing selected member" in err, (cmd, st, out, err)

        # Standalone single-package workspace: bare and '.' check/build/run/test --list/test/--json.
        solo = Path(tmp) / "solo"
        cli_dev_loop.write(solo, {
            "hirsel.hcfg": (
                b'pkg_v1.Package(\n'
                b'    name: "local/solo",\n'
                b'    version: "1.0.0",\n'
                b'    min_hirsel: "0.6.0",\n'
                b'    charge: ChargeV1,\n'
                b'    sources: [("main.hirsel", "main")],\n'
                b'    dependencies: [],\n'
                b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [], runs: [])),\n'
                b'    program: Some(Program(module: Some("main"), grants: Some([]))),\n'
                b')\n'
            ),
            "hirsel.lock": (
                b'// hirsel.lock: written by hirsel; do not edit.\n'
                b'pkg_v1.Lock(\n'
                b'    packages: [\n'
                b'        ("local/solo@1", LockRow(\n'
                b'            kind: Member(\n'
                b'                version: "1.0.0",\n'
                b'                dir: ".",\n'
                b'            ),\n'
                b'            edges: [],\n'
                b'        )),\n'
                b'    ],\n'
                b')\n'
            ),
            "main.hirsel": b"pub fn answer() -> u8 { 41u8 }\npub fn main() -> Result[(), Exit] { Error(Exit(status: int.widen(answer()))) }\n",
            "tests/laws.hirsel": b"@test\nfn check_answer() -> Result[(), ()] {\n    assert(main.answer() == 41u8)\n    Ok(())\n}\n",
        })
        solo_invoke = entry(solo)
        solo_checked = solo_invoke("check")
        assert solo_checked[0] == 0 and solo_checked[1].startswith(b"accepted: ") and b"== " not in solo_checked[1], solo_checked
        assert solo_invoke("check", ".") == solo_checked
        assert solo_invoke("check", "./") == solo_checked
        assert solo_invoke("check", "--workspace") == solo_checked
        assert solo_invoke("build", "-o", "solo_bare") == (0, b"", b"")
        assert solo_invoke("build", ".", "-o", "solo_dot") == (0, b"", b"")
        assert (solo / "solo_bare").read_bytes() == (solo / "solo_dot").read_bytes()
        assert subprocess.run([solo / "solo_bare"], cwd=solo, env={}).returncode == 41
        assert solo_invoke("run") == (41, b"", b"")
        assert solo_invoke("run", ".") == (41, b"", b"")
        assert solo_invoke("test", "--list") == (0, b"local/solo@1/laws/check_answer\n", b"")
        assert solo_invoke("test", ".", "--list") == (0, b"local/solo@1/laws/check_answer\n", b"")
        st, out, err = solo_invoke("test", "--json")
        assert st == 0 and err == b"" and json.loads(out)["result"]["passed"] is True, (st, out, err)
        st, out, err = solo_invoke("test", ".", "--json")
        assert st == 0 and err == b"" and json.loads(out)["result"]["tests"][0]["definition"] == "local/solo@1/laws/check_answer"
        st, out, err = solo_invoke("build", ".", "-o", "../escape")
        assert st == 1 and out == b"" and b"cannot write" in err, (st, out, err)
        st, out, err = solo_invoke("check", "wrong")
        assert st == 1 and out == b"" and b"missing selected member" in err, (st, out, err)

        shell = staged / "toolchain/shell"
        saved = shell.read_bytes()
        shell.chmod(0o600)
        with changed(shell, saved + b"!"):
            assert invoke("run", "app") == (1, b"", b"hirsel: the launcher refused app\n")
        shell.chmod(0o400)
        assert invoke("run", "app") == (41, b"", b"")

        # Ordinary source, directory, stdin, foreign manifest and atomic refusal via standalone hirsel fmt.
        fmt_root = Path(tmp) / "fmt-project"
        fmt_root.mkdir()
        fmt = entry(fmt_root)
        sig_in = b"pub fn f(x:u64)->u64\r\n"
        sig_canon = b"pub fn f(x: u64) -> u64\n"
        assert fmt("fmt", "--stdin", "--signatures", data=sig_in) == (0, sig_canon, b"")
        assert fmt("fmt", "--stdin", "--check", "--signatures", data=sig_in) == (1, b"", b"")
        assert fmt("fmt", "--stdin", "--check", "--signatures", data=sig_canon) == (0, b"", b"")
        assert fmt("fmt", "--stdin", data=b"// ok\r\n\xff") == (
            1, b"", b"<stdin>:2:1-2: LANG-1: source is not UTF-8\n")
        bad_source = "// header\r\nfn bad() { \"  é→😀  \" # }\r\n".encode()
        bad_stdin = fmt("fmt", "--stdin", data=bad_source)
        assert bad_stdin[:2] == (1, b"") and b"<stdin>:2:22-23: LANG-1: " in bad_stdin[2], bad_stdin
        assert fmt("fmt", "--data", "--stdin", data=b"p.P(a:1)") == (0, b"p.P(\n    a: 1,\n)\n", b"")
        assert fmt("fmt", "--data", "--stdin", "--check", data=b"p.P(a:1)") == (1, b"", b"")
        assert fmt("fmt", "--data", "--stdin", "--check", data=b"p.P(\n    a: 1,\n)\n") == (0, b"", b"")
        for check_flag in ((), ("--check",)):
            assert fmt("fmt", "--data", *check_flag) == (
                2, b"", b"hirsel: data formatting requires files or --stdin\n")
            assert fmt("fmt", "--data", "--stdin", *check_flag, data=b"p.P(") == (
                1, b"", b"<stdin>:1:5: LANG-5: expected `)` to close `(`\n")
            deep_data = b"p.P(a: " + b"[" * 64 + b"1" + b"]" * 64 + b")\n"
            assert fmt("fmt", "--data", "--stdin", *check_flag, data=deep_data) == (
                2, b"", b"<stdin>:1:72-73: resource: parser nesting limit of 128 active productions reached at bytes 71..72\n")
        assert fmt("fmt", "--data", "--stdin", data="// header\r\np.P(a: \"  é→😀  \" # )\r\n".encode()) == (
            1, b"", b"<stdin>:2:18-19: LANG-1: invalid source character\n")

        hcfg_a = fmt_root / "a.hcfg"
        hcfg_bad = fmt_root / "bad.hcfg"
        hcfg_b = fmt_root / "b.hcfg"
        hcfg_a_raw, hcfg_bad_raw, hcfg_b_raw = b"p.P(a:1)", b"p.P(", b"p.P(b:2)"
        hcfg_a.write_bytes(hcfg_a_raw)
        hcfg_bad.write_bytes(hcfg_bad_raw)
        hcfg_b.write_bytes(hcfg_b_raw)
        for check_flag in ((), ("--check",)):
            assert fmt("fmt", "--data", *check_flag) == (
                2, b"", b"hirsel: data formatting requires files or --stdin\n")
        assert fmt("fmt", "--data", "a.hcfg/x") == (
            2, b"", b"hirsel: a.hcfg/x: Not a directory (os error 20)\n")
        assert fmt("fmt", "--stdin", "--data", "a.hcfg/x") == (
            2, b"", b"hirsel: fmt --stdin takes no paths\n")
        for perm in (("a.hcfg", "bad.hcfg", "b.hcfg"), ("b.hcfg", "bad.hcfg", "a.hcfg")):
            for check_flag in ((), ("--check",)):
                assert fmt("fmt", *check_flag, *perm) == (
                    1, b"a.hcfg\nb.hcfg\n", b"bad.hcfg:1:5: LANG-5: expected `)` to close `(`\n")
                assert hcfg_a.read_bytes() == hcfg_a_raw
                assert hcfg_bad.read_bytes() == hcfg_bad_raw
                assert hcfg_b.read_bytes() == hcfg_b_raw
        hcfg_bad.unlink()
        assert fmt("fmt", "--check", "a.hcfg", "b.hcfg") == (1, b"a.hcfg\nb.hcfg\n", b"")
        assert fmt("fmt", "a.hcfg", "b.hcfg") == (0, b"a.hcfg\nb.hcfg\n", b"")
        assert hcfg_a.read_bytes() == b"p.P(\n    a: 1,\n)\n"
        assert hcfg_b.read_bytes() == b"p.P(\n    b: 2,\n)\n"
        hcfg_a.unlink()
        hcfg_b.unlink()

        good = fmt_root / "a.hirsel"
        good_raw = b"fn a(){1}"
        good.write_bytes(good_raw)
        bad = fmt_root / "bad.hirsel"
        bad.write_bytes(bad_source)
        atomic = fmt("fmt", ".")
        assert atomic[0] == 1 and atomic[1] == b"./a.hirsel\n", atomic
        assert b"./bad.hirsel:2:22-23: LANG-1: " in atomic[2], atomic
        assert good.read_bytes() == good_raw and bad.read_bytes() == bad_source
        bad.unlink()

        assert fmt("fmt", "--check", "a.hirsel") == (1, b"a.hirsel\n", b"")
        assert good.read_bytes() == good_raw
        assert fmt("fmt", "a.hirsel") == (0, b"a.hirsel\n", b"")
        assert good.read_bytes() == b"fn a() {\n    1\n}\n"
        assert fmt("fmt", "--check", ".") == (0, b"", b"")

        (fmt_root / "tree/nested").mkdir(parents=True)
        (fmt_root / "tree/.git").mkdir(parents=True)
        (fmt_root / "tree/.git/ignored.hirsel").write_bytes(b"fn broken(")
        file_b = fmt_root / "b.hirsel"
        walked_c = fmt_root / "tree/nested/c.hirsel"
        skipped = fmt_root / "tree/nested/c.txt"
        for p in (file_b, walked_c, skipped):
            p.write_bytes(b"fn b(){2}")
        assert fmt("fmt", "--check", "b.hirsel", "tree") == (1, b"b.hirsel\ntree/nested/c.hirsel\n", b"")
        assert fmt("fmt", "b.hirsel", "tree") == (0, b"b.hirsel\ntree/nested/c.hirsel\n", b"")
        assert file_b.read_bytes() == b"fn b() {\n    2\n}\n"
        assert walked_c.read_bytes() == b"fn b() {\n    2\n}\n"
        assert skipped.read_bytes() == b"fn b(){2}"

        missing = fmt("fmt", "missing.hirsel")
        assert missing[0] == 2 and b"missing.hirsel: No such file or directory" in missing[2], missing
        missing_check = fmt("fmt", "--check", "missing.hirsel")
        assert missing_check[0] == 2 and b"missing.hirsel: No such file or directory" in missing_check[2], missing_check

        outside_src = Path(tmp) / "outside.hirsel"
        outside_cfg = Path(tmp) / "outside.hcfg"
        outside_dir = Path(tmp) / "outside-dir"
        outside_dir.mkdir()
        outside_dir_src = outside_dir / "a.hirsel"
        outside_src.write_bytes(b"fn out(){1}")
        outside_cfg.write_bytes(b"p.P(a:1)")
        outside_dir_src.write_bytes(b"fn out(){1}")
        os.symlink(str(outside_src), fmt_root / "link.hirsel")
        os.symlink(str(outside_cfg), fmt_root / "link.hcfg")
        os.symlink(str(outside_dir), fmt_root / "dirlink")
        walk_link = fmt_root / "walk_link"
        walk_link.mkdir()
        (walk_link / "keep.hirsel").write_bytes(b"fn k(){1}")
        os.symlink(str(outside_src), walk_link / "esc.hirsel")
        sym_pkg = fmt_root / "sympkg"
        sym_pkg.mkdir()
        os.symlink(str(outside_cfg), sym_pkg / "hirsel.hcfg")
        (sym_pkg / "m.hirsel").write_bytes(b"fn m(){1}")
        for argv in (
            ("fmt", "../outside.hirsel"),
            ("fmt", "--data", "../outside.hcfg"),
            ("fmt", "tree/../b.hirsel"),
            ("fmt", str(outside_src)),
            ("fmt", "--data", str(outside_cfg)),
            ("fmt", "link.hirsel"),
            ("fmt", "--data", "link.hcfg"),
            ("fmt", "dirlink"),
            ("fmt", "dirlink/a.hirsel"),
            ("fmt", "walk_link"),
            ("fmt", "sympkg/m.hirsel"),
        ):
            res = fmt(*argv)
            assert res == (70, b"", b"hirsel: fmt is not served by the Hirsel command line yet\n"), (argv, res)
        assert outside_src.read_bytes() == b"fn out(){1}"
        assert outside_cfg.read_bytes() == b"p.P(a:1)"
        assert outside_dir_src.read_bytes() == b"fn out(){1}"
        assert (walk_link / "keep.hirsel").read_bytes() == b"fn k(){1}"
        assert (sym_pkg / "m.hirsel").read_bytes() == b"fn m(){1}"

        cycle = fmt_root / "cycle"
        cycle.mkdir()
        (cycle / "ok.hirsel").write_bytes(b"fn c(){1}")
        os.symlink("..", cycle / "up")
        assert fmt("fmt", "cycle") == (0, b"cycle/ok.hirsel\n", b"")
        assert (cycle / "ok.hirsel").read_bytes() == b"fn c() {\n    1\n}\n"
        assert outside_src.read_bytes() == b"fn out(){1}"

        bad_pkg = fmt_root / "badpkg"
        bad_pkg.mkdir()
        (bad_pkg / "hirsel.hcfg").write_bytes(b"pkg_v1.Package(")
        (bad_pkg / "m.hirsel").write_bytes(b"fn m(){1}")
        assert fmt("fmt", "badpkg") == (2, b"", b"hirsel: badpkg/hirsel.hcfg: invalid package manifest\n")
        assert (bad_pkg / "m.hirsel").read_bytes() == b"fn m(){1}"

        if os.geteuid() != 0:
            ro_file = fmt_root / "ro.hirsel"
            ro_file.write_bytes(b"fn r(){1}")
            locked_dir = fmt_root / "locked"
            locked_dir.mkdir()
            (locked_dir / "x.hirsel").write_bytes(b"fn x(){1}")
            os.chmod(ro_file, 0o444)
            os.chmod(locked_dir, 0o000)
            try:
                ro_res = fmt("fmt", "ro.hirsel")
                assert ro_res == (2, b"", b"hirsel: ro.hirsel: Permission denied (os error 13)\n"), ro_res
                assert ro_file.read_bytes() == b"fn r(){1}"
                ld_res = fmt("fmt", "locked")
                assert ld_res == (2, b"", b"hirsel: locked: Permission denied (os error 13)\n"), ld_res
            finally:
                os.chmod(ro_file, 0o644)
                os.chmod(locked_dir, 0o755)

        ffi = fmt_root / "ffi"
        ffi.mkdir()
        (ffi / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n    name: "fixture.test/ffi",\n    version: "1.0.0",\n    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n    sources: [("api.hirsel", "api"), ("native.hirsel", "native")],\n'
            '    dependencies: [],\n    foreign: Some([("native", Native(symbols: "aa_", archives: []))]),\n)\n')
        (ffi / "api.hirsel").write_text(
            "pub opaque type Api {}\n\npub fn ping(f: Foreign[Api]) -> u64 {\n    native.ping(f)\n}\n")
        (ffi / "native.hirsel").write_text(
            "/// Opens the codec for `channels` channels.\npub fn open(f:Foreign[api.Api],channels:i32)->i32\n\n"
            "// Raw calls follow.\npub fn ping( f: Foreign[api.Api] ) -> u64\n\n"
            "/// Closes the codec.\n/// A second doc line.\npub fn close(f: Foreign[api.Api],handle:i32)\n")
        ffi_canon = (
            "/// Opens the codec for `channels` channels.\npub fn open(f: Foreign[api.Api], channels: i32) -> i32\n\n"
            "// Raw calls follow.\npub fn ping(f: Foreign[api.Api]) -> u64\n\n"
            "/// Closes the codec.\n/// A second doc line.\npub fn close(f: Foreign[api.Api], handle: i32)\n")
        assert fmt("fmt", "--check", "ffi") == (1, b"ffi/native.hirsel\n", b"")
        assert fmt("fmt", "ffi") == (0, b"ffi/native.hirsel\n", b"")
        assert (ffi / "native.hirsel").read_text() == ffi_canon
        assert fmt("fmt", "--check", "ffi") == (0, b"", b"")

        # Real checkout package files (regular + foreign modules + HCFG) via standalone hirsel.
        root_cli = entry(ROOT)
        assert root_cli("fmt", "--check", "core/programs/ffi_laws") == (0, b"", b"")
        assert root_cli("fmt", "--check", "compiler/hirsel-format/hirsel.hcfg") == (0, b"", b"")

    writes = Path(tempfile.mkdtemp())
    iso = isolated_objects(writes)
    checkout = entry(ROOT / "compiler", iso)
    output = ROOT / "compiler" / f".dev-entry-output-{first['digest'][:12]}"
    try:
        accepted = checkout("check", "hirsel-read-source")
        assert accepted[0] == 0 and accepted[1].startswith(b"accepted: "), accepted
        assert checkout("build", "hirsel-read-source", "-o", output.name) == (0, b"", b"")
        built = output.read_bytes()
        assert checkout("check", "hirsel-read-source") == accepted
        assert checkout("build", "hirsel-read-source", "-o", output.name) == (0, b"", b"")
        assert output.read_bytes() == built and output.stat().st_mode & 0o777 == 0o700
        assert checkout("check", "hirsel-read-source") == accepted
    finally:
        output.unlink(missing_ok=True)
    assert not any(writes.rglob("*")), sorted(writes.rglob("*"))

    # Real standalone checkout packages: tools/sdk-wire (check), tools/compiler_cycle/hirsel-build-cache (check),
    # compiler/hirsel-pin-source (check + build + run), compiler/hirsel-size-class (check + test --list + test --json).
    sdk_wire = entry(ROOT / "tools/sdk-wire", iso)
    sdk_checked = sdk_wire("check")
    assert sdk_checked[0] == 0 and sdk_checked[1].startswith(b"accepted: ") and b"== " not in sdk_checked[1], sdk_checked
    assert sdk_wire("check", ".") == sdk_checked
    assert sdk_wire("check", "./") == sdk_checked
    assert sdk_wire("check", "--workspace") == sdk_checked
    st, out, err = sdk_wire("check", "other")
    assert st == 1 and out == b"" and b"missing selected member" in err, (st, out, err)

    build_cache = entry(ROOT / "tools/compiler_cycle/hirsel-build-cache", iso)
    bc_checked = build_cache("check")
    assert bc_checked[0] == 0 and bc_checked[1].startswith(b"accepted: ") and b"== " not in bc_checked[1], bc_checked
    assert build_cache("check", ".") == bc_checked

    # Packages sitting inside compiler/ but excluded from compiler/hirsel.hcfg MUST refuse per packages.md §3,
    # while standalone copies outside any enclosing workspace (as staged by Buck2) check/build/run/test cleanly.
    for excluded in (ROOT / "compiler/hirsel-pin-source", ROOT / "compiler/hirsel-size-class"):
        st, out, err = entry(excluded, iso)("check")
        assert st == 1 and out == b"" and b"does not list it as a member" in err, (excluded, st, out, err)
    with tempfile.TemporaryDirectory() as solo_tmp:
        pin_copy = Path(solo_tmp) / "hirsel-pin-source"
        shutil.copytree(ROOT / "compiler/hirsel-pin-source", pin_copy)
        pin_source = entry(pin_copy, iso)
        pin_checked = pin_source("check")
        assert pin_checked[0] == 0 and pin_checked[1].startswith(b"accepted: "), pin_checked
        assert pin_source("check", ".") == pin_checked
        pin_out = pin_copy / f".dev-entry-pin-{first['digest'][:12]}"
        assert pin_source("build", "-o", pin_out.name) == (0, b"", b"")
        first_pin = pin_out.read_bytes()
        assert pin_source("build", ".", "-o", pin_out.name) == (0, b"", b"")
        assert pin_out.read_bytes() == first_pin and pin_out.stat().st_mode & 0o777 == 0o700
        ran = subprocess.run([pin_out, "5"], input=b"hello", capture_output=True, env={}, timeout=60)
        want_pin = hashlib.sha256(struct.pack("<Q", 16) + b"hirsel.worker.v1" + struct.pack("<Q", 5) + b"hello").digest()
        assert ran.returncode == 0 and ran.stderr == b"" and ran.stdout == want_pin, ran

        sc_copy = Path(solo_tmp) / "hirsel-size-class"
        shutil.copytree(ROOT / "compiler/hirsel-size-class", sc_copy)
        size_class = entry(sc_copy, iso)
        sc_checked = size_class("check")
        assert sc_checked[0] == 0 and sc_checked[1].startswith(b"accepted: "), sc_checked
        assert size_class("check", ".") == sc_checked
        listed_bare = size_class("test", "--list")
        assert listed_bare[0] == 0 and listed_bare[2] == b"", listed_bare
        expected_tests = [line for line in listed_bare[1].decode().splitlines() if line]
        assert len(expected_tests) == 2, listed_bare
        assert size_class("test", ".", "--list") == listed_bare
        st, out, err = size_class("test", "--json")
        assert st == 0 and err == b"", (st, out[:200], err[:200])
        sc_doc = json.loads(out)
        assert sc_doc["result"]["passed"] is True
        assert [row["definition"] for row in sc_doc["result"]["tests"]] == expected_tests
        assert all(row["source"] == "executed" and row["passed"] is True for row in sc_doc["result"]["tests"])
        st, out, err = size_class("test", ".", "--exact", expected_tests[0], "--json")
        assert st == 0 and err == b"" and json.loads(out)["result"]["tests"][0]["definition"] == expected_tests[0]

    # Working package edits outside launcher inputs must run/fail and restore/pass without restaging.
    hosts = entry(ROOT / "core/hosts", iso)
    split_laws = ROOT / "core/hosts/split_bytes/laws.hirsel"
    split_saved = split_laws.read_bytes()
    needle = b"assert(resolve_payer(slot_a, 0) == Some(1001))"
    assert needle in split_saved
    split_exact = "local/split_bytes_host@1/split_bytes_host/charges_stay_independent_across_payers_and_free_orders"
    with changed(split_laws, split_saved.replace(needle, needle.replace(b"1001", b"1002"), 1)):
        st, out, err = hosts("test", "split_bytes", "--exact", split_exact)
        assert st == 1 and err == b"" and split_exact.encode() in out and b"1 failed" in out, (st, out[:200], err[:200])
    st, out, err = hosts("test", "split_bytes", "--exact", split_exact)
    assert st == 0 and err == b"" and (b"pass executed " + split_exact.encode()) in out, (st, out[:200], err[:200])

    # Staged LSP rule_links.hirsel is bound to the verified catalogue; missing, altered or symlinked is refused before parse.
    lsp_listed = checkout("test", "hirsel-lsp", "--list", "--json")
    assert lsp_listed[0] in (0, 1) and lsp_listed[2] == b"" and b"rule_links.hirsel" not in lsp_listed[1], lsp_listed
    assert json.loads(lsp_listed[1])["command"] == "test", lsp_listed
    rule_links = ROOT / "compiler/hirsel-lsp/rule_links.hirsel"
    rule_links_saved = rule_links.read_bytes()
    try:
        rule_links.unlink()
        refused_staging(staged, "rule links unit is missing or changed")
        rule_links.write_bytes(rule_links_saved.replace(b"pub fn rule_links()", b"pub fn rule_links(broken!)", 1))
        refused_staging(staged, "rule links unit is missing or changed")
        rule_links.unlink()
        with tempfile.TemporaryDirectory() as link_tmp:
            target = Path(link_tmp) / "rule_links.hirsel"
            target.write_bytes(rule_links_saved)
            rule_links.symlink_to(target)
            refused_staging(staged, "rule links unit is missing or changed")
            rule_links.unlink()
    finally:
        if rule_links.exists() or rule_links.is_symlink():
            rule_links.unlink()
        rule_links.write_bytes(rule_links_saved)
        rule_links.chmod(0o444)
    assert checkout("test", "hirsel-lsp", "--list", "--json") == lsp_listed
    assert checkout("explain", "index") == (0, (ROOT / "docs/index.md").read_bytes(), b"")
    check_build_json_laws.verify_all("hirsel-cli-args", require_repo_wasm_laws=True)

    # End-to-end lock inspect --stdin [--json] and config export FILE --json laws directly through standalone hirsel.
    cli_args_differential.check_lock_inspect_contracts(str(staged / "hirsel"), base_env=iso)
    config_export_cli_laws.verify_all(str(staged / "hirsel"), base_env=iso)

    for path, data in ((ROOT / "compiler/hirsel-cli-args/dev_entry_probe.hirsel", b"fn probe() {}\n"),
                       (ROOT / "core/core/string.hirsel", (ROOT / "core/core/string.hirsel").read_bytes() + b"\n"),
                       (ROOT / "core/std/sha256.hirsel", (ROOT / "core/std/sha256.hirsel").read_bytes() + b"\n"),
                       (ROOT / "core/front/cases/body/never-values.hirsel",
                        (ROOT / "core/front/cases/body/never-values.hirsel").read_bytes() + b"\n"),
                       (ROOT / "docs/spec/language.md", (ROOT / "docs/spec/language.md").read_bytes() + b"\n"),
                       (ROOT / "docs/COOKBOOK.md", None),
                       (ROOT / "crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg",
                        (ROOT / "crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg").read_bytes() + b"\n")):
        with changed(path, data):
            refused_staging(staged, "stale")
        assert checkout("check", "hirsel-read-source") == accepted

    record = staged / "record.json"
    saved = record.read_bytes()
    record.chmod(0o600)
    with changed(record, json.dumps(dict(json.loads(saved), digest="0" * 64)).encode()):
        refused_staging(staged, "not in the authenticated cache")
    record.chmod(0o400)

    aside = staged.with_name(staged.name + ".aside")
    staged.rename(aside)
    try:
        refused_staging(staged, "no staged development launcher")
    finally:
        aside.rename(staged)
    assert checkout("check", "hirsel-read-source") == accepted
    assert not any(writes.rglob("*")), sorted(writes.rglob("*"))
    writes.rmdir()
    print("standalone native hirsel served a clean project and the checkout with its own outputs and no object writes; "
          "cache reuse, source addition, change and removal, missing staging, changed toolchain and record refused")


if __name__ == "__main__":
    main()
