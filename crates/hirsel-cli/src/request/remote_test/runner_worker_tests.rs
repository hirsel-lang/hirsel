use super::{Terminal, worker};
use hirsel_cli_args::{Action, CompilerOption as Opt, Invocation};
use hirsel_core_ids::{CodegenProfile, launch::read_only_dir_slot};
use hirsel_pkg::package_dir::Grants;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn parse_test(args: &[&str]) -> hirsel_cli_args::Request<Opt> {
    let mut all = vec!["test".to_owned(), ".".to_owned()];
    all.extend(args.iter().map(|s| (*s).to_owned()));
    let Action::Invoke(Invocation::Compiler(request)) =
        hirsel_cli_args::parse(all).expect("parse test request")
    else {
        panic!("expected compiler invocation");
    };
    request
}

#[test]
fn remote_test_worker_validates_grants_and_plans_options_in_sealed_hirsel() {
    let mut grants = Grants::default();
    grants
        .directories
        .push(read_only_dir_slot("/etc/data").unwrap());
    worker::validate_grants(&grants, |name| name == "/etc/data").unwrap();
    assert!(
        worker::validate_grants(&grants, |_| false)
            .unwrap_err()
            .to_string()
            .contains("outside its scratch or captured fixtures")
    );

    let mut req = parse_test(&[
        "--grant",
        "ReadOnlyDir=data",
        "--target",
        "x86_64-unknown-linux-gnu",
        "-j",
        "2",
    ]);
    let fixtures = BTreeMap::from([("data".into(), PathBuf::from("/tmp/snap/fixtures/data"))]);
    worker::plan_options(
        &mut req,
        Some(CodegenProfile::Speed),
        Some(&[("pkg@1/m/t".into(), None)]),
        &fixtures,
        "x86_64-unknown-linux-gnu",
        Some(4),
    )
    .unwrap();
    assert!(
        req.options
            .contains(&Opt::Grant("ReadOnlyDir=/tmp/snap/fixtures/data".into()))
    );
    assert!(req.options.contains(&Opt::OptGoal("speed".into())));
    assert!(req.options.contains(&Opt::TestFailed));

    let mut bad_jobs = parse_test(&["-j", "8"]);
    assert!(
        worker::plan_options(
            &mut bad_jobs,
            None,
            None,
            &fixtures,
            "x86_64-unknown-linux-gnu",
            Some(4),
        )
        .unwrap_err()
        .to_string()
        .contains("exceed the runner affinity")
    );
}

#[test]
fn remote_test_worker_publishes_redacted_rows_and_debug_notes() {
    let spool = tempfile::tempdir().unwrap();
    let root = PathBuf::from("/tmp/snap-root");
    let terminal = Terminal {
        rows: 0,
        status: 0,
        diagnostic: None,
        target: "x86_64-unknown-linux-gnu".into(),
        snapshot: "snap".into(),
        compiler: "c".into(),
        checker: "chk".into(),
    };
    let rows = vec![json!({
        "definition": "pkg@1/m/fail",
        "passed": false,
        "repro": "strip-me",
        "failure": { "path": "/tmp/snap-root/pkg/a.hirsel" },
    })];
    worker::publish(spool.path(), rows, 1, terminal, &root, true).unwrap();
    let row: serde_json::Value =
        serde_json::from_slice(&std::fs::read(spool.path().join("rows/0.json")).unwrap()).unwrap();
    assert!(row["result"].get("repro").is_none());
    assert_eq!(
        row["result"]["tape_unrecorded"],
        "the original execution left no complete tape"
    );
    assert_eq!(row["result"]["failure"]["path"], "<snapshot>/pkg/a.hirsel");
    let term: Terminal =
        serde_json::from_slice(&std::fs::read(spool.path().join("terminal.json")).unwrap())
            .unwrap();
    assert_eq!(term.rows, 1);
    assert_eq!(term.status, 1);
    assert_eq!(term.diagnostic, None);
}
