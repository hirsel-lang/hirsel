use super::*;
use hirsel_envelope::CauseLinkKind;
use serde_json::json;

fn write_failure_groups(out: &mut impl Write, rows: &[Value]) -> io::Result<()> {
    let mut facts = vec![0];
    failure_facts(&mut facts, rows)?;
    out.write_all(&test_report(facts)?)
}

#[test]
fn reach_reports_production_sites_in_workspace_and_terminal() {
    use hirsel_native_fixtures::PackageLaw;
    let law = PackageLaw::new();
    law.write("work/hirsel.hcfg", r#"pkg_v1.Workspace(members: ["app"])"#);
    law.library(
        "work/app",
        "local/app",
        "1.0.0",
        "pub fn probe(n: u64) { assert(n < 10)\n    if n == 4 { assert(n > 0) }\n}\n",
        r#"dependencies: [], tests: Some(Tests(sources: [("checks.hirsel", "checks")],
                root_limit: Some(67108864), grants: [], runs: []))"#,
    );
    law.write(
        "work/app/checks.hirsel",
        "@test fn observed() -> Result[(), ()] { app.probe(2)\n    assert(true)\n    Ok(()) }\n",
    );
    let report =
        PackageLaw::pass(law.run(&["test", "--workspace", "work", "--laws", "--json", "--rerun"]));
    let doc: serde_json::Value = serde_json::from_str(&report).unwrap();
    let member = &doc["result"]["members"][0];
    assert_eq!(member["tests"][0]["reach"], 1);
    assert_eq!(
        member["reach"]["tripwires"],
        json!({"reached": 1, "total": 2})
    );
    assert_eq!(
        member["reach"]["definitions"],
        json!([{
            "definition": "local/app@1/app/probe", "total": 2,
            "unreached": ["local/app@1/app/probe#assert2"]
        }])
    );
    let terminal = PackageLaw::pass(law.run(&["test", "work/app", "--laws", "--rerun"]));
    assert!(terminal.contains("reach  local/app@1  tripwires 1/2   1 definitions with unreached\n  local/app@1/app/probe  1 of 2 unreached\n    local/app@1/app/probe#assert2   local/app@1/app.hirsel:2:17\n"), "{terminal}");
}

#[test]
fn report_outside_wait() {
    let rows = [
        serde_json::json!({"definition":"app@1/main/outside_wait","passed":false,"engine":"cranelift","failure":{"kind":"incomplete","detail":"SimOutsideWait"},"repro":"hirsel test"}),
    ];
    let diags = diagnostics_from_rows(&rows).unwrap();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, RefusalCode::Unproved);
    assert!(diags[0].cause_chain.is_empty());

    let mut groups = Vec::new();
    write_failure_groups(&mut groups, &rows).unwrap();
    let groups_text = String::from_utf8(groups).unwrap();
    assert!(
        groups_text.contains(
            "incomplete group app@1/main/outside_wait (cranelift): incomplete: SimOutsideWait"
        ),
        "{groups_text}"
    );
    assert!(!groups_text.contains("failure group"), "{groups_text}");
}

#[test]
fn report_mutual_deadlock() {
    let rows = [
        serde_json::json!({"definition":"app@1/main/mutual_deadlock","passed":false,"engine":"cranelift","failure":{"kind":"run_stop","detail":"SimDeadlock"},"repro":"hirsel test"}),
    ];
    let diags = diagnostics_from_rows(&rows).unwrap();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, RefusalCode::RunStop);
    assert_eq!(diags[0].cause_chain.len(), 1);
    assert_eq!(diags[0].cause_chain[0].kind, CauseLinkKind::RunStop);

    let mut groups = Vec::new();
    write_failure_groups(&mut groups, &rows).unwrap();
    let groups_text = String::from_utf8(groups).unwrap();
    assert!(
        groups_text.contains(
            "failure group app@1/main/mutual_deadlock (cranelift): run_stop: SimDeadlock"
        ),
        "{groups_text}"
    );
}
#[test]
fn report_mixed_failures() {
    let rows = [
        json!({"definition":"skip","passed":false,"not_run":true}),
        json!({"definition":"case","passed":false,"refusal":true,"failures":["one","two"]}),
        json!({"definition":"x","passed":false,"failure":{"kind":"not_started","site":"src:2:5","detail":"bad","causes":[{"kind":"exit"},{"kind":"Fail","site":"a:4:6"}]},"stderr_path":"a\nb","repro":"repeat"}),
    ];
    let diags = diagnostics_from_rows(&rows).unwrap();
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].message, "case: one; two");
    assert_eq!(
        diags[1].message,
        "x: not_started: bad; stderr saved to a\nb"
    );
    assert_eq!(diags[1].code, RefusalCode::NotStarted);
    assert_eq!(diags[1].primary.as_ref().unwrap().column, Some(5));
    let links = &diags[1].cause_chain;
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].kind, CauseLinkKind::StartupGrant);
    assert_eq!(links[1].kind, CauseLinkKind::Fail);
    assert_eq!(links[1].site.as_ref().unwrap().line, Some(4));
    let mut text = vec![];
    write_terminal(
        &hirsel_test_runner::test_run::session::summarize(&rows),
        &mut text,
        &rows,
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(text).unwrap(),
        "test result: 0 passed, 2 failed, 0 timed out, 0 cached, 1 not run\n  refusal case case\n  failure group x: not_started at src:2:5 (1 run)\n  repeat\n"
    );
}

#[test]
fn listing_and_skips_follow_request_output_capture() {
    let path = hirsel_core_ids::DefPath::from_full("local/app@1/m/check").unwrap();
    let listing = Listing(vec![(path.clone(), None), (path, Some(u64::MAX))]);
    let (result, printed) = hirsel_guard::output::capture(|| {
        listing.print(false).unwrap();
        Output.not_run("other");
    });
    result.unwrap();
    assert_eq!(
        String::from_utf8(printed.out).unwrap(),
        "local/app@1/m/check\nlocal/app@1/m/check (seed 18446744073709551615)\nnot run other: --fail-fast after an earlier failure\n"
    );
    assert!(printed.err.is_empty());
}

#[test]
fn simulation_reports_only_lost_participants_and_seeded_replay() {
    let mut sim: SimFailureInfo = serde_json::from_value(json!({
        "authoritative": "seed-build-settings", "original_trace_digest": "", "trace_digest": "",
        "participation": {"ran_units":[2,1], "unrun_units":[4], "ran_tasks":[[2,1],[1,1]], "unrun_tasks":[[4,3]]},
        "rejected_participation": {"ran_units":[1,3], "unrun_units":[], "ran_tasks":[[1,1]], "unrun_tasks":[[2,1]]},
        "starvation_failure":true, "root_seed":8, "strategy":"fair", "skew_mode":"none",
        "build_digest_short":"abc", "original_preemptions":3, "minimized_preemptions":2,
        "override_count":0, "skew_count":0, "minimized":true, "token":"abc123", "interleaving":["step"]
    })).unwrap();
    let notes = |sim: &SimFailureInfo| {
        let (result, printed) = hirsel_guard::output::capture(|| sim_notes(sim));
        result.unwrap();
        String::from_utf8(printed.out).unwrap()
    };
    assert_eq!(
        notes(&sim),
        concat!(
            "  authoritative: seed 8 on build abc with strategy fair and skew none\n",
            "  ready but never ran: Units {4}, tasks (Unit, task) {(4, 3)}\n",
            "  rejected replay lost Units [2], tasks [(2, 1)]. Ready but never ran: Units {}, tasks {(2, 1)}\n",
            "  debugging aid for the same symptom: --sim-fail-on-starvation --sim-strategy fair --sim-replay abc123\n",
        )
    );
    sim.authoritative = "input-script".into();
    sim.participation = None;
    assert_eq!(notes(&sim), "  input script on build abc\n");
    assert_eq!(host_note(&[]), "");
    assert_eq!(
        host_note(&["Clock".into(), "Net".into()]),
        " [host-nondeterministic: Clock, Net. A seed cannot reproduce host responses]"
    );
}

#[test]
fn explanation_reports_removed_instances_and_only_refused_diagnostics() {
    let report = Explanation {
        exit: 1,
        root: hirsel_core_ids::ContentHash([1; 32]),
        profile: vec!["engine"],
        rows: vec![
            json!({"test":"x","action":"run","seed":0,"reason":"new","changes":[{"n":1}]}),
            json!({"test":"y","action":"refused","reason":"missing \"input\""}),
        ],
        removed: vec![json!({"test":"z","seed":9})],
        rebindings: None,
    };
    assert_eq!(
        String::from_utf8(explanation(&report, false).unwrap()).unwrap(),
        format!(
            "snapshot {}\nprofile changed: engine\nrun x (seed 0): new\n  {{\"n\":1}}\nrefused y: missing \"input\"\nremoved z (seed 9)\n",
            report.root
        )
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&explanation(&report, true).unwrap()).unwrap(),
        json!(["y: missing \"input\""])
    );
}

#[test]
fn failed_execution_keeps_reason_repro_summary_and_exit() {
    use hirsel_native_fixtures::PackageLaw;
    let law = PackageLaw::new();
    law.library(
        "app",
        "local/app",
        "1.0.0",
        "pub fn value() -> u64 { 4 }\n",
        r#"dependencies: [], tests: Some(Tests(sources: [("checks.hirsel", "checks")],
                root_limit: Some(67108864), grants: [], runs: []))"#,
    );
    law.write(
        "app/checks.hirsel",
        "@test fn rejected() -> Result[(), ()] { Error(()) }\n",
    );
    let (code, terminal, error) = law.run(&["test", "app", "--rerun"]);
    assert_eq!(code, Some(1), "{terminal}\n{error}");
    assert!(terminal.starts_with("fail executed local/app@1/checks/rejected: returned an error, exit status 1: error: () ("), "{terminal}");
    assert!(
        terminal.contains(" ms)\n  repro: hirsel test "),
        "{terminal}"
    );
    assert!(terminal.contains("test result: 0 passed, 1 failed, 0 timed out, 0 cached, 0 not run\n  failure group local/app@1/checks/rejected (cranelift): error: () (1 run)\n"), "{terminal}");
    let (code, machine, error) = law.run(&["test", "app", "--rerun", "--json"]);
    assert_eq!(code, Some(1), "{machine}\n{error}");
    let message: Value = serde_json::from_str(&machine).unwrap();
    assert_eq!(message["error"]["message"], "1 failed, 0 timed out");
}
