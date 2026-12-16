use super::{
    Error, Opt, PAGE_BYTES, Page, RESULTS_BYTES, ROUTE, Request, TOKEN, forwarded, snapshot,
};
use crate::request::remote_runner::{
    Attempt, Failure, Runner, Signals, custody_deadline, interrupted, network, poll_pause,
    remaining, request_timeout, token,
};
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_ids::{CompilerIdentity, ContentHash, DefPath};
use hirsel_envelope::{
    ContractMode, Diagnostic, DiagnosticKind, Effect, Envelope, ExitClass, Outcome, Refusal,
    RefusalCode, RetryPolicy,
};
use hirsel_test_runner::test_run::{
    DEFAULT_DEBUG_REPORT_BYTES, DebugReport, REPORT_FULL, SimFailureInfo, TestCache,
    session::summarize,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Instant;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
type PlanOut = (
    Vec<String>,
    Vec<(String, String)>,
    Option<String>,
    Option<String>,
    bool,
    bool,
);

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.remote-test-client-plan.v1",
                include_bytes!(concat!("../../../remote-test-client-plan.", "ir")),
                include_bytes!(concat!("../../../remote-test-client-plan.", "digest")),
            )
            .expect("sealed remote test client plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("remote test client input");
    read_fixed(&PROGRAM(bytes).expect("remote test client worker"))
        .expect("sealed remote test client reply")
}

pub(super) fn plan_request(request: &Request<Opt>) -> Result<PlanOut, Error> {
    let entries: Vec<_> = request
        .typed
        .iter()
        .map(|(opt, words)| {
            let (tag, val) = match opt {
                Opt::Remote(_) | Opt::DebugReportBytes(_) | Opt::OptGoal(_) => (0u8, ""),
                Opt::Json => (1, ""),
                Opt::TestCache(p) => (2, p.as_str()),
                Opt::Store(p) => (3, p.as_str()),
                Opt::TestFailed => (4, ""),
                Opt::TestFixture(v) => (5, v.as_str()),
                Opt::Grant(v) => (6, v.as_str()),
                o if forwarded(o) => (7, ""),
                _ => (8, ""),
            };
            (tag, val, words.as_slice())
        })
        .collect();
    call::<Result<PlanOut, String>>((0u8, !request.arguments.is_empty(), entries))
        .map_err(Into::into)
}

pub(super) fn validate_page_rows(existing: usize, rows: &[super::Row]) -> Result<(), Failure> {
    let facts: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.sequence as u64,
                r.result["definition"].as_str().is_some(),
                r.result["passed"].as_bool().is_some(),
                r.result["passed"] == false,
                r.result.get("tape").is_some_and(|t| !t.is_null()),
                r.tape.is_some(),
            )
        })
        .collect();
    call::<Result<(), String>>((1u8, existing as u64, facts))
        .map_err(|msg| Failure::Invalid(msg.into()))
}

pub(super) fn verify_terminal(
    snapshot_id: &str,
    checker: &str,
    has_report: bool,
    rows: &[super::Row],
    terminal: &super::Terminal,
) -> Result<(), Failure> {
    let s = summarize(&rows.iter().map(|r| r.result.clone()).collect::<Vec<_>>());
    let counts = [
        s.passed,
        s.cached,
        s.failed,
        s.timed_out,
        s.incomplete,
        s.not_run,
    ]
    .map(|n| n as u64);
    let tapes: Vec<_> = rows
        .iter()
        .filter_map(|r| r.tape.as_ref().map(|t| (t.digest.as_str(), t.bytes as u64)))
        .collect();
    call::<Result<(), (u8, String)>>((
        2u8,
        snapshot_id,
        checker,
        has_report,
        rows.len() as u64,
        &terminal.snapshot,
        &terminal.checker,
        terminal.status as i64 as u64,
        terminal.rows as u64,
        &terminal.diagnostic,
        counts,
        tapes,
    ))
    .map_err(|(kind, msg)| {
        if kind == 1 {
            Failure::Unavailable(msg)
        } else {
            Failure::Invalid(msg.into())
        }
    })
}

pub(in crate::request) fn client(
    compiler: CompilerIdentity,
    request: Request<Opt>,
) -> Result<i32, Error> {
    let endpoint = request
        .options
        .iter()
        .find_map(|o| match o {
            Opt::Remote(e) => Some(e.as_str()),
            _ => None,
        })
        .ok_or("remote test requires --remote")?;
    let runner = Runner::new(endpoint, ROUTE, token(TOKEN)?, "remote test")?;
    let scope = std::fs::canonicalize(request.positional.as_deref().unwrap_or("."))?;
    let repro = crate::request::test_command::repro(&request);
    let (options, fixture_pairs, test_cache, store, json, failed) = plan_request(&request)?;
    let fixtures: BTreeMap<String, &Path> = fixture_pairs
        .iter()
        .map(|(k, v)| (k.clone(), Path::new(v.as_str())))
        .collect();
    let mut validated = request.options.clone();
    validated.retain(|o| !matches!(o, Opt::Remote(_) | Opt::TestFixture(_) | Opt::Locked));
    let flags = super::super::flags::CompilerFlags::read(validated, "test")?;
    flags.admit_opt_goal(false, hirsel_core_layout::OutputKind::Executable)?;
    let cache_path = match test_cache.or(store).map(PathBuf::from) {
        Some(path) => path,
        None => hirsel_config_schema::user_config::compiler_store()?,
    };
    let failed = failed.then(|| {
        TestCache::read_only(&cache_path)
            .map(|c| c.failures(&scope))
            .unwrap_or_default()
    });
    let _signals = Signals::install()?;
    let captured = snapshot::Files::capture(&scope, &fixtures)?;
    if captured != snapshot::Files::capture(&scope, &fixtures)? {
        return Err("remote test workspace changed during snapshot capture".into());
    }
    let checker = compiler.checker().0.to_string();
    let snapshot = captured.0.encode(
        checker.clone(),
        captured.1,
        options,
        flags.opt_goal,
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
        Err(Failure::Invalid(error)) => return Err(error),
        Err(failure) => {
            let (exit, code, class, retry, message, print_err) = match failure {
                Failure::Unavailable(reason) => (
                    hirsel_cli_args::Exit::Blocked.code(),
                    RefusalCode::Unavailable,
                    ExitClass::Blocked,
                    RetryPolicy::Read,
                    format!("remote test runner unavailable: {reason}"),
                    true,
                ),
                Failure::Interrupted => (
                    130,
                    RefusalCode::Interrupted,
                    ExitClass::Interrupted,
                    RetryPolicy::None,
                    "interrupted".to_owned(),
                    false,
                ),
                Failure::Invalid(_) => unreachable!(),
            };
            if json {
                let mut env =
                    Envelope::<serde_json::Value>::ok("test", ContractMode::Execute, None);
                env.fail_simple(code, class, DiagnosticKind::Transport, message, retry, None);
                crate::test_output::emit_test_envelope(env)?;
            } else if print_err {
                eprintln!("hirsel: {message}");
            }
            return Ok(exit);
        }
    };
    let rows: Vec<_> = rows
        .into_iter()
        .map(|row| {
            let mut result = row.result;
            if result["passed"] == false
                && result["not_run"] != true
                && let Some(test) = result["definition"].as_str().and_then(DefPath::from_full)
            {
                result["repro"] = repro.line(&test, result["seed"].as_u64(), None).into();
                if let Ok(sim) = serde_json::from_value::<SimFailureInfo>(result["sim"].clone())
                    && let Some(cmd) = repro.sim_replay(&test, None, &sim)
                {
                    if sim.authoritative == "input-script" {
                        result["repro"] = cmd.clone().into();
                    }
                    result["sim_replay"] = cmd.into();
                }
            }
            result
        })
        .collect();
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
        let mut env = Envelope::ok("test", ContractMode::Execute, Some(payload));
        if terminal.status == 0 {
            env.outcome = Outcome::new("Passed", Effect::None);
        } else {
            let (no_tests, message): (bool, String) = call((
                3u8,
                terminal.status as i64 as u64,
                &terminal.diagnostic,
                summary.failed as u64,
                summary.timed_out as u64,
                summary.incomplete as u64,
            ));
            let code = if no_tests {
                RefusalCode::NoTests
            } else {
                RefusalCode::TestFailed
            };
            let mut diagnostics = crate::test_output::diagnostics_from_rows(&rows)?;
            if let Some(diag) = &terminal.diagnostic {
                diagnostics.push(Diagnostic::error(
                    DiagnosticKind::Runtime,
                    code,
                    diag.clone(),
                ));
            }
            env.fail_with_exit(
                terminal.status,
                Refusal::new(
                    code,
                    ExitClass::from_exit(terminal.status),
                    message,
                    RetryPolicy::None,
                    None,
                ),
                diagnostics,
            );
        }
        crate::test_output::emit_test_envelope(env)?;
    } else {
        let facts: Vec<_> = rows
            .iter()
            .map(|r| {
                let grants = serde_json::from_value::<Vec<String>>(r["host_grants"].clone())
                    .unwrap_or_default();
                (
                    r["not_run"].as_bool().unwrap_or(false),
                    r["incomplete"].as_bool().unwrap_or(false),
                    r["passed"].as_bool().unwrap_or(false),
                    r["definition"].as_str().unwrap_or_default(),
                    crate::test_output::host_note(&grants),
                    r["seed"].as_u64(),
                    r["tape"].as_str(),
                    r["tape_release"].as_str(),
                    r["tape_unrecorded"].as_str(),
                    r["tape_unavailable"].as_str(),
                )
            })
            .collect();
        let formatted: Vec<(String, Vec<String>)> = call((4u8, facts));
        for (row, (headline, lines)) in rows.iter().zip(formatted) {
            println!("{headline}");
            if let Ok(sim) = serde_json::from_value(row["sim"].clone()) {
                crate::test_output::sim_notes(&sim);
            }
            for line in lines {
                println!("{line}");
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
    if !matches!(response.status().as_u16(), 201 | 202) {
        return Err(runner.http(response.status().as_u16()));
    }
    let deadline = custody_deadline(response.headers(), Instant::now())?;
    let mut rows = Vec::new();
    let mut bytes = RESULTS_BYTES;
    let terminal = loop {
        let mut response = runner
            .agent
            .get(format!("{}/results?after={}", attempt.url(), rows.len()))
            .header("Authorization", runner.authorization())
            .config()
            .timeout_global(Some(request_timeout(deadline)?))
            .build()
            .call()
            .map_err(network)?;
        match response.status().as_u16() {
            204 => {
                poll_pause(deadline)?;
                continue;
            }
            200 => {}
            status => return Err(runner.http(status)),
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
        validate_page_rows(rows.len(), &page.rows)?;
        rows.extend(page.rows);
        if let Some(terminal) = page.terminal {
            break terminal;
        }
        poll_pause(deadline)?;
    };
    verify_terminal(&snapshot.id, checker, report.is_some(), &rows, &terminal)?;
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
        let entry = match imported.entry(tape.digest.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let artifact = if tape.bytes as u64 > report.remaining() {
                    Err(("tape_unrecorded", REPORT_FULL.to_owned()))
                } else {
                    match fetch_tape(runner, &attempt, &tape, deadline) {
                        Ok(b) => report
                            .import(row.sequence, &b)
                            .map_err(|r| ("tape_unrecorded", r)),
                        Err(Failure::Unavailable(r)) => Err(("tape_unavailable", r)),
                        Err(Failure::Invalid(e)) => Err(("tape_unavailable", e.to_string())),
                        Err(Failure::Interrupted) => return Err(Failure::Interrupted),
                    }
                };
                e.insert(artifact)
            }
        };
        result.remove("tape_unrecorded");
        match entry {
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
