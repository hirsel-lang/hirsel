"""Laws for native `hirsel serve` (resident compiler) and compiler `--show-settings`."""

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
from tools.compiler_cycle.cache import staged_hirsel

CLEAN_ENV = {"PATH": "/usr/bin:/bin", "LC_ALL": "C"}


def _run(exe, args, *, cwd, env, stdin_bytes=b"", timeout=60):
    return subprocess.run(
        [str(exe), *args],
        cwd=str(cwd),
        env=env,
        input=stdin_bytes,
        capture_output=True,
        timeout=timeout,
    )


def _frame_request(mode, payload, extra=()):
    head = " ".join(["request", mode, str(len(payload)), *extra]) + "\n"
    return head.encode("utf-8") + payload


def _parse_responses(raw):
    out = []
    pos = 0
    while pos < len(raw):
        nl = raw.index(b"\n", pos)
        header = raw[pos:nl].decode("utf-8")
        parts = header.split(" ")
        assert len(parts) == 4 and parts[0] == "response", f"bad response header: {header!r}"
        status = int(parts[1])
        meta_len = int(parts[2])
        body_len = int(parts[3])
        pos = nl + 1
        meta = raw[pos:pos + meta_len].decode("utf-8")
        pos += meta_len
        body = raw[pos:pos + body_len]
        pos += body_len
        out.append((status, json.loads(meta), body))
    return out


def test_show_settings(exe, label, proc_env):
    with tempfile.TemporaryDirectory(prefix="hirsel-show-settings-") as td:
        d = Path(td)
        manifest = d / "hirsel.hcfg"
        poison = "deliberately invalid package manifest"
        manifest.write_text(poison, encoding="utf-8")
        store = d / "store"
        packages = d / "packages"

        def ask(command, extra=()):
            args = [
                command,
                str(d),
                "--show-settings",
                "--json",
                "--store",
                str(store),
                "--package-store",
                str(packages),
                "--frozen",
                *extra,
            ]
            r = _run(exe, args, cwd=d, env=proc_env)
            assert r.returncode == 0, f"[{label}] {args} rc={r.returncode} err={r.stderr!r} out={r.stdout!r}"
            assert r.stderr == b"", f"[{label}] unexpected stderr: {r.stderr!r}"
            env = json.loads(r.stdout.decode("utf-8"))
            assert env["v"] == 2, env
            assert env["command"] == command, env
            assert env["contract"] == "read", env
            assert env["exit"] == 0 and env["exit_class"] == "ok", env
            assert env["outcome"] == {"kind": "settings", "effect": "none"}, env
            assert env["diagnostics"] == [] and env["error"] is None and env["next"] == [], env
            return env["result"]

        check = ask("check")
        assert check["directory"] == str(d), check
        assert check["store"] == str(store), check
        assert check["package_store"] == str(packages), check
        assert check["locked"] is True and check["offline"] is True, check
        assert check["output_kind"] == "exe", check
        assert check["profile"] == "development", check
        assert check["engines"] == ["cranelift"], check
        assert check["codegen"] == "dev", check
        assert check["settings"]["native_instance_limit"] == 65536, check
        assert check["settings"]["schema_limits"] == {"nodes": 65536, "depth": 64}, check

        # Plain text mode emits pretty-printed JSON equal to `--json` result.
        text_r = _run(
            exe,
            [
                "check",
                str(d),
                "--show-settings",
                "--store",
                str(store),
                "--package-store",
                str(packages),
                "--frozen",
            ],
            cwd=d,
            env=proc_env,
        )
        assert text_r.returncode == 0 and text_r.stderr == b"", (text_r.returncode, text_r.stderr)
        assert b"\n  " in text_r.stdout, f"[{label}] expected pretty-printed JSON: {text_r.stdout[:120]!r}"
        assert json.loads(text_r.stdout.decode("utf-8")) == check

        build = ask("build", ["--emit", "staticlib"])
        assert build["output_kind"] == "staticlib", build
        build_cmp = dict(build)
        build_cmp["output_kind"] = "exe"
        assert build_cmp == check, (build_cmp, check)

        changed = ask(
            "build",
            [
                "--target",
                "aarch64-unknown-linux-gnu",
                "--backend",
                "llvm",
                "--grant",
                "Clock",
                "--dir",
                "data",
                "--set",
                "build.workers=2",
                "--set",
                "build.root_limit=1048576",
                "--set",
                "build.native.instance_limit=1234",
                "--set",
                "place.n_place=8192",
                "--set",
                "build.stack.reserve_bytes=16777216",
                "--set",
                "build.recording=true",
                "--set",
                "host.data.schema_nodes=1000",
                "--set",
                "host.data.schema_depth=16",
                "--entry",
                "app.main",
            ],
        )
        assert changed["target"] == "aarch64-unknown-linux-gnu", changed
        assert changed["engines"] == ["llvm"], changed
        assert changed["grants"] != check["grants"], changed
        assert changed["grants"]["mask"] == 4, changed["grants"]
        assert changed["grants"]["directories"] == ["data"], changed["grants"]
        assert changed["entry"] == "app.main", changed
        assert changed["settings"] == {
            "root_bytes": 1048576,
            "workers": 2,
            "native_instance_limit": 1234,
            "place_bytes": 8192,
            "stack_bytes": 16777216,
            "recording": True,
            "schema_limits": {"nodes": 1000, "depth": 16},
        }, changed["settings"]

        rel = ask("build", ["--release"])
        assert rel["profile"] == "release" and rel["codegen"] == "speed" and rel["engines"] == ["llvm"], rel

        recipe = ask("build", ["--emit", "recipe", "--code-store", str(d / "code")])
        assert recipe["output_kind"] == "recipe", recipe

        ios_lib = ask("build", ["--target", "aarch64-apple-ios", "--emit", "staticlib"])
        assert ios_lib["target"] == "aarch64-apple-ios" and ios_lib["output_kind"] == "staticlib", ios_lib

        eval_test = ask("test", ["--backend", "eval"])
        assert eval_test["engines"] == ["eval"], eval_test
        multi_test = ask("test", ["--backend", "eval,llvm"])
        assert multi_test["engines"] == ["eval", "llvm"], multi_test

        run_s = ask("run")
        assert run_s["profile"] == "development", run_s

        # Refusals (text and --json).
        refusals = [
            (["build", "--product", "compute", "--show-settings"], "requires a native build target"),
            (["build", "--target", "wasm32-unknown-unknown", "--show-settings"], "requires a native build target"),
            (["build", "--emit", "recipe", "--show-settings"], "--emit recipe requires build --code-store"),
            (["build", "--emit", "staticlib", "--set", "build.workers=2", "--show-settings"], "cannot be combined with build.workers"),
            (["build", "--emit", "module", "--release", "--show-settings"], "cannot be combined with --release"),
            (["build", "--opt-goal", "speed", "--emit", "staticlib", "--show-settings"], "--opt-goal requires an ordinary source native executable"),
            (["check", "--set", "unknown.key=1", "--show-settings"], "unknown setting for this command: unknown.key"),
            (["build", "--set", "build.workers=2", "--set", "build.workers=3", "--show-settings"], "build.workers: repeated setting"),
            (["build", "--set", "build.stack.reserve_bytes=16515073", "--show-settings"], "whole number of 4096-byte target pages"),
            (["build", "--target", "aarch64-apple-ios", "--show-settings"], "iOS executables require an Xcode-signed app bundle"),
            (["build", "--grant", "BogusGrant", "--show-settings"], "expected Net, Clock"),
        ]
        for args, needle in refusals:
            r = _run(exe, args, cwd=d, env=proc_env)
            assert r.returncode == 2, f"[{label}] expected exit 2 for {args}, got {r.returncode}"
            assert needle in r.stderr.decode("utf-8"), f"[{label}] {args}: missing {needle!r} in {r.stderr!r}"
            rj = _run(exe, [*args, "--json"], cwd=d, env=proc_env)
            assert rj.returncode == 2, f"[{label}] expected exit 2 for {args} --json, got {rj.returncode}"
            env = json.loads(rj.stdout.decode("utf-8"))
            assert env["v"] == 2 and env["exit"] == 2 and env["exit_class"] == "invalid", env
            assert needle in env["error"]["message"], (needle, env)

        # Crucially: invalid hirsel.hcfg untouched and neither store nor packages dir created!
        assert manifest.read_text(encoding="utf-8") == poison
        assert sorted(p.name for p in d.iterdir()) == ["hirsel.hcfg"]


def test_serve_validation_and_session(exe, label, env):
    with tempfile.TemporaryDirectory(prefix="hirsel-serve-") as td:
        d = Path(td)
        valid_cfg = d / "resident.hcfg"
        valid_cfg.write_text(
            "host_v1.ResidentSession(\n"
            "    host: ResidentHost(\n"
            "        compiler: Some(ResidentCompiler(\n"
            "            resident: Some(ResidentSettings(\n"
            "                idle_exit: Some(120),\n"
            "                budget: Some(268435456),\n"
            "            )),\n"
            "        )),\n"
            "    ),\n"
            ")\n",
            encoding="utf-8",
        )
        wrong_root = d / "wrong.hcfg"
        wrong_root.write_text("pkg_v1.Workspace(members: [])\n", encoding="utf-8")

        # Validation laws.
        cases = [
            (["serve", "somepkg"], 2, "serve takes no package: one server serves every directory"),
            (["serve", "--stop", "--set", "host.compiler.resident.idle_exit=10"], 2, "serve --stop takes no settings"),
            (["serve", "--set", "foo.bar=1"], 2, "unknown setting for this command: foo.bar"),
            (["serve", "--set", "host.compiler.resident.idle_exit=10", "--set", "host.compiler.resident.idle_exit=20"], 2, "repeated setting"),
            (["serve", "--set", "host.compiler.resident.idle_exit=0"], 2, "outside 1 through 18446744073"),
            (["serve", "--set", "host.compiler.resident.budget=999999999999"], 2, "exceeds the inherited"),
            (["serve", "--settings", "resident.hcfg", "--set", "host.compiler.resident.idle_exit=30"], 2, "set on the command line and in the configuration file"),
            (["serve", "--settings", "wrong.hcfg"], 2, "wrong nominal root"),
        ]
        for args, code, needle in cases:
            r = _run(exe, args, cwd=d, env=env)
            assert r.returncode == code, f"[{label}] {args} rc={r.returncode} err={r.stderr!r}"
            assert needle in r.stderr.decode("utf-8"), f"[{label}] {args}: missing {needle!r} in {r.stderr!r}"

        # `--stop` alone succeeds cleanly.
        r_stop = _run(exe, ["serve", "--stop"], cwd=d, env=env)
        assert r_stop.returncode == 0 and r_stop.stdout == b"" and r_stop.stderr == b"", (r_stop.returncode, r_stop.stdout, r_stop.stderr)

        # Clean empty stdin EOF exits 0.
        r_eof = _run(exe, ["serve", "--settings", "resident.hcfg", "--set", "host.compiler.resident.collect_after=2"], cwd=d, env=env, stdin_bytes=b"")
        assert r_eof.returncode == 0 and r_eof.stdout == b"" and r_eof.stderr == b"", (r_eof.returncode, r_eof.stdout, r_eof.stderr)

        # Bad protocol header returns 64.
        r_bad = _run(exe, ["serve"], cwd=d, env=env, stdin_bytes=b"not a session\n")
        assert r_bad.returncode == 64, (r_bad.returncode, r_bad.stderr)
        assert b"session v1" in r_bad.stderr, r_bad.stderr

        # Full multi-request resident session with incremental check reuse, native emit, refusal rollback, and recovery.
        src_v1 = b"pub fn helper(x: i64) -> i64 {\n    x + 1\n}\n\npub fn main() -> i64 {\n    helper(41)\n}\n"
        src_v2_trivia = b"// trivia comment edit\npub fn helper(x: i64) -> i64 {\n    x + 1\n}\n\npub fn main() -> i64 {\n    helper(41)\n}\n"
        src_v3_body = b"// trivia comment edit\npub fn helper(x: i64) -> i64 {\n    x + 2\n}\n\npub fn main() -> i64 {\n    helper(41)\n}\n"
        src_v4_bad = b"pub fn helper(x: i64) -> i64 {\n    true\n}\n\npub fn main() -> i64 {\n    helper(41)\n}\n"

        stream = b"".join([
            b"session v1\n",
            _frame_request("check", src_v1),
            _frame_request("check", src_v2_trivia),
            _frame_request("native", src_v3_body),
            _frame_request("check", src_v4_bad),
            _frame_request("check", src_v3_body),
        ])
        r_sess = _run(
            exe,
            ["serve", "--settings", "resident.hcfg", "--set", "host.compiler.resident.collect_after=2"],
            cwd=d,
            env=env,
            stdin_bytes=stream,
        )
        assert r_sess.returncode == 0, f"[{label}] serve session rc={r_sess.returncode} err={r_sess.stderr!r}"
        assert r_sess.stderr == b"", f"[{label}] unexpected stderr: {r_sess.stderr!r}"
        replies = _parse_responses(r_sess.stdout)
        assert len(replies) == 5, len(replies)

        # 1. Cold check: checked > 0, reused == 0.
        st1, m1, _ = replies[0]
        assert st1 == 0, (st1, m1)
        assert m1["checked"] == 2 and m1["reused"] == 0, m1

        # 2. Trivia-only edit: checked == 0, reused == 2 (live incremental check_session reuse!).
        st2, m2, _ = replies[1]
        assert st2 == 0, (st2, m2)
        assert m2["checked"] == 0 and m2["reused"] == 2, m2

        # 3. Single-body edit native: checked == 1, reused == 1, non-empty native code body.
        st3, m3, body3 = replies[2]
        assert st3 == 0, (st3, m3)
        assert m3["checked"] == 1 and m3["reused"] == 1, m3
        assert len(body3) > 0, "expected non-empty native output"

        # 4. Type error refusal: status 65, session rolls back cleanly.
        st4, m4, body4 = replies[3]
        assert st4 == 65, (st4, m4)
        assert len(body4) > 0, "expected refusal diagnostic body"

        # 5. Recovery after refusal: session preserved warm state!
        st5, m5, _ = replies[4]
        assert st5 == 0, (st5, m5)
        assert m5["checked"] == 0 and m5["reused"] == 2, m5


def main():
    staged = staged_hirsel()
    test_show_settings(staged, "staged", CLEAN_ENV)
    test_serve_validation_and_session(staged, "staged", CLEAN_ENV)
    print("serve_settings_laws: OK (standalone staged native hirsel)")


if __name__ == "__main__":
    main()
