"""Public `config export FILE --json` laws through the native development CLI."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT / "tools/lib"), str(ROOT)]
from tools.compiler_cycle.cache import ensure_staged_hirsel, staged_hirsel
import hcfg


@contextmanager
def in_dir(path: Path):
    prior = Path.cwd()
    os.chdir(path)
    try:
        yield
    finally:
        os.chdir(prior)


def run_cli(compiler: str, args: list[str], cwd: Path, base_env: dict[str, str] | None = None):
    env = os.environ.copy() if base_env is None else dict(base_env)
    return subprocess.run([compiler, *args], cwd=cwd, env=env, capture_output=True, text=True)


def assert_v2_ok(result, expected_root: str) -> dict:
    assert result.returncode == 0 and result.stderr == "", (result.returncode, result.stdout, result.stderr)
    env = json.loads(result.stdout)
    assert env["v"] == 2 and env["command"] == "config export" and env["contract"] == "read", env
    assert env["exit"] == 0 and env["exit_class"] == "ok", env
    assert env["outcome"] == {"kind": "Observed", "effect": "none"}, env
    assert env["diagnostics"] == [] and env["error"] is None and env["next"] == [], env
    payload = env["result"]
    assert payload["version"] == 1 and payload["root"] == expected_root, payload
    assert isinstance(payload["schema_digest"], str) and len(payload["schema_digest"]) == 64, payload
    return payload


def assert_v2_invalid(result, expected_substring: str) -> str:
    assert result.returncode == 2 and result.stderr == "", (result.returncode, result.stdout, result.stderr)
    env = json.loads(result.stdout)
    assert env["v"] == 2 and env["command"] == "config export" and env["contract"] == "read", env
    assert env["exit"] == 2 and env["exit_class"] == "invalid", env
    assert env["outcome"] == {"kind": "Invalid", "effect": "none"}, env
    assert env["result"] is None and env["next"] == [], env
    err = env["error"]
    assert err["code"] == "invalid_input" and err["exit_class"] == "invalid" and err["field"] == "arguments", err
    assert err["retry"] == {"kind": "none"}, err
    diags = env["diagnostics"]
    assert len(diags) == 1 and diags[0]["code"] == "invalid_input" and diags[0]["message"] == err["message"], env
    assert expected_substring in err["message"], (expected_substring, err["message"])
    return err["message"]


def verify_all(compiler: str | None = None, base_env: dict[str, str] | None = None) -> None:
    binary = str(staged_hirsel().resolve()) if compiler is None else str(Path(compiler).resolve())
    projections_path = ROOT / ".buck2/config-projections.json"
    re_records = json.loads(projections_path.read_bytes()) if projections_path.is_file() else {}

    # 1. Real checked repo manifests + RE projection parity + tools/lib/hcfg.py consumer (cwd-relative).
    repo_cases = [
        ("core/std/hirsel.hcfg", "pkg_v1.Package", "std"),
        ("compiler/hirsel-lsp/hirsel.hcfg", "pkg_v1.Package", "local/hirsel_lsp"),
        ("compiler/hirsel.hcfg", "pkg_v1.Workspace", None),
        ("crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg", "product_v1.HostInventoryV1", None),
        ("crates/hirsel-config-schema/fixtures/hirsel.hcfg", "pkg_v1.Workspace", None),
        ("crates/hirsel-config-schema/fixtures/app/hirsel.hcfg", "pkg_v1.Package", "local/app"),
    ]
    for rel, expected_root, expected_name in repo_cases:
        res = assert_v2_ok(run_cli(binary, ["config", "export", rel, "--json"], ROOT, base_env), expected_root)
        if expected_name is not None:
            assert res["value"]["name"] == expected_name, (rel, res["value"].get("name"))
        raw = (ROOT / rel).read_bytes()
        for key_root in (expected_root, "--auto"):
            rec = re_records.get(hcfg.projection_key(key_root, raw))
            if rec and rec["status"] == 0:
                assert res == json.loads(rec["stdout"]), f"RE projection mismatch on {rel}"
                break
        with in_dir(ROOT):
            if base_env is None:
                assert hcfg.project(rel, expected_root, compiler=binary) == res, f"hcfg.project mismatch on {rel}"
                assert hcfg.read(rel, expected_root, compiler=binary) == res["value"], f"hcfg.read mismatch on {rel}"

    # Verify --json before subcommand works identically.
    prefix_res = assert_v2_ok(
        run_cli(binary, ["--json", "config", "export", "core/std/hirsel.hcfg"], ROOT, base_env),
        "pkg_v1.Package",
    )
    assert prefix_res["value"]["name"] == "std"

    # Verify missing --json fails with stderr message and exit 2.
    no_json = run_cli(binary, ["config", "export", "core/std/hirsel.hcfg"], ROOT, base_env)
    assert no_json.returncode == 2 and no_json.stdout == "" and no_json.stderr == "hirsel: config export requires --json\n", (
        no_json.returncode, no_json.stdout, no_json.stderr,
    )

    # Verify missing file and non-relative path fail with v2 invalid envelope.
    assert_v2_invalid(
        run_cli(binary, ["config", "export", "does-not-exist.hcfg", "--json"], ROOT, base_env),
        "No such file or directory",
    )
    assert_v2_invalid(
        run_cli(binary, ["config", "export", "/etc/hosts", "--json"], ROOT, base_env),
        "relative to the current working directory",
    )
    assert_v2_invalid(
        run_cli(binary, ["config", "export", "../outside.hcfg", "--json"], ROOT, base_env),
        "relative to the current working directory",
    )

    # Verify pkg_v1.Lock validates natively through @validate(check_lock).
    lock_res = assert_v2_ok(
        run_cli(binary, ["config", "export", "compiler/hirsel.lock", "--json"], ROOT, base_env),
        "pkg_v1.Lock",
    )
    assert isinstance(lock_res["value"]["packages"], list) and len(lock_res["value"]["packages"]) > 0, lock_res

    # 2. Moved Rust CLI envelope_schema_law local/s4 assertion + catalog valid/malformed/hook-invalid cases.
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)

        # Moved from crates/hirsel-cli-bin/tests/cli_dx/envelope_schema_law.rs (s4_finite_commands_envelope_schema_law).
        s4_manifest = (
            'pkg_v1.Package(\n'
            '    name: "local/s4",\n'
            '    version: "1.0.0",\n'
            '    min_hirsel: "0.4.4",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [],\n'
            ')\n'
        )
        (work / "hirsel.hcfg").write_text(s4_manifest)
        s4 = assert_v2_ok(run_cli(binary, ["config", "export", "hirsel.hcfg", "--json"], work, base_env), "pkg_v1.Package")
        assert s4["value"]["name"] == "local/s4", s4
        if base_env is None:
            with in_dir(work):
                assert hcfg.read("hirsel.hcfg", "pkg_v1.Package", compiler=binary)["name"] == "local/s4"

        # Valid catalog cases across built-in roots (including defaults and hooked Unicode/topics/upload).
        valid_cases = [
            ("user_ok.hcfg", "user_v1.Config", "user_v1.Config(routes: [])\n", lambda v: v["git_auth"] == []),
            ("exec_ok.hcfg", "exec_v1.Policy", "exec_v1.Policy(profiles: [])\n", lambda v: v["profiles"] == []),
            (
                "reg_ok.hcfg",
                "registry.Settings",
                "registry.Settings(host: Host(registry: Some(Registry(upload: Some(Upload(frame_bytes: Some(1024), total_bytes: Some(2048)))))))\n",
                lambda v: v["host"]["registry"]["fields"][0]["upload"]["fields"][0]["frame_bytes"]["fields"][0] == "1024",
            ),
            (
                "pkg_ok_unicode.hcfg",
                "pkg_v1.Package",
                'pkg_v1.Package(name: "local/u", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], '
                'description: Some("  hello café ✓ 🚀  "), topics: Some(["abc-1", "z9"]), compute: Some(Compute(wire_bytes: 1024)))\n',
                lambda v: v["name"] == "local/u" and v["compute"]["fields"][0]["wire_bytes"] == 1024,
            ),
        ]
        for filename, expected_root, text, check_val in valid_cases:
            (work / filename).write_text(text)
            payload = assert_v2_ok(run_cli(binary, ["config", "export", filename, "--json"], work, base_env), expected_root)
            assert check_val(payload["value"]), (filename, payload["value"])

        # Structurally valid, hook-invalid cases (must run @validate hooks and fail closed).
        hook_invalid_cases = [
            (
                "pkg_bad_desc_ws.hcfg",
                'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], description: Some("   "))\n',
                "description is not a nonempty single line",
            ),
            (
                "pkg_bad_desc_nl.hcfg",
                'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], description: Some("a\\nb"))\n',
                "description is not a nonempty single line",
            ),
            (
                "pkg_bad_desc_u_ws.hcfg",
                'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], description: Some("\u3000\u00a0"))\n',
                "description is not a nonempty single line",
            ),
            (
                "pkg_bad_wire_zero.hcfg",
                'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], compute: Some(Compute(wire_bytes: 0)))\n',
                "compute.wire_bytes: value is outside 1 through 1073741824",
            ),
            (
                "pkg_bad_wire_hi.hcfg",
                'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], compute: Some(Compute(wire_bytes: 1073741825)))\n',
                "compute.wire_bytes: value is outside 1 through 1073741824",
            ),
            (
                "pkg_bad_topics.hcfg",
                'pkg_v1.Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], topics: Some(["BAD"]))\n',
                "topics must match [a-z][a-z0-9-]{1,23}",
            ),
            (
                "ws_bad_root_pkg.hcfg",
                'pkg_v1.Workspace(members: [], root_package: Some(Package(name: "local/x", version: "0.1.0", charge: ChargeV1, sources: [], dependencies: [], compute: Some(Compute(wire_bytes: 0)))))\n',
                "compute.wire_bytes: value is outside 1 through 1073741824",
            ),
            (
                "reg_bad_frame.hcfg",
                "registry.Settings(host: Host(registry: Some(Registry(upload: Some(Upload(frame_bytes: Some(0)))))))\n",
                "host.registry.upload.frame_bytes must be positive",
            ),
            (
                "reg_bad_order.hcfg",
                "registry.Settings(host: Host(registry: Some(Registry(upload: Some(Upload(frame_bytes: Some(4096), total_bytes: Some(2048)))))))\n",
                "host.registry.upload.frame_bytes exceeds host.registry.upload.total_bytes",
            ),
            (
                "lock_dup_id.hcfg",
                'pkg_v1.Lock(packages: [("local/a@1", LockRow(kind: Member(version: "1.0.0", dir: ".", exact_root: None), edges: [])), ("local/a@+1", LockRow(kind: Member(version: "1.0.0", dir: ".", exact_root: None), edges: []))])\n',
                "duplicate lock entry",
            ),
            (
                "lock_dup_edge.hcfg",
                'pkg_v1.Lock(packages: [("local/a@1", LockRow(kind: Member(version: "1.0.0", dir: ".", exact_root: None), edges: ["std@1", "std@+1"]))])\n',
                "duplicate edge",
            ),
            (
                "lock_bad_ver.hcfg",
                'pkg_v1.Lock(packages: [("local/a@1", LockRow(kind: Member(version: "2.0.0", dir: ".", exact_root: None), edges: []))])\n',
                "invalid version or version does not match package major",
            ),
            (
                "lock_bad_origin.hcfg",
                'pkg_v1.Lock(packages: [("example.com/p@1", LockRow(kind: Published(version: "1.0.0", root: "sha256:' + "a" * 64 + '", source: Registry("https://[127.0.0.1]:443"), tested: None), edges: []))])\n',
                "invalid lock source",
            ),
            (
                "lock_empty_tested.hcfg",
                'pkg_v1.Lock(packages: [("example.com/p@1", LockRow(kind: Published(version: "1.0.0", root: "sha256:' + "a" * 64 + '", source: Store, tested: Some([])), edges: []))])\n',
                "tested list must be omitted when empty",
            ),
        ]
        for filename, text, expected_msg in hook_invalid_cases:
            (work / filename).write_text(text)
            assert_v2_invalid(run_cli(binary, ["config", "export", filename, "--json"], work, base_env), expected_msg)

        # Rich valid pkg_v1.Lock exercising map growth (> 4 entries), IPv6 registry origin, and uppercase scheme folding.
        rich_lock = (
            'pkg_v1.Lock(packages: [\n'
            '    ("std@1", LockRow(kind: Toolchain, edges: [])),\n'
            '    ("local/a@1", LockRow(kind: Member(version: "1.0.0", dir: ".", exact_root: None), edges: ["std@1", "local/b@1"])),\n'
            '    ("local/b@1", LockRow(kind: Member(version: "1.0.0", dir: "b", exact_root: None), edges: [])),\n'
            '    ("local/c@1", LockRow(kind: Member(version: "1.0.0", dir: "c", exact_root: None), edges: [])),\n'
            '    ("local/d@1", LockRow(kind: Member(version: "1.0.0", dir: "d", exact_root: None), edges: [])),\n'
            '    ("example.com/p@1", LockRow(kind: Published(version: "1.0.0", root: "sha256:' + "a" * 64 + '", source: Registry("HTTPS://[2001:db8::1]:8443/"), tested: None), edges: ["std@1"])),\n'
            '])\n'
        )
        (work / "rich.lock").write_text(rich_lock)
        rich_res = assert_v2_ok(run_cli(binary, ["config", "export", "rich.lock", "--json"], work, base_env), "pkg_v1.Lock")
        assert len(rich_res["value"]["packages"]) == 6, rich_res

        # Malformed & structural error cases across catalog roots.
        malformed_cases = [
            ("syntax.hcfg", "pkg_v1.Package(\n", "data syntax"),
            ("wrong_root.hcfg", "unknown_v1.Thing()\n", "wrong nominal root"),
            ("unknown_field.hcfg", "user_v1.Config(routes: [], bogus: 1)\n", "unknown field `bogus`"),
            ("dup_field.hcfg", "user_v1.Config(routes: [], routes: [])\n", "duplicate field"),
            ("missing_field.hcfg", "user_v1.Config()\n", "missing required field"),
            ("wrong_scalar.hcfg", "exec_v1.Policy(profiles: 123)\n", "expected"),
        ]
        for filename, text, expected_msg in malformed_cases:
            (work / filename).write_text(text)
            assert_v2_invalid(run_cli(binary, ["config", "export", filename, "--json"], work, base_env), expected_msg)

    # 3. Internal structural exporter remains distinct from full decode (structural-only: empty rules).
    structure_source = (ROOT / "tools/self-hosting/config-export/main.hirsel").read_text()
    assert "evaluator.validate.validate(plan, b\"\", [], 0" in structure_source or "empty_rules" in structure_source or "check_package" not in structure_source, (
        "internal structural exporter must remain distinct from full checked hook decode"
    )
    print("config_export_cli_laws passed")


if __name__ == "__main__":
    verify_all(str(ensure_staged_hirsel()))
