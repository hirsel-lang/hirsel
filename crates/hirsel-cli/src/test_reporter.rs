use hirsel_core_driver::NativeStop;
use hirsel_core_ids::encoding::{encode_fixed, write_fixed_vec};
use hirsel_envelope::{
    ContractMode, Diagnostic, DiagnosticKind, Effect, Envelope, ExitClass, Outcome, Refusal,
    RefusalCode, RetryPolicy,
};
use hirsel_test_runner::{
    coverage::Report,
    test_run::{
        Explanation, Reach, SimFailureInfo, TestOutcome,
        session::{Reporter, Summary, json_report},
    },
};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{self, Write};
use std::sync::LazyLock;

pub(crate) fn emit_test_envelope(mut env: Envelope<Value>) -> io::Result<()> {
    env.normalize();
    hirsel_cli_args::exits::admit("test", env.exit);
    let value = serde_json::to_value(&env).map_err(io::Error::other)?;
    hirsel_meter::law_report::finish(&value)
}

pub struct Listing(pub(crate) Vec<(hirsel_core_ids::DefPath, Option<u64>)>);

impl Listing {
    pub(crate) fn print(&self, json: bool) -> io::Result<()> {
        let mut facts = encode_fixed(&(9u8, json, self.0.len()))?;
        for (test, seed) in &self.0 {
            write_fixed_vec(&mut facts, &(test.to_string(), seed))?;
        }
        let report = test_report(facts)?;
        if !json {
            print!(
                "{}",
                std::str::from_utf8(&report).map_err(io::Error::other)?
            );
            return Ok(());
        }
        let tests: Value = serde_json::from_slice(&report)?;
        let mut env = Envelope::ok(
            "test",
            ContractMode::Read,
            Some(json!({"mode": "list", "tests": tests})),
        );
        env.outcome = Outcome::new("Listed", Effect::None);
        emit_test_envelope(env)
    }
}

fn render(facts: impl Serialize) -> String {
    let report =
        test_report(encode_fixed(&facts).expect("test facts")).expect("sealed test report");
    String::from_utf8(report).expect("test report text")
}

pub(crate) fn host_note(grants: &[String]) -> String {
    render((14u8, grants))
}

fn simulation(sim: &SimFailureInfo) -> impl Serialize + '_ {
    let minimized = sim.minimized.then_some((
        sim.original_preemptions,
        sim.minimized_preemptions,
        sim.override_count,
        sim.skew_count,
    ));
    (
        &sim.authoritative,
        sim.root_seed,
        &sim.strategy,
        &sim.skew_mode,
        &sim.build_digest_short,
        &sim.participation,
        &sim.rejected_participation,
        sim.starvation_failure,
        &sim.withheld_reason,
        &sim.token,
        minimized,
        &sim.interleaving,
    )
}

pub(crate) fn sim_notes(sim: &SimFailureInfo) {
    print!("{}", render((13u8, simulation(sim))));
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
        let output = &outcome.output;
        let failure = (!passed).then(|| {
            let recorded = outcome.recorded.as_ref().map(|record| {
                (
                    outcome.nondeterminism().unwrap(),
                    String::from_utf8_lossy(&record.stdout),
                    String::from_utf8_lossy(&record.stderr),
                )
            });
            (
                outcome.definition.to_string(),
                repro,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
                outcome.incomplete(),
                output.status.success(),
                hirsel_launch::outcome_text(output.status),
                recorded,
                outcome.timed_out,
                outcome.unobserved_laws(),
                outcome
                    .sweep_failure()
                    .map(|(sweep, n, problem)| (sweep.name(), n, problem)),
            )
        });
        print!(
            "{}",
            render((
                12u8,
                source,
                label,
                laws_note,
                wall_ms.map(|ms| format!("{ms:.3}")),
                corpus_note,
                &outcome.host_grants,
                outcome.sim.as_ref().map(simulation),
                failure
            ))
        );
    }

    fn stopped(&self, label: &str, error: &NativeStop, repro: &str) {
        let foreign = if let NativeStop::ForeignRecording { site, .. } = error {
            eprintln!("{site}: recording refusal site");
            true
        } else {
            false
        };
        print!(
            "{}",
            render((15u8, label, error.to_string(), repro, foreign))
        );
    }

    fn not_run(&self, label: &str) {
        print!("{}", render((16u8, label)));
    }

    fn finish(
        &self,
        json: bool,
        code: i32,
        summary: &Summary,
        rows: &[Value],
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
            let env = test_envelope(ContractMode::Execute, report, code, "Passed", || {
                let message = String::from_utf8(test_report(summary_facts(summary, true)?)?)
                    .map_err(io::Error::other)?;
                Ok((message, diagnostics_from_rows(rows)?))
            })?;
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

fn test_envelope(
    mode: ContractMode,
    result: Value,
    exit: i32,
    success: &str,
    failure: impl FnOnce() -> io::Result<(String, Vec<Diagnostic>)>,
) -> io::Result<Envelope<Value>> {
    let mut env = Envelope::ok("test", mode, Some(result));
    match exit {
        0 => env.outcome = Outcome::new(success, Effect::None),
        2 => env.fail_simple(
            RefusalCode::NoTests,
            ExitClass::Invalid,
            DiagnosticKind::Input,
            "no tests found",
            RetryPolicy::None,
            None,
        ),
        _ => {
            let (message, diagnostics) = failure()?;
            env.fail_with_exit(
                exit,
                Refusal::new(
                    RefusalCode::TestFailed,
                    ExitClass::from_exit(exit),
                    message,
                    RetryPolicy::None,
                    None,
                ),
                diagnostics,
            );
        }
    }
    Ok(env)
}

fn summary_facts(s: &Summary, machine: bool) -> io::Result<Vec<u8>> {
    encode_fixed(&(
        10u8,
        machine,
        s.passed,
        s.failed,
        s.timed_out,
        s.incomplete,
        s.cached,
        s.not_run,
    ))
}

pub(crate) fn write_terminal(
    summary: &Summary,
    out: &mut impl Write,
    rows: &[Value],
) -> io::Result<()> {
    let mut facts = summary_facts(summary, false)?;
    failure_facts(&mut facts, rows)?;
    out.write_all(&test_report(facts)?)
}

fn explanation(report: &Explanation<'_>, json: bool) -> io::Result<Vec<u8>> {
    let mut facts = encode_fixed(&(
        11u8,
        json,
        report.root.to_string(),
        &report.profile,
        report.rows.len(),
    ))?;
    for row in &report.rows {
        let changes: Vec<_> = row["changes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(Value::to_string)
            .collect();
        write_fixed_vec(
            &mut facts,
            &(
                row["test"].as_str().unwrap_or("test"),
                row["seed"].as_u64(),
                row["action"].as_str().unwrap_or_default(),
                row["reason"].as_str().unwrap_or("refused"),
                changes,
            ),
        )?;
    }
    for row in &report.removed {
        write_fixed_vec(
            &mut facts,
            &(row["test"].as_str().unwrap(), row["seed"].as_u64()),
        )?;
    }
    test_report(facts)
}

pub(crate) fn explain(report: Explanation<'_>, json: bool) -> io::Result<i32> {
    let mut out = hirsel_guard::output::stdout().lock();
    if !json {
        out.write_all(&explanation(&report, false)?)?;
        return Ok(report.exit);
    }
    let exit = report.exit;
    let mut result = json!({
        "snapshot": report.root.to_string(),
        "tests": report.rows,
        "removed": report.removed,
        "profile_changes": report.profile,
    });
    if let Some(rebindings) = report.rebindings {
        result["rebindings"] = json!(rebindings);
    }
    let mut env = test_envelope(ContractMode::Read, result, exit, "Explained", || {
        let messages: Vec<String> = serde_json::from_slice(&explanation(&report, true)?)?;
        let diagnostics = messages
            .into_iter()
            .map(|message| {
                Diagnostic::error(DiagnosticKind::Refusal, RefusalCode::TestFailed, message)
            })
            .collect();
        Ok((
            "one or more tests were refused during explanation".into(),
            diagnostics,
        ))
    })?;
    env.normalize();
    writeln!(out, "{}", serde_json::to_string(&env)?)?;
    Ok(exit)
}

// Project only report fields. Captured streams, tapes and the rest of the
// execution evidence stay in the original rows.
pub(crate) fn failure_facts(facts: &mut Vec<u8>, rows: &[Value]) -> io::Result<()> {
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

pub(crate) fn reach_json(reach: &Reach) -> io::Result<Value> {
    Ok(serde_json::from_slice(&test_report(reach.facts(true)?)?)?)
}

pub(crate) fn test_report(facts: Vec<u8>) -> io::Result<Vec<u8>> {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: LazyLock<Result<Box<Program>, String>> = LazyLock::new(|| {
        hirsel_core_eval::validate::prepare_program(
            "hirsel.test-report.v1",
            include_bytes!(concat!("../test-report.", "ir")),
            include_bytes!(concat!("../test-report.", "digest")),
        )
        .map(|program| Box::new(program) as Box<Program>)
    });
    let program = PROGRAM
        .as_ref()
        .map_err(|error| io::Error::other(error.clone()))?;
    program(facts).map_err(io::Error::other)
}

pub(crate) fn diagnostics_from_rows(rows: &[Value]) -> io::Result<Vec<Diagnostic>> {
    let mut facts = vec![1];
    failure_facts(&mut facts, rows)?;
    Ok(serde_json::from_slice(&test_report(facts)?)?)
}

#[cfg(test)]
mod tests;
