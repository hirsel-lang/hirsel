use hirsel_core_driver::NativeStop;
use hirsel_envelope::{
    ContractMode, Diagnostic, DiagnosticKind, Effect, Envelope, ExitClass, Outcome, Refusal,
    RefusalCode, RetryPolicy,
};
use hirsel_test_runner::{
    coverage::Report,
    test_run::{
        Reach, TestOutcome,
        session::{Reporter, Summary, json_report},
    },
};
use std::io::{self, Write};

pub(crate) fn emit_test_envelope(mut env: Envelope<serde_json::Value>) -> io::Result<()> {
    env.normalize();
    hirsel_cli_args::exits::admit("test", env.exit);
    let value = serde_json::to_value(&env).map_err(io::Error::other)?;
    hirsel_meter::law_report::finish(&value)
}

pub struct Listing(pub(crate) Vec<(hirsel_core_ids::DefPath, Option<u64>)>);

impl Listing {
    pub(crate) fn rows(&self) -> impl Iterator<Item = serde_json::Value> + '_ {
        self.0
            .iter()
            .map(|(test, seed)| serde_json::json!({"definition": test.to_string(), "seed": seed}))
    }

    pub(crate) fn print(&self, json: bool) -> io::Result<()> {
        if json {
            let tests: Vec<_> = self.rows().collect();
            let mut env = Envelope::ok(
                "test",
                ContractMode::Read,
                Some(serde_json::json!({"mode": "list", "tests": tests})),
            );
            env.outcome = Outcome::new("Listed", Effect::None);
            emit_test_envelope(env)?;
        } else {
            for (test, seed) in &self.0 {
                match seed {
                    Some(seed) => println!("{test} (seed {seed})"),
                    None => println!("{test}"),
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn host_note(grants: &[String]) -> String {
    if grants.is_empty() {
        String::new()
    } else {
        format!(
            " [host-nondeterministic: {}. A seed cannot reproduce host responses]",
            grants.join(", ")
        )
    }
}

pub(crate) fn sim_notes(sim: &hirsel_test_runner::test_run::SimFailureInfo) {
    if sim.authoritative == "seed-build-settings" {
        println!(
            "  authoritative: seed {} on build {} with strategy {} and skew {}",
            sim.root_seed, sim.build_digest_short, sim.strategy, sim.skew_mode
        );
    } else {
        println!("  input script on build {}", sim.build_digest_short);
    }
    if let Some(facts) = &sim.participation {
        if facts.starved() {
            println!(
                "  ready but never ran: Units {:?}, tasks (Unit, task) {:?}",
                facts.unrun_units, facts.unrun_tasks
            );
        }
        if let Some(rejected) = &sim.rejected_participation {
            println!(
                "  rejected replay lost Units {:?}, tasks {:?}. Ready but never ran: Units {:?}, tasks {:?}",
                facts
                    .ran_units
                    .difference(&rejected.ran_units)
                    .collect::<Vec<_>>(),
                facts
                    .ran_tasks
                    .difference(&rejected.ran_tasks)
                    .collect::<Vec<_>>(),
                rejected.unrun_units,
                rejected.unrun_tasks
            );
        }
    }
    if let Some(reason) = &sim.withheld_reason {
        println!("  replay token withheld: {reason}");
    } else if let Some(token) = &sim.token
        && sim.authoritative == "seed-build-settings"
    {
        let strict = if sim.starvation_failure {
            "--sim-fail-on-starvation "
        } else {
            ""
        };
        println!(
            "  debugging aid for the same symptom: {strict}--sim-strategy {} --sim-replay {token}",
            sim.strategy
        );
    }
}

pub(crate) struct Output;

impl Reporter for Output {
    fn coverage(&self, facts: Vec<u8>) -> io::Result<Vec<u8>> {
        test_report(facts)
    }

    fn outcome(
        &self,
        outcome: &TestOutcome,
        passed: bool,
        wall_ms: Option<f64>,
        source: &str,
        label: &str,
        corpus_note: &str,
        laws_note: &str,
        repro: &str,
    ) {
        let Some(wall_ms) = wall_ms else {
            println!("pass {source} {label}{laws_note}");
            return;
        };
        let host_note = host_note(&outcome.host_grants);
        if passed {
            println!("pass {source} {label}{corpus_note}{laws_note}{host_note} ({wall_ms:.3} ms)");
            if let Some(sim) = &outcome.sim {
                sim_notes(sim);
            }
            return;
        }
        if outcome.incomplete() {
            let mut reason = "incomplete (SimOutsideWait)".to_owned();
            if !outcome.output.stderr.is_empty() {
                reason.push_str(": ");
                reason.push_str(
                    &String::from_utf8_lossy(&outcome.output.stderr)
                        .lines()
                        .collect::<Vec<_>>()
                        .join(" | "),
                );
            }
            println!(
                "incomplete {source} {label}{corpus_note}{laws_note}{host_note}: {reason} ({wall_ms:.3} ms)"
            );
            for line in String::from_utf8_lossy(&outcome.output.stdout).lines() {
                println!("  stdout: {line}");
            }
            println!("  repro: {repro}");
            return;
        }
        if let (Some(recorded), Some(detail)) = (&outcome.recorded, outcome.nondeterminism()) {
            println!(
                "fail {source} {label}{corpus_note}{laws_note}{host_note}: nondeterministic, {detail} ({wall_ms:.3} ms)"
            );
            let lines = |name: &str, bytes: &[u8]| {
                for line in String::from_utf8_lossy(bytes).lines() {
                    println!("  {name}: {line}");
                }
            };
            println!("  recorded: passed");
            lines("recorded stdout", &recorded.stdout);
            lines("recorded stderr", &recorded.stderr);
            if outcome.output.status.success() {
                println!("  this run: passed");
            } else {
                println!(
                    "  this run: {}",
                    hirsel_launch::outcome_text(outcome.output.status)
                );
            }
            lines("stdout", &outcome.output.stdout);
            lines("stderr", &outcome.output.stderr);
            println!("  repro: {repro}");
            return;
        }
        let mut reason = if outcome.timed_out {
            "execution timed out".to_owned()
        } else if let Some(cause) = outcome
            .unobserved_laws()
            .filter(|_| outcome.output.status.success())
        {
            format!("laws unobserved, {cause}")
        } else {
            hirsel_launch::outcome_text(outcome.output.status)
        };
        if let Some((sweep, ordinal, problem)) = outcome.sweep_failure() {
            let point = ordinal.map_or_else(
                || format!("{} baseline", sweep.name()),
                |n| format!("{} #{n}", sweep.name()),
            );
            reason = format!("{point}: {}", problem.unwrap_or(&reason));
        }
        if !outcome.output.stderr.is_empty() {
            reason.push_str(": ");
            reason.push_str(
                &String::from_utf8_lossy(&outcome.output.stderr)
                    .lines()
                    .collect::<Vec<_>>()
                    .join(" | "),
            );
        }
        if let Some(sim) = &outcome.sim {
            println!(
                "FAILED {} [sim seed 0x{:016x} profile={} skew={}]",
                outcome.definition, sim.root_seed, sim.strategy, sim.skew_mode
            );
            if sim.starvation_failure {
                reason = "starvation: ready work never ran".into();
            }
            println!("  reason: {reason} ({wall_ms:.3} ms)");
            sim_notes(sim);
            if sim.minimized {
                println!(
                    "  minimized: {} -> {} preemptions ({} overrides, {} skews)",
                    sim.original_preemptions,
                    sim.minimized_preemptions,
                    sim.override_count,
                    sim.skew_count
                );
            }
            if !sim.interleaving.is_empty() {
                println!("  interleaving:");
                for line in &sim.interleaving {
                    println!("    {line}");
                }
            }
            for line in String::from_utf8_lossy(&outcome.output.stdout).lines() {
                println!("  stdout: {line}");
            }
            println!("  repro: {repro}");
            return;
        }
        println!(
            "fail {source} {label}{corpus_note}{laws_note}{host_note}: {reason} ({wall_ms:.3} ms)"
        );
        for line in String::from_utf8_lossy(&outcome.output.stdout).lines() {
            println!("  stdout: {line}");
        }
        println!("  repro: {repro}");
    }

    fn stopped(&self, label: &str, error: &NativeStop, repro: &str) {
        if let NativeStop::ForeignRecording { site, .. } = error {
            eprintln!("{site}: recording refusal site");
            println!("fail executed {label}: {error}");
        } else {
            println!("fail executed {label}: {error} (time unavailable)");
        }
        println!("  repro: {repro}");
    }

    fn not_run(&self, label: &str) {
        println!("not run {label}: --fail-fast after an earlier failure");
    }

    fn finish(
        &self,
        json: bool,
        code: i32,
        summary: &Summary,
        rows: &[serde_json::Value],
        coverage: Option<&Report>,
        reach: Option<&Reach>,
        rebindings: Option<&hirsel_test_runner::test_run::DirRebindings>,
        remote: Option<&hirsel_core_driver::remote::RemoteStatus>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if json {
            let report = json_report(
                code == 0,
                summary,
                rows,
                coverage,
                reach.map(reach_json).transpose()?,
                rebindings,
                remote,
            );
            let mut env = Envelope::ok("test", ContractMode::Execute, Some(report));
            if code == 0 {
                env.outcome = Outcome::new("Passed", Effect::None);
            } else if code == 2 {
                env.fail_simple(
                    RefusalCode::NoTests,
                    ExitClass::Invalid,
                    DiagnosticKind::Input,
                    "no tests found",
                    RetryPolicy::None,
                    None,
                );
            } else {
                let diagnostics: Vec<Diagnostic> = diagnostics_from_rows(rows)?;
                let message = if summary.incomplete != 0 {
                    format!(
                        "{} failed, {} timed out, {} incomplete",
                        summary.failed, summary.timed_out, summary.incomplete
                    )
                } else {
                    format!("{} failed, {} timed out", summary.failed, summary.timed_out)
                };
                env.fail_with_exit(
                    code,
                    Refusal::new(
                        RefusalCode::TestFailed,
                        ExitClass::from_exit(code),
                        message,
                        RetryPolicy::None,
                        None,
                    ),
                    diagnostics,
                );
            }
            emit_test_envelope(env).map_err(|error| format!("write test report: {error}"))?;
        } else {
            if let Some(coverage) = coverage {
                print!("{}", coverage.text);
            }
            if let Some(reach) = reach {
                print!("{}", String::from_utf8(test_report(reach.facts(false)?)?)?);
            }
            write_terminal(summary, &mut hirsel_guard::output::stdout().lock(), rows)
                .map_err(|error| format!("write test summary: {error}"))?;
        }
        if let Some(warning) = remote.and_then(hirsel_core_driver::remote::RemoteStatus::warning) {
            eprintln!("hirsel: {warning}");
        }
        Ok(())
    }
}
pub(crate) fn write_terminal(
    summary: &Summary,
    out: &mut impl Write,
    rows: &[serde_json::Value],
) -> io::Result<()> {
    if summary.incomplete == 0 {
        writeln!(
            out,
            "test result: {} passed, {} failed, {} timed out, {} cached, {} not run",
            summary.passed, summary.failed, summary.timed_out, summary.cached, summary.not_run
        )?;
    } else {
        writeln!(
            out,
            "test result: {} passed, {} failed, {} timed out, {} incomplete, {} cached, {} not run",
            summary.passed,
            summary.failed,
            summary.timed_out,
            summary.incomplete,
            summary.cached,
            summary.not_run
        )?;
    }
    for row in rows
        .iter()
        .filter(|row| row["passed"] == false && row["refusal"] == true)
    {
        let definition = row["definition"].as_str().unwrap();
        writeln!(out, "  refusal case {definition}")?;
    }
    write_failure_groups(out, rows)
}

pub(crate) fn explain(
    report: hirsel_test_runner::test_run::Explanation<'_>,
    json: bool,
) -> io::Result<i32> {
    use hirsel_test_runner::test_run::Explanation;
    use serde_json::json;
    let Explanation {
        exit,
        root,
        rows,
        removed,
        profile,
        rebindings,
    } = report;
    let mut out = hirsel_guard::output::stdout().lock();
    if json {
        let mut result = json!({
            "snapshot": root.to_string(),
            "tests": rows,
            "removed": removed,
            "profile_changes": profile,
        });
        if let Some(rebindings) = rebindings {
            result["rebindings"] = json!(rebindings);
        }
        let mut env = Envelope::ok("test", ContractMode::Read, Some(result));
        if exit == 0 {
            env.outcome = Outcome::new("Explained", Effect::None);
        } else if exit == 2 {
            env.fail_simple(
                RefusalCode::NoTests,
                ExitClass::Invalid,
                DiagnosticKind::Input,
                "no tests found",
                RetryPolicy::None,
                None,
            );
        } else {
            let diagnostics: Vec<_> = rows
                .iter()
                .filter(|row| row["action"] == "refused")
                .map(|row| {
                    let test = row["test"].as_str().unwrap_or("test");
                    let reason = row["reason"].as_str().unwrap_or("refused");
                    Diagnostic::error(
                        DiagnosticKind::Refusal,
                        RefusalCode::TestFailed,
                        format!("{test}: {reason}"),
                    )
                })
                .collect();
            env.fail_with_exit(
                exit,
                Refusal::new(
                    RefusalCode::TestFailed,
                    ExitClass::Negative,
                    "one or more tests were refused during explanation",
                    RetryPolicy::None,
                    None,
                ),
                diagnostics,
            );
        }
        env.normalize();
        writeln!(out, "{}", serde_json::to_string(&env)?)?;
    } else {
        writeln!(out, "snapshot {root}")?;
        for field in profile {
            writeln!(out, "profile changed: {field}")?;
        }
        for row in rows {
            let test = row["test"].as_str().unwrap();
            let seed = row["seed"]
                .as_u64()
                .map_or_else(String::new, |seed| format!(" (seed {seed})"));
            writeln!(
                out,
                "{} {test}{seed}: {}",
                row["action"].as_str().unwrap(),
                row["reason"].as_str().unwrap()
            )?;
            if let Some(changes) = row["changes"].as_array() {
                for change in changes {
                    writeln!(out, "  {change}")?;
                }
            }
        }
        for row in removed {
            let test = row["test"].as_str().unwrap();
            if let Some(seed) = row["seed"].as_u64() {
                writeln!(out, "removed {test} (seed {seed})")?;
            } else {
                writeln!(out, "removed {test}")?;
            }
        }
    }
    Ok(exit)
}

// Project only report fields. Captured streams, tapes and the rest of the
// execution evidence stay in the original rows.
pub(crate) fn failure_report(rows: &[serde_json::Value], machine: bool) -> io::Result<Vec<u8>> {
    let mut facts = vec![u8::from(machine)];
    failure_facts(&mut facts, rows)?;
    if facts.len() == 1 {
        return Ok(if machine { b"[]".to_vec() } else { Vec::new() });
    }
    test_report(facts)
}

pub(crate) fn failure_facts(facts: &mut Vec<u8>, rows: &[serde_json::Value]) -> io::Result<()> {
    use hirsel_core_ids::encoding::write_fixed_vec;
    use serde_json::Value;
    for row in rows.iter().filter(|row| row["passed"] == false) {
        let failures: Vec<_> = row["failures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let failure = &row["failure"];
        let causes = failure["causes"].as_array().map_or(&[][..], Vec::as_slice);
        write_fixed_vec(
            facts,
            &(
                row["definition"].as_str().unwrap_or("test"),
                row["not_run"] == true,
                row["refusal"] == true,
                failures,
                row["engine"].as_str(),
                row["seed"].as_u64(),
                row["repro"].as_str(),
                row["stderr_path"].as_str(),
                causes.len() + 1,
            ),
        )?;
        for cause in std::iter::once(failure).chain(causes) {
            write_fixed_vec(
                facts,
                &(
                    cause["kind"].as_str().unwrap_or("failure"),
                    cause["site"].as_str().unwrap_or_default(),
                    cause["detail"].as_str(),
                ),
            )?;
        }
    }
    Ok(())
}

pub(crate) fn reach_json(reach: &Reach) -> io::Result<serde_json::Value> {
    Ok(serde_json::from_slice(&test_report(reach.facts(true)?)?)?)
}

pub(crate) fn test_report(facts: Vec<u8>) -> io::Result<Vec<u8>> {
    hirsel_core_eval::validate::run_program(
        "hirsel.test-report.v1",
        include_bytes!(concat!("../test-report.", "ir")),
        include_bytes!(concat!("../test-report.", "digest")),
        facts,
    )
    .map_err(io::Error::other)
}

pub(crate) fn diagnostics_from_rows(rows: &[serde_json::Value]) -> io::Result<Vec<Diagnostic>> {
    let report = failure_report(rows, true)?;
    Ok(serde_json::from_slice(&report)?)
}

fn write_failure_groups(out: &mut impl Write, rows: &[serde_json::Value]) -> io::Result<()> {
    out.write_all(&failure_report(rows, false)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_envelope::CauseLinkKind;
    use serde_json::json;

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
        let report = PackageLaw::pass(law.run(&[
            "test",
            "--workspace",
            "work",
            "--laws",
            "--json",
            "--rerun",
        ]));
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
}
