#!/usr/bin/env python3
"""Native laws for standalone `hirsel add` and `hirsel remove`."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle.cache import SELF_HOST_STAGE_CMD, staged_hirsel as _staged_hirsel


def staged_hirsel() -> Path:
    path = _staged_hirsel()
    if not path.is_file():
        raise RuntimeError(f"staged hirsel missing at {path}; run `{SELF_HOST_STAGE_CMD}` first")
    return path


def run_hirsel(
    hirsel: Path,
    cwd: Path,
    *args: str,
    stdin_bytes: bytes | None = None,
) -> subprocess.CompletedProcess[str]:
    env = {k: v for k, v in os.environ.items() if not k.startswith("HIRSEL_")}
    return subprocess.run(
        [str(hirsel), *args],
        cwd=cwd,
        input=stdin_bytes.decode("utf-8") if stdin_bytes is not None else None,
        text=True,
        capture_output=True,
        env=env,
        timeout=60,
    )


def write(root: Path, rel: str, body: str | bytes) -> Path:
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(body, bytes):
        path.write_bytes(body)
    else:
        path.write_text(body, encoding="utf-8")
    return path


def make_pure_app_and_lib(root: Path, extra_members: list[str] | None = None) -> None:
    members = ["lib", *(extra_members or [])]
    members_hcfg = ", ".join(f'"{m}"' for m in members)
    write(
        root,
        "hirsel.hcfg",
        f"""pkg_v1.Workspace(
    members: [{members_hcfg}],
    root_package: Some(Package(
        name: "local/app",
        version: "1.0.0",
        min_hirsel: "0.6.0",
        charge: ChargeV1,
        sources: [("main.hirsel", "main")],
        dependencies: [],
        program: Some(Program(module: Some("main"), function: Some("main"), grants: Some([]))),
    )),
)
""",
    )
    write(root, "main.hirsel", "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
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
)
""",
    )
    write(root, "lib/lib.hirsel", "pub fn answer() -> u64 { 42 }\n")


def law_add_plan_commit_and_idempotence(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_pure_app_and_lib(root)
        before_manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")

        # --plan text & json must not touch disk.
        plan_txt = run_hirsel(hirsel, root, "add", "lib", "--plan")
        assert plan_txt.returncode == 0, plan_txt
        assert "hirsel: would add lib = local/lib@1 member in hirsel.hcfg" in plan_txt.stdout, plan_txt.stdout
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest
        assert not (root / "hirsel.lock").exists()

        plan_json = run_hirsel(hirsel, root, "add", "lib", "--plan", "--json")
        assert plan_json.returncode == 0, plan_json
        env = json.loads(plan_json.stdout)
        assert env["v"] == 2
        assert env["command"] == "add"
        assert env["contract"] == "plan"
        assert env["exit"] == 0
        assert env["exit_class"] == "ok"
        assert env["outcome"] == {"kind": "Planned", "effect": "none"}
        assert env["result"]["change"] == "added"
        assert env["result"]["action"] == "add"
        assert env["result"]["committed"] == []
        assert env["result"]["plan_digest"].startswith("sha256:")
        assert env["result"]["evidence"]["alias"] == "lib"
        assert env["result"]["evidence"]["id"] == "local/lib@1"
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest
        assert not (root / "hirsel.lock").exists()

        # Commit actually writes canonical hirsel.hcfg + hirsel.lock.
        add_json = run_hirsel(hirsel, root, "add", "lib", "--json")
        assert add_json.returncode == 0, add_json
        env2 = json.loads(add_json.stdout)
        assert env2["contract"] == "submit"
        assert env2["outcome"] == {"kind": "Applied", "effect": "committed"}
        assert env2["result"]["change"] == "added"
        assert env2["result"]["committed"] == ["hirsel.hcfg", "hirsel.lock"]

        manifest_after = (root / "hirsel.hcfg").read_text(encoding="utf-8")
        assert 'Path(package: "local/lib", major: 1, path: "lib", authority: [])' in manifest_after, manifest_after
        lock_bytes = (root / "hirsel.lock").read_bytes()
        assert b"local/lib@1" in lock_bytes and b"local/app@1" in lock_bytes

        # Lock parses via `hirsel lock inspect --stdin`, and both `check` and `audit --frozen` pass!
        insp = run_hirsel(hirsel, root, "lock", "inspect", "--stdin", stdin_bytes=lock_bytes)
        assert insp.returncode == 0, insp
        chk = run_hirsel(hirsel, root, "check")
        assert chk.returncode == 0, chk
        aud = run_hirsel(hirsel, root, "audit", "--frozen")
        assert aud.returncode == 0, aud

        # Re-adding is idempotent (unchanged).
        again = run_hirsel(hirsel, root, "add", "lib", "--json")
        assert again.returncode == 0, again
        env3 = json.loads(again.stdout)
        assert env3["outcome"] == {"kind": "Unchanged", "effect": "none"}
        assert env3["result"]["change"] == "unchanged"
        assert env3["result"]["committed"] == []


def law_add_cap10_needs_allow_and_grant(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_pure_app_and_lib(root, extra_members=["netlib"])
        write(
            root,
            "netlib/hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/netlib",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("netlib.hirsel", "netlib")],
    dependencies: [],
)
""",
        )
        write(
            root,
            "netlib/netlib.hirsel",
            """fn dial(n: Net) waits {
    let mut ips: List[Ip] = list.new()
    let _ = host.resolve(n, "example.test", mut ips, Never)
}

pub fn ping(n: Net) waits {
    dial(n)
}
""",
        )
        before_manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")

        # Without --allow Net: must refuse with exit 4 (NeedsFlag / needs_allow) and 0 disk writes!
        refused_txt = run_hirsel(hirsel, root, "add", "netlib")
        assert refused_txt.returncode == 4, refused_txt
        assert "--allow Net" in refused_txt.stderr, refused_txt.stderr
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest
        assert not (root / "hirsel.lock").exists()

        refused_json = run_hirsel(hirsel, root, "add", "netlib", "--json")
        assert refused_json.returncode == 4, refused_json
        env = json.loads(refused_json.stdout)
        assert env["v"] == 2
        assert env["exit"] == 4
        assert env["exit_class"] == "needs_flag"
        assert env["outcome"] == {"kind": "Refused", "effect": "none"}
        assert env["error"]["code"] == "needs_allow"
        assert env["error"]["field"] == "allow"
        assert env["diagnostics"][0]["repair"] == {
            "kind": "needs_consent_flag",
            "flag": "--allow",
            "values": ["Net"],
        }
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest

        # Re-run with --allow Net: succeeds and writes authority: [Net]!
        ok = run_hirsel(hirsel, root, "add", "netlib", "--allow", "Net")
        assert ok.returncode == 0, ok
        assert "hirsel: added netlib = local/netlib@1 member in hirsel.hcfg" in ok.stdout, ok.stdout
        manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")
        assert "authority: [Net]" in manifest, manifest
        aud = run_hirsel(hirsel, root, "audit", "--frozen")
        assert aud.returncode == 0, aud


def make_standalone_app_and_lib(root: Path) -> None:
    write(
        root,
        "hirsel.hcfg",
        """pkg_v1.Package(
    name: "local/app",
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
)
""",
    )
    write(root, "lib/lib.hirsel", "pub fn answer() -> u64 { 42 }\n")


def law_add_as_test_and_toolchain(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_standalone_app_and_lib(root)

        # --as + --test creates tests.dependencies + hirsel.test.lock.
        add_t = run_hirsel(hirsel, root, "add", "lib", "--as", "helper", "--test")
        assert add_t.returncode == 0, add_t
        assert "hirsel: added helper = local/lib@1 member in hirsel.hcfg" in add_t.stdout, add_t.stdout
        manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")
        assert '"helper"' in manifest and "Tests(" in manifest, manifest
        assert (root / "hirsel.test.lock").exists()
        assert not (root / "hirsel.lock").exists()

        # Remove --test removes helper and prunes hirsel.test.lock.
        rem_t = run_hirsel(hirsel, root, "remove", "helper", "--test")
        assert rem_t.returncode == 0, rem_t
        assert "hirsel: removed helper = local/lib@1 from hirsel.hcfg" in rem_t.stdout, rem_t.stdout
        assert "dropped local/lib@1 1.2.3 from hirsel.test.lock" in rem_t.stdout, rem_t.stdout
        assert '"helper"' not in (root / "hirsel.hcfg").read_text(encoding="utf-8")

        # Add toolchain std@1.
        add_std = run_hirsel(hirsel, root, "add", "std@1")
        assert add_std.returncode == 0, add_std
        assert "hirsel: added std = std@1 toolchain in hirsel.hcfg" in add_std.stdout, add_std.stdout
        manifest2 = (root / "hirsel.hcfg").read_text(encoding="utf-8")
        assert 'Toolchain(package: "std", major: 1, authority: [])' in manifest2, manifest2
        assert run_hirsel(hirsel, root, "check").returncode == 0


def law_add_workspace_and_inherit(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        write(
            root,
            "hirsel.hcfg",
            """pkg_v1.Workspace(
    members: ["lib"],
    root_package: Some(Package(
        name: "local/wsapp",
        version: "1.0.0",
        min_hirsel: "0.6.0",
        charge: ChargeV1,
        sources: [("main.hirsel", "main")],
        dependencies: [],
        program: Some(Program(module: Some("main"), function: Some("main"), grants: Some([]))),
    )),
)
""",
        )
        write(root, "main.hirsel", "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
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
)
""",
        )
        write(root, "lib/lib.hirsel", "pub fn answer() -> u64 { 42 }\n")

        res = run_hirsel(hirsel, root, "add", "lib", "--workspace")
        assert res.returncode == 0, res
        manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")
        assert 'Path(package: "local/lib", major: 1, path: "lib", authority: [])' in manifest, manifest
        assert '("lib", Inherit)' in manifest, manifest
        aud = run_hirsel(hirsel, root, "audit", "--frozen")
        assert aud.returncode == 0, aud


def law_add_fail_closed_network_and_invalid(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_pure_app_and_lib(root)
        before_manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")

        for remote in (
            "https://example.test/a.hpkg",
            "git:https://example.test/repo.git",
            "example.test/remote@1.0.0",
        ):
            r_txt = run_hirsel(hirsel, root, "add", remote)
            assert r_txt.returncode == 1, (remote, r_txt)
            assert "offline" in r_txt.stderr.lower(), (remote, r_txt.stderr)

            r_json = run_hirsel(hirsel, root, "add", remote, "--json")
            assert r_json.returncode == 1, (remote, r_json)
            env = json.loads(r_json.stdout)
            assert env["v"] == 2
            assert env["outcome"] == {"kind": "Refused", "effect": "none"}
            assert env["error"]["code"] == "offline_refused"

        # Invalid option combinations and path escapes.
        assert run_hirsel(hirsel, root, "add", "lib", "--workspace", "--test").returncode == 2
        assert run_hirsel(hirsel, root, "add", "lib", "--allow", "BogusCap").returncode == 2
        assert run_hirsel(hirsel, root, "add").returncode == 2
        assert run_hirsel(hirsel, root, "add", "../outside").returncode == 2
        assert run_hirsel(hirsel, root, "add", "lib", "std@1", "--as", "dup").returncode == 2
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest
        assert not (root / "hirsel.lock").exists()


def law_remove_plan_commit_prune_and_check_guard(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_standalone_app_and_lib(root)
        assert run_hirsel(hirsel, root, "add", "lib").returncode == 0
        before_manifest = (root / "hirsel.hcfg").read_text(encoding="utf-8")
        before_lock = (root / "hirsel.lock").read_text(encoding="utf-8")

        # --plan must list pruned rows and touch nothing on disk.
        plan_json = run_hirsel(hirsel, root, "remove", "lib", "--plan", "--json")
        assert plan_json.returncode == 0, plan_json
        env = json.loads(plan_json.stdout)
        assert env["v"] == 2
        assert env["command"] == "remove"
        assert env["contract"] == "plan"
        assert env["outcome"] == {"kind": "Planned", "effect": "none"}
        assert env["result"]["change"] == "removed"
        assert env["result"]["committed"] == []
        assert env["result"]["evidence"]["pruned"] == [
            {"id": "local/lib@1", "version": "1.2.3", "root": None}
        ]
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest
        assert (root / "hirsel.lock").read_text(encoding="utf-8") == before_lock

        # Unknown alias fails cleanly.
        unk = run_hirsel(hirsel, root, "remove", "nope")
        assert unk.returncode == 2, unk

        # If main.hirsel still imports `lib`, remove must refuse before touching disk!
        write(root, "main.hirsel", "pub fn main() -> Result[(), Exit] { let _ = lib.answer()\n Ok(()) }\n")
        guarded = run_hirsel(hirsel, root, "remove", "lib", "--json")
        assert guarded.returncode == 1, guarded
        genv = json.loads(guarded.stdout)
        assert genv["error"]["code"] == "package_check_failed"
        assert (root / "hirsel.hcfg").read_text(encoding="utf-8") == before_manifest
        assert (root / "hirsel.lock").read_text(encoding="utf-8") == before_lock

        # Restore main.hirsel without `lib` usage -> remove succeeds and prunes hirsel.lock!
        write(root, "main.hirsel", "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        rem = run_hirsel(hirsel, root, "remove", "lib")
        assert rem.returncode == 0, rem
        assert "hirsel: removed lib = local/lib@1 from hirsel.hcfg" in rem.stdout, rem.stdout
        assert "dropped local/lib@1 1.2.3 from hirsel.lock" in rem.stdout, rem.stdout
        assert "local/lib" not in (root / "hirsel.hcfg").read_text(encoding="utf-8")
        assert "local/lib@1" not in (root / "hirsel.lock").read_text(encoding="utf-8")
        assert run_hirsel(hirsel, root, "check").returncode == 0
        assert run_hirsel(hirsel, root, "audit", "--frozen").returncode == 0

    # Also verify workspace remove of std@1 prunes std@1 and keeps `hirsel check` green!
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        make_pure_app_and_lib(root)
        assert run_hirsel(hirsel, root, "add", "std@1").returncode == 0
        assert run_hirsel(hirsel, root, "check").returncode == 0
        rem_std = run_hirsel(hirsel, root, "remove", "std")
        assert rem_std.returncode == 0, rem_std
        assert "dropped std@1 from hirsel.lock" in rem_std.stdout, rem_std.stdout
        assert run_hirsel(hirsel, root, "check").returncode == 0
        assert run_hirsel(hirsel, root, "audit", "--frozen").returncode == 0


def law_pack_lock_fetch_update(hirsel: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        write(
            root,
            "libpkg/hirsel.hcfg",
            """pkg_v1.Package(
    name: "example.test/mathlib",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("lib.hirsel", "lib")],
    dependencies: [
        ("std", Toolchain(package: "std", major: 1, authority: [])),
    ],
)
""",
        )
        write(root, "libpkg/lib.hirsel", "pub fn answer() -> u64 { 42 }\n")

        # 1. pack requires -o, checks before writing, and emits canonical .hpkg accepted by prepare-closure.
        assert run_hirsel(hirsel, root, "pack", "libpkg").returncode == 2
        packed = run_hirsel(hirsel, root, "pack", "libpkg", "-o", "libs/mathlib.hpkg")
        assert packed.returncode == 0, packed
        parts = packed.stdout.strip().split()
        assert parts[0] == "example.test/mathlib@1" and parts[1] == "1.0.0" and parts[2].startswith("sha256:")
        root_v1 = parts[2]
        assert run_hirsel(
            hirsel, root, "prepare-closure", "libs/mathlib.hpkg", "-o", "libs/verified.hpkg",
            "--max-bytes", "1048576", "--max-packages", "16",
        ).returncode == 0

        # 2. Consumer with Archive dep: lock --frozen fails missing, lock writes canonical lock, fetch hydrates store.
        app = root / "app"
        (app / "libs").mkdir(parents=True)
        (app / "libs/mathlib.hpkg").write_bytes((root / "libs/mathlib.hpkg").read_bytes())
        write(
            app,
            "hirsel.hcfg",
            f"""pkg_v1.Package(
    name: "example.test/app",
    version: "0.1.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [
        ("std", Toolchain(package: "std", major: 1, authority: [])),
        ("mathlib", Published(package: "example.test/mathlib", major: 1, root: "{root_v1}", locator: Archive("libs/mathlib.hpkg"), authority: [])),
    ],
    program: Some(Program(module: Some("main"), grants: Some([]))),
)
""",
        )
        write(app, "main.hirsel", "pub fn main() -> Result[(), Exit] waits { Ok(()) }\n")
        assert run_hirsel(hirsel, app, "lock", "--frozen").returncode == 1
        assert not (app / "hirsel.lock").exists()
        assert run_hirsel(hirsel, app, "lock").returncode == 0
        assert run_hirsel(hirsel, app, "lock", "--frozen").returncode == 0
        assert run_hirsel(hirsel, app, "fetch", "--package-store", "pkgstore").returncode == 0
        hex_v1 = root_v1.removeprefix("sha256:")
        assert (app / "pkgstore" / hex_v1[:2] / hex_v1[2:]).exists()
        assert run_hirsel(hirsel, app, "audit", "--frozen", "--package-store", "pkgstore").returncode == 0

        # 3. update unchanged -> exit 0 Unchanged.
        unch = run_hirsel(hirsel, app, "update", "--json")
        assert unch.returncode == 0 and json.loads(unch.stdout)["outcome"]["kind"] == "Unchanged", unch

        # 4. Bump libpkg -> update --plan (no writes) + update submit + CAP-10 refusal.
        write(root, "libpkg/lib.hirsel", "pub fn answer() -> u64 { 43 }\n")
        packed2 = run_hirsel(hirsel, root, "pack", "libpkg", "-o", "libs/mathlib_v2.hpkg")
        assert packed2.returncode == 0, packed2
        root_v2 = packed2.stdout.strip().split()[2]
        assert root_v2 != root_v1
        (app / "libs/mathlib.hpkg").write_bytes((root / "libs/mathlib_v2.hpkg").read_bytes())

        before_hcfg = (app / "hirsel.hcfg").read_text(encoding="utf-8")
        plan = run_hirsel(hirsel, app, "update", "mathlib", "--plan", "--json")
        assert plan.returncode == 0, plan
        penv = json.loads(plan.stdout)
        assert penv["contract"] == "plan" and penv["outcome"]["kind"] == "Planned"
        assert len(penv["result"]["evidence"]["rebound"]) == 1
        assert (app / "hirsel.hcfg").read_text(encoding="utf-8") == before_hcfg

        applied = run_hirsel(hirsel, app, "update", "mathlib", "--json")
        assert applied.returncode == 0, applied
        assert json.loads(applied.stdout)["outcome"]["kind"] == "Applied"
        assert root_v2 in (app / "hirsel.hcfg").read_text(encoding="utf-8")
        assert root_v2 in (app / "hirsel.lock").read_text(encoding="utf-8")
        assert run_hirsel(hirsel, app, "lock", "--frozen").returncode == 0

        # CAP-10 refusal when updated archive reaches Stdout beyond authority: [].
        write(root, "libpkg/lib.hirsel", 'pub fn say(out: Stdout) -> Result[(), WriteError] waits { stdout.write(out, "hi") }\n')
        packed3 = run_hirsel(hirsel, root, "pack", "libpkg", "-o", "libs/mathlib_v3.hpkg")
        assert packed3.returncode == 0, packed3
        (app / "libs/mathlib.hpkg").write_bytes((root / "libs/mathlib_v3.hpkg").read_bytes())
        before_v2 = (app / "hirsel.hcfg").read_text(encoding="utf-8")
        refused = run_hirsel(hirsel, app, "update", "mathlib", "--json")
        assert refused.returncode == 4, refused
        assert json.loads(refused.stdout)["exit_class"] == "needs_flag"
        assert (app / "hirsel.hcfg").read_text(encoding="utf-8") == before_v2

        # App --instance refusal and remote Registry offline refusal.
        inst = run_hirsel(hirsel, app, "update", "--instance", "prod", "v2", "--json")
        assert inst.returncode == 1 and json.loads(inst.stdout)["error"]["code"] == "app_update_ungranted"
        rem = root / "remote"
        write(
            rem,
            "hirsel.hcfg",
            f"""pkg_v1.Package(
    name: "example.test/rem",
    version: "0.1.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [
        ("std", Toolchain(package: "std", major: 1, authority: [])),
        ("ext", Published(package: "example.test/ext", major: 1, root: "{root_v1}", locator: Registry("https://registry.example.test"), authority: [])),
    ],
)
""",
        )
        write(rem, "main.hirsel", "pub fn f() -> u64 { 1 }\n")
        rem_upd = run_hirsel(hirsel, rem, "update", "--json")
        assert rem_upd.returncode == 1 and json.loads(rem_upd.stdout)["error"]["code"] == "offline_refused"
        assert run_hirsel(hirsel, rem, "fetch").returncode == 1


def law_fix_end_to_end(hirsel: Path) -> None:
    """Native `hirsel fix`: CAP-4 program/tests grants, multi-round OWN-2/OWN-7/OWN-1/EFFECT-1, --dry-run, --maybe, --frozen, --json."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)

        # 1. Clean package under --frozen --json.
        clean = root / "clean"
        write(
            clean,
            "hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/clean",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(grants: Some([Stdout]))),
)
""",
        )
        write(
            clean,
            "main.hirsel",
            'pub fn main(out: Stdout) -> Result[(), Exit] waits {\n    let _ = stdout.write(out, "ok\\n")\n    Ok(())\n}\n',
        )
        assert run_hirsel(hirsel, clean, "lock").returncode == 0
        c_res = run_hirsel(hirsel, clean, "fix", "--frozen", "--json")
        assert c_res.returncode == 0, c_res.stdout + c_res.stderr
        cj = json.loads(c_res.stdout)
        assert cj["result"]["check"]["accepted"] is True and cj["result"]["fix"]["rounds"] == 0

        # 2. Multi-grant CAP-4 (Stdout + Stderr) with --dry-run zero writes, then commit + hirsel check.
        cap4 = root / "cap4"
        cap4_hcfg = """pkg_v1.Package(
    name: "local/cap4",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(grants: Some([]))),
)
"""
        write(cap4, "hirsel.hcfg", cap4_hcfg)
        write(
            cap4,
            "main.hirsel",
            'pub fn main(out: Stdout, err: Stderr) -> Result[(), Exit] waits {\n    let _ = stdout.write(out, "hi\\n")\n    let _ = stderr.write(err, "lo\\n")\n    Ok(())\n}\n',
        )
        assert run_hirsel(hirsel, cap4, "lock").returncode == 0
        dry = run_hirsel(hirsel, cap4, "fix", "--dry-run")
        assert dry.returncode == 0, dry.stdout + dry.stderr
        assert "dry run: no file was written" in dry.stdout
        assert "granted in hirsel.hcfg program.grants: [] -> [Stdout] (round 1)" in dry.stdout
        assert "granted in hirsel.hcfg program.grants: [Stdout] -> [Stdout, Stderr] (round 2)" in dry.stdout
        assert (cap4 / "hirsel.hcfg").read_text() == cap4_hcfg

        dry_j = run_hirsel(hirsel, cap4, "fix", "--dry-run", "--json")
        assert dry_j.returncode == 0
        dj = json.loads(dry_j.stdout)
        assert dj["contract"] == "plan" and dj["outcome"]["kind"] == "Planned"
        assert dj["result"]["fix"]["rounds"] == 2
        assert dj["result"]["fix"]["grants"][-1]["after"] == ["Stdout", "Stderr"]

        commit = run_hirsel(hirsel, cap4, "fix")
        assert commit.returncode == 0, commit.stdout + commit.stderr
        assert "Some([Stdout, Stderr])" in (cap4 / "hirsel.hcfg").read_text()
        assert run_hirsel(hirsel, cap4, "check").returncode == 0

        # 3. Missing tests.grants CAP-4 + hirsel test passes.
        tpkg = root / "testcap4"
        write(
            tpkg,
            "hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/testcap4",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("lib.hirsel", "lib")],
    dependencies: [],
    tests: Some(Tests(sources: [("t.hirsel", "t")], root_limit: Some(2147483648), grants: [], runs: [])),
)
""",
        )
        write(tpkg, "lib.hirsel", "pub fn one() -> i64 { 1 }\n")
        write(tpkg, "t.hirsel", '@test\npub fn writes(out: Stdout) waits {\n    let _ = stdout.write(out, "ok\\n")\n}\n')
        assert run_hirsel(hirsel, tpkg, "lock").returncode == 0
        tr = run_hirsel(hirsel, tpkg, "fix")
        assert tr.returncode == 0 and "granted in hirsel.hcfg tests.grants: [] -> [Stdout] (round 1)" in tr.stdout
        assert run_hirsel(hirsel, tpkg, "test").returncode == 0

        # 4. Multi-round OWN-2 + CAP-4.
        multi = root / "multi"
        write(
            multi,
            "hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/multi",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(grants: Some([]))),
)
""",
        )
        write(
            multi,
            "main.hirsel",
            'fn bump(mut x: i64) { x += 1 }\npub fn main(out: Stdout) -> Result[(), Exit] waits {\n    let mut n: i64 = 1\n    bump(n)\n    let _ = stdout.write(out, "ok\\n")\n    Ok(())\n}\n',
        )
        assert run_hirsel(hirsel, multi, "lock").returncode == 0
        mr = run_hirsel(hirsel, multi, "fix")
        assert mr.returncode == 0
        assert "fixed OWN-2 in main.hirsel (round 1)" in mr.stdout
        assert "granted in hirsel.hcfg program.grants: [] -> [Stdout] (round 2)" in mr.stdout
        assert run_hirsel(hirsel, multi, "check").returncode == 0

        # 5. OWN-7 (Safe) + OWN-1 & EFFECT-1 (--maybe gating).
        own = root / "own"
        write(
            own,
            "hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/own",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(grants: Some([Stdout]))),
)
""",
        )
        write(
            own,
            "main.hirsel",
            'fn consume(take s: String) -> u64 { string.byte_len(s) }\nfn read_only(x: i64) -> i64 { x }\npub fn main(out: Stdout) -> Result[(), Exit] waits {\n    let mut n: i64 = 1\n    let _ = read_only(mut n)\n    let s = string.from("hi")\n    let _ = consume(s)\n    say(out)\n    Ok(())\n}\nfn say(out: Stdout) { let _ = stdout.write(out, "hi\\n") }\n',
        )
        assert run_hirsel(hirsel, own, "lock").returncode == 0
        o1 = run_hirsel(hirsel, own, "fix")
        assert o1.returncode == 1
        assert "fixed OWN-7 in main.hirsel (round 1)" in o1.stdout
        assert "needs --maybe or --placeholder" in o1.stdout
        o2 = run_hirsel(hirsel, own, "fix", "--maybe")
        assert o2.returncode == 0, o2.stdout + o2.stderr
        assert "fixed EFFECT-1 in main.hirsel" in o2.stdout
        assert "fixed OWN-1 in main.hirsel" in o2.stdout
        assert run_hirsel(hirsel, own, "check").returncode == 0

        # 6. Unfixable type error + --frozen missing lockfile refusal.
        bad = root / "bad"
        write(
            bad,
            "hirsel.hcfg",
            """pkg_v1.Package(
    name: "local/bad",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
)
""",
        )
        write(bad, "main.hirsel", 'pub fn bad() -> i64 { "nope" }\n')
        br = run_hirsel(hirsel, bad, "fix", "--json")
        assert br.returncode == 1
        bj = json.loads(br.stdout)
        assert bj["result"]["check"]["accepted"] is False and len(bj["diagnostics"]) == 1
        fr = run_hirsel(hirsel, bad, "fix", "--frozen", "--json")
        assert fr.returncode == 1 and "missing under --locked/--frozen" in json.loads(fr.stdout)["error"]["message"]


def main() -> int:
    hirsel = staged_hirsel()
    laws = [
        law_add_plan_commit_and_idempotence,
        law_add_cap10_needs_allow_and_grant,
        law_add_as_test_and_toolchain,
        law_add_workspace_and_inherit,
        law_add_fail_closed_network_and_invalid,
        law_remove_plan_commit_prune_and_check_guard,
        law_pack_lock_fetch_update,
        law_fix_end_to_end,
    ]
    for law in laws:
        law(hirsel)
        print(f"PASS {law.__name__}")
    print(f"ALL {len(laws)} dep_edit laws passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
