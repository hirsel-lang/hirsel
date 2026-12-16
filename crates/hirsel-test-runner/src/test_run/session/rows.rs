use super::*;
use crate::test_run::LawReport;
use hirsel_observation_format::outcome::{self, CauseRecord, OutcomeRecord};
use serde_json::{Value, json};
use std::os::unix::process::ExitStatusExt;

impl Units {
    pub(super) fn report(
        &self,
        report: &mut Report,
        unit: usize,
        result: Option<TestResult>,
        pending: Option<Pending>,
    ) {
        let (test, seed, engine) = self.instances[unit].clone();
        let doc = self
            .doc_locations
            .as_ref()
            .and_then(|sites| sites.get(&test));
        let (json, several) = (self.json, self.engines);
        let label = match (seed, several) {
            (None, false) => test.to_string(),
            (Some(seed), false) => format!("{test} (seed {seed})"),
            (None, true) => format!("{test} ({})", engine.name()),
            (Some(seed), true) => format!("{test} (seed {seed}, {})", engine.name()),
        };
        let label = if let Some(site) = doc {
            format!("{label} ({site})")
        } else {
            label
        };
        let Some(result) = result else {
            if !json {
                self.reporter.not_run(&label);
            }
            let mut row =
                serde_json::json!({"definition":test.to_string(),"passed":false,"not_run":true});
            if let Some(seed) = seed {
                row["seed"] = seed.into();
            }
            row["engine"] = engine.name().into();
            if let Some(member) = &self.member {
                row["member"] = member.as_str().into();
            }
            report.rows.push(row);
            return;
        };
        let repro = self.repro.line(&test, seed, several.then_some(engine));
        let mut row = match result {
            Ok((outcome, source)) => {
                let stderr_path = self.write_outputs(report, &test, seed, engine, &outcome.output);
                let passed = outcome.passed();
                let wall_ms =
                    (source == Source::Executed).then(|| outcome.wall_time.as_secs_f64() * 1000.0);
                let original_wall_ms = (source == Source::Cached)
                    .then(|| u64::try_from(outcome.wall_time.as_millis()).unwrap_or(u64::MAX));
                let source = source.as_str();
                let corpus_note = outcome
                    .corpus
                    .map_or_else(String::new, |state| format!(" [property corpus {state}]"));
                let strength = self.laws.then(|| outcome.laws.strength());
                let mut laws_note = strength.map_or_else(String::new, |class| format!(" {class}"));
                let index = report.rows.len();
                if let Some((session, _)) = &mut report.coverage {
                    laws_note.push_str(&session.run(index, &test, seed, passed, &outcome.coverage));
                }
                let sim_replay = outcome
                    .sim
                    .as_ref()
                    .and_then(|sim| self.repro.sim_replay(&test, several.then_some(engine), sim));
                let repro = if outcome
                    .sim
                    .as_ref()
                    .is_some_and(|sim| sim.authoritative == "input-script")
                {
                    sim_replay.clone().unwrap_or(repro)
                } else {
                    repro
                };
                if !json {
                    self.reporter.outcome(
                        &outcome,
                        passed,
                        wall_ms,
                        source,
                        &label,
                        &corpus_note,
                        &laws_note,
                        &repro,
                    );
                }
                let mut row = serde_json::json!({"definition":test.to_string(),"passed":passed,"source":source,"status":outcome.output.status.code(),"stdout":String::from_utf8_lossy(&outcome.output.stdout),"timed_out":outcome.timed_out,"wall_ms":wall_ms,"original_wall_ms":original_wall_ms});
                if outcome.incomplete() {
                    row["incomplete"] = true.into();
                    row["verdict"] = "incomplete".into();
                } else if !outcome.host_grants.is_empty() {
                    row["verdict"] = "host-nondeterministic".into();
                }
                if !outcome.host_grants.is_empty() {
                    row["host_grants"] = serde_json::json!(outcome.host_grants);
                }
                if let Some(command) = sim_replay {
                    row["sim_replay"] = command.into();
                }
                if let Some(sim) = &outcome.sim {
                    row["sim"] = serde_json::json!(sim);
                }
                if !passed {
                    row["failure"] = of_outcome(&outcome);
                    row["repro"] = repro.into();
                    attach_stderr_path(&mut row, stderr_path, json);
                }
                if let Some(state) = outcome.corpus {
                    row["property_corpus"] = state.into();
                }
                if let Some(debug) = &self.debug
                    && !passed
                {
                    let retained =
                        pending.map(|pending| debug.finish(self.first_row + index, pending));
                    let tape = retained.as_ref().or(outcome.tape.as_ref());
                    let missing = Tape::Unrecorded("the run wrote no tape".into());
                    tape.unwrap_or(&missing).report(
                        &self.repro,
                        &test,
                        seed,
                        several.then_some(engine),
                        json,
                        &mut row,
                    );
                }
                if let Some(strength) = strength {
                    let reach = report
                        .reach
                        .as_mut()
                        .and_then(|suite| suite.test(&label, Some(&outcome.laws)));
                    if !json {
                        outcome.laws.print();
                        if let Some(reach) = reach {
                            println!("  reach {reach} tripwires");
                        }
                    }
                    row["law_strength"] = strength.into();
                    row["laws"] = outcome.laws.json_rows();
                    row["reach"] = reach.into();
                }
                row
            }
            Err(error) => {
                let index = report.rows.len();
                if let Some((session, _)) = &mut report.coverage {
                    session.run(
                        index,
                        &test,
                        seed,
                        false,
                        &RunCoverage::Unobserved("stopped".into()),
                    );
                }
                let mut row = serde_json::json!({"definition":test.to_string(),"passed":false,"source":"executed","failure":of_stop(&error),"repro":repro,"wall_ms":null});
                if self.debug.is_some() {
                    Tape::Unrecorded("the test stopped before it could record a tape".into())
                        .report(
                            &self.repro,
                            &test,
                            seed,
                            several.then_some(engine),
                            json,
                            &mut row,
                        );
                }
                if let Some(suite) = &mut report.reach {
                    let foreign = matches!(error, NativeStop::ForeignRecording { .. });
                    suite.test(&label, foreign.then_some(&LawReport::Foreign));
                }
                if self.laws {
                    row["law_strength"] = if matches!(error, NativeStop::ForeignRecording { .. }) {
                        "unobserved (FFI-8)"
                    } else {
                        "unobserved"
                    }
                    .into();
                    row["laws"] = serde_json::json!([]);
                }
                if !json {
                    self.reporter.stopped(&label, &error, &repro);
                }
                row
            }
        };
        if let Some(site) = doc
            && let Some(failure) = row.get_mut("failure")
            && failure["site"].is_null()
        {
            failure["site"] = site.as_str().into();
        }
        if let Some(seed) = seed {
            row["seed"] = seed.into();
        }
        row["engine"] = engine.name().into();
        if let Some(member) = &self.member {
            row["member"] = member.as_str().into();
        }
        report.rows.push(row);
    }
}

fn failure(kind: &str, site: Option<&str>, detail: Option<String>) -> Value {
    json!({"kind": kind, "site": site, "detail": detail})
}

pub(super) fn of_outcome(outcome: &TestOutcome) -> Value {
    if let Some((sweep, ordinal, problem)) = outcome.sweep_failure() {
        let mut row = problem.map_or_else(
            || of_run(outcome),
            |problem| failure(sweep.name(), None, Some(problem.to_owned())),
        );
        if let Some(ordinal) = ordinal {
            row[sweep.name()] = ordinal.into();
        }
        return row;
    }
    let Some(recorded) = &outcome.recorded else {
        return of_run(outcome);
    };
    // Never retried: a determined run that contradicts its recorded pass is a
    // runtime or runner fault, reported with both runs' outputs.
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let output = &outcome.output;
    let mut run = json!({
        "status": output.status.code(),
        "stdout": text(&output.stdout),
        "stderr": text(&output.stderr),
    });
    if !output.status.success() {
        run["failure"] = of_run(outcome);
    }
    let mut failure = failure("nondeterministic", None, outcome.nondeterminism());
    failure["recorded"] = json!({
        "status": 0,
        "stdout": text(&recorded.stdout),
        "stderr": text(&recorded.stderr),
    });
    if let Some(tester) = recorded.tester {
        failure["recorded"]["tester"] = tester.to_string().into();
    }
    failure["run"] = run;
    failure
}

fn of_run(outcome: &TestOutcome) -> Value {
    if outcome
        .sim
        .as_ref()
        .is_some_and(|sim| sim.starvation_failure)
    {
        return failure("starvation", None, Some("ready work never ran".into()));
    }
    if outcome.timed_out {
        return failure("timed_out", None, None);
    }
    if outcome.output.status.success()
        && let Some(cause) = outcome.unobserved_laws()
    {
        return failure("unobserved", None, Some(cause.to_owned()));
    }
    let decoded = outcome.outcome_record.as_deref().and_then(outcome::decode);
    let status = outcome.output.status;
    match status.code() {
        Some(101) => match decoded {
            Some(OutcomeRecord::CauseChain(causes)) if !causes.is_empty() => {
                let mut rows = causes.iter().map(cause_record_value);
                let mut primary = rows.next().unwrap();
                let rest: Vec<Value> = rows.collect();
                if !rest.is_empty() {
                    primary["causes"] = rest.into();
                }
                primary
            }
            _ => failure("failure", None, None),
        },
        Some(102) => match decoded {
            Some(OutcomeRecord::RunStop { name }) if name == crate::test_run::SIM_OUTSIDE_WAIT => {
                failure("incomplete", None, Some(name))
            }
            Some(OutcomeRecord::RunStop { name }) => failure("run_stop", None, Some(name)),
            _ => failure("run_stop", None, None),
        },
        Some(103) => match decoded {
            Some(OutcomeRecord::NotStarted { message }) => {
                failure("not_started", None, Some(message))
            }
            _ => failure("not_started", None, None),
        },
        Some(code) => match decoded {
            Some(OutcomeRecord::MainError { message }) if code == 1 => {
                failure("error", None, Some(message))
            }
            _ => failure("exit", None, Some(format!("status {code}"))),
        },
        None => match status.signal() {
            Some(signal) => {
                let mut row = failure("signal", None, Some(status.to_string()));
                row["signal"] = signal.into();
                row
            }
            None => failure("exit", None, Some(hirsel_launch::outcome_text(status))),
        },
    }
}

fn attach_stderr_path(row: &mut Value, path: Option<PathBuf>, json: bool) {
    let Some(path) = path else { return };
    let failure = &row["failure"];
    let run = if failure["kind"] == "nondeterministic" {
        &failure["run"]["failure"]
    } else {
        failure
    };
    if matches!(run["kind"].as_str(), Some("signal" | "exit")) {
        if !json {
            println!("  stderr: {}", path.display());
        }
        row["stderr_path"] = path.display().to_string().into();
    }
}

fn cause_record_value(record: &CauseRecord) -> Value {
    let kind = outcome::cause_name(record.kind).unwrap_or("failure");
    let mut detail = if let Some(detail) = &record.detail {
        Some(detail.clone())
    } else if let Some(message) = &record.message {
        Some(message.clone())
    } else if let (Some(requested), Some(available)) = (record.requested, record.available) {
        Some(format!("requested: {requested}, available: {available}"))
    } else {
        None
    };
    if let Some(limit) = record.root_limit {
        let note = format!("root limit {limit} bytes, raise tests.root_limit");
        detail = Some(match detail {
            Some(existing) => format!("{existing} ({note})"),
            None => note,
        });
    }
    failure(kind, record.site.as_deref(), detail)
}

fn of_stop(stop: &NativeStop) -> Value {
    let site = match stop {
        NativeStop::ForeignRecording { site, .. } => Some(site.as_str()),
        _ => None,
    };
    failure("stopped", site, Some(stop.to_string()))
}
