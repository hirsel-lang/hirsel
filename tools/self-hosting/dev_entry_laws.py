"""tools/hirsel serves a clean project and the checkout itself from one staged launcher, stays fresh
across its own outputs and refuses missing, stale or changed staging. Usage: dev_entry_laws.py."""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]
import cli_dev_loop
import dev_entry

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
    def invoke(*args, data=b""):
        r = subprocess.run([ROOT / "tools/hirsel", *args], input=data, cwd=cwd, env=env, capture_output=True,
                           timeout=240)
        print(args, r.returncode, r.stdout[:160], r.stderr[:240], flush=True)
        return r.returncode, r.stdout, r.stderr
    return invoke


def refused(result, words):
    status, out, err = result
    assert status == dev_entry.UNAVAILABLE and out == b"" and words in err, result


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
        # Member directory inside a workspace cannot act as a standalone package root without a lock.
        nested = entry(project / "app")
        st, out, err = nested("check", ".")
        assert st == 1 and out == b"" and b"cannot read hirsel.lock" in err, (st, out, err)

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

        # Ordinary source, directory, stdin, foreign manifest and atomic refusal via tools/hirsel fmt.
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
        escape = fmt("fmt", "../escape.hirsel")
        assert escape[0] == 70, escape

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

        # Real checkout package files (regular + foreign modules) via tools/hirsel.
        root_cli = entry(ROOT)
        assert root_cli("fmt", "--check", "core/programs/ffi_laws") == (0, b"", b"")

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

    pin_source = entry(ROOT / "compiler/hirsel-pin-source", iso)
    pin_checked = pin_source("check")
    assert pin_checked[0] == 0 and pin_checked[1].startswith(b"accepted: "), pin_checked
    assert pin_source("check", ".") == pin_checked
    pin_out = ROOT / "compiler/hirsel-pin-source" / f".dev-entry-pin-{first['digest'][:12]}"
    try:
        assert pin_source("build", "-o", pin_out.name) == (0, b"", b"")
        first_pin = pin_out.read_bytes()
        assert pin_source("build", ".", "-o", pin_out.name) == (0, b"", b"")
        assert pin_out.read_bytes() == first_pin and pin_out.stat().st_mode & 0o777 == 0o700
        ran = subprocess.run([pin_out, "5"], input=b"hello", capture_output=True, env={}, timeout=60)
        want_pin = hashlib.sha256(struct.pack("<Q", 16) + b"hirsel.worker.v1" + struct.pack("<Q", 5) + b"hello").digest()
        assert ran.returncode == 0 and ran.stderr == b"" and ran.stdout == want_pin, ran
    finally:
        pin_out.unlink(missing_ok=True)

    size_class = entry(ROOT / "compiler/hirsel-size-class", iso)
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
            refused(checkout("check", "hirsel-read-source"), b"stale")
        assert checkout("check", "hirsel-read-source") == accepted

    record = staged / "record.json"
    saved = record.read_bytes()
    record.chmod(0o600)
    with changed(record, json.dumps(dict(json.loads(saved), digest="0" * 64)).encode()):
        refused(checkout("check", "hirsel-read-source"), b"not in the authenticated cache")
    record.chmod(0o400)

    aside = staged.with_name(staged.name + ".aside")
    staged.rename(aside)
    try:
        refused(checkout("check", "hirsel-read-source"), b"no staged development launcher")
    finally:
        aside.rename(staged)
    assert checkout("check", "hirsel-read-source") == accepted
    assert not any(writes.rglob("*")), sorted(writes.rglob("*"))
    writes.rmdir()
    print("tools/hirsel served a clean project and the checkout with its own outputs and no object writes; "
          "cache reuse, source addition, change and removal, missing staging, changed toolchain and record refused")


if __name__ == "__main__":
    main()
