use hirsel_cli_args::{CompilerOption as Opt, Request};
use hirsel_core_driver::{CheckProduct, Meter, native::NativeOptions};
use hirsel_core_ids::DefPath;
use hirsel_pkg::package_dir::TestRuns;
use hirsel_test_runner::test_run::link_only::link_all;
use std::{io, path::PathBuf, sync::Arc};
pub(crate) fn requested(invocation: &Request<Opt>) -> io::Result<bool> {
    if !invocation.options.iter().any(|id| *id == Opt::LinkOnly) {
        return Ok(false);
    }
    for option in &invocation.options {
        let conflict = match option {
            Opt::Laws => "--laws",
            Opt::TestDebug => "--debug",
            Opt::DebugReportBytes(_) => "--debug-report-bytes",
            Opt::Coverage => "--coverage",
            Opt::CoverageOut(_) => "--coverage-out",
            Opt::CoverageBase(_) => "--coverage-base",
            Opt::CoverageTargets(_) => "--coverage-targets",
            Opt::CoverageRuns => "--coverage-runs",
            Opt::Sim => "--sim",
            Opt::SimSeed(_) => "--seed",
            Opt::SimSeeds(_) => "--seeds",
            Opt::SimSkew(_) => "--sim-skew",
            Opt::SimStrategy(_) => "--sim-strategy",
            Opt::SimFailOnStarvation => "--sim-fail-on-starvation",
            Opt::SimMinimize => "--sim-minimize",
            Opt::NoSimMinimize => "--no-sim-minimize",
            Opt::SimReplay(_) => "--sim-replay",
            Opt::AllowBuildDrift => "--allow-build-drift",
            Opt::AllowHostGrants => "--allow-host-grants",
            Opt::SeedBase(_) => "--seed-base",
            Opt::PropertyCorpus(_) => "--property-corpus",
            Opt::Replay => "--replay",
            Opt::ExplainTests => "--explain",
            Opt::TestSince(_) => "--since",
            Opt::TestCache(_) => "--test-cache",
            Opt::NoCacheWrite => "--no-cache-write",
            Opt::TestOutputs(_) => "--test-outputs",
            Opt::Rerun => "--rerun",
            Opt::TestFailed => "--failed",
            Opt::FailFast => "--fail-fast",
            Opt::FailEach(_) => "--fail-each",
            Opt::ListTests => "--list",
            Opt::TestBackend(engines) if engines.contains(',') || engines == "eval" => "--backend",
            Opt::Emulator(_) => "--emulator",
            Opt::Sysroot(_) => "--sysroot",
            Opt::LogicalChargeReport(_) => "--logical-charge-report",
            _ => continue,
        };
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("test --link-only cannot be combined with {conflict}"),
        ));
    }
    Ok(true)
}

// Release tests publish their recipes first so the checked product drops before assembly.
pub(crate) fn link_only(
    product: Arc<CheckProduct>,
    options: &NativeOptions,
    runs: &TestRuns,
    tests: &[DefPath],
    json: bool,
    mut meter: Meter,
    metrics: Option<PathBuf>,
) -> io::Result<i32> {
    let linked = link_all(product, options, runs, tests);
    let mut rows = Vec::new();
    let mut failed = tests.is_empty();
    let mut diagnostics = Vec::new();
    for (test, outcome) in tests.iter().zip(linked) {
        let stopped = outcome.err().map(|error| error.to_string());
        failed |= stopped.is_some();
        if json {
            if let Some(error) = &stopped {
                diagnostics.push(hirsel_envelope::Diagnostic::error(
                    hirsel_envelope::DiagnosticKind::Refusal,
                    hirsel_envelope::RefusalCode::BuildRefused,
                    format!("{test}: {error}"),
                ));
            }
            rows.push(serde_json::json!({
                "definition": test.to_string(),
                "linked": stopped.is_none(),
                "stopped": stopped,
            }));
        } else if let Some(error) = stopped {
            println!("link failed {test}: {error}");
        } else {
            println!("linked {test}");
        }
    }
    let exit = if tests.is_empty() {
        2
    } else {
        i32::from(failed)
    };
    if json {
        let mut env = hirsel_envelope::Envelope::ok(
            "test",
            hirsel_envelope::ContractMode::Execute,
            Some(serde_json::json!({"linked": !failed, "tests": rows})),
        );
        if exit == 0 {
            env.outcome = hirsel_envelope::Outcome::new("Linked", hirsel_envelope::Effect::None);
        } else if tests.is_empty() {
            env.fail_simple(
                hirsel_envelope::RefusalCode::NoTests,
                hirsel_envelope::ExitClass::Invalid,
                hirsel_envelope::DiagnosticKind::Input,
                "no tests found",
                hirsel_envelope::RetryPolicy::None,
                None,
            );
        } else {
            env.fail_with_exit(
                exit,
                hirsel_envelope::Refusal::new(
                    hirsel_envelope::RefusalCode::BuildRefused,
                    hirsel_envelope::ExitClass::Negative,
                    "one or more tests failed to link",
                    hirsel_envelope::RetryPolicy::None,
                    None,
                ),
                diagnostics,
            );
        }
        let _ = crate::test_output::emit_test_envelope(env);
    } else if tests.is_empty() {
        eprintln!("no tests found");
    }
    meter.finish("link only");
    if let Some(path) = metrics {
        meter.write_metrics(path)?;
    }
    Ok(exit)
}
