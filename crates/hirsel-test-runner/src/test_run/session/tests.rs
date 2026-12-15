use super::super::launch::Observe;
use super::super::sim_minimize::SimLaunchContext;
use super::*;
use hirsel_envelope::{CauseLinkKind, RefusalCode};
use hirsel_observation_format::outcome::{self, OutcomeRecord};
use std::os::unix::fs::PermissionsExt;

struct NullReporter;

impl Reporter for NullReporter {
    fn outcome(
        &self,
        _: &TestOutcome,
        _: bool,
        _: Option<f64>,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) {
    }

    fn stopped(&self, _: &str, _: &NativeStop, _: &str) {}

    fn not_run(&self, _: &str) {}

    fn finish(
        &self,
        _: bool,
        _: i32,
        _: &Summary,
        _: &[serde_json::Value],
        _: Option<&crate::coverage::Report>,
        _: Option<&(String, serde_json::Value)>,
        _: Option<&crate::test_run::DirRebindings>,
        _: Option<&hirsel_core_driver::remote::RemoteStatus>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        Ok(())
    }
}

static NULL_REPORTER: NullReporter = NullReporter;

fn test_path(name: &str) -> DefPath {
    DefPath::from_full(&format!("app@1/main/{name}")).unwrap()
}

fn write_script(dir: &Path, name: &str, body: &str) -> LaunchSpec {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let command = hirsel_launch::command(&path).unwrap();
    LaunchSpec::new(
        &command,
        Default::default(),
        Observe {
            laws: None,
            coverage: None,
            foreign: false,
        },
        None,
    )
}

fn run_stop_record(name: &str) -> Vec<u8> {
    outcome::encode(&OutcomeRecord::RunStop {
        name: name.to_owned(),
    })
}

fn sim_unit_in_run_phase(
    test: DefPath,
    seed: u64,
    spec: LaunchSpec,
    enable_minimize: bool,
    host_nondeterministic: bool,
) -> Unit {
    Unit {
        place_seed: None,
        open_places: Vec::new(),
        sealed_creds: Vec::new(),
        test,
        seed: Some(seed),
        engine: Engine::Native(hirsel_core_driver::native::Backend::Cranelift),
        sweep_jobs: 1,
        memory_budget: 0,
        phase: Phase::Run(
            None,
            None,
            Some(Box::new(SimLaunchContext {
                spec,
                build_digest_short: "0123456789abcdef".to_owned(),
                root_seed: seed,
                config: hirsel_core_ids::sim_token::SimRunConfig {
                    minimize: enable_minimize,
                    ..Default::default()
                },
                capture: None,
                host_grants: if host_nondeterministic {
                    vec!["HostClock parameter `c`".into()]
                } else {
                    Vec::new()
                },
            })),
        ),
        pending: None,
    }
}

fn report_single_outcome(
    dir: &Path,
    test: DefPath,
    seed: u64,
    outcome: TestOutcome,
) -> serde_json::Value {
    let units = Units {
        first_task: None,
        builds: crate::test_run::build_grant::Budget::new(),
        reporter: &NULL_REPORTER,
        doc_locations: None,
        product: None,
        options: NativeOptions::development(
            hirsel_compiler_id::IDENTITY,
            hirsel_core_driver::host::HOST_TARGET.triple().into(),
            dir.join("rt.a"),
            hirsel_core_driver::native::Link::Driver(dir.join("cc")),
            dir.join("program"),
            dir.join("cas"),
        ),
        runner: Runner::Native,
        timeout: None,
        replay: false,
        replay_tape: None,
        expect_verdict: None,
        cache: None,
        rerun: false,
        laws: false,
        debug: None,
        rebindings: None,
        member: None,
        first_row: 0,
        plain_runtime: None,
        corpus: None,
        units: Vec::new(),
        instances: vec![(
            test,
            Some(seed),
            Engine::Native(hirsel_core_driver::native::Backend::Cranelift),
        )],
        engines: false,
        building: BTreeMap::new(),
        repro: Repro {
            dir: "app".to_owned(),
            settings: vec!["--sim".to_owned()],
        },
        fail_fast: false,
        outputs: None,
        failed: AtomicBool::new(false),
        damaged_body: Mutex::new(None),
        failures: None,
        report: Mutex::new(Report {
            ended: BTreeMap::new(),
            reported: 0,
            rows: Vec::new(),
            coverage: None,
            reach: None,
            outputs_error: None,
        }),
        narrowed: false,
        no_tests: false,
        json: true,
    };
    let mut report = lock(&units.report);
    units.report(&mut report, 0, Some(Ok((outcome, Source::Executed))), None);
    report.rows.pop().unwrap()
}

#[test]
fn sim_outside_wait_maps_to_incomplete_and_skips_capture_minimization_and_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("capture-ran");
    let spec = write_script(
        dir.path(),
        "capture.sh",
        &format!("touch '{}'\nexit 102", marker.display()),
    );
    let test = test_path("outside_wait");
    for (enable_minimize, host_nondeterministic) in [(true, false), (false, true), (true, true)] {
        let mut unit = sim_unit_in_run_phase(
            test.clone(),
            7,
            spec.clone_for_sim(),
            enable_minimize,
            host_nondeterministic,
        );
        let ran = Ran::from_exit_record(
            102,
            b"run stop: SimOutsideWait\nSimOutsideWait: no simulated moves left\n".to_vec(),
            Some(run_stop_record("SimOutsideWait")),
        );
        let next = unit
            .advance(None, &Context::default(), Some(Ok(ran)))
            .expect("advance succeeds");
        let Err((outcome, Source::Executed)) = next else {
            panic!("expected terminal outcome");
        };

        assert!(!outcome.passed());
        assert!(outcome.is_sim_outside_wait());
        assert!(outcome.incomplete());
        assert!(outcome.sim.is_none());
        assert!(
            !marker.exists(),
            "SimOutsideWait must not spawn capture or minimization"
        );

        let row = report_single_outcome(dir.path(), test.clone(), 7, outcome);
        assert_eq!(row["passed"], false, "{row}");
        assert_eq!(row["incomplete"], true, "{row}");
        assert_eq!(row["verdict"], "incomplete", "{row}");
        assert_eq!(row["status"], 102, "{row}");
        assert_eq!(row.get("host_grants").is_some(), host_nondeterministic);
        assert!(row.get("sim").is_none(), "{row}");
        assert_eq!(row["failure"]["kind"], "incomplete", "{row}");
        assert_eq!(row["failure"]["detail"], "SimOutsideWait", "{row}");
        let repro = row["repro"].as_str().unwrap();
        assert!(
            !repro.contains("--sim-replay"),
            "SimOutsideWait repro must not emit a replay token: {repro}"
        );

        let rows = [row];
        let summary = Summary::from_rows(&rows);
        assert_eq!(summary.passed, 0);
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.timed_out, 0);
        assert_eq!(summary.incomplete, 1);
        let summary_json = serde_json::to_value(&summary).unwrap();
        assert_eq!(summary_json["incomplete"], 1);
        assert_eq!(summary_json["failed"], 0);

        let diags = failure::diagnostics_from_rows(&rows);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, RefusalCode::Unproved);
        assert!(diags[0].cause_chain.is_empty());

        let mut groups = Vec::new();
        failure::write_failure_groups(&mut groups, &rows).unwrap();
        let groups_text = String::from_utf8(groups).unwrap();
        assert!(
            groups_text.contains(
                "incomplete group app@1/main/outside_wait (cranelift): incomplete: SimOutsideWait"
            ),
            "{groups_text}"
        );
        assert!(!groups_text.contains("failure group"), "{groups_text}");
    }
}

fn capture_json() -> serde_json::Value {
    serde_json::json!({
        "root_seed": 11, "strategy": "uniform", "skew_mode": "off",
        "trace_digest": "original", "preemptions": 3, "step_count": 5,
        "decisions_len": 4, "outcome": "exited:1", "script_matched": true,
        "sparse_overrides": [[0, 1]], "skew_events": [], "interleaving": [],
        "ran_units": [0, 1], "unrun_units": [],
        "ran_tasks": [[0,0],[1,0]], "unrun_tasks": []
    })
}

fn set_capture(unit: &mut Unit, value: &serde_json::Value) {
    let Phase::Run(_, _, Some(ctx)) = &mut unit.phase else {
        panic!()
    };
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), value.to_string()).unwrap();
    ctx.capture = Some(file);
}

#[test]
fn sim_mixed_failure_keeps_observation_without_reexecution() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("capture-ran");
    let spec = write_script(
        dir.path(),
        "host.sh",
        &format!("touch '{}'", marker.display()),
    );
    let test = test_path("observed");
    let mut unit = sim_unit_in_run_phase(test.clone(), 11, spec, true, true);
    let ran = Ran::from_exit_record(101, b"assertion failed".to_vec(), None);
    let Err((outcome, Source::Executed)) = unit
        .advance(None, &Context::default(), Some(Ok(ran)))
        .unwrap()
    else {
        panic!()
    };
    assert!(!marker.exists());
    assert_eq!(outcome.output.stderr, b"assertion failed");
    let row = report_single_outcome(dir.path(), test, 11, outcome);
    assert_eq!(row["status"], 101);
    assert_eq!(row["verdict"], "host-nondeterministic");
    assert_eq!(row["host_grants"][0], "HostClock parameter `c`");
    assert!(row.get("sim").is_none());
    assert!(row.get("sim_replay").is_none());
}

#[test]
fn sim_final_replay_withholds_unverified_scripts_even_after_matching_probe() {
    let dir = tempfile::tempdir().unwrap();
    let test = test_path("verify");
    for variant in [
        "pass",
        "failure",
        "outside-wait",
        "missing",
        "seed",
        "strategy",
        "skew",
        "script",
        "unit",
        "task",
        "output",
        "trace",
        "absent-evidence",
    ] {
        let marker = dir.path().join(variant);
        let mut final_cap = capture_json();
        let mut status = 1;
        let mut stderr = "original";
        let mut stdout = "";
        match variant {
            "pass" => {
                status = 0;
                final_cap["outcome"] = "exited:0".into();
            }
            "failure" => stderr = "different",
            "outside-wait" => final_cap["outcome"] = "outside-wait".into(),
            "missing" => final_cap = serde_json::Value::Null,
            "seed" => final_cap["root_seed"] = 12.into(),
            "strategy" => final_cap["strategy"] = "pct4".into(),
            "skew" => final_cap["skew_mode"] = "bounded".into(),
            "trace" => final_cap["trace_digest"] = "different".into(),
            "script" => final_cap["script_matched"] = false.into(),
            "unit" => {
                final_cap["ran_units"] = serde_json::json!([0]);
                final_cap["unrun_units"] = serde_json::json!([1]);
                final_cap["ran_tasks"] = serde_json::json!([[0, 0]]);
            }
            "task" => {
                final_cap["ran_tasks"] = serde_json::json!([[0, 0]]);
                final_cap["unrun_tasks"] = serde_json::json!([[1, 0]]);
            }
            "output" => stdout = "different",
            "absent-evidence" => {
                final_cap.as_object_mut().unwrap().remove("ran_tasks");
            }
            _ => panic!(),
        }
        let spec = write_script(
            dir.path(),
            "probe.sh",
            &format!(
                r#"test -n "$HIRSEL_TEST_SIM_SCRIPT"
if [ ! -f '{marker}' ]; then
  printf '%s' '{initial}' > "$HIRSEL_TEST_SIM_CAPTURE"
  printf original >&2
else
  printf '%s' '{final_cap}' > "$HIRSEL_TEST_SIM_CAPTURE"
  printf '{stderr}' >&2
  printf '%s' '{stdout}'
  printf x >> '{marker}'
  exit {status}
fi
printf x >> '{marker}'
exit 1"#,
                marker = marker.display(),
                initial = capture_json()
            ),
        );
        let mut unit = sim_unit_in_run_phase(test.clone(), 11, spec, true, false);
        set_capture(&mut unit, &capture_json());
        let ran = Ran::from_exit_record(1, b"original".to_vec(), None);
        let Err((outcome, Source::Executed)) = unit
            .advance(None, &Context::default(), Some(Ok(ran)))
            .unwrap()
        else {
            panic!()
        };
        let row = report_single_outcome(dir.path(), test.clone(), 11, outcome);
        assert_eq!(std::fs::read(marker).unwrap(), b"xx", "{variant}");
        assert_eq!(row["sim"]["authoritative"], "seed-build-settings");
        assert_eq!(row["sim"]["trace_digest"], "original");
        assert_eq!(row["sim"]["minimized"], false);
        assert!(
            row["sim"]["withheld_reason"].is_string(),
            "{variant}: {row}"
        );
        assert!(
            row["sim"]["token"].is_null() && row.get("sim_replay").is_none(),
            "{variant}: {row}"
        );
        assert!(row["repro"].as_str().unwrap().contains("--seed 11"));
        if matches!(variant, "unit" | "task") {
            assert_eq!(row["sim"]["withheld_reason"], "participation changed");
            assert!(row["sim"]["rejected_participation"].is_object());
        }
    }
}

#[test]
fn sim_starvation_can_be_the_failure_and_must_survive_replay() {
    let dir = tempfile::tempdir().unwrap();
    let test = test_path("starvation");
    let mut capture = capture_json();
    capture["outcome"] = "exited:0".into();
    capture["unrun_units"] = serde_json::json!([2]);
    capture["unrun_tasks"] = serde_json::json!([[0, 1]]);
    for strict in [false, true] {
        let spec = write_script(
            dir.path(),
            "starve.sh",
            &format!("printf '%s' '{capture}' > \"$HIRSEL_TEST_SIM_CAPTURE\""),
        );
        let mut unit = sim_unit_in_run_phase(test.clone(), 11, spec, true, false);
        set_capture(&mut unit, &capture);
        let Phase::Run(_, _, Some(ctx)) = &mut unit.phase else {
            panic!()
        };
        ctx.config.fail_on_starvation = strict;
        let ran = Ran::from_exit_record(0, vec![], None);
        let Err((outcome, Source::Executed)) = unit
            .advance(None, &Context::default(), Some(Ok(ran)))
            .unwrap()
        else {
            panic!()
        };
        let row = report_single_outcome(dir.path(), test.clone(), 11, outcome);
        assert_eq!(row["passed"], !strict);
        assert_eq!(
            row["sim"]["participation"]["unrun_units"],
            serde_json::json!([2])
        );
        assert_eq!(
            row["sim"]["participation"]["unrun_tasks"],
            serde_json::json!([[0, 1]])
        );
        assert_eq!(row["sim"]["token"].is_string(), strict, "{row}");
        if strict {
            assert_eq!(row["failure"]["kind"], "starvation");
        }
    }
}

#[test]
fn sim_deadlock_behavior_remains_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let test = test_path("mutual_deadlock");
    let record_path = dir.path().join("deadlock.hout");
    std::fs::write(&record_path, run_stop_record("SimDeadlock")).unwrap();
    let capture_json = serde_json::json!({
        "root_seed": 42,
        "script_matched": true, "ran_units": [0], "unrun_units": [],
        "ran_tasks": [[0,0]], "unrun_tasks": [],
        "strategy": "uniform",
        "skew_mode": "off",
        "trace_digest": "deadbeef",
        "preemptions": 2,
        "now_world_ns": 500,
        "step_count": 3,
        "decisions_len": 2,
        "outcome": "deadlock",
        "sparse_overrides": [[0, 1]],
        "skew_events": [],
        "interleaving": ["step 0 run Unit(0)"]
    });
    let capture_path = dir.path().join("deadlock-capture.json");
    std::fs::write(&capture_path, capture_json.to_string()).unwrap();
    let spec = write_script(
        dir.path(),
        "deadlock.sh",
        &format!(
            "cp '{}' \"$HIRSEL_TEST_SIM_CAPTURE\"\neval \"cat '{}' >&$HIRSEL_OUTCOME_FD\"\nexit 102",
            capture_path.display(),
            record_path.display()
        ),
    );

    let mut unit = sim_unit_in_run_phase(test.clone(), 42, spec, true, false);
    set_capture(&mut unit, &capture_json);
    let ran = Ran::from_exit_record(
        102,
        b"run stop: SimDeadlock\nSimDeadlock: whole-world quiescence\n".to_vec(),
        Some(run_stop_record("SimDeadlock")),
    );
    let next = unit
        .advance(None, &Context::default(), Some(Ok(ran)))
        .expect("advance succeeds");
    let Err((outcome, Source::Executed)) = next else {
        panic!("expected terminal outcome");
    };

    assert!(!outcome.passed());
    assert!(!outcome.is_sim_outside_wait());
    assert!(!outcome.incomplete());
    let sim = outcome
        .sim
        .as_ref()
        .expect("SimDeadlock must still capture and minimize");
    assert!(sim.minimized);
    assert!(
        sim.token
            .as_deref()
            .is_some_and(|token| token.starts_with("hsim1:"))
    );

    let row = report_single_outcome(dir.path(), test, 42, outcome);
    assert_eq!(row["passed"], false, "{row}");
    assert!(row.get("incomplete").is_none(), "{row}");
    assert!(row.get("verdict").is_none(), "{row}");
    assert_eq!(row["status"], 102, "{row}");
    assert_eq!(row["failure"]["kind"], "run_stop", "{row}");
    assert_eq!(row["failure"]["detail"], "SimDeadlock", "{row}");
    assert!(
        row["sim"]["token"]
            .as_str()
            .is_some_and(|token| token.starts_with("hsim1:")),
        "{row}"
    );
    assert!(
        row["sim_replay"]
            .as_str()
            .is_some_and(|repro| repro.contains("--sim-replay hsim1:")),
        "{row}"
    );

    let rows = [row];
    let summary = Summary::from_rows(&rows);
    assert_eq!(summary.passed, 0);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.timed_out, 0);
    assert_eq!(summary.incomplete, 0);
    let summary_json = serde_json::to_value(&summary).unwrap();
    assert!(summary_json.get("incomplete").is_none(), "{summary_json}");
    assert_eq!(summary_json["failed"], 1);

    let diags = failure::diagnostics_from_rows(&rows);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, RefusalCode::RunStop);
    assert_eq!(diags[0].cause_chain.len(), 1);
    assert_eq!(diags[0].cause_chain[0].kind, CauseLinkKind::RunStop);

    let mut groups = Vec::new();
    failure::write_failure_groups(&mut groups, &rows).unwrap();
    let groups_text = String::from_utf8(groups).unwrap();
    assert!(
        groups_text.contains(
            "failure group app@1/main/mutual_deadlock (cranelift): run_stop: SimDeadlock"
        ),
        "{groups_text}"
    );
}

#[test]
fn sim_outside_wait_requires_typed_run_stop_and_exit_102() {
    let test = test_path("spoof");

    let spoofed_stderr = Ran::from_exit_record(
        102,
        b"run stop: SimOutsideWait\n".to_vec(),
        Some(run_stop_record("SimDeadlock")),
    )
    .outcome(&test);
    assert!(!spoofed_stderr.is_sim_outside_wait());
    assert_eq!(failure::of_outcome(&spoofed_stderr)["kind"], "run_stop");
    assert_eq!(
        failure::of_outcome(&spoofed_stderr)["detail"],
        "SimDeadlock"
    );

    let missing_record =
        Ran::from_exit_record(102, b"run stop: SimOutsideWait\n".to_vec(), None).outcome(&test);
    assert!(!missing_record.is_sim_outside_wait());
    assert_eq!(failure::of_outcome(&missing_record)["kind"], "run_stop");

    let wrong_exit = Ran::from_exit_record(
        101,
        b"run stop: SimOutsideWait\n".to_vec(),
        Some(run_stop_record("SimOutsideWait")),
    )
    .outcome(&test);
    assert!(!wrong_exit.is_sim_outside_wait());
    assert_eq!(failure::of_outcome(&wrong_exit)["kind"], "failure");

    let mut timed_out = Ran::from_exit_record(
        102,
        b"run stop: SimOutsideWait\n".to_vec(),
        Some(run_stop_record("SimOutsideWait")),
    )
    .outcome(&test);
    timed_out.timed_out = true;
    assert!(!timed_out.is_sim_outside_wait());
    assert_eq!(failure::of_outcome(&timed_out)["kind"], "timed_out");
}
