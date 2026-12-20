"""Live subprocess & OS E2E custody checks for `check`, `build`, `test`, and LSP.

Pure CLI flag parsing, `--json` position parity, compiler arm flag validation, Direct recipe
framing/tamper checks, fail-closed `--remote` JSON v2 envelopes, LANG-11/Unicode diagnostic
rendering, and test fixture/capability policy refusals now run in parallel native `@test` in:
  - `compiler/hirsel-cli-args/check_build_cli_laws.hirsel`
  - `compiler/hirsel-compiler/tests/check_build_policy_laws.hirsel`

This module retains only the irreducible live-binary E2E checks (real compiler workspace,
executable ELF output & no-partial-write guarantees, OS `openat2` read-only/symlink/magic-link
fixture custody, parallel `-j 8` / `--test-timeout` SIGKILL scheduling, `issued_admission`,
and `lsp_dev_laws.verify_lsp`) called by `dev_entry_laws.py` and `compiler_laws.py`.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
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
from tools.compiler_cycle.cache import ensure_staged_hirsel, staged_hirsel
import lsp_dev_laws

_ACTIVE_HIRSEL: Path | None = None

ENVELOPE_KEYS = frozenset((
    "v", "command", "contract", "exit", "exit_class", "outcome", "result", "diagnostics", "error", "next",
))
FORBIDDEN_RESULT_KEYS = frozenset(("diagnostics", "incomplete", "resources", "stopped", "warnings"))
VALID_DIAG_KINDS = frozenset(("refusal", "gap", "resource", "runtime", "authority", "input", "transport", "internal"))
VALID_CODES = frozenset(("check_refused", "build_refused", "invalid_input", "internal"))

PACKAGE_MANIFEST = (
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

PACKAGE_LOCK = (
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


def _hirsel_path(hirsel: Path | None = None) -> Path:
    if hirsel is not None:
        return Path(hirsel).resolve()
    if _ACTIVE_HIRSEL is not None:
        return _ACTIVE_HIRSEL
    return staged_hirsel()


def _run(args, cwd, env=None):
    r = subprocess.run([str(_hirsel_path()), *args], cwd=cwd, stdin=subprocess.DEVNULL,
                       capture_output=True, text=True, timeout=240, env=env)
    return r.returncode, r.stdout, r.stderr


def assert_envelope(doc, *, command, contract, exit_code):
    assert isinstance(doc, dict) and set(doc.keys()) == ENVELOPE_KEYS, doc
    assert doc["v"] == 2 and doc["command"] == command and doc["contract"] == contract, doc
    assert doc["exit"] == exit_code, doc
    assert isinstance(doc["outcome"], dict) and set(doc["outcome"].keys()) == {"kind", "effect"}, doc["outcome"]
    assert isinstance(doc["diagnostics"], list) and isinstance(doc["next"], list), doc
    if isinstance(doc["result"], dict):
        assert not (FORBIDDEN_RESULT_KEYS & set(doc["result"].keys())), doc["result"]
    if exit_code == 0:
        assert doc["exit_class"] == "ok" and doc["error"] is None, doc
        assert all(d.get("severity") != "error" for d in doc["diagnostics"]), doc["diagnostics"]
    else:
        assert doc["exit_class"] != "ok" and isinstance(doc["error"], dict), doc
        err = doc["error"]
        codes = VALID_CODES | ({"no_tests", "test_failed", "timed_out"} if command == "test" else set())
        kinds = VALID_DIAG_KINDS | ({"compiler"} if command == "test" else set())
        assert err["code"] in codes and err["exit_class"] == doc["exit_class"], err
        assert isinstance(err["message"], str) and err["message"], err
        assert err["retry"] in ("none", {"kind": "none"}), err
        assert any(d.get("severity") == "error" for d in doc["diagnostics"]), doc["diagnostics"]
        for d in doc["diagnostics"]:
            assert d["kind"] in kinds and d["code"] in codes, d


def _write_pkg(directory: Path, source: str) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "hirsel.hcfg").write_text(PACKAGE_MANIFEST)
    (directory / "hirsel.lock").write_text(PACKAGE_LOCK)
    (directory / "main.hirsel").write_text(source)


def verify_compiler_workspace(member: str = "hirsel-source") -> None:
    compiler = ROOT / "compiler"
    for args in (["check", member, "--json"], ["--json", "check", member]):
        rc, out, err = _run(args, compiler)
        assert rc == 0 and err == "", (args, rc, out[:300], err[:300])
        doc = json.loads(out)
        assert_envelope(doc, command="check", contract="read", exit_code=0)
        res = doc["result"]
        assert res["accepted"] is True and res["files"] > 0 and res["checked_definitions"] > 0, res
        if member == "hirsel-cli-args":
            assert res["files"] >= 133 and res["checked_definitions"] >= 4500, res
        assert len(res["root"]) == 64 and res["source_bytes"] > 0 and res["native"] is None, res

    for args, cmd, contract in ((["check", "--json"], "check", "read"), (["--json", "build", "."], "build", "execute")):
        rc, out, err = _run(args, compiler)
        assert rc == 2 and err == "", (args, rc, out[:300], err[:300])
        doc = json.loads(out)
        assert_envelope(doc, command=cmd, contract=contract, exit_code=2)
        assert doc["result"]["manifest"] == "./hirsel.hcfg" and member in doc["result"]["members"], doc["result"]

    rc, out, err = _run(["check", "--workspace", "--json"], compiler)
    assert rc == 2 and err == "", (rc, out[:300], err[:300])
    doc = json.loads(out)
    assert_envelope(doc, command="check", contract="read", exit_code=2)
    assert doc["error"]["message"] == "--workspace accepts --json only with test", doc["error"]


def verify_request_store_and_workspace() -> None:
    with tempfile.TemporaryDirectory(prefix="workspace-build-") as tmp:
        root = Path(tmp)
        ws = root / "ws"
        files = dict(cli_dev_loop.FILES)
        lib = files["lib/hirsel.hcfg"]
        files["lib/hirsel.hcfg"] = lib.replace(
            b"dependencies: [],", b'dependencies: [], program: Some(Program(module: Some("math"), grants: Some([]))),'
        )
        files[cli_dev_loop.LIB] += b"pub fn main() -> Result[(), Exit] { Ok(()) }\n"
        cli_dev_loop.write(ws, files)

        def packs(store):
            return {p: p.stat().st_mtime_ns for p in (root / store).glob("packs/g0/*.hpack")}

        solo = root / "solo"
        _write_pkg(solo, "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        for command in ("check", "build"):
            rc, out, err = _run([command, "--store", "shared", "--json"], solo)
            assert rc == 0 and not err and json.loads(out)["exit"] == 0, (rc, out, err)
            assert packs("solo/shared")
        single = (solo / "program").read_bytes()
        (solo / "hirsel.hcfg").write_text(
            "pkg_v1.Workspace(members: [], root_package: Some(" + PACKAGE_MANIFEST.removeprefix("pkg_v1.") + "))\n"
        )
        rc, out, err = _run(["build", "--workspace"], solo)
        assert (rc, out, err) == (0, "== .\n", "") and (solo / "program").read_bytes() == single, (rc, out, err)

        check = ["check", "--workspace", "ws", "--store", "checks"]
        rc, out, err = _run(check, root)
        assert rc == 0 and not err and out.startswith("== lib\n") and "\n== app\n" in out, (rc, out, err)
        cold = packs("checks")
        assert cold and _run(check, root) == (rc, out, err) and packs("checks") == cold
        damaged = next(iter(cold))
        original = damaged.read_bytes()
        damaged.write_bytes(b"damaged")
        assert _run(check, root) == (rc, out, err) and damaged.read_bytes() == original

        rc, out, err = _run(["build", "--workspace", "ws", "--store", "objects"], root)
        assert (rc, out, err) == (0, "== lib\n== app\n", ""), (rc, out, err)
        assert len(packs("objects")) > len(cold)
        for member, code in (("lib", 0), ("app", 41)):
            exe = ws / member / "program"
            assert subprocess.run([exe], cwd=ws, env={}).returncode == code
            rc, out, err = _run(["build", member, "-o", "single"], ws)
            assert rc == 0 and exe.read_bytes() == (ws / "single").read_bytes(), (rc, out, err)
            exe.unlink()

        (ws / "lib/hirsel.hcfg").write_bytes(lib)
        rc, out, err = _run(["build", "--workspace"], ws)
        assert (rc, out) == (1, "== lib\n== app\n") and err.endswith(
            "hirsel: members that failed: lib (exit 1)\n"
        ), (rc, out, err)
        assert not (ws / "lib/program").exists() and (ws / "app/program").is_file()
        rc, out, err = _run(["build", "--workspace", "-o", "single", "ws"], root)
        assert rc == 2 and "--workspace" in err and not (root / "single").exists(), (rc, out, err)
        rc, out, err = _run(["build", "--workspace"], ws / "app")
        assert rc == 1 and "--workspace requires a workspace manifest" in err, (rc, out, err)
        rc, out, err = _run(["check", "app", "--store", "../escape"], ws)
        assert rc == 2 and "--store" in err and not (root / "escape").exists(), (rc, out, err)

        cache, outside = root / "cache", root / "outside"
        outside.mkdir()
        (cache / "hirsel").mkdir(parents=True)
        (cache / "hirsel/link").symlink_to(outside)
        env = {**os.environ, "HIRSEL_CACHE_DIR": str(cache / "hirsel")}
        rc, out, err = _run(["check", "--store", str(cache / "hirsel/shared")], solo, env)
        assert (rc, err) == (0, "") and packs("cache/hirsel/shared"), (rc, out, err)
        for store in (outside / "store", cache / "hirsel/link/store"):
            rc, out, err = _run(["check", "--store", str(store)], solo, env)
            assert rc != 0 and "--store" in err and not any(outside.iterdir()), (store, rc, out, err)


def verify_live_build_and_recipe() -> None:
    shell_path = _hirsel_path().parent / "toolchain" / "shell"
    with tempfile.TemporaryDirectory(prefix="check-build-live-") as tmp:
        root = Path(tmp)
        bad = root / "bad"
        _write_pkg(bad, "pub fn main() -> Result[(), Exit] { Ok(()) }\npub fn f() -> u64 { true }\n")
        rc, out, err = _run(["build", ".", "-o", "out_bin", "--json"], bad)
        assert rc == 1 and err == "" and not (bad / "out_bin").exists(), (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=1)
        assert doc["diagnostics"][0]["rule"] == "LANG-11", doc["diagnostics"]
        assert doc["diagnostics"][0]["explain"]["spec_url"].endswith("/docs/spec/language.md#lang-11-typing-is-local")

        clean = root / "clean"
        _write_pkg(clean, "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        rc, out, err = _run(["build", ".", "-o", "app1", "--runtime", str(shell_path), "--json"], clean)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=0)
        assert doc["outcome"] == {"kind": "Built", "effect": "committed"}, doc
        assert len(doc["result"]["native"]["identity"]) == 64 and doc["result"]["native"]["linked"] is True
        assert subprocess.run([str(clean / "app1")], cwd=clean, env={}).returncode == 0

        rc, out, err = _run(["build", ".", "-o", "../escape", "--json"], clean)
        assert rc == 1 and err == "" and not (root / "escape").exists(), (rc, out, err)
        assert_envelope(json.loads(out), command="build", contract="execute", exit_code=1)

        rc, out, err = _run(["build", ".", "--emit", "recipe", "--code-store", "cs", "--json"], clean)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=0)
        root_hash = doc["result"]["recipe"]
        assert len(root_hash) == 64, doc

        rc, out, err = _run(["build", "--recipe", root_hash, "--code-store", "cs", "-o", "from_recipe", "--json"], clean)
        assert rc == 0 and err == "", (rc, out, err)
        assembled = json.loads(out)
        assert_envelope(assembled, command="build", contract="execute", exit_code=0)
        recipe = clean / "from_recipe"
        if (_hirsel_path().parent / "toolchain/tasks-shell").is_file():
            assert assembled["result"]["native"]["linked"] is True, assembled
            assert subprocess.run([recipe], cwd=clean, env={}).returncode == 0
        else:
            # Without a live runtime the packed recipe emits a relocatable ELF.
            assert assembled["result"]["native"]["linked"] is False, assembled
            assert recipe.read_bytes()[:18] == b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x01\x00"

        for args, code, needle in (
            (["build", ".", "--runtime", "main.hirsel", "--json"], 1,
             "invalid target shell for x86_64-unknown-linux-gnu: shell truncated"),
            (["build", ".", "--runtime", "missing.shell", "--json"], 1, "cannot read --runtime missing.shell"),
            (["build", ".", "--member", "web", "--json"], 2, "APP-SELECT: --member selects an App member"),
        ):
            rc, out, err = _run(args, clean)
            assert rc == code and err == "" and needle in json.loads(out)["error"]["message"], (args, rc, out, err)

def verify_test_run_groups() -> None:
    with tempfile.TemporaryDirectory(prefix="test-run-groups-") as tmp:
        ws = Path(tmp)
        files = cli_dev_loop.workspace()
        files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(
            b'grants: [], runs: []',
            b'grants: [Stdout], runs: ['
            b'("local/app@1/laws/b_fail", TestRun(root_limit: Some(1048576), grant_change: Some(ReplaceAll([])))),'
            b'("local/app@1/laws/d_pass", TestRun(root_limit: Some(2097152)))]')
        laws = b'''@test
fn a_out(out: Stdout) waits { let _ = stdout.write(out, "first") }
@test
fn b_fail() -> Result[(), ()] { Error(()) }
@test
fn c_out(out: Stdout) waits { let _ = stdout.write(out, "third") }
@test
fn d_pass() {}
'''
        files["app/tests/laws.hirsel"] = laws
        cli_dev_loop.write(ws, files)
        args = ["test", "app", "--all", "--grant", "Stdout", "--grant", "Telemetry", "--rerun", "-j", "2", "--json"]
        rc, out, err = _run(args, ws)
        doc = json.loads(out)
        assert rc == 1 and not err and doc["result"], (rc, out, err)
        assert doc["result"]["summary"] == dict(passed=3, failed=1, timed_out=0, cached=0, not_run=0), doc
        rows = doc["result"]["tests"]
        assert [(r["definition"].split("/")[-1], r["passed"], r["stdout"]) for r in rows] == [
            ("a_out", True, "first"), ("b_fail", False, ""), ("c_out", True, "third"), ("d_pass", True, "")], rows
        # The CLI approval and the sibling's declaration cannot restore a removed stream.
        (ws / "app/tests/laws.hirsel").write_bytes(laws.replace(b"b_fail()", b"b_fail(out: Stdout)"))
        rc, out, err = _run(args, ws)
        doc = json.loads(out)
        assert rc == 1 and not err and doc["result"] is None, (rc, out, err)
        assert "test parameters exceed declared test stream grants" in doc["error"]["message"], doc


def verify_test_directory_grants(*, scoped: bool) -> None:
    with tempfile.TemporaryDirectory(prefix="test-directory-") as tmp:
        ws = Path(tmp)
        files = cli_dev_loop.workspace()
        grants = b'Dir("sandbox")'
        params = b'root: Dir'
        args = ["test", "app", "--all", "--no-cache", "--json"]
        if scoped:
            grants += b', Clock, Tasks, Net(Listen(cidr: "127.0.0.1/32", first_port: 0, last_port: 65535))'
            params += b', clock: Clock, tasks: Tasks, net: Net'
            args += ["--grant", "Clock", "--grant", "Tasks", "--grant", "Net"]
        files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(b'grants: []', b'grants: [' + grants + b']')
        files["app/tests/laws.hirsel"] = (
            b'@test\nfn write_here(' + params + b') waits { result.unwrap(host.mkdir(root, "created")) }\n'
        )
        cli_dev_loop.write(ws, files)
        sandbox = ws / "sandbox"
        sandbox.mkdir()
        rc, out, err = _run(args, ws)
        doc = json.loads(out)
        assert rc == 1 and not err and doc["result"] is None, (rc, out, err)
        assert doc["error"]["message"] == "missing --grant Fs", doc
        assert not list(sandbox.iterdir()) and not (ws / "created").exists()
        rc, out, err = _run([*args, "--grant", "Fs"], ws)
        doc = json.loads(out)
        assert rc == 0 and not err and doc["result"]["summary"]["passed"] == 1, (rc, out, err)
        assert doc["result"]["tests"][0]["source"] == "executed"
        assert (sandbox / "created").is_dir() and not (ws / "created").exists()


def verify_test_network_grants() -> None:
    with tempfile.TemporaryDirectory(prefix="test-network-") as tmp:
        ws = Path(tmp)
        files = cli_dev_loop.workspace()
        files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(
            b'grants: []',
            b'grants: [Dir("sandbox"), Clock, Random, Tasks, '
            b'Net(Listen(cidr: "127.0.0.1/32", first_port: 0, last_port: 65535))]')
        files["app/tests/laws.hirsel"] = b'''
fn sample(r: Random, n: Net) waits {
    let mut raw: Bytes = list.with_capacity(8)
    host.random(r, mut raw)
    assert(list.len(raw) == 8)
    let (take site, addr) = result.unwrap(host.listen(n, Addr(ip: V4(127, 0, 0, 1), port: 0), 4))
    assert(addr.port != 0)
}
@test
fn a_client(r: Random, tasks: Tasks, n: Net) waits { sample(r, n) }
@test
fn b_service(parent: Dir, clock: Clock, r: Random, tasks: Tasks, n: Net) waits {
    sample(r, n)
    result.unwrap(host.mkdir(parent, "done"))
}
'''
        cli_dev_loop.write(ws, files)
        sandbox = ws / "sandbox"
        sandbox.mkdir()
        args = ["test", "app", "--all", "--no-cache", "--json", "--grant", "Clock", "--grant", "Tasks", "--grant", "Fs"]
        rule = "Net=Listen 127.0.0.1/32 0-65535"
        for extra, reason in [
            (["--grant", rule], "missing --grant Random"),
            (["--grant", "Random", "--grant", "Net=Listen 127.0.0.2/32 0-65535"], "missing --grant Net"),
        ]:
            rc, out, err = _run([*args, *extra], ws)
            doc = json.loads(out)
            assert rc == 1 and not err and doc["result"] is None, (rc, out, err)
            assert doc["error"]["message"] == reason and not list(sandbox.iterdir()), doc
        rc, out, err = _run([*args, "--grant", "Random", "--grant", rule], ws)
        doc = json.loads(out)
        assert rc == 0 and not err and doc["result"]["summary"]["passed"] == 2, (rc, out, err)
        assert all(row["source"] == "executed" for row in doc["result"]["tests"]), doc
        assert (sandbox / "done").is_dir()


def verify_mixed_test_providers() -> None:
    with tempfile.TemporaryDirectory(prefix="mixed-providers-") as tmp:
        ws = Path(tmp)
        files = cli_dev_loop.workspace()
        files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(
            b'grants: []', b'grants: [ReadOnlyDir("sandbox"), Clock, Random, Tasks]')
        files["app/tests/laws.hirsel"] = b'''
fn serve(take port: Served[DirOp]) waits {
    let mut s = take port
    let Some(take sub) = provide.next(mut s) else { fail("missing subdirectory") }
    let OpenDir(dir: 0, ..) = provide.dir_op(sub) else { fail("wrong root") }
    result.unwrap(provide.reply(mut s, take sub, provide.dir_reply(Dir(42))))
    let Some(take open) = provide.next(mut s) else { fail("missing open") }
    let Open(dir: 42, mode: Read, ..) = provide.dir_op(open) else { fail("wrong open") }
    result.unwrap(provide.reply(mut s, take open, provide.dir_reply(File(7))))
    let Some(take read) = provide.next(mut s) else { fail("missing read") }
    let Read(file: 7, ..) = provide.dir_op(read) else { fail("wrong file") }
    result.unwrap(provide.reply(mut s, take read, provide.dir_reply(Failed(Other(55)))))
    let Some(take drop) = provide.next(mut s) else { fail("missing release") }
    let Released(id: 7) = provide.dir_op(drop) else { fail("wrong release") }
}
fn read_first(d: Dir) -> Result[u64, IoError] waits {
    let mut f = host.open(d, "same", Read)?
    let mut b: Bytes = list.with_capacity(8)
    host.read(mut f, mut b)
}
fn draw(r: Random) -> Bytes waits {
    let mut b: Bytes = list.with_capacity(8)
    host.random(r, mut b)
    take b
}
fn now(c: Clock) -> u64 { host.wall_ms(c) }
@test
fn mixed(root: Dir, live: Clock, r: Random, tasks: Tasks) waits {
    let (d, take port) = provide.dir(bytes 4096)
    let worker = task.spawn(tasks, bytes 65536, take port, serve)
    assert(result.unwrap(read_first(root)) == 4)
    let Error(Denied) = host.restrict(root, []) else { fail("raw descriptor became a view") }
    let child = result.unwrap(host.open_dir(host.read_only(d), "child"))
    let leaf = result.unwrap(host.restrict(child, []))
    let Error(Denied) = host.mkdir(leaf, "forbidden") else { fail("lost read-only rights") }
    let Error(Other(55)) = read_first(leaf) else { fail("wrong provider") }
    result.unwrap(task.join(take worker))
    assert(result.unwrap(read_first(root)) == 4)
    let (v, _hand) = provide.clock(0, 7)
    assert(now(v) == 7 && now(live) > 7)
    let seeded = draw(provide.random(31))
    assert(list.len(draw(r)) == 8 && draw(provide.random(31)) == seeded)
}
'''
        cli_dev_loop.write(ws, files)
        (ws / "sandbox").mkdir()
        (ws / "sandbox/same").write_bytes(b"disk")
        args = ["test", "app", "--all", "--no-cache", "--json"]
        for grant in ["Clock", "Random", "Tasks"]:
            args += ["--grant", grant]
        # The constructor cannot satisfy the live parameter's approval.
        rc, out, err = _run(args, ws)
        doc = json.loads(out)
        assert rc == 1 and not err and doc["result"] is None, (rc, out, err)
        assert doc["error"]["message"] == "missing --grant Fs", doc
        rc, out, err = _run([*args, "--grant", "Fs"], ws)
        doc = json.loads(out)
        assert rc == 0 and not err and doc["result"]["summary"]["passed"] == 1, (rc, out, err)
        assert doc["result"]["tests"][0]["source"] == "executed"


def verify_live_test_fixtures_and_parallel(*, require_repo_wasm_laws: bool = False) -> None:
    verify_test_run_groups()
    verify_test_directory_grants(scoped=False)
    compiler = ROOT / "compiler"
    repo_wasm_laws = (ROOT / "core/programs/wasm_laws").resolve()
    has_repo_wasm = (repo_wasm_laws / "box.wasm").is_file()
    if require_repo_wasm_laws:
        assert has_repo_wasm, f"missing {repo_wasm_laws / 'box.wasm'}"

    staged_rec = json.loads((_hirsel_path().parent / "record.json").read_text())
    if staged_rec.get("tasks_shell_digest"):
        verify_test_directory_grants(scoped=True)
        verify_test_network_grants()
        verify_mixed_test_providers()
    if has_repo_wasm:
        rc, out, err = _run(["test", "--all", "hirsel-code-admission", "--list", "--json", "--fixture",
                             f"wasm_laws={repo_wasm_laws}"], compiler)
        assert rc == 0 and err == "" and len(json.loads(out)["result"]["tests"]) == 70, (rc, out, err)
        if staged_rec.get("tasks_shell_digest"):
            rc, out, err = _run(["test", "--all", "hirsel-code-admission", "--json", "--rerun", "--grant", "Tasks",
                                 "--fixture", f"wasm_laws={repo_wasm_laws}"], compiler)
            assert rc == 0 and err == "" and json.loads(out)["result"]["summary"]["passed"] == 70, (rc, out, err)
        else:
            rc, out, err = _run(["test", "--all", "hirsel-code-admission", "--grant", "Tasks", "--exact",
                                 "local/hirsel_code_admission@0/publication/pinned_box",
                                 "--json", "--rerun", "--fixture", f"wasm_laws={repo_wasm_laws}"], compiler)
            assert rc == 70 and err == "", (rc, out, err)
            assert json.loads(out)["error"]["message"] == "Tasks requires a staged live target shell (set HIRSEL_TARGET_SHELL_X86_64 and restage)"

    # Live OS openat2 read-only / symlink / magic-link fixture custody + unrelated /tmp execution.
    box_bytes = (repo_wasm_laws / "box.wasm").read_bytes() if has_repo_wasm else b"\x00asm\x01\x00\x00\x00box-fixture"
    box_sha256 = hashlib.sha256(box_bytes).hexdigest()
    with tempfile.TemporaryDirectory(prefix="live-fixture-e2e-") as tmp:
        root = Path(tmp)
        proj = root / "proj"
        rel_fx = root / "rel_wasm_laws"
        (proj / "tests").mkdir(parents=True)
        rel_fx.mkdir()
        (rel_fx / "box.wasm").write_bytes(box_bytes)
        (root / "outside.txt").write_text("secret-outside")
        (root / "not_a_dir").write_text("file")
        os.symlink(root / "outside.txt", rel_fx / "escape_link")
        os.symlink(rel_fx, root / "leaf_link")
        (proj / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "local/box_consumer",\n    version: "1.0.0",\n    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],\n'
            '    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [], runs: [])),\n'
            ')\n'
        )
        (proj / "hirsel.lock").write_text(
            '// hirsel.lock: written by hirsel; do not edit.\n'
            'pkg_v1.Lock(\n'
            '    packages: [\n'
            '        ("local/box_consumer@1", LockRow(\n'
            '            kind: Member(\n'
            '                version: "1.0.0",\n'
            '                dir: ".",\n'
            '            ),\n'
            '            edges: ["std@1"],\n'
            '        )),\n'
            '        ("std@1", LockRow(\n'
            '            kind: Toolchain,\n'
            '            edges: [],\n'
            '        )),\n'
            '    ],\n'
            ')\n'
        )
        (proj / "main.hirsel").write_text("pub fn ok() -> u64 { 1u64 }\n")
        (proj / "tests/laws.hirsel").write_text(
            'fn hex(digest: Inline[u8, 32]) -> String {\n'
            '    let d = "0123456789abcdef"\n'
            '    let mut out = string.with_capacity(64)\n'
            '    for i in 0u64 .. 32 {\n'
            '        string.push(mut out, string.slice(d, int.widen(digest[i] >> 4), int.widen(digest[i] >> 4) + 1))\n'
            '        string.push(mut out, string.slice(d, int.widen(digest[i] & 15), int.widen(digest[i] & 15) + 1))\n'
            '    }\n    out\n}\n'
            '@test\nfn reads_box(wasm_laws: Dir) -> Result[(), String] waits {\n'
            '    let mut raw: Bytes = list.new()\n'
            '    let Ok(()) = std.file.read(wasm_laws, mut raw, "box.wasm") else { return Error("read") }\n'
            f'    if list.len(raw) != {len(box_bytes)}u64 || hex(std.sha256.hash(raw)) != "{box_sha256}" {{ return Error("digest") }}\n'
            '    if let Ok(_) = std.file.write(wasm_laws, "nope.txt", b"x") { return Error("ro write") }\n'
            '    let mut esc: Bytes = list.new()\n'
            '    if let Ok(_) = std.file.read(wasm_laws, mut esc, "../outside.txt") { return Error("parent") }\n'
            '    if let Ok(_) = std.file.read(wasm_laws, mut esc, "/etc/passwd") { return Error("abs") }\n'
            '    if let Ok(_) = std.file.read(wasm_laws, mut esc, "escape_link") { return Error("symlink") }\n'
            '    Ok(())\n}\n'
        )
        rc, out, err = _run(["test", "--all", ".", "--json", "--rerun", "--fixture", "wasm_laws=../rel_wasm_laws"], proj)
        assert rc == 0 and err == "" and json.loads(out)["result"]["passed"] is True, (rc, out, err)
        assert not (rel_fx / "nope.txt").exists()

        for bad_dir in ("missing_dir", "../not_a_dir", "../leaf_link", "/proc/self/fd/3"):
            rc, out, err = _run(["test", "--all", ".", "--list", "--json", "--fixture", f"wasm_laws={bad_dir}"], proj)
            assert rc == 1 and err == "" and json.loads(out)["error"]["field"] == "fixture", (bad_dir, rc, out, err)

    # Live rerun + issued_admission E2E.
    rc, out, err = _run(["test", "--all", "hirsel-core-diag", "--json", "--rerun", "--filter", "does_not_exist"], compiler)
    assert rc == 2 and json.loads(out)["error"]["code"] == "no_tests", (rc, out, err)
    has_issued = (
        (ROOT / "core/programs/wasm_laws/box.wasm").is_file()
        and (ROOT / "core/hosts/net").is_dir()
        and (ROOT / "tools/tests/issued_admission.py").is_file()
    )
    if require_repo_wasm_laws:
        assert has_issued, "missing issued_admission repo inputs"
    if has_issued:
        from tools.tests.issued_admission import stage_admission

        # Exact selection rejects fixtures unused by the selected definition.
        with tempfile.TemporaryDirectory(prefix="issued-admission-") as tmp:
            workspace = Path(tmp)
            package = stage_admission(workspace)
            rc, out, err = _run(["test", "--all", package.name, "--rerun", "--json", "--exact",
                                 "local/hirsel_code_admission@0/net_host/admission_checks_the_issued_root_before_activation"],
                                workspace)
            assert rc == 0 and not err, (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="test", contract="execute", exit_code=0)
        assert doc["result"]["passed"] is True and doc["result"]["summary"]["passed"] == 1, doc

    # Live parallel `-j 8` speedup, concurrent fd-8 fixture handoff, and `--test-timeout 1` SIGKILL.
    with tempfile.TemporaryDirectory(prefix="parallel-laws-") as tmp:
        ws = Path(tmp)
        files = dict(cli_dev_loop.workspace())
        laws = [
            f"@test\nfn a_slow_{k:02d}() -> Result[(), ()] {{\n"
            f"    let mut x = 0u64\n    for i in 0u64 .. 250000000u64 {{ x = x + (i & 1u64) }}\n"
            f"    assert(x == 125000000u64)\n    Ok(())\n}}\n"
            for k in range(8)
        ] + [f"@test\nfn b_fast_{k:02d}() -> Result[(), ()] {{ assert({k}u64 + 1u64 == {k + 1}u64)\n Ok(()) }}\n" for k in range(6)]
        files["app/tests/laws.hirsel"] = "\n".join(laws).encode()
        cli_dev_loop.write(ws, files)
        expected_defs = [f"local/app@1/laws/a_slow_{k:02d}" for k in range(8)] + [f"local/app@1/laws/b_fast_{k:02d}" for k in range(6)]

        t0 = time.monotonic()
        rc1, out1, err1 = _run(["test", "--all", "app", "-j", "1", "--json", "--rerun"], ws)
        dt1 = time.monotonic() - t0
        t0 = time.monotonic()
        rc8, out8, err8 = _run(["test", "--all", "app", "-j", "8", "--json", "--rerun"], ws)
        dt8 = time.monotonic() - t0
        assert rc1 == 0 and err1 == "" and rc8 == 0 and err8 == "", (rc1, rc8, err1, err8)
        doc1, doc8 = json.loads(out1), json.loads(out8)
        assert [t["definition"] for t in doc1["result"]["tests"]] == expected_defs
        assert [t["definition"] for t in doc8["result"]["tests"]] == expected_defs
        if (os.cpu_count() or 1) >= 4:
            assert dt8 < dt1, f"expected -j 8 ({dt8:.2f}s) < -j 1 ({dt1:.2f}s)"

        fx_dir = ws / "fixtures/fx"
        fx_dir.mkdir(parents=True)
        (fx_dir / "hello.txt").write_bytes(b"parallel-fixture-ok")
        (ws / "app/tests/laws.hirsel").write_text("\n".join(
            f'@test\nfn fx_{k:02d}(fx: Dir) -> Result[(), String] waits {{\n'
            f'    let Ok(take mut f) = host.open(fx, "hello.txt", Read) else {{ return Error("open") }}\n'
            f'    let mut buf: Bytes = list.new()\n    list.reserve(mut buf, 64)\n'
            f'    let Ok(n) = host.read_at(mut f, 0, mut buf) else {{ return Error("read") }}\n'
            f'    if n != 19u64 || buf[0] != b\'p\' || buf[18] != b\'k\' {{ return Error("bytes") }}\n'
            f'    if let Ok(_) = host.open(fx, "nope.txt", CreateNew) {{ return Error("write") }}\n'
            f'    Ok(())\n}}\n'
            for k in range(8)
        ))
        rc_fx, out_fx, err_fx = _run(["test", "--all", "app", "-j", "8", "--json", "--rerun", "--fixture", "fx=fixtures/fx"], ws)
        assert rc_fx == 0 and err_fx == "" and json.loads(out_fx)["result"]["summary"]["passed"] == 8, (rc_fx, out_fx, err_fx)
        assert not (fx_dir / "nope.txt").exists()

        (ws / "app/tests/laws.hirsel").write_text(
            "@test\nfn a_fast() -> Result[(), ()] { Ok(()) }\n"
            "@test\nfn b_hang() -> Result[(), ()] { loop {} }\n"
            "@test\nfn c_fast() -> Result[(), ()] { Ok(()) }\n"
        )
        t0 = time.monotonic()
        rc_to, out_to, err_to = _run(["test", "--all", "app", "-j", "3", "--test-timeout", "1", "--json", "--rerun"], ws)
        dt_to = time.monotonic() - t0
        assert rc_to == 1 and err_to == "" and dt_to < 10.0, (rc_to, dt_to, out_to, err_to)
        doc_to = json.loads(out_to)
        assert_envelope(doc_to, command="test", contract="execute", exit_code=1)
        assert doc_to["result"]["summary"] == {"passed": 2, "failed": 0, "timed_out": 1, "cached": 0, "not_run": 0}, doc_to
        assert doc_to["result"]["tests"][1]["repro"] == "hirsel test app --all --exact local/app@1/laws/b_hang --test-timeout 1 --rerun"


def _watch_verdict(doc):
    diags = sorted((d.get("rule"), d.get("message")) for d in doc["diagnostics"])
    accepted = doc["result"]["accepted"] if isinstance(doc["result"], dict) else None
    return doc["exit"], doc["outcome"]["kind"], accepted, diags


class _Watch:
    def __init__(self, args, cwd):
        self.proc = subprocess.Popen(
            [str(_hirsel_path()), *args], cwd=cwd, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        )
        self.buf = b""

    def next_doc(self, timeout):
        deadline = time.monotonic() + timeout
        fd = self.proc.stdout.fileno()
        while b"\n" not in self.buf:
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([fd], [], [], left)[0]:
                return None
            chunk = os.read(fd, 65536)
            if not chunk:
                return None
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)

    def close(self):
        if self.proc.poll() is None:
            self.proc.send_signal(signal.SIGINT)
            try:
                rc = self.proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
                raise AssertionError("watch did not exit on SIGINT")
            assert rc == 130, rc


def _atomic_write(path: Path, text: str) -> None:
    tmp = path.with_name(f".{path.name}.tmp")
    tmp.write_text(text)
    os.replace(tmp, path)


def _write_library(directory: Path, source: str, lock: bool) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    manifest = PACKAGE_MANIFEST.replace('    program: Some(Program(module: Some("main"), grants: Some([]))),\n', "")
    assert manifest != PACKAGE_MANIFEST
    (directory / "hirsel.hcfg").write_text(manifest)
    if lock:
        (directory / "hirsel.lock").write_text(PACKAGE_LOCK)
    (directory / "main.hirsel").write_text(source)


def _bytes_read(pid: int) -> int:
    return int(re.search(r"^rchar: (\d+)$", Path(f"/proc/{pid}/io").read_text(), re.M)[1])


def verify_live_check_watch() -> None:
    """Every material edit yields a fresh-equal envelope under plain and `--offline` watches;
    a comment-only save yields none and leaves the watch alive.

    `rechecked` counts the distinct bodies each route entered. One-shot checks enter every
    concrete body, including the one that refuses; a watch's resident session, with or
    without `--offline`, enters only bodies it cannot replay. Generic instances count;
    templates, whose header walk runs on every request, do not. A parse or manifest refusal
    enters none.

    An idle watch polls every 40 ms but reads its unchanged inputs only on the reconciliation
    every 25th poll: two quiet seconds read the watched bytes at most a few times, where
    reading on every poll reads them about fifty times."""
    body = lambda expr: f"pub fn value() -> u64 {{ {expr} }}\n"
    generic = "fn id[T](take x: T) -> T { x }\n" + body("id(45u64)")
    many = generic + "".join(f"pub fn f{i}() -> u64 {{ {i}u64 }}\n" for i in range(40))
    touch = lambda f: f.with_name("hirsel.hcfg").write_text(f.with_name("hirsel.hcfg").read_text() + "\n")
    # (name, edit, one-shot rechecked, resident-session rechecked)
    edits = [
        ("manifest save, same source", touch, 1, 0),
        ("in-place type error", lambda f: f.write_text(body("true")), 1, 1),
        ("atomic rename repair", lambda f: _atomic_write(f, body("42u64")), 1, 1),
        ("equal-length edit", lambda f: f.write_text(body("43u64")), 1, 1),
        ("ignored comment", lambda f: f.write_text(body("43u64") + "// note\n"), None, None),
        ("syntax error", lambda f: f.write_text(body("43u64 +")), 0, 0),
        ("delete source", lambda f: f.unlink(), 0, 0),
        ("recreate source", lambda f: _atomic_write(f, body("44u64")), 1, 1),
        ("generic instance", lambda f: f.write_text(generic), 2, 2),
        ("forty more bodies", lambda f: f.write_text(many), 42, 40),
    ]
    count_errors = []
    with tempfile.TemporaryDirectory() as tmp:
        for layout in ("package", "member"):
            for opts in ([], ["--offline"]):
                ws = Path(tmp) / f"{layout}{'-'.join([''] + [o.strip('-') for o in opts])}"
                if layout == "package":
                    _write_library(ws, body("41u64"), True)
                    operand, src = ".", ws / "main.hirsel"
                else:
                    ws.mkdir()
                    (ws / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["app"])\n')
                    (ws / "hirsel.lock").write_text(PACKAGE_LOCK.replace('dir: "."', 'dir: "app"'))
                    _write_library(ws / "app", body("41u64"), False)
                    operand, src = "app", ws / "app/main.hirsel"
                fresh = lambda: _run(["check", operand, "--json", *opts], ws)
                watch = _Watch(["check", operand, "--watch", "--json", *opts], ws)
                try:
                    rc, out, _ = fresh()
                    want = json.loads(out)
                    first = watch.next_doc(60)
                    assert first is not None, (layout, opts, "no initial result")
                    assert _watch_verdict(first) == _watch_verdict(want), (layout, opts, first, out)
                    assert first["exit"] == 0, (layout, opts, first)
                    assert want["result"]["rechecked"] == first["result"]["rechecked"] == 1, (layout, opts, want, first)
                    watched = sum(f.stat().st_size for f in ws.rglob("*")
                                  if f.is_file() and (f.suffix == ".hirsel" or f.name in ("hirsel.hcfg", "hirsel.lock")))
                    time.sleep(0.5)
                    before = _bytes_read(watch.proc.pid)
                    time.sleep(2.0)
                    idle = _bytes_read(watch.proc.pid) - before
                    assert idle <= 4 * watched, (layout, opts, idle, watched)
                    for name, edit, one_shot, session in edits:
                        time.sleep(0.1)
                        edit(src)
                        if one_shot is None:
                            assert watch.next_doc(1.5) is None, (layout, opts, name)
                            continue
                        got = watch.next_doc(30)
                        assert got is not None, (layout, opts, name, "no result after edit")
                        rc, out, _ = fresh()
                        want = json.loads(out)
                        assert rc == want["exit"] and _watch_verdict(got) == _watch_verdict(want), (layout, opts, name, got, want)
                        checked = lambda doc: doc["result"]["rechecked"] if isinstance(doc["result"], dict) else 0
                        assert checked(want) == one_shot, (layout, opts, name, want)
                        if checked(got) != session:
                            count_errors.append((layout, opts, name, session, checked(got)))
                finally:
                    watch.close()
    assert not count_errors, ("watch rechecked (expected, actual)", count_errors)


def verify_library_root() -> None:
    """A library root is usable only when it holds the toolchain's own core and std sources."""
    with tempfile.TemporaryDirectory(prefix="check-build-libraries-") as tmp:
        root = Path(tmp)
        app = root / "app"
        _write_pkg(app, "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        same = str(ROOT / "core")
        rc, out, err = _run(["build", ".", "--release", "--libraries", same, "-o", "app1"], app)
        assert rc == 0 and err == "", (rc, out, err)
        assert subprocess.run([str(app / "app1")], cwd=app, env={}).returncode == 0
        rc, out, err = _run(["run", ".", "--libraries", same], app)
        assert rc == 0, (rc, out, err)

        libs = root / "libs"
        for part in ("core", "std"):
            shutil.copytree(ROOT / "core" / part, libs / part)
        edited = sorted((libs / "std").glob("*.hirsel"))[0]
        edited.write_bytes(edited.read_bytes() + b"\n")
        needle = f"std/{edited.name} differs"
        rc, out, err = _run(["build", ".", "--libraries", str(libs), "-o", "app2"], app)
        assert rc == 1 and needle in err and not (app / "app2").exists(), (rc, out, err)
        rc, out, err = _run(["run", ".", "--libraries", str(libs)], app)
        assert rc == 1 and needle in err, (rc, out, err)


def verify_run_grants() -> None:
    """A served run grants its program the named streams, workspace directories and Exec policy, nothing outside."""
    with tempfile.TemporaryDirectory(prefix="check-run-grants-") as tmp:
        app = Path(tmp) / "app"
        _write_pkg(app, (
            "pub fn main(argv: Args, out: Stdout, err: Stderr, d: Dir) -> Result[(), Exit] waits {\n"
            "    let mut f = result.unwrap(host.open(d, \"note.txt\", Read))\n"
            "    let mut data: Bytes = list.with_capacity(16)\n"
            "    let n = result.unwrap(host.read(mut f, mut data))\n"
            "    let _ = stdout.write_line(out, \"\\(args.len(argv)) \\(n)\")\n"
            "    Ok(())\n"
            "}\n"
        ))
        (app / "note.txt").write_text("hello")
        rc, out, err = _run(["run", ".", "--dir", ".", "--grant", "Stdout", "--grant", "Stderr", "--", "x", "y"], app)
        assert (rc, out) == (0, "2 5\n"), (rc, out, err)
        for escape in ("..", "/"):
            rc, out, err = _run(["run", ".", "--dir", escape, "--grant", "Stdout", "--grant", "Stderr"], app)
            assert rc != 0 and out == "", (escape, rc, out, err)

        tool = Path(shutil.which("true")).resolve()
        digest = hashlib.sha256(tool.read_bytes()).hexdigest()
        (app / "exec.hcfg").write_text(
            f'exec_v1.Policy(profiles: [("t", Profile(image: "{tool}", sha256: "{digest}", argv0: "true", '
            f'args: [[Rest]], env: [], dirs: [("w", "{app}")]))])\n')
        (app / "main.hirsel").write_text(
            "pub fn main(out: Stdout, e: Exec) -> Result[(), Exit] waits {\n"
            "    let _ = stdout.write_line(out, \"started\")\n"
            "    Ok(())\n"
            "}\n")
        rc, out, err = _run(["run", ".", "--grant", "Stdout", "--grant", "Exec=exec.hcfg t"], app)
        assert rc == 0 and out.endswith("started\n"), (rc, out, err)


def verify_all(
    workspace_member: str = "hirsel-source",
    *,
    require_repo_wasm_laws: bool = False,
    hirsel: Path | None = None,
) -> None:
    global _ACTIVE_HIRSEL
    prior = _ACTIVE_HIRSEL
    resolved = _hirsel_path(hirsel)
    _ACTIVE_HIRSEL = resolved
    try:
        verify_compiler_workspace(workspace_member)
        verify_request_store_and_workspace()
        verify_live_build_and_recipe()
        verify_library_root()
        verify_run_grants()
        verify_live_test_fixtures_and_parallel(require_repo_wasm_laws=require_repo_wasm_laws)
        lsp_dev_laws.verify_lsp(resolved)
        verify_live_check_watch()
    finally:
        _ACTIVE_HIRSEL = prior


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("member", nargs="?", default="hirsel-cli-args")
    parser.add_argument("--hirsel", type=Path, help="test an existing stage without rebuilding it")
    args = parser.parse_args()
    verify_all(
        args.member,
        require_repo_wasm_laws=True,
        hirsel=args.hirsel or ensure_staged_hirsel(),
    )
    print("check_build_json_laws passed")
