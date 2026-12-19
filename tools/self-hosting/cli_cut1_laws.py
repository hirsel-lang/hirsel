"""Focused native CLI laws for Domino 4 Cut 1 wired arms in standalone native `hirsel`."""

import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import dev_entry

HIRSEL = dev_entry.staged_binary()


def _put_bytes(b: bytes) -> bytes:
    return struct.pack("<I", len(b)) + b


def _put_str(s: str) -> bytes:
    return _put_bytes(s.encode("utf-8"))


def _make_manifest(grants=("Clock", "Dir=."), version=13, trailing=b"") -> bytes:
    digest = bytes([0x11] * 32)
    release = bytes([0x22] * 32)
    recipe = bytes([0x33] * 32)
    entry_rev = bytes([0x44] * 32)
    hook_rev = bytes([0x55] * 32)
    out = bytearray()
    out += struct.pack("<II", 0xFFFFFFFF, version)
    out += _put_bytes(digest)
    out += _put_str("x86_64-unknown-linux-gnu")
    out += struct.pack("<Q", 4096)
    out += _put_bytes(b"")
    out += struct.pack("<I", 2)
    # entry 0: compute
    out += struct.pack("<I", 0)
    out += _put_bytes(b"\x03local/app@1/main/ping")
    out += _put_bytes(b"") + _put_bytes(b"")
    out += struct.pack("<I", 0)
    out += struct.pack("<Q", 1024)
    out += struct.pack("<I", 0)
    out += struct.pack("<QQ", 0xDEAD, 0xBEEF)
    out += _put_bytes(entry_rev)
    # entry 1: transact
    out += struct.pack("<I", 1)
    out += _put_bytes(b"\x03local/app@1/main/write")
    out += _put_bytes(b"") + _put_bytes(b"")
    out += struct.pack("<II", 1, 0)
    out += struct.pack("<Q", 2048)
    out += struct.pack("<I", 0)
    out += struct.pack("<QQ", 0x1234, 0x5678)
    out += _put_bytes(b"")
    # 0 tables, 0 bindings
    out += struct.pack("<II", 0, 0)
    # 1 hook: connect
    out += struct.pack("<I", 1)
    out += struct.pack("<I", 0)
    out += _put_bytes(b"\x03local/app@1/main/on_connect")
    out += _put_bytes(hook_rev)
    out += struct.pack("<QQ", 65536, 100000)
    # 0 host_entries, sizing=None
    out += struct.pack("<II", 0, 0)
    # suffix
    out += _put_bytes(release)
    out += struct.pack("<I", len(grants))
    for g in grants:
        out += _put_str(g)
    out += struct.pack("<Q", 16777216)
    out += _put_bytes(recipe)
    out += trailing
    return bytes(out)


def check_settings_describe() -> None:
    op = (ROOT / "docs/operator-settings.md").read_bytes()
    launch = (ROOT / "docs/launch-settings.md").read_bytes()
    r = subprocess.run([str(HIRSEL), "settings", "describe"], capture_output=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (0, op + b"\n" + launch, b""), (r.returncode, len(r.stdout), r.stderr)
    r = subprocess.run([str(HIRSEL), "settings", "describe", "launch"], capture_output=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (0, launch, b""), (r.returncode, len(r.stdout), r.stderr)
    r = subprocess.run([str(HIRSEL), "settings", "describe", "bogus"], capture_output=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (2, b"", b"hirsel: unknown settings owner: bogus\n"), r


def check_simple_namespaces() -> None:
    for cmd in (
        ["settings"], ["config"], ["data"], ["docs"], ["manifest"], ["cache"], ["cache", "verdict"],
        ["assets"], ["registry"], ["registry", "ci"], ["fleet"], ["host"], ["host", "quota"],
        ["store"], ["sdk"], ["tape"], ["dev", "link"], ["toolchain"], ["toolchain", "setup"],
        ["toolchain", "override"], ["op"], ["secret"], ["front"],
    ):
        r = subprocess.run([str(HIRSEL), *cmd], capture_output=True, timeout=30)
        assert r.returncode == 0 and r.stderr == b"" and b"Usage:" in r.stdout, (cmd, r.returncode, r.stderr)
        rj = subprocess.run([str(HIRSEL), *cmd, "--help", "--json"], capture_output=True, timeout=30)
        assert rj.returncode == 0 and rj.stderr == b"", (cmd, rj.returncode, rj.stderr)
        env = json.loads(rj.stdout)
        assert env["exit"] == 0, (cmd, env)


def check_manifest_show() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        r = subprocess.run([str(HIRSEL), "manifest", "show"], cwd=cwd, capture_output=True, timeout=30)
        assert (r.returncode, r.stderr) == (2, b"hirsel: manifest show requires a path\n"), r
        r = subprocess.run([str(HIRSEL), "manifest", "show", "missing.bin"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"No such file or directory" in r.stderr, r
        for name, magic, label in (
            ("elf", b"\x7fELF" + b"\x00" * 16, b"ELF executable"),
            ("macho64", b"\xcf\xfa\xed\xfe" + b"\x00" * 16, b"Mach-O executable"),
            ("machofat", b"\xca\xfe\xba\xbe" + b"\x00" * 16, b"Mach-O executable"),
        ):
            (cwd / name).write_bytes(magic)
            r = subprocess.run([str(HIRSEL), "manifest", "show", name], cwd=cwd, capture_output=True, timeout=30)
            assert r.returncode == 2 and label in r.stderr and b"build --manifest" in r.stderr, (name, r)

        (cwd / "good.manifest").write_bytes(_make_manifest())
        r = subprocess.run([str(HIRSEL), "manifest", "show", "good.manifest"], cwd=cwd, capture_output=True, timeout=30)
        want = (
            f"recipe {'33' * 32}\n"
            f"release {'22' * 32}\n"
            f"digest {'11' * 32}\n"
            "target x86_64-unknown-linux-gnu\n"
            "n_place 4096\n"
            "root_limit 16777216\n"
            "grant Clock\n"
            "grant Dir=.\n"
            f"entry compute local/app@1/main/ping dead beef {'44' * 32}\n"
            "entry transact local/app@1/main/write 1234 5678 unavailable\n"
            f"hook connect local/app@1/main/on_connect {'55' * 32} 65536 100000\n"
        ).encode()
        assert (r.returncode, r.stdout, r.stderr) == (0, want, b""), (r.returncode, r.stdout, r.stderr)

        (cwd / "unsorted.manifest").write_bytes(_make_manifest(grants=("Dir=.", "Clock")))
        r = subprocess.run([str(HIRSEL), "manifest", "show", "unsorted.manifest"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"out of order" in r.stderr, r

        (cwd / "badver.manifest").write_bytes(_make_manifest(version=9))
        r = subprocess.run([str(HIRSEL), "manifest", "show", "badver.manifest"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"unsupported describe layout version 9" in r.stderr, r

        (cwd / "trailing.manifest").write_bytes(_make_manifest(trailing=b"\x00"))
        r = subprocess.run([str(HIRSEL), "manifest", "show", "trailing.manifest"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"trailing bytes" in r.stderr, r


def check_config_vector_package() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        r = subprocess.run([str(HIRSEL), "config", "vector-package"], cwd=cwd, capture_output=True, timeout=30)
        assert r.returncode == 2 and b"PACKAGE.hcfg VECTOR.hcfg ABSOLUTE_FIXTURE_DIR" in r.stderr, r

        pkg = (
            'pkg_v1.Package(\n'
            '    name: "local/demo",\n'
            '    version: "0.1.0",\n'
            '    min_hirsel: "0.4.4",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [\n'
            '        ("std", Toolchain(package: "std", major: 1, authority: [])),\n'
            '    ],\n'
            ')\n'
        )
        vec = (
            'pkg_v1.VectorTests(\n'
            '    tests: Tests(\n'
            '        sources: [("vec_tests.hirsel", "vec_tests")],\n'
            '        runs: [],\n'
            '        grants: [ReadOnlyDir("fixtures"), Clock],\n'
            '    ),\n'
            '    dependencies: [\n'
            '        ("alpha", Path(package: "local/alpha", major: 0, path: "../alpha", authority: [])),\n'
            '        ("std", Toolchain(package: "std", major: 1, authority: [])),\n'
            '    ],\n'
            ')\n'
        )
        (cwd / "hirsel.hcfg").write_text(pkg)
        (cwd / "vector.hcfg").write_text(vec)

        # Valid composition rewrites ReadOnlyDir("fixtures"), inserts tests + sorted alpha dep, accepts matching std dep.
        r = subprocess.run(
            [str(HIRSEL), "config", "vector-package", "hirsel.hcfg", "vector.hcfg", "/abs/path/fixtures"],
            cwd=cwd, capture_output=True, text=True, timeout=30,
        )
        assert r.returncode == 0 and r.stderr == "", (r.returncode, r.stdout, r.stderr)
        assert 'ReadOnlyDir("/abs/path/fixtures")' in r.stdout, r.stdout
        assert 'tests: Some(Tests(' in r.stdout, r.stdout
        assert r.stdout.index('"alpha"') < r.stdout.index('"std"'), r.stdout
        # Composed output must itself pass `data check` and `config export --json`.
        (cwd / "composed.hcfg").write_text(r.stdout)
        chk = subprocess.run([str(HIRSEL), "data", "check", "composed.hcfg"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert chk.returncode == 0 and chk.stdout == "composed.hcfg: valid\n", (chk.returncode, chk.stdout, chk.stderr)

        # Reject relative fixture dir.
        r = subprocess.run(
            [str(HIRSEL), "config", "vector-package", "hirsel.hcfg", "vector.hcfg", "rel/fixtures"],
            cwd=cwd, capture_output=True, text=True, timeout=30,
        )
        assert r.returncode == 2 and "expected an absolute vector directory" in r.stderr, r

        # Reject mismatched fixture basename.
        r = subprocess.run(
            [str(HIRSEL), "config", "vector-package", "hirsel.hcfg", "vector.hcfg", "/abs/path/other"],
            cwd=cwd, capture_output=True, text=True, timeout=30,
        )
        assert r.returncode == 2 and 'unexpected vector directory "fixtures"' in r.stderr, r

        # Reject DirView grant in vector tests.
        (cwd / "dirview.hcfg").write_text(
            'pkg_v1.VectorTests(tests: Tests(sources: [], runs: [], grants: [DirView(path: "fixtures", rights: [Read])]), dependencies: [])\n'
        )
        r = subprocess.run(
            [str(HIRSEL), "config", "vector-package", "hirsel.hcfg", "dirview.hcfg", "/abs/path/fixtures"],
            cwd=cwd, capture_output=True, text=True, timeout=30,
        )
        assert r.returncode == 2 and "DirView" in r.stderr, r

        # Reject conflicting dependency alias.
        (cwd / "conflict.hcfg").write_text(
            'pkg_v1.VectorTests(\n'
            '    tests: Tests(sources: [], runs: [], grants: []),\n'
            '    dependencies: [("std", Path(package: "local/std", major: 1, path: "../std", authority: []))],\n'
            ')\n'
        )
        r = subprocess.run(
            [str(HIRSEL), "config", "vector-package", "hirsel.hcfg", "conflict.hcfg", "/abs/path/fixtures"],
            cwd=cwd, capture_output=True, text=True, timeout=30,
        )
        assert r.returncode == 2 and "conflicts with the package" in r.stderr, r


def check_data_check() -> None:
    # 1. Valid repo manifest (text + JSON)
    r = subprocess.run([str(HIRSEL), "data", "check", "core/std/hirsel.hcfg"], cwd=ROOT, capture_output=True, text=True, timeout=30)
    assert (r.returncode, r.stdout, r.stderr) == (0, "core/std/hirsel.hcfg: valid\n", ""), r
    rj = subprocess.run([str(HIRSEL), "data", "check", "core/std/hirsel.hcfg", "--json"], cwd=ROOT, capture_output=True, text=True, timeout=30)
    assert rj.returncode == 0 and rj.stderr == "", rj
    env = json.loads(rj.stdout)
    assert env["v"] == 2 and env["command"] == "data check" and env["contract"] == "read" and env["exit"] == 0, env
    assert env["result"]["verdict"] == "valid" and env["result"]["root"] == "pkg_v1.Package", env

    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        # Missing FILE
        r = subprocess.run([str(HIRSEL), "data", "check", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert r.returncode == 2 and json.loads(r.stdout)["error"]["code"] == "invalid_input", r

        # Unknown field with spelling fix edit + hint (text + JSON)
        valid_pkg = (
            'pkg_v1.Package(\r\n'
            '  name: "local/app",\r\n'
            '  version: "0.1.0",\r\n'
            '  charge: ChargeV1,\r\n'
            '  sources: [("main.hirsel", "main")],\r\n'
            '  dependencies: [],\r\n'
            ')\r\n'
        )
        typo_pkg = valid_pkg.replace("name:", "nmae:")
        (cwd / "hirsel.hcfg").write_text(typo_pkg)
        rt = subprocess.run([str(HIRSEL), "data", "check", "hirsel.hcfg"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert rt.returncode == 1 and "data.unknown_field" in rt.stdout and "did you mean `name`?" in rt.stdout, rt
        rj = subprocess.run([str(HIRSEL), "data", "check", "hirsel.hcfg", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert rj.returncode == 1 and rj.stderr == "", rj
        env = json.loads(rj.stdout)
        assert env["exit"] == 1 and env["exit_class"] == "negative" and env["error"]["code"] == "data_invalid", env
        diag = [d for d in env["diagnostics"] if d["rule"] == "data.unknown_field"][0]
        assert diag["primary"]["line"] == 2 and diag["primary"]["column"] == 3, diag
        edit = diag["fixes"][0]["edits"][0]
        assert edit["old"] == "nmae" and edit["text"] == "name", edit
        s, e = edit["span"]["start"], edit["span"]["end"]
        fixed = typo_pkg[:s] + edit["text"] + typo_pkg[e:]
        assert fixed == valid_pkg, (fixed, valid_pkg)

        # Hook-invalid document (check_package fires)
        (cwd / "bad_hook.hcfg").write_text(
            'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], compute: Some(Compute(wire_bytes: 0)))\n'
        )
        rh = subprocess.run([str(HIRSEL), "data", "check", "bad_hook.hcfg", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert rh.returncode == 1, rh
        henv = json.loads(rh.stdout)
        assert henv["result"]["issues"][0]["code"] == "compute.wire_bytes", henv

        # Wrong nominal root for role-specific filename config.hcfg
        (cwd / "config.hcfg").write_text('exec_v1.Policy(profiles: [])\n')
        rw = subprocess.run([str(HIRSEL), "data", "check", "config.hcfg", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert rw.returncode == 1 and json.loads(rw.stdout)["result"]["issues"][0]["code"] == "data.root", rw

        # Unresolved custom root (no workspace in separate empty dir -> data.root.no_workspace, exit 4)
        solo = cwd / "solo"
        solo.mkdir()
        (solo / "custom.hcfg").write_text("custom_v1.Thing()\n")
        ru = subprocess.run([str(HIRSEL), "data", "check", "custom.hcfg", "--json"], cwd=solo, capture_output=True, text=True, timeout=30)
        assert ru.returncode == 4 and ru.stderr == "", ru
        uenv = json.loads(ru.stdout)
        assert uenv["exit"] == 4 and uenv["exit_class"] == "needs_flag" and uenv["error"]["code"] == "data_root_unresolved", uenv
        assert uenv["result"]["unresolved"]["code"] == "data.root.no_workspace", uenv


def check_version_and_upgrade() -> None:
    # `version` text output
    rv = subprocess.run([str(HIRSEL), "version"], capture_output=True, text=True, timeout=30)
    assert rv.returncode == 0 and rv.stderr == "", rv
    assert rv.stdout.startswith("hirsel 0.0.0-dev\n") and "\ntarget x86_64-unknown-linux-gnu\n" in rv.stdout, rv.stdout
    assert "\ninstall unknown\nreceipt none\n" in rv.stdout, rv.stdout

    # `version --json` v2 read envelope
    rvj = subprocess.run([str(HIRSEL), "version", "--json"], capture_output=True, text=True, timeout=30)
    assert rvj.returncode == 0 and rvj.stderr == "", rvj
    venv = json.loads(rvj.stdout)
    assert venv["v"] == 2 and venv["command"] == "version" and venv["contract"] == "read" and venv["exit"] == 0, venv
    assert venv["result"]["version"] == "0.0.0-dev" and venv["result"]["target"] == "x86_64-unknown-linux-gnu", venv
    assert venv["result"]["install_method"] == "unknown" and len(venv["result"]["compiler"]) == 64, venv

    # `upgrade` flag conflicts and validation
    for args, contract, field, substr in (
        (["upgrade", "--check", "--dry-run", "--json"], "read", "mode", "mutually exclusive"),
        (["upgrade", "--version", "v0.4.4", "--channel", "latest", "--json"], "submit", "version", "mutually exclusive"),
        (["upgrade", "--channel", "bogus", "--json"], "submit", "channel", "latest, canary or nightly"),
        (["upgrade", "--version", "not-semver", "--json"], "submit", "version", "exact SemVer"),
    ):
        ru = subprocess.run([str(HIRSEL), *args], capture_output=True, text=True, timeout=30)
        assert ru.returncode == 2 and ru.stderr == "", (args, ru)
        uenv = json.loads(ru.stdout)
        assert uenv["command"] == "upgrade" and uenv["contract"] == contract and uenv["exit"] == 2, (args, uenv)
        assert uenv["error"]["code"] == "invalid_input" and uenv["error"]["field"] == field and substr in uenv["error"]["message"], (args, uenv)

    # `upgrade` / `upgrade --check` / `upgrade --dry-run` on development launcher -> unowned_prefix (exit 1)
    for extra, contract in (([], "submit"), (["--check"], "read"), (["--dry-run"], "plan")):
        ru = subprocess.run([str(HIRSEL), "upgrade", *extra, "--json"], capture_output=True, text=True, timeout=30)
        assert ru.returncode == 1 and ru.stderr == "", (extra, ru)
        uenv = json.loads(ru.stdout)
        assert uenv["command"] == "upgrade" and uenv["contract"] == contract and uenv["exit"] == 1, (extra, uenv)
        assert uenv["target"] == "x86_64-unknown-linux-gnu", uenv
        assert uenv["error"]["code"] == "unowned_prefix" and len(uenv["next"]) == 2, uenv
    rut = subprocess.run([str(HIRSEL), "upgrade", "--check"], capture_output=True, text=True, timeout=30)
    assert rut.returncode == 1 and rut.stdout == "" and "hirsel: unowned_prefix:" in rut.stderr, rut


def check_vendor_info_and_docs() -> None:
    import hashlib

    # 1. `vendor info` requires --json
    r = subprocess.run([str(HIRSEL), "vendor", "info"], cwd=ROOT, capture_output=True, text=True, timeout=30)
    assert r.returncode == 2 and "vendor info requires --json" in r.stderr, r

    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        # No workspace -> skip="no-workspace", key=null
        r0 = subprocess.run([str(HIRSEL), "vendor", "info", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert r0.returncode == 0 and r0.stderr == "", r0
        e0 = json.loads(r0.stdout)
        assert e0["command"] == "vendor info" and e0["result"]["skip"] == "no-workspace" and e0["result"]["key"] is None, e0

        # Workspace without lock -> skip="no-lock", workspace digest computed from sorted member IDs
        (cwd / "pkg-b").mkdir()
        (cwd / "pkg-a").mkdir()
        (cwd / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["pkg-b", "pkg-a"])\n')
        (cwd / "pkg-b/hirsel.hcfg").write_text('pkg_v1.Package(name: "local/b", version: "2.1.0", charge: ChargeV1, sources: [], dependencies: [])\n')
        (cwd / "pkg-a/hirsel.hcfg").write_text('pkg_v1.Package(name: "local/a", version: "1.0.0", charge: ChargeV1, sources: [], dependencies: [])\n')
        want_ws = hashlib.sha256(b"local/a@1\nlocal/b@2").hexdigest()
        r1 = subprocess.run([str(HIRSEL), "vendor", "info", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert r1.returncode == 0 and r1.stderr == "", r1
        e1 = json.loads(r1.stdout)
        assert e1["result"]["skip"] == "no-lock" and e1["result"]["workspace"] == want_ws and e1["result"]["key"] is None, e1

        # With hirsel.lock -> key matches exact Rust preimage JSON hash
        lock_bytes = b'pkg_v1.Lock(packages: [])\n'
        (cwd / "hirsel.lock").write_bytes(lock_bytes)
        want_lock = hashlib.sha256(lock_bytes).hexdigest()
        preimage = json.dumps(
            {"schema": 1, "release_record_sha256": None, "workspace": want_ws, "lock_sha256": want_lock},
            separators=(",", ":"),
        ).encode()
        want_key = hashlib.sha256(preimage).hexdigest()
        r2 = subprocess.run([str(HIRSEL), "vendor", "info", "--json"], cwd=cwd, capture_output=True, text=True, timeout=30)
        assert r2.returncode == 0 and r2.stderr == "", r2
        e2 = json.loads(r2.stdout)
        assert e2["result"] == {
            "schema": 1,
            "key": want_key,
            "skip": None,
            "release_record_sha256": None,
            "workspace": want_ws,
            "lock_sha256": want_lock,
        }, e2

    # 2. `docs search`, `docs show`, `docs dump` argument validation & missing-sidecar contract
    for args, cmd, contract, field, substr in (
        (["docs", "search", "--json"], "docs search", "read", "arguments", "docs search requires QUERY"),
        (["docs", "show", "--json"], "docs show", "read", "arguments", "docs show requires ID"),
        (["docs", "dump", "--json"], "docs dump", "execute", "arguments", "docs dump requires DIR"),
        (["docs", "search", "foo", "--limit", "0", "--json"], "docs search", "read", "limit", "between 1 and 100"),
        (["docs", "search", "foo", "--limit", "101", "--json"], "docs search", "read", "limit", "between 1 and 100"),
    ):
        rd = subprocess.run([str(HIRSEL), *args], capture_output=True, text=True, timeout=30)
        assert rd.returncode == 2 and rd.stderr == "", (args, rd)
        denv = json.loads(rd.stdout)
        assert denv["command"] == cmd and denv["contract"] == contract and denv["exit"] == 2, (args, denv)
        assert denv["error"]["code"] == "invalid_input" and denv["error"]["field"] == field and substr in denv["error"]["message"], (args, denv)

    for args, cmd, contract in (
        (["docs", "search", "hot reload", "--json"], "docs search", "read"),
        (["docs", "show", "guide/primer", "--json"], "docs show", "read"),
        (["docs", "dump", "out-dir", "--json"], "docs dump", "execute"),
    ):
        rd = subprocess.run([str(HIRSEL), *args], capture_output=True, text=True, timeout=30)
        assert rd.returncode == 66 and rd.stderr == "", (args, rd)
        denv = json.loads(rd.stdout)
        assert denv["command"] == cmd and denv["contract"] == contract and denv["exit"] == 66 and denv["exit_class"] == "missing", (args, denv)
        assert denv["error"]["code"] == "missing_file" and "hirsel explain index" in denv["error"]["message"], (args, denv)
    rdt = subprocess.run([str(HIRSEL), "docs", "search", "hot reload"], capture_output=True, text=True, timeout=30)
    assert rdt.returncode == 66 and rdt.stdout == "" and "hirsel: missing_file:" in rdt.stderr, rdt


def check_standalone_boot_and_libexec() -> None:
    import os
    import stat

    if str(HERE) not in sys.path:
        sys.path.insert(0, str(HERE))
    import cli_dev_control_laws as dc_laws
    import dev_entry

    staged = dev_entry.staged_dir()
    native_bin = staged / "hirsel"
    dev_ctrl_bin = staged / "toolchain/libexec/hirsel/dev-control"
    starter_bin = staged / "toolchain/libexec/hirsel/place-starter"
    assert native_bin.is_file() and dev_ctrl_bin.is_file() and starter_bin.is_file(), (
        native_bin, dev_ctrl_bin, starter_bin
    )

    # 1. Direct standalone execution of native `hirsel` WITHOUT `tools/hirsel` or Python fd-3 wrapper.
    clean_env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "LC_ALL": "C"}
    r = subprocess.run([str(native_bin), "--version"], env=clean_env, capture_output=True, text=True, timeout=30)
    assert r.returncode == 0 and r.stdout.startswith("hirsel "), r
    r = subprocess.run([str(native_bin), "explain", "index"], env=clean_env, capture_output=True, text=True, timeout=30)
    assert r.returncode == 0 and "Hirsel task map" in r.stdout, r
    r = subprocess.run([str(native_bin), "settings", "describe", "launch"], env=clean_env, capture_output=True, text=True, timeout=30)
    assert r.returncode == 0 and r.stdout == (ROOT / "docs/launch-settings.md").read_text(), r
    r = subprocess.run([str(native_bin), "data", "check", "core/std/hirsel.hcfg"], cwd=ROOT, env=clean_env, capture_output=True, text=True, timeout=30)
    assert r.returncode == 0 and r.stdout == "core/std/hirsel.hcfg: valid\n", r

    # 2. Direct standalone `new --place` via native `hirsel` -> confined `libexec/hirsel/place-starter`.
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        r = subprocess.run([str(native_bin), "new", "acme.dev/directplace", "--place"], cwd=work, env=clean_env, capture_output=True, text=True, timeout=30)
        assert r.returncode == 0 and r.stderr == "", r
        jwk = work / "directplace/.dev-issuer.jwk"
        assert jwk.is_file() and stat.S_IMODE(jwk.stat().st_mode) == 0o600, jwk
        rf = subprocess.run(
            [str(native_bin), "fmt", "--check", "hirsel.hcfg", "app.hirsel", "main.hirsel", "auth.hirsel", "tests.hirsel"],
            cwd=work / "directplace", env=clean_env, capture_output=True, text=True, timeout=30,
        )
        assert rf.returncode == 0, rf

        # 3. All 6 `dev-control` commands via standalone native `hirsel` with live UnixServer.
        xdg = work / "run"
        xdg.mkdir(mode=0o700)
        runtime_dir = xdg / "hirsel"
        runtime_dir.mkdir(mode=0o700)
        proj = work / "proj"
        proj.mkdir(mode=0o700)
        (proj / ".hirsel-dev").mkdir(mode=0o700)
        link_proj = work / "proj-link"
        link_proj.symlink_to(proj)
        st = proj.stat()
        canonical = os.fsencode(proj.resolve())
        sock_path = runtime_dir / dc_laws.expected_socket_name(canonical, st.st_dev, st.st_ino)
        dc_env = {**clean_env, "XDG_RUNTIME_DIR": str(xdg)}

        def reply(req: bytes, _idx: int) -> bytes:
            text = req.decode("utf-8", errors="replace")
            if text.startswith("link "):
                return json.dumps({"address": "127.0.0.1:41234", "state": text}).encode()
            return json.dumps({"session": "s1", "state": text}).encode()

        with dc_laws.UnixServer(sock_path, reply) as srv:
            # Explicit, default, and symlinked directories through standalone native `hirsel`.
            cases = [
                (native_bin, ["dev", "link", "hold", "in", "--json"], proj, dc_env, "dev link hold", b"link hold in"),
                (native_bin, ["dev", "link", "open", str(link_proj), "--json"], work, dc_env, "dev link open", b"link open"),
                (native_bin, ["dev", "link", "cut", "proj", "--json"], work, dc_env, "dev link cut", b"link cut"),
                (native_bin, ["dev", "checkpoint", "snap1", str(proj), "--json"], work, dc_env, "dev checkpoint", b"checkpoint snap1"),
                (native_bin, ["dev", "restore", "snap1", "--json"], proj, dc_env, "dev restore", b"restore snap1"),
            ]
            for exe, args, cwd_dir, run_env, cmd_name, want_wire in cases:
                before = srv.count()
                res = subprocess.run([str(exe), *args], cwd=cwd_dir, env=run_env, capture_output=True, text=True, timeout=20)
                assert res.returncode == 0 and res.stderr == "", (exe, args, res)
                env_json = json.loads(res.stdout)
                assert env_json["v"] == 2 and env_json["command"] == cmd_name and env_json["exit"] == 0, (args, env_json)
                assert srv.count() == before + 1 and srv.seen[-1][0] == want_wire, (args, srv.seen[-1])

        # `dev stop` polls until socket closes after receiving stopping:true — verify with 1-shot stopping server.
        with dc_laws.UnixServer(sock_path, lambda _req, _idx: b'{"session":"s1","stopping":true}') as srv:
            def close_after_first() -> None:
                import time
                deadline = time.monotonic() + 5.0
                while srv.count() < 1 and time.monotonic() < deadline:
                    time.sleep(0.01)
                srv.close()
                if sock_path.exists():
                    sock_path.unlink()

            import threading
            closer = threading.Thread(target=close_after_first, daemon=True)
            closer.start()
            res = subprocess.run([str(native_bin), "dev", "stop", str(proj), "--json"], cwd=work, env=dc_env, capture_output=True, text=True, timeout=20)
            closer.join(timeout=5)
            assert res.returncode == 0 and res.stderr == "", res
            env_json = json.loads(res.stdout)
            assert env_json["v"] == 2 and env_json["command"] == "dev stop" and env_json["exit"] == 0, env_json

        # Invalid directory target -> invalid_input on field "directory", exit 2 (text + JSON)
        missing = subprocess.run([str(native_bin), "dev", "stop", "does-not-exist", "--json"], cwd=work, env=dc_env, capture_output=True, text=True, timeout=20)
        assert missing.returncode == 2 and missing.stderr == "", missing
        menv = json.loads(missing.stdout)
        assert menv["command"] == "dev stop" and menv["error"]["code"] == "invalid_input" and menv["error"]["field"] == "directory", menv
        not_a_dir = work / "plain.txt"
        not_a_dir.write_text("hi")
        nad = subprocess.run([str(native_bin), "dev", "link", "open", str(not_a_dir)], cwd=work, env=dc_env, capture_output=True, text=True, timeout=20)
        assert nad.returncode == 2 and nad.stdout == "" and "Not a directory" in nad.stderr, nad

        # Tampered `libexec/hirsel/dev-control` must be refused BEFORE exec.
        raw_dc = dev_ctrl_bin.read_bytes()
        try:
            dev_ctrl_bin.chmod(0o600)
            dev_ctrl_bin.write_bytes(raw_dc[:-1] + bytes([raw_dc[-1] ^ 1]))
            dev_ctrl_bin.chmod(0o500)
            tampered = subprocess.run([str(native_bin), "dev", "stop", str(proj)], cwd=work, env=dc_env, capture_output=True, text=True, timeout=20)
            assert tampered.returncode == 1 and "refused dev-control" in tampered.stderr, tampered
        finally:
            dev_ctrl_bin.chmod(0o600)
            dev_ctrl_bin.write_bytes(raw_dc)
            dev_ctrl_bin.chmod(0o500)


def check_builtin_rules_and_build_describe() -> None:
    import hashlib
    import shutil
    import struct

    def verify_seal(raw: bytes) -> tuple[str, bytes]:
        parts = raw.split(b"\n", 3)
        assert len(parts) == 4 and parts[0] == b"hirsel.builtin.rules.v3", parts[:3]
        schema_line = parts[1].decode("ascii")
        seal_line = parts[2].decode("ascii")
        assert schema_line.startswith("schema ") and seal_line.startswith("seal "), (schema_line, seal_line)
        binding = bytes.fromhex(schema_line[len("schema "):])
        envelope = parts[3]
        h = hashlib.sha256()
        for piece in (b"hirsel.builtin.rules.v3", binding, envelope):
            h.update(struct.pack("<Q", len(piece)))
            h.update(piece)
        assert h.hexdigest() == seal_line[len("seal "):], "seal mismatch"
        return schema_line, envelope

    with tempfile.TemporaryDirectory(prefix="hirsel-cut1-br-") as td:
        tmp = Path(td)
        fake_repo = tmp / "repo"
        for rel in (
            "crates/hirsel-config-schema/schemas",
            "core/std/lock-schema.hirsel",
            "core/programs/platform/host-settings.hirsel",
            "core/programs/runner/edge-policy-schema.hirsel",
            "core/programs/registry_policy/policy-schema.hirsel",
        ):
            src = ROOT / rel
            dst = fake_repo / rel
            if src.is_dir():
                shutil.copytree(src, dst)
            else:
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(src, dst)

        # Usage and path-escape guards
        bad_arity = subprocess.run([str(HIRSEL), "builtin-rules", "a", "b"], cwd=tmp, capture_output=True, text=True)
        assert bad_arity.returncode == 2 and "usage: hirsel builtin-rules [REPO]" in bad_arity.stderr, bad_arity
        bad_escape = subprocess.run([str(HIRSEL), "builtin-rules", ".."], cwd=tmp, capture_output=True, text=True)
        assert bad_escape.returncode == 1 and "Dir=." in bad_escape.stderr, bad_escape

        # Full repo (with pkg_v1.Lock hooked) fails closed cleanly naming missing closed*.hirsel Map/View ops
        full = subprocess.run([str(HIRSEL), "builtin-rules", "repo"], cwd=tmp, capture_output=True, text=True)
        assert full.returncode == 1 and "pkg_v1.Lock" in full.stderr and "closed*.hirsel" in full.stderr, full
        assert not (fake_repo / "crates/hirsel-config-schema/rules").exists(), "fail-closed must write no partial files"

        # With pkg_v1.Lock unhooked in the temp copy, Package, Workspace, and Settings emit
        # sealed witnesses whose plans and slots match checked-in witnesses byte-for-byte.
        ls = fake_repo / "core/std/lock-schema.hirsel"
        ls.write_text(ls.read_text().replace("@validate(check_lock)", "// unhooked for 3-root test"))
        gen = subprocess.run([str(HIRSEL), "builtin-rules", "repo"], cwd=tmp, capture_output=True, text=True)
        assert gen.returncode == 0 and gen.stderr == "", gen
        gen_dir = fake_repo / "crates/hirsel-config-schema/rules"
        orig_dir = ROOT / "crates/hirsel-config-schema/rules"
        expected_names = ["pkg_v1.Package.witness", "pkg_v1.Workspace.witness", "registry.Settings.witness"]
        assert sorted(p.name for p in gen_dir.iterdir()) == expected_names
        for name in expected_names:
            gen_schema, gbody = verify_seal((gen_dir / name).read_bytes())
            orig_schema, obody = verify_seal((orig_dir / name).read_bytes())
            assert gbody[:56] == obody[:56], f"{name}: envelope header/digest/slot mismatch"
            glen = int.from_bytes(gbody[56:64], "little")
            olen = int.from_bytes(obody[56:64], "little")
            assert glen == olen and gbody[64:64 + glen] == obody[64:64 + olen], f"{name}: plan bytes differ"
            if name == "registry.Settings.witness":
                assert gen_schema == orig_schema, f"{name}: schema binding hash mismatch"

        # --build-sdk-describe and build-describe emit working executables + DescribeLaunch JSON
        subprocess.run([str(HIRSEL), "new", "demo"], cwd=tmp, check=True, capture_output=True, text=True)
        d1 = subprocess.run(
            [str(HIRSEL), "--build-sdk-describe", "demo", "--no-debug-bundle", "-o", "demo-bin"],
            cwd=tmp, capture_output=True, text=True,
        )
        assert d1.returncode == 0 and d1.stderr == "", d1
        assert json.loads(d1.stdout) == {"n_place": 16777216, "exec": []}, d1.stdout
        run_bin = subprocess.run([str(tmp / "demo-bin")], capture_output=True, text=True)
        assert run_bin.returncode == 0 and "Hello, Hirsel!" in run_bin.stdout, run_bin

        d2 = subprocess.run(
            [str(HIRSEL), "build-describe", "demo", "--set", "place.n_place=33554432", "--grant", "Exec=profiles.hcfg probe", "-o", "demo-bin2"],
            cwd=tmp, capture_output=True, text=True,
        )
        assert d2.returncode == 0 and d2.stderr == "", d2
        assert json.loads(d2.stdout) == {"n_place": 33554432, "exec": ["--hirsel-exec=profiles.hcfg probe"]}, d2.stdout

        for bad_args in (
            ["--set", "place.n_place=0"],
            ["--set", "unknown.key=1"],
            ["--set", "place.n_place=65536", "--set", "place.n_place=65536"],
        ):
            bad = subprocess.run(
                [str(HIRSEL), "--build-sdk-describe", "demo", *bad_args, "-o", "demo-bad"],
                cwd=tmp, capture_output=True, text=True,
            )
            assert bad.returncode == 2, (bad_args, bad)


def check_dev_token_and_launcher_run() -> None:
    import base64
    import struct
    import time
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

    def b64url_decode(s: str) -> bytes:
        return base64.urlsafe_b64decode(s + "=" * ((4 - len(s) % 4) % 4))

    def build_elf64_with_launch(launch_payload: bytes) -> bytes:
        shstrtab = b"\x00.shstrtab\x00.hirsel_launch\x00"
        sec_off = 64
        str_off = sec_off + len(launch_payload)
        shoff = (str_off + len(shstrtab) + 7) & ~7
        pad = b"\x00" * (shoff - (str_off + len(shstrtab)))
        ehdr = struct.pack(
            "<16sHHIQQQIHHHHHH",
            b"\x7fELF\x02\x01\x01" + b"\x00" * 9,
            3, 62, 1, 0, 0, shoff, 0, 64, 0, 0, 64, 3, 1,
        )
        sh_null = b"\x00" * 64
        sh_str = struct.pack("<IIQQQQIIQQ", 1, 3, 0, 0, str_off, len(shstrtab), 0, 0, 1, 0)
        sh_launch = struct.pack("<IIQQQQIIQQ", 11, 1, 0, 0, sec_off, len(launch_payload), 0, 0, 8, 0)
        return ehdr + launch_payload + shstrtab + pad + sh_null + sh_str + sh_launch

    with tempfile.TemporaryDirectory(prefix="hirsel-cut1-devtok-") as td:
        tmp = Path(td)
        # 1. `dev token` happy paths (relative, cwd default, absolute) + Ed25519 verification.
        mk = subprocess.run([str(HIRSEL), "new", "placeapp", "--place"], cwd=tmp, capture_output=True, text=True)
        assert mk.returncode == 0, mk
        app_dir = tmp / "placeapp"
        jwk_path = app_dir / ".dev-issuer.jwk"
        jwk = json.loads(jwk_path.read_text())
        pub = Ed25519PublicKey.from_public_bytes(b64url_decode(jwk["x"]))

        now0 = int(time.time())
        t1 = subprocess.run(
            [str(HIRSEL), "dev", "token", "placeapp", "--subject", "alice", "--lifetime", "120"],
            cwd=tmp, capture_output=True, text=True,
        )
        assert t1.returncode == 0 and t1.stderr == "", t1
        parts = t1.stdout.strip().split(".")
        assert len(parts) == 3, t1.stdout
        assert json.loads(b64url_decode(parts[0])) == {"alg": "EdDSA", "kid": "local"}
        claims = json.loads(b64url_decode(parts[1]))
        assert claims["iss"] == "https://place.local.invalid"
        assert claims["aud"] == "place-starter"
        assert claims["sub"] == "alice"
        assert abs(claims["exp"] - (now0 + 120)) <= 5, (claims, now0)
        pub.verify(b64url_decode(parts[2]), f"{parts[0]}.{parts[1]}".encode("ascii"))

        t2 = subprocess.run([str(HIRSEL), "dev", "token"], cwd=app_dir, capture_output=True, text=True)
        assert t2.returncode == 0 and t2.stderr == "", t2
        p2 = t2.stdout.strip().split(".")
        c2 = json.loads(b64url_decode(p2[1]))
        assert c2["sub"] == "local" and abs(c2["exp"] - (now0 + 600)) <= 10
        pub.verify(b64url_decode(p2[2]), f"{p2[0]}.{p2[1]}".encode("ascii"))

        t3 = subprocess.run([str(HIRSEL), "dev", "token", str(app_dir)], cwd=tmp, capture_output=True, text=True)
        assert t3.returncode == 0 and t3.stderr == "", t3
        p3 = t3.stdout.strip().split(".")
        pub.verify(b64url_decode(p3[2]), f"{p3[0]}.{p3[1]}".encode("ascii"))

        # `dev token` validation & security refusals.
        for bad_args, needle in (
            (["placeapp", "--lifetime", "0"], "1 to 3600"),
            (["placeapp", "--lifetime", "3601"], "1 to 3600"),
            (["placeapp", "--subject", ""], "1 and 64"),
            (["missing_dir"], "No such file or directory"),
        ):
            r = subprocess.run([str(HIRSEL), "dev", "token", *bad_args], cwd=tmp, capture_output=True, text=True)
            assert r.returncode == 1 and needle in r.stderr, (bad_args, r)

        jwk_path.chmod(0o644)
        bad_mode = subprocess.run([str(HIRSEL), "dev", "token", "placeapp"], cwd=tmp, capture_output=True, text=True)
        assert bad_mode.returncode == 1 and "chmod 600" in bad_mode.stderr, bad_mode
        jwk_path.chmod(0o600)

        sym_dir = tmp / "symplace"
        sym_dir.mkdir()
        (sym_dir / ".dev-issuer.jwk").symlink_to(jwk_path)
        bad_sym = subprocess.run([str(HIRSEL), "dev", "token", "symplace"], cwd=tmp, capture_output=True, text=True)
        assert bad_sym.returncode == 1 and "symbolic links" in bad_sym.stderr, bad_sym

        bad_jwk_dir = tmp / "badjwk"
        bad_jwk_dir.mkdir()
        bad_jwk_file = bad_jwk_dir / ".dev-issuer.jwk"
        mismatched = dict(jwk)
        mismatched["x"] = base64.urlsafe_b64encode(bytes(32)).decode("ascii").rstrip("=")
        bad_jwk_file.write_text(json.dumps(mismatched))
        bad_jwk_file.chmod(0o600)
        bad_pair = subprocess.run([str(HIRSEL), "dev", "token", "badjwk"], cwd=tmp, capture_output=True, text=True)
        assert bad_pair.returncode == 1 and "valid Ed25519 private JWK" in bad_pair.stderr, bad_pair

        bad_jwk_file.write_text("{not json")
        bad_json = subprocess.run([str(HIRSEL), "dev", "token", "badjwk"], cwd=tmp, capture_output=True, text=True)
        assert bad_json.returncode == 1 and "valid Ed25519 private JWK" in bad_json.stderr, bad_json

        # 2. `launcher run` direct execution + non-zero exit + ELF/.hirsel_launch/host-settings guards.
        subprocess.run([str(HIRSEL), "new", "demo"], cwd=tmp, check=True, capture_output=True, text=True)
        demo_dir = tmp / "demo"
        subprocess.run([str(HIRSEL), "build", "-o", "demo-bin"], cwd=demo_dir, check=True, capture_output=True, text=True)
        lr_ok = subprocess.run(
            [str(HIRSEL), "launcher", "run", "./demo-bin", "--", "arg1"],
            cwd=demo_dir, capture_output=True, text=True,
        )
        assert lr_ok.returncode == 0 and lr_ok.stdout == "Hello, Hirsel!\n" and lr_ok.stderr == "", lr_ok
        lr_abs = subprocess.run(
            [str(HIRSEL), "launcher", "run", str(demo_dir / "demo-bin")],
            cwd=tmp, capture_output=True, text=True,
        )
        assert lr_abs.returncode == 0 and lr_abs.stdout == "Hello, Hirsel!\n", lr_abs

        fail_dir = tmp / "failapp"
        subprocess.run([str(HIRSEL), "new", "failapp"], cwd=tmp, check=True, capture_output=True, text=True)
        (fail_dir / "main.hirsel").write_text(
            "pub fn main(_out: Stdout) -> Result[(), String] waits {\n    Error(\"boom\")\n}\n"
        )
        subprocess.run([str(HIRSEL), "build", "-o", "fail-bin"], cwd=fail_dir, check=True, capture_output=True, text=True)
        lr_fail = subprocess.run(
            [str(HIRSEL), "launcher", "run", "./fail-bin"],
            cwd=fail_dir, capture_output=True, text=True,
        )
        assert lr_fail.returncode == 1 and "returned an error, exit status 1" in lr_fail.stderr, lr_fail

        lr_missing = subprocess.run([str(HIRSEL), "launcher", "run"], cwd=tmp, capture_output=True, text=True)
        assert lr_missing.returncode == 1 and "launcher run requires IMAGE" in lr_missing.stderr, lr_missing

        plain = tmp / "not_hirsel"
        plain.write_bytes(b"not an elf binary")
        lr_plain = subprocess.run([str(HIRSEL), "launcher", "run", "./not_hirsel"], cwd=tmp, capture_output=True, text=True)
        assert lr_plain.returncode == 1 and "launcher run requires a built Hirsel executable" in lr_plain.stderr, lr_plain

        called_elf = tmp / "called_places.elf"
        called_elf.write_bytes(
            build_elf64_with_launch(
                struct.pack("<Q", 0) + json.dumps({"places": {"called": ["shop"]}}).encode("utf-8")
            )
        )
        lr_called = subprocess.run([str(HIRSEL), "launcher", "run", "./called_places.elf"], cwd=tmp, capture_output=True, text=True)
        assert lr_called.returncode == 1 and "a called Places slot requires a serving class assignment" in lr_called.stderr, lr_called

        svc_elf = tmp / "svc_place.elf"
        svc_elf.write_bytes(
            build_elf64_with_launch(
                struct.pack("<Q", 1) + json.dumps({"resolver": True}).encode("utf-8")
            )
        )
        lr_svc = subprocess.run([str(HIRSEL), "launcher", "run", "./svc_place.elf"], cwd=tmp, capture_output=True, text=True)
        assert lr_svc.returncode == 1 and "Place runtime" in lr_svc.stderr and "launcher DNS resolver (Net)" in lr_svc.stderr, lr_svc

        lr_dup = subprocess.run(
            [
                str(HIRSEL), "launcher", "run", "./demo-bin", "--",
                "--hirsel-registry-host-settings=a.hcfg",
                "--hirsel-registry-host-settings=b.hcfg",
            ],
            cwd=demo_dir, capture_output=True, text=True,
        )
        assert lr_dup.returncode == 1 and "registry host settings assigned twice" in lr_dup.stderr, lr_dup

        bad_host = demo_dir / "bad_host.hcfg"
        bad_host.write_text(
            "host_v1.Host(registry_readiness: Some(RegistryReadiness(enabled: Some(true), threshold_ms: Some(0))))\n"
        )
        lr_bad_host = subprocess.run(
            [str(HIRSEL), "launcher", "run", "./demo-bin", "--", "--hirsel-registry-host-settings=bad_host.hcfg"],
            cwd=demo_dir, capture_output=True, text=True,
        )
        assert lr_bad_host.returncode == 1 and "threshold_ms" in lr_bad_host.stderr, lr_bad_host

        good_host = demo_dir / "good_host.hcfg"
        good_host.write_text(
            "host_v1.Host(registry_readiness: Some(RegistryReadiness(enabled: Some(true), threshold_ms: Some(250), memory_bytes: Some(8192), interval_ms: Some(90000))))\n"
        )
        lr_good_host = subprocess.run(
            [str(HIRSEL), "launcher", "run", "./demo-bin", "--", "--hirsel-registry-host-settings=good_host.hcfg"],
            cwd=demo_dir, capture_output=True, text=True,
        )
        assert lr_good_host.returncode == 0 and lr_good_host.stdout == "Hello, Hirsel!\n", lr_good_host


def check_dev_cli() -> None:
    def parse_dev_ndjson(raw: str) -> tuple[dict, dict]:
        lines = [line for line in raw.splitlines() if line.strip()]
        assert len(lines) == 2, f"expected 2 NDJSON lines, got {len(lines)}: {raw!r}"
        r1, r2 = json.loads(lines[0]), json.loads(lines[1])
        assert r1["v"] == 2 and r1["kind"] == "refusal" and r1["subject"] == {"kind": "dev"}, r1
        assert r2["v"] == 2 and r2["kind"] == "end" and r2["subject"] == {"kind": "dev"}, r2
        p2 = r2["payload"]
        assert p2["v"] == 2 and p2["command"] == "dev" and p2["contract"] == "execute", p2
        assert p2["result"] is None and p2["next"] == [], p2
        return r1["payload"], p2

    with tempfile.TemporaryDirectory(prefix="hirsel-cut1-dev-") as td:
        tmp = Path(td)
        subprocess.run([str(HIRSEL), "new", "demo"], cwd=tmp, check=True, capture_output=True, text=True)

        # Validation refusals (text mode -> exit 1)
        for args, needle in (
            (["demo", "--record"], "does not support --record"),
            (["demo", "--port", "99999"], "0 to 65535"),
            (["demo", "--fresh", "--store", "st"], "cannot be combined with --store"),
            (["demo", "--prepare", "--prepare-class", "hub/p"], "--prepare cannot be combined with --prepare-class"),
            (["demo", "--prepare", "--fresh"], "preparation cannot be combined with --fresh"),
            (["demo", "--grant", "Exec"], "Exec=FILE NAME"),
            (["demo", "--set", "host.objects_cache_bytes=1024"], "objects-cache=0 invariant violated"),
            (["demo", "--set", "host.unknown_setting=1"], "unknown dev setting"),
            (["demo", "--", "--hirsel-install"], "dev chooses the store activation"),
            (["demo", "--member", "api"], "--member selects an app.hirsel Place"),
            (["demo", "--attach", "web/api=http://127.0.0.1:8080"], "bind the inputs of an App"),
            (["demo", "--disconnected"], "bind the inputs of an App"),
            (["demo", "--prepare"], "preparation requires an App"),
            (["demo", "--recipe", "api=abc"], "pinned Place classes"),
            (["demo", "--approve-classes", "deadbeef"], "approves the classes of an App"),
        ):
            r = subprocess.run([str(HIRSEL), "dev", *args], cwd=tmp, capture_output=True, text=True)
            assert r.returncode == 1 and needle in r.stderr, (args, r)

        # Validation refusal under --json -> exit 2 + 2-line NDJSON Invalid envelope
        rj = subprocess.run([str(HIRSEL), "dev", "demo", "--record", "--json"], cwd=tmp, capture_output=True, text=True)
        assert rj.returncode == 2 and rj.stderr == "", rj
        ref1, end1 = parse_dev_ndjson(rj.stdout)
        assert ref1["code"] == "invalid_input" and ref1["exit_class"] == "invalid", ref1
        assert end1["exit"] == 2 and end1["outcome"] == {"kind": "Invalid", "effect": "none"}, end1
        assert "does not support --record" in ref1["message"], ref1

        # --settings host_v1.DevSession validation
        good_dev_cfg = tmp / "dev_settings.hcfg"
        good_dev_cfg.write_text("host_v1.DevSession(host: DevHost())\n")
        bad_dev_cfg = tmp / "bad_dev_settings.hcfg"
        bad_dev_cfg.write_text("not_a_schema()\n")
        r_bad_cfg = subprocess.run(
            [str(HIRSEL), "dev", "demo", "--settings", "bad_dev_settings.hcfg"],
            cwd=tmp, capture_output=True, text=True,
        )
        assert r_bad_cfg.returncode == 1, r_bad_cfg

        # Valid ordinary package + valid --settings + valid --set -> fail-closed host-supervisor boundary
        r_pkg_txt = subprocess.run(
            [str(HIRSEL), "dev", "demo", "--settings", "dev_settings.hcfg", "--set", "place.n_place=16777216"],
            cwd=tmp, capture_output=True, text=True,
        )
        assert r_pkg_txt.returncode == 1 and "Net loopback proxy" in r_pkg_txt.stderr and "hirsel-runtime" in r_pkg_txt.stderr, r_pkg_txt

        r_pkg_json = subprocess.run(
            [str(HIRSEL), "dev", "demo", "--json"],
            cwd=tmp, capture_output=True, text=True,
        )
        assert r_pkg_json.returncode == 75 and r_pkg_json.stderr == "", r_pkg_json
        ref_b, end_b = parse_dev_ndjson(r_pkg_json.stdout)
        assert ref_b["code"] == "unavailable" and ref_b["exit_class"] == "blocked", ref_b
        assert end_b["exit"] == 75 and end_b["outcome"] == {"kind": "Blocked", "effect": "none"}, end_b

        # App (app.hirsel) validation + direct guest_eval (dev_session_plan + dev_classes) + fail-closed boundary
        app_dir = tmp / "myapp"
        app_dir.mkdir()
        (app_dir / "app.hirsel").write_text("// minimal app marker\n")
        for bad_app_args, needle in (
            (["myapp", "--attach", "bad_format"], "CONSUMER/SLOT=ADDRESS"),
            (["myapp", "--prepare-class", "bad_format"], "HUB_KEY/CLASS_PARAMETER"),
            (["myapp", "--recipe", "bad_format"], "MEMBER=HASH"),
        ):
            ra = subprocess.run([str(HIRSEL), "dev", *bad_app_args], cwd=tmp, capture_output=True, text=True)
            assert ra.returncode == 1 and needle in ra.stderr, (bad_app_args, ra)

        r_app_ok = subprocess.run(
            [
                str(HIRSEL), "dev", "myapp",
                "--member", "api",
                "--attach", "web/api=http://127.0.0.1:8080",
                "--approve-classes", "deadbeef",
                "--json",
            ],
            cwd=tmp, capture_output=True, text=True,
        )
        assert r_app_ok.returncode == 75 and r_app_ok.stderr == "", r_app_ok
        ref_a, end_a = parse_dev_ndjson(r_app_ok.stdout)
        assert ref_a["code"] == "unavailable" and end_a["outcome"] == {"kind": "Blocked", "effect": "none"}


def main() -> None:
    global HIRSEL
    HIRSEL = dev_entry.ensure_staged()
    check_settings_describe()
    check_simple_namespaces()
    check_manifest_show()
    check_config_vector_package()
    check_data_check()
    check_version_and_upgrade()
    check_vendor_info_and_docs()
    check_standalone_boot_and_libexec()
    check_builtin_rules_and_build_describe()
    check_dev_token_and_launcher_run()
    check_dev_cli()
    import pkg_archive_cli_laws
    pkg_archive_cli_laws.main()
    import secret_runner_cli_laws
    secret_runner_cli_laws.main()
    import publish_cli_laws
    publish_cli_laws.main()
    import cache_discovery_registry_laws
    cache_discovery_registry_laws.main()
    import sdk_keygen_cli_laws
    sdk_keygen_cli_laws.main()
    print("cli_cut1_laws: SettingsDescribe, Simple namespaces, manifest show, config vector-package, data check, version, upgrade, vendor info, docs, standalone boot, libexec helpers, builtin-rules, build-describe, dev token, launcher run, dev, prepare-closure, vendor export|import, assets export, publish, secret, host test-runner, cache, search, info, registry admin, registry keygen, and sdk passed")


if __name__ == "__main__":
    main()
