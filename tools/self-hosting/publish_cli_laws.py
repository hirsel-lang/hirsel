"""Focused native CLI laws for `hirsel publish` (libraries, workspaces, and signed App archives)."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
from tools.compiler_cycle.cache import ensure_staged_hirsel, staged_hirsel

HIRSEL = staged_hirsel()


def _run(args, *, cwd):
    return subprocess.run(
        [str(HIRSEL), *args],
        cwd=cwd,
        env={},
        capture_output=True,
    )


def _uleb(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def _text(s: str) -> bytes:
    raw = s.encode("utf-8")
    return _uleb(len(raw)) + raw


def _frame(raw: bytes) -> bytes:
    return _uleb(len(raw)) + raw


def _v7_root(
    *,
    name: str,
    version: tuple[int, int, int],
    min_hirsel: tuple[int, int, int],
    deps: list[tuple[str, str, int, int, bytes | None, int, int]],
    files: list[tuple[str, list[str], bytes]],
) -> bytes:
    out = bytearray()
    out += _uleb(7)
    for part in min_hirsel:
        out += _uleb(part)
    out += _text(name)
    for part in version:
        out += _uleb(part)
    out += _text("")
    out += _text("charge-v1")
    # check.default_comptime()
    for v in (16777216, 67108864, 4096, 33554432):
        out += _uleb(v)
    out += _uleb(len(deps))
    for alias, pkg, maj, tag, root, fmin, fpat in sorted(deps, key=lambda d: d[0]):
        out += _text(alias)
        out += _text(pkg)
        out += _uleb(maj)
        out.append(tag)
        if tag != 0:
            assert root is not None and len(root) == 32
            out += root
        if tag == 2:
            out += _uleb(fmin)
            out += _uleb(fpat)
    out += _uleb(len(files))
    for rel, mod, data in sorted(files, key=lambda f: f[0]):
        out += _text(rel)
        out += _uleb(len(mod))
        for seg in mod:
            out += _text(seg)
        out += _frame(data)
    out += _uleb(0)  # foreign
    out += _uleb(0)  # assets
    domain = b"hirsel.library-root.v1"
    payload = bytes(out)
    return hashlib.sha256(
        len(domain).to_bytes(8, "little") + domain + len(payload).to_bytes(8, "little") + payload
    ).digest()


def _write_single_pkg(root: Path, *, name: str, version: str, min_hirsel: str, code: str) -> None:
    root.mkdir(parents=True, exist_ok=True)
    (root / "hirsel.hcfg").write_text(
        f'pkg_v1.Package(\n'
        f'    name: "{name}",\n'
        f'    version: "{version}",\n'
        f'    min_hirsel: "{min_hirsel}",\n'
        f'    charge: ChargeV1,\n'
        f'    sources: [("lib.hirsel", "lib")],\n'
        f'    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],\n'
        f')\n'
    )
    (root / "lib.hirsel").write_text(code)
    major = version.split(".")[0]
    (root / "hirsel.lock").write_text(
        f'// hirsel.lock: written by hirsel; do not edit.\n'
        f'pkg_v1.Lock(\n'
        f'    packages: [\n'
        f'        ("{name}@{major}", LockRow(\n'
        f'            kind: Member(\n'
        f'                version: "{version}",\n'
        f'                dir: ".",\n'
        f'            ),\n'
        f'            edges: ["std@1"],\n'
        f'        )),\n'
        f'        ("std@1", LockRow(\n'
        f'            kind: Toolchain,\n'
        f'            edges: [],\n'
        f'        )),\n'
        f'    ],\n'
        f')\n'
    )


def test_option_validation(tmp: Path) -> None:
    empty = tmp / "empty"
    empty.mkdir()

    r = _run(["publish", "-o", "out.hpkg", "--json"], cwd=empty)
    assert r.returncode == 2, f"expected 2, got {r.returncode} {r.stdout!r} {r.stderr!r}"
    env = json.loads(r.stdout.decode())
    assert env["v"] == 2 and env["command"] == "publish" and env["contract"] == "submit"
    assert env["exit_class"] == "invalid" and env["error"]["code"] == "invalid_input"
    assert "-o requires a signed App archive" in env["error"]["message"]

    r_dry = _run(["publish", "-o", "out.hpkg", "--dry-run", "--json"], cwd=empty)
    assert r_dry.returncode == 2
    assert json.loads(r_dry.stdout.decode())["contract"] == "plan"

    r_commit = _run(["publish", "--source-commit", "DEAD" * 10, "--json"], cwd=empty)
    assert r_commit.returncode == 2
    assert "--source-commit requires a lowercase 40- or 64-digit Git object name" in json.loads(r_commit.stdout.decode())["error"]["message"]

    r_keys = _run(["publish", "--key", "a.key", "--agent-key", "SHA256:abc"], cwd=empty)
    assert r_keys.returncode == 2
    assert "choose one of --key and --agent-key" in r_keys.stderr.decode()

    r_noman = _run(["publish"], cwd=empty)
    assert r_noman.returncode == 2
    assert "has no workspace manifest" in r_noman.stderr.decode()

    r_esc = _run(["publish", "../outside"], cwd=empty)
    assert r_esc.returncode == 2


def test_local_refusals(tmp: Path) -> None:
    # 1. local/* package name refused
    local_dir = tmp / "local_pkg"
    _write_single_pkg(
        local_dir,
        name="local/demo",
        version="1.0.0",
        min_hirsel="0.6.0",
        code="pub fn answer() -> u64 { 42 }\n",
    )
    r = _run(["publish", "--dry-run", "--json"], cwd=local_dir)
    assert r.returncode == 1, r
    env = json.loads(r.stdout.decode())
    assert env["contract"] == "plan"
    assert env["error"]["code"] == "registry_check_failed"
    assert "needs a scoped package name to publish" in env["error"]["message"]

    # 2. invalid min_hirsel ("0.0.0" local-only or future "9.9.9") refused
    old_min = tmp / "old_min"
    _write_single_pkg(
        old_min,
        name="example.com/old_min",
        version="1.0.0",
        min_hirsel="0.0.0",
        code="pub fn answer() -> u64 { 42 }\n",
    )
    r = _run(["publish", "--dry-run"], cwd=old_min)
    assert r.returncode == 1
    assert "registry_check_failed" in r.stderr.decode(), r.stderr.decode()

    # 3. Compiler typecheck failure caught BEFORE registry boundary
    broken = tmp / "broken_pkg"
    _write_single_pkg(
        broken,
        name="example.com/broken",
        version="1.0.0",
        min_hirsel="0.6.0",
        code='pub fn answer() -> u64 { "not a number" }\n',
    )
    r = _run(["publish", "--dry-run", "--json"], cwd=broken)
    assert r.returncode == 1, r
    env = json.loads(r.stdout.decode())
    assert env["error"]["code"] == "registry_check_failed", env
    assert "LANG-11" in env["error"]["message"] and "`u64`" in env["error"]["message"], env


def test_verified_workspace_and_v7_roots(tmp: Path) -> None:
    ws = tmp / "ws"
    (ws / "base").mkdir(parents=True)
    (ws / "top").mkdir(parents=True)
    base_code = "pub fn offset() -> u64 { 40 }\n"
    top_code = "pub fn answer() -> u64 { base.lib.offset() + 2 }\n"

    (ws / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["top", "base"])\n')
    (ws / "base/hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "example.com/base",\n'
        '    version: "1.2.3",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [("lib.hirsel", "lib")],\n'
        '    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],\n'
        ')\n'
    )
    (ws / "base/lib.hirsel").write_text(base_code)

    (ws / "top/hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "example.com/top",\n'
        '    version: "1.0.0",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [("lib.hirsel", "lib")],\n'
        '    dependencies: [\n'
        '        ("std", Toolchain(package: "std", major: 1, authority: [])),\n'
        '        ("base", Path(package: "example.com/base", major: 1, path: "../base", authority: [])),\n'
        '    ],\n'
        ')\n'
    )
    (ws / "top/lib.hirsel").write_text(top_code)

    (ws / "hirsel.lock").write_text(
        '// hirsel.lock: written by hirsel; do not edit.\n'
        'pkg_v1.Lock(\n'
        '    packages: [\n'
        '        ("example.com/base@1", LockRow(\n'
        '            kind: Member(\n'
        '                version: "1.2.3",\n'
        '                dir: "base",\n'
        '            ),\n'
        '            edges: ["std@1"],\n'
        '        )),\n'
        '        ("example.com/top@1", LockRow(\n'
        '            kind: Member(\n'
        '                version: "1.0.0",\n'
        '                dir: "top",\n'
        '            ),\n'
        '            edges: ["example.com/base@1", "std@1"],\n'
        '        )),\n'
        '        ("std@1", LockRow(\n'
        '            kind: Toolchain,\n'
        '            edges: [],\n'
        '        )),\n'
        '    ],\n'
        ')\n'
    )

    # Workspace root without --workspace refuses
    r_now = _run(["publish", "--dry-run"], cwd=ws)
    assert r_now.returncode == 1
    assert "workspace has multiple members" in r_now.stderr.decode()

    # Workspace publish verifies both members in topological order (base before top)
    r_ws = _run(
        ["publish", "--workspace", "--dry-run", "--source-commit", "a" * 40, "--json"],
        cwd=ws,
    )
    assert r_ws.returncode == 1, f"expected 1, got {r_ws.returncode} {r_ws.stdout!r} {r_ws.stderr!r}"
    env = json.loads(r_ws.stdout.decode())
    assert env["v"] == 2 and env["command"] == "publish" and env["contract"] == "plan"
    assert env["error"]["code"] == "registry_authority", env
    planned = env["result"]["planned_members"]
    assert [m["id"] for m in planned] == ["example.com/base@1", "example.com/top@1"], planned

    expected_base = _v7_root(
        name="example.com/base",
        version=(1, 2, 3),
        min_hirsel=(0, 6, 0),
        deps=[("std", "std", 1, 0, None, 0, 0)],
        files=[("lib.hirsel", ["lib"], base_code.encode())],
    )
    expected_top_ws = _v7_root(
        name="example.com/top",
        version=(1, 0, 0),
        min_hirsel=(0, 6, 0),
        deps=[
            ("base", "example.com/base", 1, 2, expected_base, 2, 3),
            ("std", "std", 1, 0, None, 0, 0),
        ],
        files=[("lib.hirsel", ["lib"], top_code.encode())],
    )
    assert planned[0]["root"] == f"sha256:{expected_base.hex()}", planned[0]
    assert planned[1]["root"] == f"sha256:{expected_top_ws.hex()}", planned[1]

    # Single-member selection (`publish top`) binds workspace dep with tag=1 (non-workspace)
    r_one = _run(["publish", "top", "--dry-run", "--json"], cwd=ws)
    assert r_one.returncode == 1
    env_one = json.loads(r_one.stdout.decode())
    assert env_one["error"]["code"] == "registry_authority", env_one
    planned_one = env_one["result"]["planned_members"]
    expected_top_single = _v7_root(
        name="example.com/top",
        version=(1, 0, 0),
        min_hirsel=(0, 6, 0),
        deps=[
            ("base", "example.com/base", 1, 1, expected_base, 0, 0),
            ("std", "std", 1, 0, None, 0, 0),
        ],
        files=[("lib.hirsel", ["lib"], top_code.encode())],
    )
    assert planned_one[1]["root"] == f"sha256:{expected_top_single.hex()}", planned_one


def test_signed_app_archive(tmp: Path) -> None:
    app_dir = tmp / "app_pub"
    app_dir.mkdir()
    app_root = bytes(range(32))
    archive = app_dir / "demo.hpkg"
    archive.write_bytes(b"HIRSCLOS\x01\x0c" + app_root + _uleb(2) + b"\x00" * 16)

    bad_opt = _run(["publish", "demo.hpkg", "--workspace"], cwd=app_dir)
    assert bad_opt.returncode == 1
    assert "App publication uses the signed file" in bad_opt.stderr.decode()

    bad_keys = _run(["publish", "demo.hpkg", "--key", "k", "--agent-key", "a"], cwd=app_dir)
    assert bad_keys.returncode == 1
    assert "choose one of --key and --agent-key" in bad_keys.stderr.decode()

    ok_hdr = _run(["publish", "demo.hpkg", "-o", "logged.hpkg", "--dry-run", "--json"], cwd=app_dir)
    assert ok_hdr.returncode == 1, ok_hdr
    env = json.loads(ok_hdr.stdout.decode())
    assert env["contract"] == "plan" and env["error"]["code"] == "registry_authority"
    assert env["result"]["app_root"] == f"sha256:{app_root.hex()}"
    assert env["result"]["payload_count"] == 2

    trunc = app_dir / "trunc.hpkg"
    trunc.write_bytes(b"HIRSCLOS\x01\x0c" + b"\x00" * 10)
    r_trunc = _run(["publish", "trunc.hpkg"], cwd=app_dir)
    assert r_trunc.returncode == 1
    assert "truncated" in r_trunc.stderr.decode()


def main() -> None:
    ensure_staged_hirsel()
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        test_option_validation(tmp)
        test_local_refusals(tmp)
        test_verified_workspace_and_v7_roots(tmp)
        test_signed_app_archive(tmp)
    print("publish_cli_laws: ok")


if __name__ == "__main__":
    main()
