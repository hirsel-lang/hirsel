use super::{Artifact, Row, Terminal, client};
use crate::request::remote_runner::Failure;
use hirsel_cli_args::{Action, Invocation};
use serde_json::json;

fn parse_test(args: &[&str]) -> hirsel_cli_args::Request<hirsel_cli_args::CompilerOption> {
    let mut all = vec!["test".to_owned(), ".".to_owned()];
    all.extend(args.iter().map(|s| (*s).to_owned()));
    let Action::Invoke(Invocation::Compiler(request)) =
        hirsel_cli_args::parse_detailed(all).expect("parse test request")
    else {
        panic!("expected compiler invocation");
    };
    request
}

#[test]
fn remote_test_client_plan_request_rewrites_fixtures_and_rejects_invalid() {
    let req = parse_test(&[
        "--remote",
        "https://runner.example",
        "--json",
        "--failed",
        "--test-cache",
        "/tmp/cache",
        "--fixture",
        "data=/tmp/data",
        "--grant",
        "ReadOnlyDir=/tmp/ro",
        "--grant",
        "Clock",
        "--filter",
        "smoke",
    ]);
    let (options, fixtures, cache, store, json, failed) = client::plan_request(&req).unwrap();
    assert_eq!(
        options,
        vec![
            "--grant",
            "ReadOnlyDir=cli-0",
            "--grant",
            "Clock",
            "--filter",
            "smoke"
        ]
    );
    assert_eq!(
        fixtures,
        vec![
            ("data".to_owned(), "/tmp/data".to_owned()),
            ("cli-0".to_owned(), "/tmp/ro".to_owned()),
        ]
    );
    assert_eq!(cache.as_deref(), Some("/tmp/cache"));
    assert_eq!(store, None);
    assert!(json);
    assert!(failed);

    let collision = parse_test(&[
        "--remote",
        "https://runner.example",
        "--fixture",
        "cli-0=/tmp/a",
        "--grant",
        "ReadOnlyDir=/tmp/b",
    ]);
    assert!(
        client::plan_request(&collision)
            .unwrap_err()
            .to_string()
            .contains("collides")
    );

    let bad_opt = parse_test(&["--remote", "https://runner.example", "--watch"]);
    assert!(
        client::plan_request(&bad_opt)
            .unwrap_err()
            .to_string()
            .contains("unavailable with test --remote")
    );
}

#[test]
fn remote_test_client_validates_rows_and_terminal_in_sealed_hirsel() {
    let hex64 = "0123456789abcdef".repeat(4);
    let rows = vec![
        Row {
            sequence: 0,
            result: json!({"definition": "pkg@1/m/ok", "passed": true}),
            tape: None,
        },
        Row {
            sequence: 1,
            result: json!({"definition": "pkg@1/m/bad", "passed": false}),
            tape: Some(Artifact {
                digest: hex64.clone(),
                bytes: 512,
            }),
        },
    ];
    client::validate_page_rows(0, &rows).unwrap();
    assert!(matches!(
        client::validate_page_rows(1, &rows),
        Err(Failure::Invalid(_))
    ));

    let terminal = Terminal {
        rows: 2,
        status: 1,
        diagnostic: None,
        target: "x86_64-unknown-linux-gnu".into(),
        snapshot: "snap-1".into(),
        compiler: "c1".into(),
        checker: "chk-1".into(),
    };
    client::verify_terminal("snap-1", "chk-1", true, &rows, &terminal).unwrap();
    assert!(matches!(
        client::verify_terminal("snap-1", "chk-1", false, &rows, &terminal),
        Err(Failure::Invalid(_))
    ));
    let refused = Terminal {
        rows: 0,
        status: 75,
        diagnostic: Some("busy".into()),
        target: "x86_64-unknown-linux-gnu".into(),
        snapshot: "snap-1".into(),
        compiler: "c1".into(),
        checker: "other".into(),
    };
    assert!(matches!(
        client::verify_terminal("snap-1", "chk-1", false, &[], &refused),
        Err(Failure::Unavailable(msg)) if msg == "busy"
    ));
}
