"""Native standalone `hirsel audit` laws."""

from __future__ import annotations

import hashlib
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
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle.cache import stage_hirsel, staged_hirsel


def run_hirsel(hirsel: Path, cwd: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(hirsel), *args],
        cwd=cwd,
        env={"PATH": "/usr/bin:/bin", "HOME": str(cwd)},
        text=True,
        capture_output=True,
    )


def write(base: Path, rel: str, content: str | bytes) -> None:
    path = base / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(content, bytes):
        path.write_bytes(content)
    else:
        path.write_text(content, encoding="utf-8")


def uleb(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def encode_frame(data: bytes) -> bytes:
    return uleb(len(data)) + data


def encode_text(s: str) -> bytes:
    return encode_frame(s.encode("utf-8"))


def encode_v7_library(
    name: str,
    version: tuple[int, int, int],
    min_hirsel: tuple[int, int, int],
    files: list[tuple[str, list[str], bytes]],
    assets: list[tuple[str, bytes]] | None = None,
) -> tuple[bytes, str]:
    out = bytearray()
    out += uleb(7)
    for part in min_hirsel:
        out += uleb(part)
    out += encode_text(name)
    for part in version:
        out += uleb(part)
    out += encode_text("")
    out += encode_text("charge-v1")
    out += uleb(16777216)
    out += uleb(67108864)
    out += uleb(4096)
    out += uleb(33554432)
    out += uleb(0)  # bindings
    out += uleb(len(files))
    for path, mod, body in sorted(files, key=lambda x: x[0]):
        out += encode_text(path)
        out += uleb(len(mod))
        for seg in mod:
            out += encode_text(seg)
        out += encode_frame(body)
    out += uleb(0)  # foreign
    asset_rows = sorted(assets or [], key=lambda x: x[0])
    out += uleb(len(asset_rows))
    for ap, abody in asset_rows:
        out += encode_text(ap)
        out += encode_frame(abody)
    raw = bytes(out)
    domain = b"hirsel.library-root.v1"
    digest = hashlib.sha256(
        struct.pack("<Q", len(domain)) + domain + struct.pack("<Q", len(raw)) + raw
    ).hexdigest()
    return raw, digest


def law_zero_deps_standalone(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        write(
            root,
            "hirsel.hcfg",
            """pkg_v1.Package(
    name: "solo",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(module: Some("main"), function: Some("main"), grants: Some([]))),
)
""",
        )
        write(root, "main.hirsel", "pub fn main() -> Result[(), Exit] { Ok(()) }\n")

        res = run_hirsel(hirsel, root, "audit")
        assert res.returncode == 0, res
        assert res.stdout == "Audit complete, 0 dependency rows reported.\n", res.stdout
        assert res.stderr == "", res.stderr

        jres = run_hirsel(hirsel, root, "audit", "--json")
        assert jres.returncode == 0, jres
        env = json.loads(jres.stdout)
        assert env["v"] == 2
        assert env["command"] == "audit"
        assert env["contract"] == "read"
        assert env["exit"] == 0
        assert env["outcome"]["kind"] == "Passed"
        assert env["result"] == {"packages": [], "minimums": []}
        assert env["diagnostics"] == []
        assert env["error"] is None


def make_workspace(root: Path, authority: str = "[Net]", include_test_dep: bool = False) -> None:
    members = '["app", "lib", "helper"]' if include_test_dep else '["app", "lib"]'
    write(root, "hirsel.hcfg", f"pkg_v1.Workspace(members: {members})\n")
    write(
        root,
        "lib/hirsel.hcfg",
        """pkg_v1.Package(
    name: "local/lib",
    version: "1.2.3",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("lib.hirsel", "lib")],
    dependencies: [],
    assets: Some(["web/app.js", "web/style.css"]),
)
""",
    )
    write(root, "lib/web/app.js", b"console.log(1);\n")
    write(root, "lib/web/style.css", b"body{}\n")
    write(
        root,
        "lib/lib.hirsel",
        """pub fn pure_val() -> u64 {
    42
}

pub fn takes_clock(_c: Clock) -> u64 {
    7
}

fn dial(n: Net) waits {
    let mut ips: List[Ip] = list.new()
    let _ = host.resolve(n, "example.test", mut ips, Never)
}

pub fn ping(n: Net) waits {
    dial(n)
}
""",
    )
    if include_test_dep:
        write(
            root,
            "helper/hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/helper",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("helper.hirsel", "helper")],
    dependencies: [],
)
""",
        )
        write(root, "helper/helper.hirsel", "pub fn seed() -> u64 { 9 }\n")
        tests_block = """    tests: Some(Tests(
        sources: [("app_test.hirsel", "app_test")],
        dependencies: [("helper", Path(package: "local/helper", major: 1, path: "../helper", authority: []))],
    )),
"""
        write(
            root,
            "app/app_test.hirsel",
            "@test\nfn uses_helper() -> Result[(), ()] {\n    assert(helper.helper.seed() == 9)\n    Ok(())\n}\n",
        )
    else:
        tests_block = ""
    write(
        root,
        "app/hirsel.hcfg",
        f"""pkg_v1.Package(
    name: "local/app",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("lib", Path(package: "local/lib", major: 1, path: "../lib", authority: {authority}))],
{tests_block}    program: Some(Program(module: Some("main"), function: Some("main"), grants: Some([]))),
)
""",
    )
    write(
        root,
        "app/main.hirsel",
        "pub fn main() -> Result[(), Exit] {\n    let _ = lib.lib.pure_val()\n    Ok(())\n}\n",
    )


def law_workspace_cards_assets_and_minimums(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_workspace(root, authority="[Net]")

        text = run_hirsel(hirsel, root, "audit", "app")
        assert text.returncode == 0, text
        assert "local/app@1: min_hirsel 0.6.0; highest dependency minimum 0.6.0 (local/lib@1)\n" in text.stdout, text.stdout
        assert "local/lib@1 1.2.3 member (member:lib)\n" in text.stdout, text.stdout
        assert "  app/hirsel.hcfg: dependencies.lib authority = [Net]\n" in text.stdout, text.stdout
        assert "  ships 2 assets, 23 bytes: web/app.js, web/style.css\n" in text.stdout, text.stdout
        assert "    lib/ping: [Net] (host.resolve)\n" in text.stdout, text.stdout
        assert "    lib/takes_clock: takes [Clock], returns []\n" in text.stdout, text.stdout
        assert "  verdict: Net\n" in text.stdout, text.stdout

        # Also check workspace-root `hirsel audit` without positional dir.
        ws_json = run_hirsel(hirsel, root, "audit", "--json")
        assert ws_json.returncode == 0, ws_json
        env = json.loads(ws_json.stdout)
        assert env["v"] == 2
        assert env["exit"] == 0
        assert len(env["result"]["packages"]) == 1, env
        pkg = env["result"]["packages"][0]
        assert pkg["id"] == "local/lib@1"
        assert pkg["version"] == "1.2.3"
        assert pkg["root"] is None
        assert pkg["source"] == "member:lib"
        assert pkg["min_hirsel"] == "0.6.0"
        assert pkg["assets"] == "ships 2 assets, 23 bytes: web/app.js, web/style.css"
        assert pkg["bindings"] == [{"row": "app/hirsel.hcfg: dependencies.lib", "authority": ["Net"]}]
        card = pkg["card"]
        assert card["verdict"] == ["Net"]
        assert card["carried"]["lib/takes_clock"] == {"takes": ["Clock"], "returns": []}
        assert card["carried"]["lib/ping"] == {"takes": ["Net"], "returns": []}
        assert "lib/pure_val" not in card["carried"]
        assert card["reached"]["lib/pure_val"]["kinds"] == []
        assert card["reached"]["lib/ping"]["kinds"] == ["Net"]
        assert card["reached"]["lib/ping"]["operations"] == ["host.resolve"]
        assert card["witness"]["Net"] == "local/lib@1/lib/ping -> local/lib@1/lib/dial -> Resolve"
        assert card["reached"]["lib/ping"]["witness"]["Net"] == "local/lib@1/lib/ping -> local/lib@1/lib/dial -> Resolve"
        assert env["result"]["minimums"] == [
            {
                "member": "local/app@1",
                "min_hirsel": "0.6.0",
                "dependency": "local/lib@1",
                "requires": "0.6.0",
            }
        ]


def law_cap10_authority_refusal_and_witness(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_workspace(root, authority="[Clock]")

        tres = run_hirsel(hirsel, root, "audit", "app")
        assert tres.returncode == 2, tres
        assert "local/lib@1 1.2.3 member (member:lib)" in tres.stdout, tres.stdout
        assert 'app/hirsel.hcfg: dependencies.lib: local/lib@1 reaches Net, which authority = ["Clock"] does not grant' in tres.stderr, tres.stderr
        assert "Net: local/lib@1/lib/ping -> local/lib@1/lib/dial -> Resolve" in tres.stderr, tres.stderr

        jres = run_hirsel(hirsel, root, "audit", "app", "--json")
        assert jres.returncode == 2, jres
        env = json.loads(jres.stdout)
        assert env["v"] == 2
        assert env["exit"] == 2
        assert env["exit_class"] == "invalid"
        assert env["outcome"]["kind"] == "Refused"
        assert env["error"]["code"] == "authority_denied"
        assert "local/lib@1/lib/ping -> local/lib@1/lib/dial -> Resolve" in env["error"]["message"]
        assert env["diagnostics"][0]["kind"] == "authority"
        assert env["diagnostics"][0]["code"] == "authority_denied"
        card = env["result"]["packages"][0]["card"]
        assert card["witness"] == {"Net": "local/lib@1/lib/ping -> local/lib@1/lib/dial -> Resolve"}


def law_release_excludes_test_deps(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_workspace(root, authority="[Net]", include_test_dep=True)

        full = run_hirsel(hirsel, root, "audit", "app", "--json")
        assert full.returncode == 0, full
        full_ids = [p["id"] for p in json.loads(full.stdout)["result"]["packages"]]
        assert full_ids == ["local/helper@1", "local/lib@1"], full_ids
        helper_pkg = json.loads(full.stdout)["result"]["packages"][0]
        assert helper_pkg["bindings"] == [{"row": "app/hirsel.hcfg: tests.dependencies.helper", "authority": []}]
        assert helper_pkg["card"]["verdict"] == "pure"

        rel = run_hirsel(hirsel, root, "audit", "app", "--release", "--json")
        assert rel.returncode == 0, rel
        rel_ids = [p["id"] for p in json.loads(rel.stdout)["result"]["packages"]]
        assert rel_ids == ["local/lib@1"], rel_ids


def law_locked_and_frozen(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_workspace(root, authority="[Net]")

        missing = run_hirsel(hirsel, root, "audit", "app", "--locked", "--json")
        assert missing.returncode == 1, missing
        env = json.loads(missing.stdout)
        assert env["v"] == 2 and env["exit"] == 1
        assert "hirsel.lock is missing under --locked" in env["error"]["message"]

        write(
            root,
            "hirsel.lock",
            """pkg_v1.Lock(
    packages: [
        ("local/app@1", LockRow(kind: Member(version: "1.0.0", dir: "app"), edges: ["local/lib@1"])),
        ("local/lib@1", LockRow(kind: Member(version: "1.2.3", dir: "lib"), edges: [])),
    ],
)
""",
        )
        ok = run_hirsel(hirsel, root, "audit", "app", "--frozen", "--json")
        assert ok.returncode == 0, ok

        write(
            root,
            "hirsel.lock",
            """pkg_v1.Lock(
    packages: [
        ("local/app@1", LockRow(kind: Member(version: "1.0.0", dir: "app"), edges: ["local/lib@1"])),
        ("local/lib@1", LockRow(kind: Member(version: "9.9.9", dir: "lib"), edges: [])),
    ],
)
""",
        )
        stale = run_hirsel(hirsel, root, "audit", "app", "--frozen")
        assert stale.returncode == 1, stale
        assert "hirsel.lock is out of date under --frozen" in stale.stderr, stale.stderr


def law_published_store_and_offline_fail_closed(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        raw, digest = encode_v7_library(
            "example.test/publib",
            (1, 4, 0),
            (0, 6, 0),
            [("publib.hirsel", ["publib"], b"pub fn answer() -> u64 { 77 }\n")],
            assets=[("web/note.js", b"hello")],
        )
        store = root / "store"
        write(store, f"{digest[:2]}/{digest[2:]}", raw)
        write(
            root,
            "hirsel.hcfg",
            f"""pkg_v1.Package(
    name: "local/consumer",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [
        ("publib", Published(
            package: "example.test/publib",
            major: 1,
            root: "sha256:{digest}",
            locator: Store,
            authority: [],
        )),
    ],
    program: Some(Program(module: Some("main"), function: Some("main"), grants: Some([]))),
)
""",
        )
        write(
            root,
            "main.hirsel",
            "pub fn main() -> Result[(), Exit] {\n    let _ = publib.publib.answer()\n    Ok(())\n}\n",
        )
        ok = run_hirsel(hirsel, root, "audit", "--package-store", str(store), "--json")
        assert ok.returncode == 0, ok
        env = json.loads(ok.stdout)
        assert len(env["result"]["packages"]) == 1
        p = env["result"]["packages"][0]
        assert p["id"] == "example.test/publib@1"
        assert p["version"] == "1.4.0"
        assert p["root"] == f"sha256:{digest}"
        assert p["source"] == "store"
        assert p["assets"] == "ships 1 asset, 5 bytes: web/note.js"
        assert p["card"]["verdict"] == "pure"

        # Empty store must fail closed offline without attempting network fetch.
        empty_store = root / "empty-store"
        empty_store.mkdir()
        miss = run_hirsel(hirsel, root, "audit", "--package-store", str(empty_store), "--json")
        assert miss.returncode == 1, miss
        menv = json.loads(miss.stdout)
        assert menv["v"] == 2 and menv["exit"] == 1
        assert "not in the local package store" in menv["error"]["message"]


def law_since_and_error_cases(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        # Missing manifest
        no_m = run_hirsel(hirsel, root, "audit", "--json")
        assert no_m.returncode == 1, no_m
        env = json.loads(no_m.stdout)
        assert env["v"] == 2 and env["exit"] == 1
        assert "audit requires a package manifest" in env["error"]["message"]

        # --since fails closed cleanly (text & json)
        since_t = run_hirsel(hirsel, root, "audit", "--since", "v1")
        assert since_t.returncode == 1, since_t
        assert "cannot audit revision v1" in since_t.stderr

        since_j = run_hirsel(hirsel, root, "audit", "--since", "v1", "--json")
        assert since_j.returncode == 1, since_j
        senv = json.loads(since_j.stdout)
        assert senv["v"] == 2 and senv["exit"] == 1
        assert "cannot audit revision v1" in senv["error"]["message"]

        # Invalid -C setting
        bad_c = run_hirsel(hirsel, root, "audit", "-C", "badsetting", "--json")
        assert bad_c.returncode == 2, bad_c
        benv = json.loads(bad_c.stdout)
        assert benv["v"] == 2 and benv["error"]["code"] == "invalid_input"


def main() -> None:
    staged = staged_hirsel()
    if not staged.is_file():
        stage_hirsel()
    law_zero_deps_standalone(staged)
    law_workspace_cards_assets_and_minimums(staged)
    law_cap10_authority_refusal_and_witness(staged)
    law_release_excludes_test_deps(staged)
    law_locked_and_frozen(staged)
    law_published_store_and_offline_fail_closed(staged)
    law_since_and_error_cases(staged)
    print("audit_laws: all 7 laws passed")


if __name__ == "__main__":
    main()
