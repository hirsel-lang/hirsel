"""Live checked-CLI coverage for `check` and `build` JSON envelopes and Unicode LANG-11 diagnostics.

Covers both `--json` flag positions, real compiler workspace checking, workspace-root and
`--workspace --json` refusals, clean and refused package builds without partial output,
structured primary/secondary sites, declared/required types, explain refs, next actions,
and tab-expanded Unicode source excerpts.
"""

import hashlib
import json
import os
from pathlib import Path
import re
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
from tools.compiler_cycle.cache import ensure_staged_hirsel, staged_hirsel, staged_hirsel_dir
import lsp_dev_laws

_ACTIVE_HIRSEL: Path | None = None


def _hirsel_path(hirsel: Path | None = None) -> Path:
    if hirsel is not None:
        return Path(hirsel)
    if _ACTIVE_HIRSEL is not None:
        return _ACTIVE_HIRSEL
    return staged_hirsel()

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


def _run(args, cwd):
    r = subprocess.run([str(_hirsel_path()), *args], cwd=cwd, stdin=subprocess.DEVNULL,
                       capture_output=True, text=True, timeout=240)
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
        if command == "test":
            assert err["retry"] in ("none", {"kind": "none"}), err
        else:
            assert err["retry"] == {"kind": "none"}, err
        assert len(doc["diagnostics"]) >= 1, doc
        assert any(d.get("severity") == "error" for d in doc["diagnostics"]), doc["diagnostics"]
        for d in doc["diagnostics"]:
            assert d["kind"] in kinds and d["code"] in codes, d
            assert isinstance(d["message"], str) and d["message"], d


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
        assert doc["outcome"] == {"kind": "Observed", "effect": "none"}, doc
        assert doc["diagnostics"] == [] and doc["next"] == [], doc
        res = doc["result"]
        assert res["accepted"] is True and res["files"] > 0 and res["checked_definitions"] > 0, res
        if member == "hirsel-cli-args":
            assert res["files"] >= 133 and res["checked_definitions"] >= 4500, res
        assert len(res["root"]) == 64 and res["source_bytes"] > 0 and res["native"] is None, res

    for args, cmd, contract in (
        (["check", "--json"], "check", "read"),
        (["--json", "check"], "check", "read"),
        (["check", ".", "--json"], "check", "read"),
        (["build", "--json"], "build", "execute"),
        (["--json", "build", "."], "build", "execute"),
    ):
        rc, out, err = _run(args, compiler)
        assert rc == 2 and err == "", (args, rc, out[:300], err[:300])
        doc = json.loads(out)
        assert_envelope(doc, command=cmd, contract=contract, exit_code=2)
        assert doc["exit_class"] == "invalid" and doc["outcome"] == {"kind": "Invalid", "effect": "none"}, doc
        assert doc["error"]["code"] == "invalid_input" and doc["error"]["field"] == "package", doc
        assert doc["result"]["manifest"] == "./hirsel.hcfg" and member in doc["result"]["members"], doc["result"]

    for args in (["check", "--workspace", "--json"], ["--json", "check", "--workspace"]):
        rc, out, err = _run(args, compiler)
        assert rc == 2 and err == "", (args, rc, out[:300], err[:300])
        doc = json.loads(out)
        assert_envelope(doc, command="check", contract="read", exit_code=2)
        assert doc["error"]["code"] == "invalid_input" and doc["error"]["field"] == "arguments", doc
        assert doc["error"]["message"] == "--workspace accepts --json only with test", doc["error"]
        assert doc["result"] is None, doc


def verify_acceptance_cases() -> None:
    with tempfile.TemporaryDirectory(prefix="check-build-json-") as tmp:
        root = Path(tmp)

        # Case 1: unreached ill-typed definition refused identically by check and build (no output written).
        bad = root / "bad"
        _write_pkg(bad, "pub fn main() -> Result[(), Exit] { Ok(()) }\npub fn f() -> u64 { true }\n")
        for action, contract, code, variants in (
            ("check", "read", "check_refused", (["check", ".", "--json"], ["--json", "check", "."], ["check", "--json"])),
            ("build", "execute", "build_refused", (["build", ".", "--json"], ["--json", "build", "."], ["build", ".", "-o", "out_bin", "--json"])),
        ):
            for args in variants:
                rc, out, err = _run(args, bad)
                assert rc == 1 and err == "", (args, rc, out, err)
                assert not (bad / "out_bin").exists() and not (bad / "program").exists()
                doc = json.loads(out)
                assert_envelope(doc, command=action, contract=contract, exit_code=1)
                assert doc["error"]["code"] == code, doc
                assert doc["result"]["accepted"] is False and doc["result"]["native"] is None, doc["result"]
                assert len(doc["diagnostics"]) == 1, doc["diagnostics"]
                ref = doc["diagnostics"][0]
                assert ref["kind"] == "refusal" and ref["rule"] == "LANG-11", ref
                assert ref["explain"]["command"] == "hirsel explain LANG-11 --shape 'bool | u64'", ref["explain"]
                spec_url = ref["explain"]["spec_url"]
                assert spec_url.startswith("https://github.com/hirsel-lang/hirsel/blob/"), spec_url
                assert spec_url.endswith("/docs/spec/language.md#lang-11-typing-is-local"), spec_url
                assert doc["next"] == [{
                    "kind": "explain",
                    "rule": "LANG-11",
                    "argv": ["hirsel", "explain", "LANG-11", "--shape", "bool | u64"],
                }], doc["next"]
                assert (ref["primary"]["line"], ref["primary"]["column"]) == (2, 21), ref["primary"]
                assert ref["declared"] == "bool" and ref["required"] == "u64", ref

        # Clean package check and build in both JSON positions, plus output write refusal.
        clean = root / "clean"
        _write_pkg(clean, "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        for args in (["check", ".", "--json"], ["--json", "check", "."]):
            rc, out, err = _run(args, clean)
            assert rc == 0 and err == "", (args, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="check", contract="read", exit_code=0)
            assert doc["result"]["accepted"] is True and doc["next"] == [], doc

        for args, exe_name in ((["build", ".", "-o", "app1", "--json"], "app1"),
                               (["--json", "build", ".", "-o", "app2"], "app2")):
            rc, out, err = _run(args, clean)
            assert rc == 0 and err == "", (args, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="build", contract="execute", exit_code=0)
            assert doc["outcome"] == {"kind": "Built", "effect": "committed"}, doc
            native = doc["result"]["native"]
            assert doc["result"]["accepted"] is True and native["executable"] == exe_name, doc["result"]
            assert len(native["identity"]) == 64 and native["linked"] is True, native
            assert native["observation_mode"] is False and native["debug_lines"] is False, native
            assert subprocess.run([str(clean / exe_name)], cwd=clean, env={}).returncode == 0

        rc, out, err = _run(["build", ".", "-o", "../escape", "--json"], clean)
        assert rc == 1 and err == "" and not (root / "escape").exists(), (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=1)
        assert doc["error"]["code"] == "build_refused" and doc["result"] is None, doc

        for args, cmd, contract in (
            (["check", "..", "--json"], "check", "read"),
            (["--json", "build", "../app"], "build", "execute"),
        ):
            rc, out, err = _run(args, clean)
            assert rc == 1 and err == "", (args, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command=cmd, contract=contract, exit_code=1)
            assert doc["error"]["code"] == "invalid_input" and doc["error"]["field"] == "package", doc

        # Syntax error preserves structured primary site.
        syntax = root / "syntax"
        _write_pkg(syntax, "pub fn main() -> Result[(), Exit] {\n    let x =\n}\n")
        rc, out, err = _run(["check", ".", "--json"], syntax)
        assert rc == 1 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="check", contract="read", exit_code=1)
        assert doc["error"]["code"] == "check_refused" and doc["diagnostics"][0]["primary"]["line"] >= 2, doc

        # Case 2: Unicode tab-expanded terminal excerpt + JSON causal declared_here secondary.
        uni = root / "uni"
        _write_pkg(
            uni,
            'fn port(value: u16) -> u16 { value }\n'
            'fn wrong() -> u16 {\n'
            '\tlet _ = "é"; port(true)\n'
            '}\n'
            'pub fn main() -> Result[(), Exit] { Ok(()) }\n',
        )
        rc, out, err = _run(["check", "."], uni)
        assert rc == 1 and out == "", (rc, out, err)
        assert '3 |     let _ = "é"; port(true)' in err, err
        assert f"    | {' ' * 22}^~~~" in err, err
        assert "declared here:" in err, err
        assert "1 | fn port(value: u16) -> u16 { value }" in err, err
        assert "  declared: bool\n  required: u16" in err, err

        for args, cmd, contract, code in (
            (["check", ".", "--json"], "check", "read", "check_refused"),
            (["--json", "check", "."], "check", "read", "check_refused"),
            (["build", ".", "-o", "nope", "--json"], "build", "execute", "build_refused"),
        ):
            rc, out, err = _run(args, uni)
            assert rc == 1 and err == "" and not (uni / "nope").exists(), (args, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command=cmd, contract=contract, exit_code=1)
            assert doc["error"]["code"] == code, doc
            found = [d for d in doc["diagnostics"] if d.get("rule") == "LANG-11"]
            assert len(found) == 1, doc["diagnostics"]
            diag = found[0]
            assert diag["primary"]["line"] == 3, diag
            assert diag["secondary"][0]["role"] == "declared_here", diag
            assert diag["secondary"][0]["site"]["line"] == 1, diag
            assert diag["declared"] == "bool" and diag["required"] == "u16", diag
            assert "shape" not in diag["explain"], diag["explain"]
            assert doc["next"] == [{"kind": "explain", "rule": "LANG-11", "argv": ["hirsel", "explain", "LANG-11"]}], doc["next"]


def verify_test_fixtures(*, require_repo_wasm_laws: bool = False) -> None:
    compiler = ROOT / "compiler"
    repo_wasm_laws = (ROOT / "core/programs/wasm_laws").resolve()
    has_repo_wasm = (repo_wasm_laws / "box.wasm").is_file()
    if require_repo_wasm_laws:
        assert has_repo_wasm, f"missing {repo_wasm_laws / 'box.wasm'}"

    # Real compiler/hirsel-code-admission refuses unbound fixture at wasm_box.hirsel:148;
    # when core/programs/wasm_laws is supplied via absolute or cwd-relative path, all 28 tests
    # check and list cleanly, the 25 pure compute_join tests execute on Direct, and the
    # (Dir, Tasks) tests fail closed at Direct emission until Tasks runtime/shell support lands.
    rc, out, err = _run(["test", "hirsel-code-admission", "--list", "--json"], compiler)
    assert rc == 1 and err == "", (rc, out, err)
    assert "wasm_box.hirsel:148" in json.loads(out)["error"]["message"], out
    staged_rec = json.loads((staged_hirsel_dir() / "record.json").read_text())
    if has_repo_wasm:
        for ext in (f"wasm_laws={repo_wasm_laws}", "wasm_laws=../core/programs/wasm_laws"):
            rc, out, err = _run(["test", "hirsel-code-admission", "--list", "--json", "--fixture", ext], compiler)
            assert rc == 0 and err == "", (ext, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="test", contract="read", exit_code=0)
            listed = [row["definition"] for row in doc["result"]["tests"]]
            assert len(listed) == 28, (ext, len(listed))
            assert "local/hirsel_code_admission@0/publication/pinned_box" in listed, listed
        rc, out, err = _run(["test", "hirsel-code-admission", "--filter", "compute_", "--json", "--rerun",
                             "--fixture", f"wasm_laws={repo_wasm_laws}"], compiler)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="test", contract="execute", exit_code=0)
        assert doc["result"]["passed"] is True and doc["result"]["summary"]["passed"] == 25, doc
        assert doc["result"]["summary"]["cached"] == 0, doc
        if staged_rec.get("tasks_shell_digest"):
            rc, out, err = _run(["test", "hirsel-code-admission", "--json", "--rerun",
                                 "--fixture", f"wasm_laws={repo_wasm_laws}"], compiler)
            assert rc == 0 and err == "", (rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="test", contract="execute", exit_code=0)
            assert doc["result"]["passed"] is True and doc["result"]["summary"]["passed"] == 28, doc
        else:
            rc, out, err = _run(["test", "hirsel-code-admission", "--exact",
                                 "local/hirsel_code_admission@0/publication/pinned_box",
                                 "--json", "--rerun", "--fixture", f"wasm_laws={repo_wasm_laws}"], compiler)
            assert rc == 70 and err == "", (rc, out, err)
            doc = json.loads(out)
            assert doc["v"] == 2 and doc["command"] == "test" and doc["contract"] == "execute" and doc["exit"] == 70, doc
            assert doc["exit_class"] == "forwarded" and doc["outcome"] == {"kind": "Refused", "effect": "none"}, doc
            assert (doc["result"] is None
                    and doc["error"]["message"] == "Tasks requires a staged live target shell (set HIRSEL_TARGET_SHELL_X86_64 and restage)"), doc

    # End-to-end Direct @test(wasm_laws: Dir) from an unrelated /tmp project directory:
    # absolute + cwd-relative --fixture, real box.wasm byte/SHA-256 verification,
    # read-only write refusal, escape & escaping-symlink refusals, and pure sibling execution.
    box_bytes = (repo_wasm_laws / "box.wasm").read_bytes() if has_repo_wasm else b"\x00asm\x01\x00\x00\x00box-fixture"
    box_sha256 = hashlib.sha256(box_bytes).hexdigest()
    box_len = len(box_bytes)
    with tempfile.TemporaryDirectory(prefix="unrelated-fixture-proj-") as tmp:
        root = Path(tmp)
        proj = root / "proj"
        proj.mkdir()
        rel_fx = root / "rel_wasm_laws"
        rel_fx.mkdir()
        (rel_fx / "box.wasm").write_bytes(box_bytes)
        (root / "outside.txt").write_text("secret-outside")
        os.symlink(root / "outside.txt", rel_fx / "escape_link")
        (proj / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "local/box_consumer",\n'
            '    version: "1.0.0",\n'
            '    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [\n'
            '        ("std", Toolchain(package: "std", major: 1, authority: [])),\n'
            '    ],\n'
            '    tests: Some(Tests(\n'
            '        sources: [("tests/laws.hirsel", "laws")],\n'
            '        grants: [],\n'
            '        runs: [],\n'
            '    )),\n'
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
        (proj / "tests").mkdir()
        (proj / "tests/laws.hirsel").write_text(
            'fn hex(digest: Inline[u8, 32]) -> String {\n'
            '    let digits = "0123456789abcdef"\n'
            '    let mut out = string.with_capacity(64)\n'
            '    for i in 0u64 .. 32 {\n'
            '        string.push(mut out, string.slice(digits, int.widen(digest[i] >> 4), int.widen(digest[i] >> 4) + 1))\n'
            '        string.push(mut out, string.slice(digits, int.widen(digest[i] & 15), int.widen(digest[i] & 15) + 1))\n'
            '    }\n'
            '    out\n'
            '}\n'
            '@test\n'
            'fn pure_sibling() -> Result[(), ()] {\n'
            '    assert(main.ok() == 1u64)\n'
            '    Ok(())\n'
            '}\n'
            '@test\n'
            'fn reads_box(wasm_laws: Dir) -> Result[(), String] waits {\n'
            '    let mut raw: Bytes = list.new()\n'
            '    let Ok(()) = std.file.read(wasm_laws, mut raw, "box.wasm") else {\n'
            '        return Error("could not read box.wasm")\n'
            '    }\n'
            f'    if list.len(raw) != {box_len}u64 {{ return Error("wrong box.wasm length") }}\n'
            f'    if hex(std.sha256.hash(raw)) != "{box_sha256}" {{ return Error("wrong box.wasm digest") }}\n'
            '    if let Ok(_) = std.file.write(wasm_laws, "should_fail.txt", b"nope") {\n'
            '        return Error("write to read-only fixture succeeded")\n'
            '    }\n'
            '    let mut escaped: Bytes = list.new()\n'
            '    if let Ok(_) = std.file.read(wasm_laws, mut escaped, "../outside.txt") {\n'
            '        return Error("parent escape succeeded")\n'
            '    }\n'
            '    if let Ok(_) = std.file.read(wasm_laws, mut escaped, "/etc/passwd") {\n'
            '        return Error("absolute read succeeded")\n'
            '    }\n'
            '    if let Ok(_) = std.file.read(wasm_laws, mut escaped, "escape_link") {\n'
            '        return Error("escaping symlink read succeeded")\n'
            '    }\n'
            '    Ok(())\n'
            '}\n'
        )
        abs_target = repo_wasm_laws if has_repo_wasm else rel_fx.resolve()
        for fx_spec, check_dir in ((f"wasm_laws={abs_target}", abs_target),
                                   ("wasm_laws=../rel_wasm_laws", rel_fx)):
            rc, out, err = _run(["test", ".", "--json", "--rerun", "--fixture", fx_spec], proj)
            assert rc == 0 and err == "", (fx_spec, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="test", contract="execute", exit_code=0)
            assert doc["result"]["passed"] is True and doc["result"]["summary"]["passed"] == 2, doc
            assert doc["result"]["summary"]["cached"] == 0, doc
            assert all(t["source"] == "executed" for t in doc["result"]["tests"]), doc
            assert not (check_dir / "should_fail.txt").exists()

        rc, out, err = _run(["--json", "test", ".", "--rerun", "--exact", "local/box_consumer@1/laws/reads_box",
                             "--fixture", f"wasm_laws={abs_target}"], proj)
        assert rc == 0 and err == "" and json.loads(out)["result"]["passed"] is True, (rc, out, err)
        rc, out, err = _run(["test", ".", "--rerun", "--exact", "local/box_consumer@1/laws/pure_sibling", "--json",
                             "--fixture", f"wasm_laws={abs_target}"], proj)
        assert rc == 0 and err == "" and json.loads(out)["result"]["passed"] is True, (rc, out, err)

    with tempfile.TemporaryDirectory(prefix="fixture-laws-") as tmp:
        ws = Path(tmp)
        files = dict(cli_dev_loop.workspace())
        files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(b"grants: [],", b"grants: [Tasks],")
        base_laws = (
            b'@test\n'
            b'fn pure() -> Result[(), ()] {\n'
            b'    assert(1u8 + 1u8 == 2u8)\n'
            b'    Ok(())\n'
            b'}\n'
            b'@test\n'
            b'fn pinned(wasm_laws: Dir, tasks: Tasks) -> Result[(), ()] waits {\n'
            b'    let _ = host.open(wasm_laws, "box.wasm", Read)\n'
            b'    let _ = tasks\n'
            b'    Ok(())\n'
            b'}\n'
        )
        files["app/tests/laws.hirsel"] = base_laws
        cli_dev_loop.write(ws, files)
        (ws / "fixtures/wasm_laws").mkdir(parents=True)
        (ws / "fixtures/wasm_laws/box.wasm").write_bytes(b"\x00asm\x01\x00\x00\x00")
        (ws / "not_a_dir").write_text("file")
        os.symlink(ws / "fixtures/wasm_laws", ws / "leaf_link")
        os.symlink(ws / "fixtures", ws / "mid_link")

        # Missing/unbound fixture refused.
        rc, out, err = _run(["test", "app", "--list", "--json"], ws)
        assert rc == 1 and "test parameters exceed declared test stream grants" in json.loads(out)["error"]["message"]

        # Valid local fixture list in both --json positions and normalized relative forms.
        for fx_path in ("fixtures/wasm_laws", "./fixtures/wasm_laws", "fixtures/wasm_laws/"):
            for args in (["test", "app", "--list", "--json", "--fixture", f"wasm_laws={fx_path}"],
                         ["--json", "test", "app", "--list", "--fixture", f"wasm_laws={fx_path}"]):
                rc, out, err = _run(args, ws)
                assert rc == 0 and err == "", (args, rc, out, err)
                doc = json.loads(out)
                assert_envelope(doc, command="test", contract="read", exit_code=0)
                names = [r["definition"] for r in doc["result"]["tests"]]
                assert names == ["local/app@1/laws/pinned", "local/app@1/laws/pure"], names

        # Pure test executes and passes under --fixture; Dir+Tasks test fails closed at exit 70.
        rc, out, err = _run(["test", "app", "--exact", "local/app@1/laws/pure", "--json",
                             "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="test", contract="execute", exit_code=0)
        assert doc["result"]["passed"] is True and doc["result"]["tests"][0]["definition"] == "local/app@1/laws/pure"

        if staged_rec.get("tasks_shell_digest"):
            rc, out, err = _run(["test", "app", "--exact", "local/app@1/laws/pinned", "--json",
                                 "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
            assert rc == 0 and err == "", (rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="test", contract="execute", exit_code=0)
            assert doc["result"]["passed"] is True and doc["result"]["tests"][0]["definition"] == "local/app@1/laws/pinned"
        else:
            rc, out, err = _run(["test", "app", "--exact", "local/app@1/laws/pinned", "--json",
                                 "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
            assert rc == 70 and err == "", (rc, out, err)
            msg = json.loads(out)["error"]["message"]
            assert msg == "Tasks requires a staged live target shell (set HIRSEL_TARGET_SHELL_X86_64 and restage)", msg

        # Syntax, bad name, and repeated fixture name refusals -> exit 2 invalid_input.
        for bad_arg, needle in (
            ("wasm_laws", "--fixture requires NAME=DIR"),
            ("=fixtures/wasm_laws", "one path component"),
            ("wasm_laws=", "--fixture requires NAME=DIR"),
            ("a/b=fixtures/wasm_laws", "one path component"),
            (".=fixtures/wasm_laws", "one path component"),
            ("..=fixtures/wasm_laws", "one path component"),
        ):
            rc, out, err = _run(["test", "app", "--list", "--json", "--fixture", bad_arg], ws)
            assert rc == 2 and err == "", (bad_arg, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="test", contract="read", exit_code=2)
            assert doc["error"]["code"] == "invalid_input" and needle in doc["error"]["message"], doc
            rc2, out2, err2 = _run(["test", "app", "--list", "--fixture", bad_arg], ws)
            assert rc2 == 2 and out2 == "" and needle in err2, (bad_arg, rc2, out2, err2)

        rc, out, err = _run(["test", "app", "--list", "--json",
                             "--fixture", "wasm_laws=fixtures/wasm_laws",
                             "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
        assert rc == 2 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="test", contract="read", exit_code=2)
        assert "duplicate test fixture wasm_laws" in doc["error"]["message"], doc

        # Missing dir, file, leaf symlink, intermediate symlink, magic link -> exit 1 invalid_input.
        for bad_dir in ("missing_dir", "not_a_dir", "leaf_link", "mid_link/wasm_laws", "/proc/self/fd/3"):
            rc, out, err = _run(["test", "app", "--list", "--json", "--fixture", f"wasm_laws={bad_dir}"], ws)
            assert rc == 1 and err == "", (bad_dir, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command="test", contract="read", exit_code=1)
            assert doc["error"]["code"] == "invalid_input" and doc["error"]["field"] == "fixture", doc

        # Unused / mismatched fixture -> exit 1.
        for fx_args in (("--fixture", "wrong=fixtures/wasm_laws"),
                        ("--fixture", "wasm_laws=fixtures/wasm_laws", "--fixture", "extra=fixtures/wasm_laws")):
            rc, out, err = _run(["test", "app", "--list", "--json", *fx_args], ws)
            assert rc == 1 and "unused test fixture" in json.loads(out)["error"]["message"], (fx_args, rc, out, err)

        # Overscoped non-matching test and overscoped dependency -> exit 1.
        (ws / "app/tests/laws.hirsel").write_bytes(
            base_laws + b"\n@test\nfn sneaky() { let opt: Option[Dir] = None; if let Some(d) = opt { let _ = d } }\n")
        rc, out, err = _run(["test", "app", "--list", "--json", "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
        assert rc == 1 and "member capability unsupported" in json.loads(out)["error"]["message"], (rc, out, err)
        (ws / "app/tests/laws.hirsel").write_bytes(base_laws)
        (ws / "lib/lib.hirsel").write_bytes(files["lib/lib.hirsel"] + b"\npub fn dep_dir(d: Dir) { let _ = d }\n")
        rc, out, err = _run(["test", "app", "--list", "--json", "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
        assert rc == 1 and "member capability unsupported" in json.loads(out)["error"]["message"], (rc, out, err)
        # Dependency using task.* without authority: [Tasks] stays refused even when app tests declare grants: [Tasks].
        (ws / "lib/lib.hirsel").write_bytes(
            files["lib/lib.hirsel"] + b"\npub fn dep_task_call() waits { let opt: Option[Task[()]] = None; if let Some(take h) = take opt { let _ = task.join(take h) } }\n")
        rc, out, err = _run(["test", "app", "--list", "--json", "--fixture", "wasm_laws=fixtures/wasm_laws"], ws)
        assert rc == 1 and "member capability unsupported" in json.loads(out)["error"]["message"], (rc, out, err)
        (ws / "lib/lib.hirsel").write_bytes(files["lib/lib.hirsel"])
        # Tests using task.* or Tasks parameter without grants: [Tasks] stay refused.
        (ws / "app/hirsel.hcfg").write_bytes(files["app/hirsel.hcfg"].replace(b"grants: [Tasks],", b"grants: [],"))
        (ws / "app/tests/laws.hirsel").write_bytes(
            b"@test\nfn ungranted_task_call() waits { let opt: Option[Task[()]] = None; if let Some(take h) = take opt { let _ = task.join(take h) } }\n")
        rc, out, err = _run(["test", "app", "--list", "--json"], ws)
        assert rc == 1 and "member capability unsupported" in json.loads(out)["error"]["message"], (rc, out, err)
        (ws / "app/tests/laws.hirsel").write_bytes(b"@test\nfn ungranted_task_param(t: Tasks) { let _ = t }\n")
        rc, out, err = _run(["test", "app", "--list", "--json"], ws)
        assert rc == 1 and "test parameters exceed declared test stream grants" in json.loads(out)["error"]["message"], (rc, out, err)


def verify_test_rerun(*, require_repo_wasm_laws: bool = False) -> None:
    compiler = ROOT / "compiler"
    for args in (
        ["test", "hirsel-core-diag", "--json", "--rerun"],
        ["--json", "test", "hirsel-core-diag", "--rerun"],
    ):
        rc, out, err = _run(args, compiler)
        assert rc == 0 and err == "", (args, rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="test", contract="execute", exit_code=0)
        assert doc["result"]["passed"] is True, doc
        assert doc["result"]["summary"] == {"passed": 4, "failed": 0, "timed_out": 0, "cached": 0, "not_run": 0}, doc
        assert all(row["source"] == "executed" and row["wall_ms"] >= 0 for row in doc["result"]["tests"]), doc

    rc, out, err = _run(["test", "hirsel-core-diag", "--json", "--rerun", "--filter", "law_headings"], compiler)
    assert rc == 0 and err == "", (rc, out, err)
    doc = json.loads(out)
    assert [row["definition"] for row in doc["result"]["tests"]] == [
        "hirsel.ai/core_diag@1/laws/law_headings_and_fences"
    ], doc

    rc, out, err = _run([
        "test", "hirsel-core-diag", "--json", "--rerun",
        "--exact", "hirsel.ai/core_diag@1/laws/law_headings_and_fences",
    ], compiler)
    assert rc == 0 and err == "", (rc, out, err)
    assert len(json.loads(out)["result"]["tests"]) == 1, out

    rc, out, err = _run(["test", "hirsel-core-diag", "--list", "--json", "--rerun"], compiler)
    assert rc == 0 and err == "", (rc, out, err)
    listed = json.loads(out)
    assert_envelope(listed, command="test", contract="read", exit_code=0)
    assert listed["result"]["mode"] == "list" and len(listed["result"]["tests"]) == 4, listed

    for bad_args in (
        ["test", "hirsel-core-diag", "--rerun", "--bogus"],
        ["test", "hirsel-core-diag", "--rerun=1"],
    ):
        rc, out, err = _run(bad_args, compiler)
        assert rc == 2 and "unknown option" in err, (bad_args, rc, out, err)

    rc, out, err = _run(["test", "hirsel-core-diag", "--json", "--rerun", "--filter", "does_not_exist"], compiler)
    assert rc == 2 and err == "", (rc, out, err)
    no_tests = json.loads(out)
    assert_envelope(no_tests, command="test", contract="execute", exit_code=2)
    assert no_tests["error"]["code"] == "no_tests", no_tests

    rc, out, err = _run(["test", "hirsel-core-diag", "--rerun", "--backend", "eval"], compiler)
    assert rc == 2 and "--backend eval is unavailable" in err, (rc, out, err)

    with tempfile.TemporaryDirectory(prefix="rerun-fail-") as tmp:
        ws = Path(tmp)
        files = dict(cli_dev_loop.workspace())
        files["app/tests/laws.hirsel"] = b"@test\nfn rejected() -> Result[(), ()] { Error(()) }\n"
        cli_dev_loop.write(ws, files)
        expected_repro = "hirsel test app --exact local/app@1/laws/rejected --rerun"
        rc, out, err = _run(["test", "app", "--rerun"], ws)
        assert rc == 1 and err == "", (rc, out, err)
        assert f"repro: {expected_repro}\n" in out, out
        rc, out, err = _run(["test", "app", "--rerun", "--json"], ws)
        assert rc == 1 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="test", contract="execute", exit_code=1)
        assert doc["result"]["tests"][0]["source"] == "executed", doc
        assert doc["result"]["tests"][0]["repro"] == expected_repro, doc
        assert doc["error"]["message"] == "1 failed, 0 timed out", doc

    has_issued = (
        (ROOT / "core/programs/wasm_laws/box.wasm").is_file()
        and (ROOT / "core/hosts/net").is_dir()
        and (ROOT / "tools/tests/issued_admission.py").is_file()
    )
    if require_repo_wasm_laws:
        assert has_issued, "missing issued_admission repo inputs"
    if has_issued:
        proc = subprocess.run(
            [sys.executable, "-B", "-m", "tools.tests.issued_admission", str(_hirsel_path()), "--json"],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        assert proc.returncode == 0 and proc.stderr == "", (proc.returncode, proc.stdout, proc.stderr)
        doc = json.loads(proc.stdout)
        assert_envelope(doc, command="test", contract="execute", exit_code=0)
        assert doc["result"]["passed"] is True and doc["result"]["summary"] == {
            "passed": 1, "failed": 0, "timed_out": 0, "cached": 0, "not_run": 0,
        }, doc
        row = doc["result"]["tests"][0]
        assert row["definition"] == "local/hirsel_code_admission@0/net_host/admission_checks_the_issued_root_before_activation", row
        assert row["passed"] is True and row["source"] == "executed" and row["engine"] == "direct", row


def verify_test_parallel() -> None:
    with tempfile.TemporaryDirectory(prefix="parallel-laws-") as tmp:
        ws = Path(tmp)
        files = dict(cli_dev_loop.workspace())
        laws = []
        for k in range(8):
            laws.append(
                f"@test\n"
                f"fn a_slow_{k:02d}() -> Result[(), ()] {{\n"
                f"    let mut x = 0u64\n"
                f"    for i in 0u64 .. 250000000u64 {{\n"
                f"        x = x + (i & 1u64)\n"
                f"    }}\n"
                f"    assert(x == 125000000u64)\n"
                f"    Ok(())\n"
                f"}}\n"
            )
        for k in range(6):
            laws.append(
                f"@test\n"
                f"fn b_fast_{k:02d}() -> Result[(), ()] {{\n"
                f"    assert({k}u64 + 1u64 == {k + 1}u64)\n"
                f"    Ok(())\n"
                f"}}\n"
            )
        files["app/tests/laws.hirsel"] = "\n".join(laws).encode()
        cli_dev_loop.write(ws, files)

        expected_defs = (
            [f"local/app@1/laws/a_slow_{k:02d}" for k in range(8)]
            + [f"local/app@1/laws/b_fast_{k:02d}" for k in range(6)]
        )

        t0 = time.monotonic()
        rc1, out1, err1 = _run(["test", "app", "-j", "1", "--json", "--rerun"], ws)
        dt1 = time.monotonic() - t0
        assert rc1 == 0 and err1 == "", (rc1, out1, err1)
        doc1 = json.loads(out1)
        assert_envelope(doc1, command="test", contract="execute", exit_code=0)
        assert [t["definition"] for t in doc1["result"]["tests"]] == expected_defs
        assert doc1["result"]["summary"] == {"passed": 14, "failed": 0, "timed_out": 0, "cached": 0, "not_run": 0}

        t0 = time.monotonic()
        rc8, out8, err8 = _run(["test", "app", "-j", "8", "--json", "--rerun"], ws)
        dt8 = time.monotonic() - t0
        assert rc8 == 0 and err8 == "", (rc8, out8, err8)
        doc8 = json.loads(out8)
        assert_envelope(doc8, command="test", contract="execute", exit_code=0)
        assert [t["definition"] for t in doc8["result"]["tests"]] == expected_defs
        assert doc8["result"]["summary"] == doc1["result"]["summary"]
        # Parallel execution must run materially faster than serial and never starve fast slots.
        if (os.cpu_count() or 1) >= 4:
            assert dt8 < dt1, f"expected -j 8 ({dt8:.2f}s) < -j 1 ({dt1:.2f}s)"
        fast_walls = [float(t["wall_ms"]) for t in doc8["result"]["tests"] if "b_fast_" in t["definition"]]
        assert all(w < 2000.0 for w in fast_walls), fast_walls

        rc_txt1, txt1, err_txt1 = _run(["test", "app", "-j", "1", "--rerun"], ws)
        rc_txt8, txt8, err_txt8 = _run(["test", "app", "-j", "8", "--rerun"], ws)
        assert rc_txt1 == 0 and err_txt1 == "" and rc_txt8 == 0 and err_txt8 == ""
        assert re.findall(r"^pass executed ([^\s]+)", txt1, re.M) == expected_defs
        assert re.findall(r"^pass executed ([^\s]+)", txt8, re.M) == expected_defs

        # Concurrent --fixture fd-8 read-only handoff across parallel workers.
        fx_dir = ws / "fixtures/fx"
        fx_dir.mkdir(parents=True)
        (fx_dir / "hello.txt").write_bytes(b"parallel-fixture-ok")
        fx_laws = []
        for k in range(8):
            fx_laws.append(
                f"@test\n"
                f"fn fx_{k:02d}(fx: Dir) -> Result[(), String] waits {{\n"
                f"    let Ok(take mut f) = host.open(fx, \"hello.txt\", Read) else {{\n"
                f"        return Error(\"open failed\")\n"
                f"    }}\n"
                f"    let mut buf: Bytes = list.new()\n"
                f"    list.reserve(mut buf, 64)\n"
                f"    let Ok(n) = host.read_at(mut f, 0, mut buf) else {{ return Error(\"read failed\") }}\n"
                f"    if n != 19u64 || buf[0] != b'p' || buf[18] != b'k' {{ return Error(\"bad bytes\") }}\n"
                f"    if let Ok(_) = host.open(fx, \"nope.txt\", CreateNew) {{\n"
                f"        return Error(\"write succeeded\")\n"
                f"    }}\n"
                f"    Ok(())\n"
                f"}}\n"
            )
        (ws / "app/tests/laws.hirsel").write_text("\n".join(fx_laws))
        rc_fx, out_fx, err_fx = _run(
            ["test", "app", "-j", "8", "--json", "--rerun", "--fixture", "fx=fixtures/fx"], ws,
        )
        assert rc_fx == 0 and err_fx == "", (rc_fx, out_fx, err_fx)
        doc_fx = json.loads(out_fx)
        assert_envelope(doc_fx, command="test", contract="execute", exit_code=0)
        assert doc_fx["result"]["summary"] == {"passed": 8, "failed": 0, "timed_out": 0, "cached": 0, "not_run": 0}
        assert [t["definition"] for t in doc_fx["result"]["tests"]] == [f"local/app@1/laws/fx_{k:02d}" for k in range(8)]
        assert not (fx_dir / "nope.txt").exists()

        # Per-test --test-timeout enforcement kills hanging tests while passing fast siblings.
        (ws / "app/tests/laws.hirsel").write_text(
            "@test\nfn a_fast() -> Result[(), ()] { Ok(()) }\n"
            "@test\nfn b_hang() -> Result[(), ()] { loop {} }\n"
            "@test\nfn c_fast() -> Result[(), ()] { Ok(()) }\n"
        )
        t0 = time.monotonic()
        rc_to, out_to, err_to = _run(["test", "app", "-j", "3", "--test-timeout", "1", "--json", "--rerun"], ws)
        dt_to = time.monotonic() - t0
        assert rc_to == 1 and err_to == "" and dt_to < 10.0, (rc_to, dt_to, out_to, err_to)
        doc_to = json.loads(out_to)
        assert_envelope(doc_to, command="test", contract="execute", exit_code=1)
        assert doc_to["result"]["summary"] == {"passed": 2, "failed": 0, "timed_out": 1, "cached": 0, "not_run": 0}, doc_to
        assert doc_to["error"]["message"] == "0 failed, 1 timed out", doc_to
        rows_to = doc_to["result"]["tests"]
        assert [r["definition"] for r in rows_to] == [
            "local/app@1/laws/a_fast",
            "local/app@1/laws/b_hang",
            "local/app@1/laws/c_fast",
        ], rows_to
        assert rows_to[0]["passed"] is True and rows_to[0]["timed_out"] is False
        assert rows_to[1]["passed"] is False and rows_to[1]["timed_out"] is True
        assert rows_to[1]["repro"] == "hirsel test app --exact local/app@1/laws/b_hang --test-timeout 1 --rerun", rows_to[1]
        assert rows_to[2]["passed"] is True and rows_to[2]["timed_out"] is False

        rc_tot, out_tot, err_tot = _run(["test", "app", "-j", "3", "--test-timeout", "1", "--rerun"], ws)
        assert rc_tot == 1 and err_tot == "", (rc_tot, out_tot, err_tot)
        assert "timed out after 1s" in out_tot, out_tot
        assert "test result: 2 passed, 0 failed, 1 timed out, 0 cached, 0 not run" in out_tot, out_tot
        assert "repro: hirsel test app --exact local/app@1/laws/b_hang --test-timeout 1 --rerun\n" in out_tot, out_tot

        # Invalid -j and --test-timeout values refuse with exit 2 in both text and JSON.
        for bad_flags in (
            ["-j", "0"],
            ["-j", "abc"],
            ["-j"],
            ["--test-timeout", "0"],
            ["--test-timeout", "abc"],
            ["--test-timeout"],
        ):
            rc_j, out_j, err_j = _run(["test", "app", "--json", *bad_flags], ws)
            assert rc_j == 2 and err_j == "", (bad_flags, rc_j, out_j, err_j)
            doc_j = json.loads(out_j)
            assert_envelope(doc_j, command="test", contract="execute", exit_code=2)
            assert doc_j["error"]["code"] == "invalid_input", (bad_flags, doc_j)
            rc_t, out_t, err_t = _run(["test", "app", *bad_flags], ws)
            assert rc_t == 2 and err_t != "", (bad_flags, rc_t, out_t, err_t)


def verify_compiler_arm_flags() -> None:
    shell_path = _hirsel_path().parent / "toolchain" / "shell"
    with tempfile.TemporaryDirectory(prefix="compiler-arm-flags-") as tmp:
        d = Path(tmp)
        (d / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "local/flags",\n'
            '    version: "1.0.0",\n'
            '    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [],\n'
            '    program: Some(Program(module: Some("main"), grants: Some([]))),\n'
            '    tests: Some(Tests(sources: [("tests.hirsel", "tests")])),\n'
            ')\n'
        )
        (d / "hirsel.lock").write_text(
            '// hirsel.lock: written by hirsel; do not edit.\n'
            'pkg_v1.Lock(\n'
            '    packages: [\n'
            '        ("local/flags@1", LockRow(\n'
            '            kind: Member(\n'
            '                version: "1.0.0",\n'
            '                dir: ".",\n'
            '            ),\n'
            '            edges: [],\n'
            '        )),\n'
            '    ],\n'
            ')\n'
        )
        (d / "main.hirsel").write_text("pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        (d / "tests.hirsel").write_text("@test\nfn ok_law() -> Result[(), ()] { Ok(()) }\n")

        # 1. Positive host Direct invocations for --release, --target, --backend, --runtime.
        for args in (
            ["build", ".", "--release", "-o", "b_rel", "--json"],
            ["build", ".", "--target", "x86_64-unknown-linux-gnu", "--backend", "llvm", "-o", "b_llvm"],
            ["build", ".", "--backend", "cranelift", "--runtime", str(shell_path), "-o", "b_rt"],
            ["run", ".", "--release", "--backend", "llvm", "--target", "x86_64-unknown-linux-gnu", "--runtime", str(shell_path)],
            ["test", ".", "--release", "--backend", "cranelift,llvm", "--target", "x86_64-unknown-linux-gnu", "--runtime", str(shell_path), "--json"],
            ["test", ".", "--list", "--backend", "eval", "--json"],
        ):
            rc, out, err = _run(args, d)
            assert rc == 0, (args, rc, out, err)
        assert subprocess.run([str(d / "b_rel")], cwd=d, env={}).returncode == 0
        assert subprocess.run([str(d / "b_llvm")], cwd=d, env={}).returncode == 0
        assert subprocess.run([str(d / "b_rt")], cwd=d, env={}).returncode == 0

        # 2. --emit recipe + --recipe code-store round-trip and tamper refusal.
        rc, out, err = _run(["build", ".", "--emit", "recipe", "--code-store", "cs"], d)
        assert rc == 0 and err == "" and len(out.strip()) == 64, (rc, out, err)
        root_hash = out.strip()
        rc, out, err = _run(["build", ".", "--emit", "recipe", "--code-store", "cs", "--json"], d)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=0)
        assert doc["outcome"] == {"kind": "Published", "effect": "committed"}, doc
        assert doc["result"] == {"recipe": root_hash}, doc

        rc, out, err = _run(["build", "--recipe", root_hash, "--code-store", "cs", "-o", "from_recipe"], d)
        assert rc == 0 and err == "" and out == "built from_recipe\n", (rc, out, err)
        assert subprocess.run([str(d / "from_recipe")], cwd=d, env={}).returncode == 0

        rc, out, err = _run(["build", "--recipe", root_hash, "--code-store", "cs", "-o", "from_recipe_j", "--json"], d)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=0)
        assert doc["outcome"] == {"kind": "Built", "effect": "committed"}, doc
        assert doc["result"]["native"]["executable"] == "from_recipe_j", doc
        assert subprocess.run([str(d / "from_recipe_j")], cwd=d, env={}).returncode == 0

        recipe_file = d / "cs" / "recipes" / root_hash
        raw = recipe_file.read_bytes()
        recipe_file.write_bytes(raw[:-1] + bytes([raw[-1] ^ 1]))
        rc, out, err = _run(["build", "--recipe", root_hash, "--code-store", "cs", "-o", "tampered"], d)
        assert rc == 2 and "digest mismatch" in err and not (d / "tampered").exists(), (rc, out, err)

        # 3. Validation refusals (target, backend, runtime, recipe, non-App --member, --remote policy).
        for args, cmd, contract, needle in (
            (["build", ".", "--target", "bogus-triple", "--json"], "build", "execute", "unsupported native target"),
            (["build", ".", "--target", "aarch64-apple-ios", "--json"], "build", "execute", "Xcode-signed app bundle"),
            (["build", ".", "--target", "aarch64-unknown-linux-gnu", "--json"], "build", "execute", "no staged target shell"),
            (["run", ".", "--target", "aarch64-unknown-linux-gnu", "--json"], "run", "execute", "cannot be executed on host"),
            (["build", ".", "--backend", "bogus", "--json"], "build", "execute", "expected cranelift or llvm"),
            (["test", ".", "--backend", "eval", "--json"], "test", "execute", "--backend eval is unavailable"),
            (["test", ".", "--backend", "cranelift,cranelift", "--json"], "test", "execute", "duplicate test backend"),
            (["build", ".", "--runtime", "main.hirsel", "--json"], "build", "execute", "does not match the pinned native Direct target shell"),
            (["build", ".", "--runtime", "missing.shell", "--json"], "build", "execute", "cannot read --runtime"),
            (["build", "--recipe", "nothex", "--code-store", "cs", "--json"], "build", "execute", "64 lowercase hex"),
            (["build", "--recipe", root_hash, "--json"], "build", "execute", "--recipe requires --code-store DIR"),
            (["build", ".", "--recipe", root_hash, "--code-store", "cs", "--json"], "build", "execute", "--recipe supplies source, target, limits and grants"),
            (["build", ".", "--member", "web", "--json"], "build", "execute", "APP-SELECT: --member selects an App member"),
            (["run", ".", "--member", "web", "--json"], "run", "execute", "APP-SELECT: --member selects an App member"),
            (["build", ".", "--remote", "https://builder.example", "--json"], "build", "execute", "build --remote requires --release"),
            (["build", ".", "--release", "--remote", "https://builder.example", "--target", "x86_64-unknown-linux-gnu", "--json"], "build", "execute", "is unavailable with build --remote"),
            (["test", ".", "--remote", "https://runner.example", "--workspace", "--json"], "test", "execute", "is unavailable with test --remote"),
        ):
            rc, out, err = _run(args, d)
            assert rc == 2 and err == "", (args, rc, out, err)
            doc = json.loads(out)
            assert_envelope(doc, command=cmd, contract=contract, exit_code=2)
            assert doc["error"]["code"] == "invalid_input" and needle in doc["error"]["message"], (args, doc)

        # 4. Fail-closed ungranted --remote on build and test (exit 69 blocked/unavailable).
        for args, cmd, needle in (
            (["build", ".", "--release", "--remote", "https://builder.example", "--json"], "build", "remote builder unavailable"),
            (["test", ".", "--remote", "https://runner.example", "--json"], "test", "remote test runner unavailable"),
        ):
            rc, out, err = _run(args, d)
            assert rc == 69 and err == "", (args, rc, out, err)
            doc = json.loads(out)
            assert doc["v"] == 2 and doc["command"] == cmd and doc["contract"] == "execute", doc
            assert doc["exit"] == 69 and doc["exit_class"] == "blocked", doc
            assert doc["outcome"] == {"kind": "Blocked", "effect": "none"}, doc
            assert doc["error"]["code"] == "unavailable" and doc["error"]["retry"] == {"kind": "read"}, doc
            assert needle in doc["error"]["message"], doc
            assert doc["diagnostics"][0]["kind"] == "transport" and doc["diagnostics"][0]["code"] == "unavailable", doc

        # 5. build --remote refuses when app.hirsel applies.
        (d / "app.hirsel").write_text("// stub app\n")
        rc, out, err = _run(["build", ".", "--release", "--remote", "https://builder.example", "--json"], d)
        assert rc == 2 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert_envelope(doc, command="build", contract="execute", exit_code=2)
        assert "an App build takes no --remote" in doc["error"]["message"], doc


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
        verify_acceptance_cases()
        verify_compiler_arm_flags()
        verify_test_fixtures(require_repo_wasm_laws=require_repo_wasm_laws)
        verify_test_rerun(require_repo_wasm_laws=require_repo_wasm_laws)
        verify_test_parallel()
        lsp_dev_laws.verify_lsp(resolved)
    finally:
        _ACTIVE_HIRSEL = prior


if __name__ == "__main__":
    verify_all(
        sys.argv[1] if len(sys.argv) > 1 else "hirsel-cli-args",
        require_repo_wasm_laws=True,
        hirsel=ensure_staged_hirsel(),
    )
    print("check_build_json_laws passed")
