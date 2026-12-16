use super::*;
use crate::test_run::{
    Reach,
    launch::{self, OutputBudget},
};

struct Finished {
    code: i32,
    summary: Summary,
    rows: Vec<serde_json::Value>,
    coverage: Option<crate::coverage::Report>,
    reach: Option<Reach>,
    rebindings: Option<crate::test_run::DirRebindings>,
    remote: Option<hirsel_core_driver::remote::RemoteStatus>,
}

pub(super) fn stage_native_handoff(
    units: &mut [Unit],
    prepare: &Prepare,
    first_task: Option<usize>,
) -> (bool, Option<hirsel_core_driver::native::StagedObjects>) {
    let can_handoff = !prepare.explain
        && !prepare.replay
        && prepare.replay_tape.is_none()
        && prepare.corpus.is_none()
        && prepare.coverage.is_none()
        && !units.is_empty()
        && (!prepare.fail_fast || units.len() == 1)
        && units.iter().all(|unit| {
            unit.engine != Engine::Eval
                && matches!(unit.phase, Phase::Start(Err(_)) | Phase::Start(Ok(_)))
        });
    if !can_handoff {
        return (false, None);
    }
    let share = units.len() > 1
        && units.iter().any(|unit| {
            matches!(
                unit.engine,
                Engine::Native(hirsel_core_driver::native::Backend::Cranelift)
            )
        });
    let mut stage = || {
        crate::test_run::progress::watch(units.len(), |progress| {
            stage_units(units, prepare, first_task, progress)
        })
    };
    if share {
        hirsel_core_driver::link_batch::share_batch_links(stage)
    } else {
        stage()
    }
}

fn stage_units(
    units: &mut [Unit],
    prepare: &Prepare,
    first_task: Option<usize>,
    progress: &crate::test_run::progress::Progress,
) -> (bool, Option<hirsel_core_driver::native::StagedObjects>) {
    let recorded =
        (prepare.laws || prepare.debug.is_some()).then_some(prepare.plain_runtime.as_deref());
    let mut all_staged = true;
    let batch = units.len() > 1;
    let mut staged = crate::test_run::StagedBatch {
        profiles: prepare.output.is_some().then(Default::default),
        ..Default::default()
    };
    let total = units.len();
    let mut cached = 0;
    let start = std::time::Instant::now();
    let interactive = crate::test_run::interactive_progress();
    if interactive {
        eprintln!("hirsel test: checking pass cache and preparing native tests ({total} selected)");
    }
    for (index, unit) in units.iter_mut().enumerate() {
        let _task = first_task.map(|first| law_report::task(first + index));
        let options = match std::mem::replace(&mut unit.phase, Phase::Done) {
            Phase::Start(Ok(options)) => options,
            other => {
                unit.phase = other;
                continue;
            }
        };
        progress.subject(&unit.test, index + 1, cached);
        match crate::test_run::TestProduct(&prepare.product).prepare_test_launch(
            &unit.test,
            &options,
            &prepare.runner,
            prepare.cache.as_ref(),
            prepare.rerun,
            unit.seed,
            recorded,
            prepare.laws,
            prepare.timeout,
            true,
            Some(progress),
            batch.then_some(&mut staged),
            prepare.rebound.as_ref().map(|dirs| &dirs.rebindings),
        ) {
            Ok(crate::test_run::PreparedTestLaunch::Cached(outcome)) => {
                cached += 1;
                law_report::event("cache_hit");
                unit.phase = Phase::Cached(outcome);
            }
            Ok(crate::test_run::PreparedTestLaunch::Staged(staged)) => {
                unit.phase = Phase::Staged(staged);
            }
            Ok(crate::test_run::PreparedTestLaunch::Ready(_)) => {
                all_staged = false;
                unit.phase = Phase::Start(Ok(options));
            }
            Err(stop) => {
                unit.phase = Phase::Start(Err(stop));
            }
        }
    }
    if interactive {
        let pending = units
            .iter()
            .filter(|unit| matches!(unit.phase, Phase::Staged(_)))
            .count();
        if pending == 0 {
            eprintln!("hirsel test: {cached}/{total} cached");
        } else {
            eprintln!(
                "hirsel test: {cached}/{total} cached, staged {pending} in {:.1}s, building harnesses",
                start.elapsed().as_secs_f64()
            );
        }
    }
    staged.objects.finish_staging();
    (all_staged, batch.then_some(staged.objects))
}

pub(super) fn pre_emit_staged_objects(
    units: &mut [Unit],
    shared: hirsel_core_driver::native::StagedObjects,
) {
    let builds: Vec<_> = units
        .iter()
        .filter_map(|unit| match &unit.phase {
            Phase::Staged(staged) => staged.object_build(),
            _ => None,
        })
        .collect();
    if builds.is_empty() {
        return;
    }
    if let Err(error) = shared.pre_emit_and_release(&builds) {
        for unit in units {
            if matches!(unit.phase, Phase::Staged(ref staged) if staged.object_build().is_some()) {
                unit.phase = Phase::Start(Err(NativeStop::Link(error.to_string())));
            }
        }
    }
}

pub(super) fn group_harnesses(units: &mut [Unit]) {
    let mut groups = BTreeMap::new();
    for (index, unit) in units.iter().enumerate() {
        if let Phase::Staged(staged) = &unit.phase
            && let Some(profile) = staged.profile
            && let Ok(services) = hirsel_core_driver::encode(&(
                &unit.place_seed,
                &unit.open_places,
                &unit.sealed_creds,
            ))
        {
            groups
                .entry((unit.engine.name(), profile, services))
                .or_insert_with(Vec::new)
                .push(index);
        }
    }
    for indices in groups.values().filter(|indices| indices.len() > 1) {
        let harness = Arc::new(crate::test_run::harness::Harness::default());
        for &index in indices {
            if let Phase::Staged(staged) = &mut units[index].phase {
                harness.add(&mut staged.build);
            }
        }
    }
}

/// The staged builds of one test on one engine, as its seeds, link once: the
/// first to link holds its image in memory for the others, in any order.
pub(super) fn share_repeated_links(units: &mut [Unit]) {
    let staged = |unit: &Unit| match &unit.phase {
        Phase::Staged(staged) => staged.object_build().is_some(),
        _ => false,
    };
    let mut builds = BTreeMap::new();
    for unit in units.iter().filter(|unit| staged(unit)) {
        *builds.entry((&unit.test, unit.engine.name())).or_insert(0) += 1;
    }
    let reuses: Vec<usize> = units
        .iter()
        .map(|unit| match staged(unit) {
            true => builds[&(&unit.test, unit.engine.name())] - 1,
            false => 0,
        })
        .collect();
    if reuses.iter().all(|&reuses| reuses == 0) {
        return;
    }
    let reuse = Arc::new(hirsel_core_driver::native::LinkReuse::default());
    for (unit, reuses) in units.iter_mut().zip(reuses) {
        if let Phase::Staged(staged) = &mut unit.phase
            && let Some(build) = staged.object_build_mut()
            && reuses > 0
        {
            build.reuse_link(Arc::clone(&reuse), reuses);
        }
    }
}

impl TestSession {
    pub fn conclude(self) -> Result<i32, Box<dyn std::error::Error>> {
        self.drive_local()?;
        self.finish()
    }

    pub fn conclude_json(
        self,
        reach_json: fn(&Reach) -> io::Result<serde_json::Value>,
    ) -> Result<(i32, serde_json::Value), Box<dyn std::error::Error>> {
        self.drive_local()?;
        self.finish_with(|_, _, finished| {
            Ok(json_report(
                finished.code == 0,
                &finished.summary,
                &finished.rows,
                finished.coverage.as_ref(),
                finished.reach.as_ref().map(reach_json).transpose()?,
                finished.rebindings.as_ref(),
                finished.remote.as_ref(),
            ))
        })
    }

    fn drive_local(&self) -> io::Result<()> {
        self.drive(LaunchSpec::run)?;
        if let Some(error) = self.units.take_damaged_body() {
            return Err(error);
        }
        Ok(())
    }

    fn drive(&self, execute: impl Fn(LaunchSpec) -> io::Result<Ran> + Sync) -> io::Result<()> {
        let _execution = hirsel_meter::law_report::span("scheduler");
        launch::drive(&self.plan, &self.units, execute)
    }

    pub fn conclude_report(
        self,
        per_stream: usize,
        total_output: usize,
        report: impl FnOnce(i32, Vec<serde_json::Value>) -> Result<(), Box<dyn std::error::Error>>,
    ) -> Result<i32, Box<dyn std::error::Error>> {
        let planned = self.plan.exclusive.len() + lock(&self.units.report).rows.len();
        let budget = OutputBudget::new(per_stream, total_output);
        self.drive(|spec| spec.run_bounded(&budget))?;
        self.finish_with(|_, _, finished| {
            if finished.rows.len() != planned {
                return Err("target test session did not account for every planned row".into());
            }
            report(finished.code, finished.rows)
        })
        .map(|(code, ())| code)
    }

    pub fn finish(self) -> Result<i32, Box<dyn std::error::Error>> {
        self.finish_with(|reporter, json, finished| {
            reporter.finish(
                json,
                finished.code,
                &finished.summary,
                &finished.rows,
                finished.coverage.as_ref(),
                finished.reach.as_ref(),
                finished.rebindings.as_ref(),
                finished.remote.as_ref(),
            )
        })
        .map(|(code, ())| code)
    }

    fn finish_with<T>(
        self,
        report: impl FnOnce(&dyn Reporter, bool, Finished) -> Result<T, Box<dyn std::error::Error>>,
    ) -> Result<(i32, T), Box<dyn std::error::Error>> {
        let Self {
            units,
            mut meter,
            metrics,
            ..
        } = self;
        let timing = hirsel_meter::law_report::span("reporting");
        let Report {
            mut rows,
            coverage,
            reach,
            outputs_error,
            ..
        } = units
            .report
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let coverage = if let Some((session, flags)) = coverage {
            let scope = units.options.coverage.as_ref().unwrap();
            let product = units
                .product
                .as_deref()
                .expect("coverage test session holds checked product");
            session.finish(product, scope, &mut rows, &flags, units.reporter)
        } else {
            Ok(None)
        };
        let reach = reach.filter(|_| !units.narrowed);
        if let Some((store, scope)) = &units.failures
            && let Err(error) = store.record_result_rows(scope, &rows)
        {
            eprintln!("hirsel: could not record the failed tests for --failed: {error}");
        }
        let summary = Summary::from_rows(&rows);
        let failed = summary.failed != 0 || summary.timed_out != 0 || summary.incomplete != 0;
        drop(timing);
        // Native builds and failed selections write after planning. Publish
        // their packs before the caller can report completion and exit.
        let _ = hirsel_store::commit_all();
        let remote = units
            .options
            .remote
            .as_deref()
            .map(hirsel_core_driver::remote::Remote::status)
            .filter(hirsel_core_driver::remote::RemoteStatus::unavailable);
        let code = if units.no_tests { 2 } else { i32::from(failed) };
        let report = report(
            units.reporter,
            units.json,
            Finished {
                code,
                summary,
                rows,
                coverage: coverage?,
                reach,
                rebindings: units.rebindings,
                remote,
            },
        )?;
        meter.finish("test execution/output");
        if let Some(error) = outputs_error {
            return Err(format!("could not write --test-outputs: {error}").into());
        }
        if let Some(path) = &metrics {
            meter.write_metrics(path.clone())?;
        }
        Ok((code, report))
    }
}

impl Units {
    pub(super) fn write_outputs(
        &self,
        report: &mut Report,
        test: &DefPath,
        seed: Option<u64>,
        engine: Engine,
        output: &std::process::Output,
    ) -> Option<PathBuf> {
        let dir = self.outputs.as_deref()?;
        if report.outputs_error.is_some() {
            return None;
        }
        let engine_dir = self.engines.then(|| dir.join(engine.name()));
        match crate::test_run::streams::write(
            engine_dir.as_deref().unwrap_or(dir),
            test,
            seed,
            output,
        ) {
            Ok(stderr) => Some(stderr),
            Err(error) => {
                report.outputs_error = Some(error);
                None
            }
        }
    }
}

pub fn json_report(
    passed: bool,
    summary: &Summary,
    rows: &[serde_json::Value],
    coverage: Option<&crate::coverage::Report>,
    reach: Option<serde_json::Value>,
    rebindings: Option<&crate::test_run::DirRebindings>,
    remote: Option<&hirsel_core_driver::remote::RemoteStatus>,
) -> serde_json::Value {
    let mut report = serde_json::json!({"passed": passed, "tests": rows, "summary": summary});
    if let Some(rebindings) = rebindings {
        report["rebindings"] = serde_json::json!(rebindings);
    }
    if let Some(coverage) = coverage {
        report["coverage"] = coverage.document.clone();
    }
    if let Some(reach) = reach {
        report["reach"] = reach;
    }
    if let Some(remote) = remote {
        report["remote"] = serde_json::json!(remote);
    }
    report
}

pub trait Reporter: Sync {
    fn coverage(&self, facts: Vec<u8>) -> io::Result<Vec<u8>>;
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
    );
    fn stopped(&self, label: &str, error: &NativeStop, repro: &str);
    fn not_run(&self, label: &str);
    #[expect(clippy::too_many_arguments, reason = "one per report section")]
    fn finish(
        &self,
        json: bool,
        code: i32,
        summary: &Summary,
        rows: &[serde_json::Value],
        coverage: Option<&crate::coverage::Report>,
        reach: Option<&Reach>,
        rebindings: Option<&crate::test_run::DirRebindings>,
        remote: Option<&hirsel_core_driver::remote::RemoteStatus>,
    ) -> Result<(), Box<dyn std::error::Error>>;
}

fn failure_facts(outcome: &TestOutcome) -> impl serde::Serialize + '_ {
    use hirsel_observation_format::outcome::{self as obs, OutcomeRecord};
    use std::os::unix::process::ExitStatusExt;
    let sweep = outcome
        .sweep_failure()
        .map(|(s, o, p)| (s.name(), o.map(|n| n as u64), p));
    let output = &outcome.output;
    let status = output.status;
    let recorded = outcome.recorded.as_ref().map(|r| {
        (
            String::from_utf8_lossy(&r.stdout).into_owned(),
            String::from_utf8_lossy(&r.stderr).into_owned(),
            r.tester.map(|t| t.to_string()),
            outcome.nondeterminism(),
            status.code().map(|c| c as u32),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
            status.success(),
        )
    });
    let (decoded_tag, decoded_causes, decoded_text) =
        match outcome.outcome_record.as_deref().and_then(obs::decode) {
            None => (0u8, Vec::new(), String::new()),
            Some(OutcomeRecord::CauseChain(causes)) => (
                1u8,
                causes
                    .into_iter()
                    .map(|c| {
                        (
                            obs::cause_name(c.kind).unwrap_or("failure"),
                            c.site,
                            c.detail,
                            c.message,
                            c.requested,
                            c.available,
                            c.root_limit,
                        )
                    })
                    .collect(),
                String::new(),
            ),
            Some(OutcomeRecord::RunStop { name }) => (2u8, Vec::new(), name),
            Some(OutcomeRecord::NotStarted { message }) => (3u8, Vec::new(), message),
            Some(OutcomeRecord::MainError { message }) => (4u8, Vec::new(), message),
        };
    let status_text = if status.signal().is_some() {
        status.to_string()
    } else if status.code().is_none() {
        hirsel_launch::outcome_text(status)
    } else {
        String::new()
    };
    let run = (
        outcome.sim.as_ref().is_some_and(|s| s.starvation_failure),
        outcome.timed_out,
        status.success(),
        outcome.unobserved_laws(),
        status.code().map(|c| c as u32),
        status.signal().map(|s| s as u32),
        status_text,
        decoded_tag,
        decoded_causes,
        decoded_text,
    );
    (sweep, recorded, run)
}

fn session_row<T: serde::de::DeserializeOwned>(facts: impl serde::Serialize) -> T {
    hirsel_core_driver::test_inputs::test_session_row(facts).expect("sealed test session row")
}

#[cfg(test)]
pub(super) fn of_outcome(outcome: &TestOutcome) -> serde_json::Value {
    let raw: String = session_row((0u8, failure_facts(outcome)));
    serde_json::from_str(&raw).expect("valid failure json")
}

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
            .and_then(|s| s.get(&test))
            .map(String::as_str);
        let (json, several) = (self.json, self.engines);
        let header = (
            test.to_string(),
            seed,
            engine.name(),
            several,
            doc,
            self.member.as_deref(),
        );
        let Some(result) = result else {
            let (label, raw): (String, String) = session_row((1u8, header));
            if !json {
                self.reporter.not_run(&label);
            }
            report
                .rows
                .push(serde_json::from_str(&raw).expect("valid row json"));
            return;
        };
        let base_repro = self.repro.line(&test, seed, several.then_some(engine));
        let row = match result {
            Ok((outcome, source)) => {
                let stderr_path = self.write_outputs(report, &test, seed, engine, &outcome.output);
                let passed = outcome.passed();
                let wall_ms =
                    (source == Source::Executed).then(|| outcome.wall_time.as_secs_f64() * 1000.0);
                let original_wall_ms = (source == Source::Cached)
                    .then(|| u64::try_from(outcome.wall_time.as_millis()).unwrap_or(u64::MAX));
                let strength = self.laws.then(|| outcome.laws.strength());
                let index = report.rows.len();
                let coverage_note = report.coverage.as_mut().map_or_else(String::new, |(s, _)| {
                    s.run(index, &test, seed, passed, &outcome.coverage)
                });
                let sim_replay = outcome
                    .sim
                    .as_ref()
                    .and_then(|sim| self.repro.sim_replay(&test, several.then_some(engine), sim));
                let (label, corpus_note, laws_note, repro, attach_stderr, raw): (
                    String,
                    String,
                    String,
                    String,
                    bool,
                    String,
                ) = session_row((
                    2u8,
                    header,
                    (
                        passed,
                        source.as_str(),
                        outcome.output.status.code().map(|c| c as u32),
                        String::from_utf8_lossy(&outcome.output.stdout).into_owned(),
                        outcome.timed_out,
                        wall_ms.map(|v| serde_json::json!(v).to_string()),
                        original_wall_ms,
                    ),
                    (
                        outcome.incomplete(),
                        &outcome.host_grants,
                        sim_replay.as_deref(),
                        outcome
                            .sim
                            .as_ref()
                            .is_some_and(|s| s.authoritative == "input-script"),
                        outcome
                            .sim
                            .as_ref()
                            .map(|s| serde_json::json!(s).to_string()),
                        &base_repro,
                    ),
                    (
                        outcome.corpus,
                        strength,
                        &coverage_note,
                        strength.map(|_| outcome.laws.json_rows().to_string()),
                        stderr_path.as_ref().map(|p| p.display().to_string()),
                        (!passed).then(|| failure_facts(&outcome)),
                    ),
                ));
                if !json {
                    self.reporter.outcome(
                        &outcome,
                        passed,
                        wall_ms,
                        source.as_str(),
                        &label,
                        &corpus_note,
                        &laws_note,
                        &repro,
                    );
                    if attach_stderr && let Some(path) = &stderr_path {
                        println!("  stderr: {}", path.display());
                    }
                }
                let mut row: serde_json::Value =
                    serde_json::from_str(&raw).expect("valid row json");
                if let Some(debug) = &self.debug
                    && !passed
                {
                    let retained = pending.map(|p| debug.finish(self.first_row + index, p));
                    let missing = Tape::Unrecorded("the run wrote no tape".into());
                    retained
                        .as_ref()
                        .or(outcome.tape.as_ref())
                        .unwrap_or(&missing)
                        .report(
                            &self.repro,
                            &test,
                            seed,
                            several.then_some(engine),
                            json,
                            &mut row,
                        );
                }
                if strength.is_some() {
                    let reach = report
                        .reach
                        .as_mut()
                        .and_then(|s| s.test(&label, Some(&outcome.laws)));
                    if !json {
                        outcome.laws.print();
                        if let Some(reach) = reach {
                            println!("  reach {reach} tripwires");
                        }
                    }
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
                let stop_site = match &error {
                    NativeStop::ForeignRecording { site, .. } => Some(site.as_str()),
                    _ => None,
                };
                let is_foreign = matches!(error, NativeStop::ForeignRecording { .. });
                let (label, raw): (String, String) = session_row((
                    3u8,
                    header,
                    stop_site,
                    error.to_string(),
                    is_foreign,
                    self.laws,
                    &base_repro,
                ));
                let mut row: serde_json::Value =
                    serde_json::from_str(&raw).expect("valid row json");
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
                    suite.test(
                        &label,
                        is_foreign.then_some(&crate::test_run::LawReport::Foreign),
                    );
                }
                if !json {
                    self.reporter.stopped(&label, &error, &base_repro);
                }
                row
            }
        };
        report.rows.push(row);
    }
}
