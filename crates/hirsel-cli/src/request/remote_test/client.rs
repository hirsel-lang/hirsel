use super::{
    ARTIFACT_BYTES, ARTIFACT_TOTAL, Error, Opt, PAGE_BYTES, Page, RESULTS_BYTES, ROUTE, ROWS,
    Request, TOKEN, forwarded, snapshot,
};
use crate::request::remote_runner::{
    Attempt, Failure, Runner, Signals, custody_deadline, interrupted, network, poll_pause,
    remaining, request_timeout, token,
};
use hirsel_core_ids::{CompilerIdentity, ContentHash, DefPath};
use hirsel_test_runner::test_run::{
    DEFAULT_DEBUG_REPORT_BYTES, DebugReport, REPORT_FULL, TestCache, session::summarize,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(in crate::request) fn client(
    compiler: CompilerIdentity,
    request: Request<Opt>,
) -> Result<i32, Error> {
    let endpoint = request
        .options
        .iter()
        .find_map(|option| match option {
            Opt::Remote(endpoint) => Some(endpoint.as_str()),
            _ => None,
        })
        .ok_or("remote test requires --remote")?;
    let runner = Runner::new(endpoint, ROUTE, token(TOKEN)?, "remote test")?;
    let dir = request.positional.as_deref().unwrap_or(".");
    let scope = std::fs::canonicalize(dir)?;
    let repro = crate::request::test_command::repro(&request);
    let mut options = Vec::new();
    let mut fixtures = BTreeMap::new();
    let mut cli_fixtures = Vec::new();
    let mut test_cache = None;
    let mut store = None;
    let mut json = false;
    let mut failed = false;
    for (option, words) in &request.typed {
        match option {
            Opt::Remote(_) | Opt::DebugReportBytes(_) | Opt::OptGoal(_) => {}
            Opt::Json => json = true,
            Opt::TestCache(path) => test_cache = Some(PathBuf::from(path)),
            Opt::Store(path) => store = Some(PathBuf::from(path)),
            Opt::TestFailed => failed = true,
            Opt::TestFixture(value) => {
                let (name, path) = value.split_once('=').ok_or("--fixture requires NAME=DIR")?;
                snapshot::binding(name)?;
                if fixtures.insert(name.to_owned(), Path::new(path)).is_some() {
                    return Err("duplicate remote test fixture binding".into());
                }
            }
            Opt::Grant(value) if value.starts_with("ReadOnlyDir=") => {
                cli_fixtures.push((options.len(), Path::new(&value["ReadOnlyDir=".len()..])));
                options.extend(words.iter().cloned());
            }
            option if forwarded(option) => options.extend(words.iter().cloned()),
            _ => return Err(format!("{} is unavailable with test --remote", words[0]).into()),
        }
    }
    for (number, (index, path)) in cli_fixtures.into_iter().enumerate() {
        let name = format!("cli-{number}");
        if fixtures.insert(name.clone(), path).is_some() {
            return Err("remote test fixture name collides with a CLI directory grant".into());
        }
        options[index + 1] = format!("ReadOnlyDir={name}");
    }
    if !request.arguments.is_empty() {
        return Err("test --remote does not take guest arguments".into());
    }
    let mut validated = request.options.clone();
    validated
        .retain(|option| !matches!(option, Opt::Remote(_) | Opt::TestFixture(_) | Opt::Locked));
    let flags = super::super::flags::CompilerFlags::read(validated, "test")?;
    flags.admit_opt_goal(false, hirsel_core_layout::OutputKind::Executable)?;
    let goal = flags.opt_goal;
    let cache_path = match test_cache.or(store) {
        Some(path) => path,
        None => hirsel_config_schema::user_config::compiler_store()?,
    };
    let failed = failed.then(|| {
        TestCache::read_only(&cache_path)
            .map(|cache| cache.failures(&scope))
            .unwrap_or_default()
    });
    let _signals = Signals::install()?;
    let captured = snapshot::Files::capture(&scope, &fixtures)?;
    if captured != snapshot::Files::capture(&scope, &fixtures)? {
        return Err("remote test workspace changed during snapshot capture".into());
    }
    let (files, member) = captured;
    let checker = compiler.checker().0.to_string();
    let snapshot = files.encode(
        checker.clone(),
        member,
        options,
        goal,
        failed,
        fixtures.into_keys().collect(),
    )?;
    if interrupted() {
        return Ok(hirsel_cli_args::Exit::Interrupted.code());
    }
    let debug = flags.test_schedule.debug.then(|| {
        DebugReport::new(
            cache_path.clone(),
            flags
                .test_schedule
                .debug_report_bytes
                .unwrap_or(DEFAULT_DEBUG_REPORT_BYTES),
        )
    });
    report(
        run(&runner, &snapshot, &checker, debug.as_ref()),
        json,
        &scope,
        &cache_path,
        &repro,
    )
}

fn report(
    result: Result<(Vec<super::Row>, super::Terminal), Failure>,
    json: bool,
    scope: &Path,
    cache_path: &Path,
    repro: &hirsel_test_runner::test_run::Repro,
) -> Result<i32, Error> {
    let (rows, terminal) = match result {
        Ok(result) => result,
        Err(Failure::Unavailable(reason)) => {
            let exit = hirsel_cli_args::Exit::Blocked.code();
            if json {
                let mut env = hirsel_envelope::Envelope::<serde_json::Value>::ok(
                    "test",
                    hirsel_envelope::ContractMode::Execute,
                    None,
                );
                env.fail_simple(
                    hirsel_envelope::RefusalCode::Unavailable,
                    hirsel_envelope::ExitClass::Blocked,
                    hirsel_envelope::DiagnosticKind::Transport,
                    format!("remote test runner unavailable: {reason}"),
                    hirsel_envelope::RetryPolicy::Read,
                    None,
                );
                crate::test_output::emit_test_envelope(env)?;
            } else {
                eprintln!("hirsel: remote test runner unavailable: {reason}");
            }
            return Ok(exit);
        }
        Err(Failure::Interrupted) => {
            if json {
                let mut env = hirsel_envelope::Envelope::<serde_json::Value>::ok(
                    "test",
                    hirsel_envelope::ContractMode::Execute,
                    None,
                );
                env.fail_simple(
                    hirsel_envelope::RefusalCode::Interrupted,
                    hirsel_envelope::ExitClass::Interrupted,
                    hirsel_envelope::DiagnosticKind::Transport,
                    "interrupted",
                    hirsel_envelope::RetryPolicy::None,
                    None,
                );
                crate::test_output::emit_test_envelope(env)?;
            }
            return Ok(130);
        }
        Err(Failure::Invalid(error)) => return Err(error),
    };
    let rows = rows
        .into_iter()
        .map(|row| {
            let mut result = row.result;
            if result["passed"] == false
                && result["not_run"] != true
                && let Some(test) = result["definition"].as_str().and_then(DefPath::from_full)
            {
                result["repro"] = repro.line(&test, result["seed"].as_u64(), None).into();
                if let Ok(sim) = serde_json::from_value::<
                    hirsel_test_runner::test_run::SimFailureInfo,
                >(result["sim"].clone())
                    && let Some(command) = repro.sim_replay(&test, None, &sim)
                {
                    if sim.authoritative == "input-script" {
                        result["repro"] = command.clone().into();
                    }
                    result["sim_replay"] = command.into();
                }
            }
            result
        })
        .collect::<Vec<_>>();
    if let Some(cache) = TestCache::open(cache_path)
        && let Err(error) = cache.record_result_rows(scope, &rows)
    {
        eprintln!("hirsel: could not record the failed tests for --failed: {error}");
    }
    let summary = summarize(&rows);
    if json {
        let payload = serde_json::json!({
            "passed": terminal.status == 0,
            "tests": rows,
            "summary": summary,
            "target": terminal.target,
            "compiler": terminal.compiler,
            "snapshot": terminal.snapshot,
            "diagnostic": terminal.diagnostic,
        });
        let mut env = hirsel_envelope::Envelope::ok(
            "test",
            hirsel_envelope::ContractMode::Execute,
            Some(payload),
        );
        if terminal.status == 0 {
            env.outcome = hirsel_envelope::Outcome::new("Passed", hirsel_envelope::Effect::None);
        } else {
            let mut diagnostics = hirsel_test_runner::test_run::diagnostics_from_rows(&rows);
            if let Some(diag) = &terminal.diagnostic {
                diagnostics.push(hirsel_envelope::Diagnostic::error(
                    hirsel_envelope::DiagnosticKind::Runtime,
                    if terminal.status == 2 {
                        hirsel_envelope::RefusalCode::NoTests
                    } else {
                        hirsel_envelope::RefusalCode::TestFailed
                    },
                    diag.clone(),
                ));
            }
            let code = if terminal.status == 2 {
                hirsel_envelope::RefusalCode::NoTests
            } else {
                hirsel_envelope::RefusalCode::TestFailed
            };
            let message = terminal.diagnostic.clone().unwrap_or_else(|| {
                if summary.incomplete != 0 {
                    format!(
                        "{} failed, {} timed out, {} incomplete",
                        summary.failed, summary.timed_out, summary.incomplete
                    )
                } else {
                    format!("{} failed, {} timed out", summary.failed, summary.timed_out)
                }
            });
            env.fail_with_exit(
                terminal.status,
                hirsel_envelope::Refusal::new(
                    code,
                    hirsel_envelope::ExitClass::from_exit(terminal.status),
                    message,
                    hirsel_envelope::RetryPolicy::None,
                    None,
                ),
                diagnostics,
            );
        }
        crate::test_output::emit_test_envelope(env)?;
    } else {
        for row in &rows {
            let category = match (
                row["not_run"].as_bool(),
                row["incomplete"].as_bool(),
                row["passed"].as_bool(),
            ) {
                (Some(true), _, _) => "not run",
                (_, Some(true), _) => "incomplete",
                (_, _, Some(true)) => "pass",
                _ => "fail",
            };
            let name = row["definition"].as_str().unwrap_or_default();
            let grants = serde_json::from_value::<Vec<String>>(row["host_grants"].clone())
                .unwrap_or_default();
            let note = crate::test_output::host_note(&grants);
            if let Some(seed) = row["seed"].as_u64() {
                println!("{category} remote {name} (seed {seed}){note}");
            } else {
                println!("{category} remote {name}{note}");
            }
            if let Ok(sim) = serde_json::from_value(row["sim"].clone()) {
                crate::test_output::sim_notes(&sim);
            }
            if let Some(path) = row["tape"].as_str() {
                println!("  tape: {path}");
                if let Some(release) = row["tape_release"].as_str() {
                    println!("  release reports: {release}");
                }
            }
            if let Some(reason) = row["tape_unrecorded"].as_str() {
                println!("  no tape: {reason}");
            }
            if let Some(reason) = row["tape_unavailable"].as_str() {
                println!("  tape unavailable: {reason}");
            }
        }
        if let Some(diagnostic) = &terminal.diagnostic {
            eprintln!("hirsel: {diagnostic}");
        }
        crate::test_output::write_terminal(
            &summary,
            &mut hirsel_guard::output::stdout().lock(),
            &rows,
        )?;
    }
    Ok(terminal.status)
}

fn run(
    runner: &Runner,
    snapshot: &snapshot::Encoded,
    checker: &str,
    report: Option<&DebugReport>,
) -> Result<(Vec<super::Row>, super::Terminal), Failure> {
    let attempt = runner.attempt()?;
    let response = runner
        .agent
        .put(attempt.url())
        .header("Authorization", runner.authorization())
        .header("Content-Type", "application/vnd.hirsel.test-workspace.v1")
        .send(snapshot.body.as_slice())
        .map_err(network)?;
    match response.status().as_u16() {
        201 | 202 => {}
        status => return Err(runner.http(status)),
    }
    let deadline = custody_deadline(response.headers(), Instant::now())?;
    let mut rows = Vec::new();
    let mut bytes = RESULTS_BYTES;
    let terminal = loop {
        let url = format!("{}/results?after={}", attempt.url(), rows.len());
        let mut response = runner
            .agent
            .get(&url)
            .header("Authorization", runner.authorization())
            .config()
            .timeout_global(Some(request_timeout(deadline)?))
            .build()
            .call()
            .map_err(network)?;
        let status = response.status().as_u16();
        if status == 204 {
            poll_pause(deadline)?;
            continue;
        }
        if status != 200 {
            return Err(runner.http(status));
        }
        let encoded = response
            .body_mut()
            .with_config()
            .limit(PAGE_BYTES as u64)
            .read_to_vec()
            .map_err(network)?;
        remaining(deadline)?;
        bytes = bytes
            .checked_sub(encoded.len())
            .ok_or_else(|| Failure::Invalid("remote test result exceeds its byte limit".into()))?;
        let page: Page =
            serde_json::from_slice(&encoded).map_err(|error| Failure::Invalid(error.into()))?;
        for row in page.rows {
            if rows.len() == ROWS
                || row.sequence != rows.len()
                || row.result["definition"].as_str().is_none()
                || row.result["passed"].as_bool().is_none()
                || row.result.get("tape").is_some_and(|tape| !tape.is_null())
                || (row.tape.is_some() && row.result["passed"] != false)
            {
                return Err(Failure::Invalid("invalid remote test result row".into()));
            }
            rows.push(row);
        }
        if let Some(terminal) = page.terminal {
            break terminal;
        }
        poll_pause(deadline)?;
    };
    if terminal.snapshot != snapshot.id {
        return Err(Failure::Invalid(
            "remote test terminal names a different snapshot".into(),
        ));
    }
    if terminal.status == 75 && rows.is_empty() && terminal.rows == 0 {
        return Err(Failure::Unavailable(
            terminal
                .diagnostic
                .unwrap_or_else(|| "target placement was refused".into()),
        ));
    }
    if terminal.checker != checker {
        return Err(Failure::Invalid(
            "remote test terminal names a different checker".into(),
        ));
    }
    let summary = summarize(
        &rows
            .iter()
            .map(|row| row.result.clone())
            .collect::<Vec<_>>(),
    );
    let valid_status = match terminal.status {
        0 => {
            summary.passed + summary.cached != 0
                && summary.failed + summary.timed_out + summary.incomplete + summary.not_run == 0
                && terminal.diagnostic.is_none()
        }
        1 => {
            summary.failed + summary.timed_out + summary.incomplete != 0
                || terminal.diagnostic.is_some()
        }
        2 => terminal.diagnostic.is_some(),
        _ => false,
    };
    if !valid_status || terminal.rows != rows.len() {
        return Err(Failure::Invalid(
            "remote test terminal result does not account for its rows".into(),
        ));
    }
    let mut lengths = BTreeMap::new();
    let mut wire = ARTIFACT_TOTAL;
    for tape in rows.iter().filter_map(|row| row.tape.as_ref()) {
        if report.is_none()
            || tape.digest.len() != 64
            || !tape.digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            || tape.bytes == 0
            || tape.bytes > ARTIFACT_BYTES
        {
            return Err(Failure::Invalid(
                "invalid remote test tape descriptor".into(),
            ));
        }
        match lengths.insert(&tape.digest, tape.bytes) {
            Some(length) if length != tape.bytes => {
                return Err(Failure::Invalid(
                    "inconsistent remote test tape length".into(),
                ));
            }
            Some(_) => (),
            None => {
                wire = wire.checked_sub(tape.bytes).ok_or_else(|| {
                    Failure::Invalid("remote test tapes exceed the download limit".into())
                })?
            }
        }
    }
    let mut imported = BTreeMap::new();
    for row in &mut rows {
        let result = row
            .result
            .as_object_mut()
            .ok_or_else(|| Failure::Invalid("invalid remote test row".into()))?;
        for local in [
            "replay",
            "repro",
            "sim_replay",
            "tape_release",
            "tape_unavailable",
        ] {
            result.remove(local);
        }
        let Some(tape) = row.tape.take() else {
            if result.contains_key("tape_unrecorded") {
                result.insert("tape".into(), serde_json::Value::Null);
            }
            continue;
        };
        let report = report.expect("the descriptors were admitted only for debug requests");
        let imported = match imported.entry(tape.digest.clone()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let artifact = if tape.bytes as u64 > report.remaining() {
                    Err(("tape_unrecorded", REPORT_FULL.to_owned()))
                } else {
                    match fetch_tape(runner, &attempt, &tape, deadline) {
                        Ok(bytes) => report
                            .import(row.sequence, &bytes)
                            .map_err(|reason| ("tape_unrecorded", reason)),
                        Err(Failure::Unavailable(reason)) => Err(("tape_unavailable", reason)),
                        Err(Failure::Invalid(error)) => {
                            Err(("tape_unavailable", error.to_string()))
                        }
                        Err(Failure::Interrupted) => return Err(Failure::Interrupted),
                    }
                };
                entry.insert(artifact)
            }
        };
        result.remove("tape_unrecorded");
        match imported {
            Ok(path) => {
                result.insert("tape".into(), path.display().to_string().into());
                result.insert("tape_release".into(), DebugReport::release(path).into());
            }
            Err((key, reason)) => {
                result.insert("tape".into(), serde_json::Value::Null);
                result.insert((*key).into(), reason.as_str().into());
            }
        }
    }
    Ok((rows, terminal))
}

fn fetch_tape(
    runner: &Runner,
    attempt: &Attempt<'_>,
    tape: &super::Artifact,
    deadline: Instant,
) -> Result<Vec<u8>, Failure> {
    let mut response = runner
        .agent
        .get(format!("{}/artifacts/{}", attempt.url(), tape.digest))
        .header("Authorization", runner.authorization())
        .config()
        .timeout_global(Some(request_timeout(deadline)?))
        .build()
        .call()
        .map_err(network)?;
    if response.status().as_u16() != 200 {
        return Err(runner.http(response.status().as_u16()));
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(tape.bytes as u64)
        .read_to_vec()
        .map_err(network)?;
    remaining(deadline)?;
    if bytes.len() != tape.bytes || ContentHash::of_bytes(&bytes).to_string() != tape.digest {
        return Err(Failure::Invalid(
            "remote test tape failed length or digest verification".into(),
        ));
    }
    Ok(bytes)
}
