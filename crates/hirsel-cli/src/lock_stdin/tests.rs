use super::*;
use hirsel_cli_args::{Action, Invocation, parse};
use serde_json::Value;

const ROOT_SUB: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const ROOT_LIB: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const ROOT_SHARED: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const ROOT_TOOL_ONLY: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

fn realistic_lock() -> String {
    format!(
        r#"// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("example.test/lib@1", LockRow(
            kind: Published(
                version: "1.2.0",
                root: "sha256:{ROOT_LIB}",
                source: Registry("https://pkg.example.test"),
            ),
            edges: ["example.test/shared@1"],
        )),
        ("example.test/shared@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:{ROOT_SHARED}",
                source: Via("example.test/lib@1"),
            ),
            edges: [],
        )),
        ("example.test/toolchain_only@1", LockRow(
            kind: Published(
                version: "1.3.0",
                root: "sha256:{ROOT_TOOL_ONLY}",
                source: Via("toolhost@1"),
            ),
            edges: [],
        )),
        ("local/app@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: ".",
            ),
            edges: ["example.test/lib@1", "local/sub@1", "std@1", "toolhost@1"],
        )),
        ("local/sub@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "sub",
                exact_root: Some("sha256:{ROOT_SUB}"),
            ),
            edges: ["std@1"],
        )),
        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),
        ("toolhost@1", LockRow(
            kind: Toolchain,
            edges: ["example.test/shared@1", "example.test/toolchain_only@1"],
        )),
    ],
)
"#
    )
}

#[test]
fn cli_args_parse_lock_inspect_and_mark_offline() {
    let Action::Invoke(Invocation::LockInspect(req)) =
        parse(["lock", "inspect", "--stdin", "--json"].map(str::to_owned)).unwrap()
    else {
        panic!("expected LockInspect invocation");
    };
    assert_eq!(req.command.name, "lock inspect");
    assert!(req.options.contains(&LockInspectOption::LockStdin));
    assert!(req.options.contains(&LockInspectOption::Json));
    assert!(req.positional.is_none());

    assert!(parse(["lock", "inspect", "hirsel.lock"].map(str::to_owned)).is_err());

    let os: Vec<std::ffi::OsString> = ["lock", "inspect", "--stdin"]
        .into_iter()
        .map(Into::into)
        .collect();
    assert!(hirsel_cli_args::requires_offline(&os));
}

#[test]
fn distinguishes_member_inventory_from_complete_publication_closure() {
    let lock = realistic_lock();
    let (exit, captured) =
        hirsel_guard::output::capture(|| run_with_reader(lock.as_bytes(), true, Limits::default()));
    assert_eq!(
        exit.unwrap(),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&captured.err)
    );
    assert!(captured.err.is_empty());

    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["command"], "lock inspect");
    assert_eq!(env["exit"], 0);
    assert_eq!(env["outcome"]["kind"], "Observed");
    let result = &env["result"];
    assert_eq!(result["inert"], true);
    assert_eq!(result["source"], "stdin");

    let inv = &result["inventory"];
    assert_eq!(inv["boundary"], "toolchain");
    assert_eq!(
        inv["locals"],
        json!([
            {"directory": ".", "identity": "local/app@1", "exact_root": null},
            {"directory": "sub", "identity": "local/sub@1", "exact_root": ROOT_SUB},
        ])
    );
    assert_eq!(
        inv["pins"],
        json!([
            {"identity": "example.test/lib@1", "root": ROOT_LIB},
            {"identity": "example.test/shared@1", "root": ROOT_SHARED},
        ])
    );

    let closure = &result["publication_closure"];
    assert_eq!(closure["boundary"], "complete");
    assert_eq!(closure["toolchains"], json!(["std@1", "toolhost@1"]));
    assert_eq!(
        closure["pins"],
        json!([
            {
                "identity": "example.test/lib@1",
                "version": "1.2.0",
                "root": ROOT_LIB,
                "source": "registry:https://pkg.example.test",
                "toolchain_only": false,
            },
            {
                "identity": "example.test/shared@1",
                "version": "1.0.0",
                "root": ROOT_SHARED,
                "source": "via:example.test/lib@1",
                "toolchain_only": false,
            },
            {
                "identity": "example.test/toolchain_only@1",
                "version": "1.3.0",
                "root": ROOT_TOOL_ONLY,
                "source": "via:toolhost@1",
                "toolchain_only": true,
            },
        ])
    );
    assert_eq!(
        closure["toolchain_only_pins"],
        json!([
            {"identity": "example.test/toolchain_only@1", "root": ROOT_TOOL_ONLY},
        ])
    );

    let (text_exit, text_captured) = hirsel_guard::output::capture(|| {
        run_with_reader(lock.as_bytes(), false, Limits::default())
    });
    assert_eq!(text_exit.unwrap(), 0);
    let text = String::from_utf8(text_captured.out).unwrap();
    assert!(text.contains("Member / compiler-query inventory (stops at Toolchain):"));
    assert!(text.contains("Complete frozen publication closure:"));
    assert!(text.contains("(toolchain-only)"));
}

#[test]
fn workspace_without_root_package_emits_dot_with_null_identity() {
    let lock = r#"pkg_v1.Lock(
    packages: [
        ("local/sub@1", LockRow(
            kind: Member(version: "1.0.0", dir: "sub"),
            edges: ["std@1"],
        )),
        ("std@1", LockRow(kind: Toolchain, edges: [])),
    ],
)
"#;
    let (exit, captured) =
        hirsel_guard::output::capture(|| run_with_reader(lock.as_bytes(), true, Limits::default()));
    assert_eq!(exit.unwrap(), 0);
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    let result = &env["result"];
    assert_eq!(
        result["inventory"]["locals"],
        json!([
            {"directory": ".", "identity": null, "exact_root": null},
            {"directory": "sub", "identity": "local/sub@1", "exact_root": null},
        ])
    );
    assert_eq!(result["inventory"]["pins"], json!([]));
    assert_eq!(
        result["publication_closure"]["toolchains"],
        json!(["std@1"])
    );
}

#[test]
fn executes_from_empty_unrelated_cwd_with_zero_workspace_resolution() {
    let empty = tempfile::tempdir().unwrap();
    assert!(std::fs::read_dir(empty.path()).unwrap().next().is_none());

    let lock = format!(
        r#"pkg_v1.Lock(
    packages: [
        ("example.test/archived@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:{ROOT_LIB}",
                source: Archive("does/not/exist.hpkg"),
            ),
            edges: [],
        )),
        ("local/app@1", LockRow(
            kind: Member(version: "1.0.0", dir: "missing_member_dir"),
            edges: ["example.test/archived@1"],
        )),
    ],
)
"#
    );
    let (exit, captured) =
        hirsel_guard::output::capture(|| run_with_reader(lock.as_bytes(), true, Limits::default()));
    assert_eq!(exit.unwrap(), 0);
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["exit"], 0);
    assert_eq!(env["outcome"]["kind"], "Observed");
    assert_eq!(
        env["result"]["publication_closure"]["pins"][0]["source"],
        "archive:does/not/exist.hpkg"
    );
    assert!(std::fs::read_dir(empty.path()).unwrap().next().is_none());
}

#[test]
fn refuses_missing_stdin_flag_malformed_input_and_oversized_stdin() {
    let Action::Invoke(Invocation::LockInspect(req)) =
        parse(["lock", "inspect", "--json"].map(str::to_owned)).unwrap()
    else {
        panic!("expected LockInspect invocation");
    };
    let (exit, captured) = hirsel_guard::output::capture(|| run(req));
    assert_eq!(exit.unwrap(), ExitClass::Invalid.code());
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["outcome"]["kind"], "Invalid");
    assert_eq!(env["error"]["code"], "invalid_input");

    let (exit, captured) = hirsel_guard::output::capture(|| {
        run_with_reader(&b"not a valid lockfile {{{"[..], true, Limits::default())
    });
    assert_eq!(exit.unwrap(), ExitClass::Negative.code());
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["outcome"]["kind"], "Refused");
    assert_eq!(env["error"]["code"], "data_invalid");

    let disconnected = format!(
        r#"pkg_v1.Lock(
    packages: [
        ("example.test/orphan@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:{ROOT_LIB}",
                source: Store,
            ),
            edges: [],
        )),
    ],
)
"#
    );
    let (exit, captured) = hirsel_guard::output::capture(|| {
        run_with_reader(disconnected.as_bytes(), true, Limits::default())
    });
    assert_eq!(exit.unwrap(), ExitClass::Negative.code());
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["outcome"]["kind"], "Refused");
    assert_eq!(env["error"]["code"], "data_invalid");
    assert_eq!(env["result"]["error"], "malformed_graph");

    let (exit, captured) = hirsel_guard::output::capture(|| {
        run_with_reader(&b"version = 1\n[[package]]\n"[..], true, Limits::default())
    });
    assert_eq!(exit.unwrap(), ExitClass::Negative.code());
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["outcome"]["kind"], "Refused");
    assert_eq!(env["result"]["error"], "legacy_toml");

    let tiny_limits = Limits {
        input_bytes: 32,
        ..Limits::default()
    };
    let oversized = vec![b' '; 1024];
    let (exit, captured) =
        hirsel_guard::output::capture(|| run_with_reader(oversized.as_slice(), true, tiny_limits));
    assert_eq!(exit.unwrap(), ExitClass::Refused.code());
    let env: Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(env["outcome"]["kind"], "Refused");
    assert_eq!(env["error"]["code"], "data_incomplete");
}

#[test]
fn graph_refusals_do_not_return_a_partial_inventory() {
    let lock = realistic_lock();
    for (input, kind) in [
        (lock.replace(ROOT_TOOL_ONLY, ROOT_LIB), "duplicate"),
        (
            lock.replace("Via(\"toolhost@1\")", "Via(\"missing@1\")"),
            "missing",
        ),
        (
            lock.replace("Via(\"toolhost@1\")", "Via(\"std@1\")"),
            "malformed_graph",
        ),
        (
            lock.replace("dir: \"sub\"", "dir: \"@sub\""),
            "malformed_graph",
        ),
        (lock.replace("dir: \"sub\"", "dir: \"a/../b\""), "document"),
    ] {
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(input.as_bytes(), true, Limits::default())
        });
        assert_eq!(exit.unwrap(), ExitClass::Negative.code());
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["error"]["code"], "data_invalid");
        let mut result = json!({"inert": true, "source": "stdin", "valid": false});
        if kind != "document" {
            result["error"] = json!(kind);
        }
        assert_eq!(env["result"], result);
    }
}
