use super::TestOutcome;
use super::launch::LaunchSpec;
use hirsel_core_ids::{
    DefPath,
    launch::{TEST_SIM_CAPTURE_ENV, TEST_SIM_SCRIPT_ENV, TEST_SIM_SKEW_ENV},
    sim_token::{SimRunConfig, SimScheduleToken, SimScriptPayload},
};
use hirsel_observation_format::outcome::{self, OutcomeRecord};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

pub const DEFAULT_MINIMIZE_BUDGET: Duration = Duration::from_secs(5);

pub(super) struct SimLaunchContext {
    pub spec: LaunchSpec,
    pub build_digest_short: String,
    pub root_seed: u64,
    pub config: SimRunConfig,
    pub host_grants: Vec<String>,
    pub capture: Option<tempfile::NamedTempFile>,
}

impl LaunchSpec {
    pub(super) fn clone_for_sim(&self) -> Self {
        Self {
            collection: None,
            place_seed: self.place_seed.clone(),
            open_places: self.open_places.clone(),
            sealed_creds: self.sealed_creds.clone(),
            compiler_args: self.compiler_args.clone(),
            test_sweep: None,
            sweep_jobs: 1,
            memory_budget: self.memory_budget,
            program: self.program.clone(),
            args: self.args.clone(),
            env: self.env.clone(),
            slots: self.slots.clone(),
            image: self.image.clone(),
            laws: None,
            coverage: None,
            foreign: self.foreign,
            timeout: self.timeout,
        }
    }
}

pub(super) fn configure_sim(
    spec: &mut LaunchSpec,
    options: &hirsel_core_driver::native::NativeOptions,
    build_identity: &hirsel_core_ids::ContentHash,
    seed: Option<u64>,
    host_grants: Vec<String>,
) -> Result<Option<Box<SimLaunchContext>>, hirsel_core_driver::NativeStop> {
    if !options.sim_providers.sim_world {
        return Ok(None);
    }
    let build_digest_short = SimScheduleToken::short_digest(build_identity);
    let config = options.sim_config.clone().unwrap_or_else(|| SimRunConfig {
        minimize: true,
        ..Default::default()
    });
    if let Some(skew) = &config.skew {
        spec.set_env(TEST_SIM_SKEW_ENV, skew);
    }
    if let Some(strategy) = &config.strategy {
        spec.set_env(hirsel_core_ids::launch::TEST_SIM_STRATEGY_ENV, strategy);
    }
    if let Some(token) = &config.replay {
        token
            .verify_build_digest(&build_digest_short, config.allow_build_drift)
            .map_err(hirsel_core_driver::NativeStop::Entry)?;
        apply_script(spec, &token.payload, &token.skew_mode);
    }
    let mut context = SimLaunchContext {
        spec: spec.clone_for_sim(),
        build_digest_short,
        root_seed: seed.unwrap_or(0),
        config,
        host_grants,
        capture: None,
    };
    if context.host_grants.is_empty() {
        context.capture = Some(attach_capture(spec)?);
    }
    Ok(Some(Box::new(context)))
}

fn attach_capture(spec: &mut LaunchSpec) -> std::io::Result<tempfile::NamedTempFile> {
    let file = tempfile::NamedTempFile::new()?;
    spec.env
        .push((TEST_SIM_CAPTURE_ENV.into(), Some(file.path().into())));
    Ok(file)
}

fn apply_script(spec: &mut LaunchSpec, script: &SimScriptPayload, skew: &str) {
    spec.set_env(TEST_SIM_SKEW_ENV, skew);
    spec.set_env(TEST_SIM_SCRIPT_ENV, &script.encode_base32());
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Participation {
    pub ran_units: BTreeSet<u64>,
    pub unrun_units: BTreeSet<u64>,
    pub ran_tasks: BTreeSet<(u64, u64)>,
    pub unrun_tasks: BTreeSet<(u64, u64)>,
}

impl Participation {
    pub fn starved(&self) -> bool {
        !self.unrun_units.is_empty() || !self.unrun_tasks.is_empty()
    }

    fn consistent(&self) -> bool {
        !self.ran_units.is_empty()
            && self.ran_units.is_disjoint(&self.unrun_units)
            && self.ran_tasks.is_disjoint(&self.unrun_tasks)
            && self
                .ran_tasks
                .iter()
                .chain(&self.unrun_tasks)
                .all(|(unit, _)| self.ran_units.contains(unit))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct SimCapture {
    #[serde(flatten)]
    participation: Participation,
    script_matched: bool,
    pub root_seed: u64,
    pub strategy: String,
    pub skew_mode: String,
    pub trace_digest: String,
    pub preemptions: usize,
    pub step_count: u64,
    pub decisions_len: usize,
    pub outcome: String,
    pub sparse_overrides: Vec<(u64, u16)>,
    pub skew_events: Vec<(u64, u64)>,
    pub interleaving: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SimFailureInfo {
    pub authoritative: String,
    pub original_trace_digest: String,
    pub participation: Option<Participation>,
    pub rejected_participation: Option<Participation>,
    pub withheld_reason: Option<String>,
    pub starvation_failure: bool,
    pub root_seed: u64,
    pub strategy: String,
    pub skew_mode: String,
    pub build_digest_short: String,
    pub trace_digest: String,
    pub original_preemptions: usize,
    pub minimized_preemptions: usize,
    pub override_count: usize,
    pub skew_count: usize,
    pub minimized: bool,
    pub token: Option<String>,
    pub interleaving: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FailureSignature {
    exit_code: Option<i32>,
    timed_out: bool,
    kind: String,
    primary: String,
}

impl FailureSignature {
    pub(crate) fn of(outcome: &TestOutcome) -> Self {
        let decoded = outcome.outcome_record.as_deref().and_then(outcome::decode);
        let (kind, primary) = match decoded {
            Some(OutcomeRecord::CauseChain(causes)) if !causes.is_empty() => {
                let first = &causes[0];
                let kind = outcome::cause_name(first.kind)
                    .unwrap_or("Cause")
                    .to_owned();
                let primary = format!(
                    "{}:{}",
                    first.site.as_deref().unwrap_or(""),
                    first
                        .detail
                        .as_deref()
                        .or(first.message.as_deref())
                        .unwrap_or("")
                );
                (kind, primary)
            }
            Some(OutcomeRecord::RunStop { name }) => ("RunStop".to_owned(), name),
            Some(OutcomeRecord::NotStarted { message }) => ("NotStarted".to_owned(), message),
            Some(OutcomeRecord::MainError { message }) => ("MainError".to_owned(), message),
            _ => {
                let first_line = String::from_utf8_lossy(&outcome.output.stderr)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_owned();
                ("Exit".to_owned(), first_line)
            }
        };
        Self {
            exit_code: outcome.output.status.code(),
            timed_out: outcome.timed_out,
            kind,
            primary,
        }
    }
}

impl SimCapture {
    fn read(file: &tempfile::NamedTempFile) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file.path()).ok()?).ok()
    }

    fn confirms(&self, outcome: &TestOutcome, seed: u64) -> bool {
        if self.root_seed != seed
            || self.trace_digest.is_empty()
            || !self.script_matched
            || !self.participation.consistent()
            || outcome.timed_out
            || outcome.is_sim_outside_wait()
        {
            return false;
        }
        let Some(code) = outcome.output.status.code() else {
            return false;
        };
        if let Some(OutcomeRecord::RunStop { name }) =
            outcome.outcome_record.as_deref().and_then(outcome::decode)
        {
            return code == 102
                && (self.outcome == format!("stopped:{name}")
                    || name == "SimDeadlock" && self.outcome == "deadlock");
        }
        self.outcome == format!("exited:{code}")
    }
}

pub(super) fn capture_and_minimize(
    test: &DefPath,
    ctx: &SimLaunchContext,
    original: &TestOutcome,
) -> Result<Option<SimFailureInfo>, hirsel_core_driver::NativeStop> {
    let cfg = &ctx.config;
    let capture = ctx.capture.as_ref().and_then(SimCapture::read);
    let valid = capture.as_ref().filter(|cap| {
        cap.confirms(original, ctx.root_seed)
            && cfg
                .strategy
                .as_deref()
                .is_none_or(|s| cap.strategy == s || s == "pct" && cap.strategy == "pct3")
            && cfg.skew.as_deref().is_none_or(|s| cap.skew_mode == s)
    });
    let starvation_failure = original.passed() && cfg.fail_on_starvation;
    if original.passed() {
        if starvation_failure && valid.is_none() {
            return Err(hirsel_core_driver::NativeStop::Entry(
                "cannot check --sim-fail-on-starvation without verified simulation participation"
                    .into(),
            ));
        }
        if !valid.is_some_and(|cap| cap.participation.starved()) {
            return Ok(None);
        }
    }
    let mut info = SimFailureInfo {
        authoritative: if cfg.replay.is_some() {
            "input-script"
        } else {
            "seed-build-settings"
        }
        .into(),
        root_seed: ctx.root_seed,
        build_digest_short: ctx.build_digest_short.clone(),
        strategy: valid
            .map(|cap| cap.strategy.clone())
            .or_else(|| cfg.strategy.clone())
            .unwrap_or_else(|| "seeded".into()),
        skew_mode: valid
            .map(|cap| cap.skew_mode.clone())
            .or_else(|| cfg.skew.clone())
            .unwrap_or_else(|| "seeded".into()),
        participation: valid.map(|cap| cap.participation.clone()),
        rejected_participation: None,
        original_trace_digest: valid
            .map(|cap| cap.trace_digest.clone())
            .unwrap_or_default(),
        original_preemptions: valid.map_or(0, |cap| cap.preemptions),
        trace_digest: valid
            .map(|cap| cap.trace_digest.clone())
            .unwrap_or_default(),
        interleaving: valid
            .map(|cap| cap.interleaving.clone())
            .unwrap_or_default(),
        minimized: false,
        minimized_preemptions: 0,
        override_count: 0,
        skew_count: 0,
        token: None,
        withheld_reason: None,
        starvation_failure,
    };
    let Some(initial) = valid else {
        info.withheld_reason = Some("original capture missing or inconsistent".into());
        return Ok(Some(info));
    };
    if original.passed() && !starvation_failure {
        return Ok(Some(info));
    }
    if let Some(token) = &cfg.replay {
        if token.build_digest_short == ctx.build_digest_short
            && token.root_seed == ctx.root_seed
            && token.skew_mode == initial.skew_mode
        {
            info.token = Some(token.encode());
            info.override_count = token.payload.overrides.len();
            info.skew_count = token.payload.skew_overrides.len();
        } else {
            info.withheld_reason =
                Some("input script used with different build or settings".into());
        }
        return Ok(Some(info));
    }

    let target_sig = FailureSignature::of(original);
    let replay = |payload: &SimScriptPayload| {
        let mut spec = ctx.spec.clone_for_sim();
        apply_script(&mut spec, payload, &initial.skew_mode);
        let file = attach_capture(&mut spec).ok()?;
        let outcome = spec.run().ok()?.outcome(test);
        Some((outcome, SimCapture::read(&file)?))
    };
    let verify = |outcome: &TestOutcome, cap: &SimCapture| -> Result<(), &'static str> {
        if !cap.confirms(outcome, ctx.root_seed)
            || cap.strategy != initial.strategy
            || cap.skew_mode != initial.skew_mode
        {
            return Err("divergent replay or unverified configuration");
        }
        if outcome.passed() && !(starvation_failure && cap.participation.starved()) {
            return Err("replay passed");
        }
        if FailureSignature::of(outcome) != target_sig {
            return Err("failure signature changed");
        }
        if cap.participation != initial.participation {
            return Err("participation changed");
        }
        if outcome.output.stdout != original.output.stdout {
            return Err("test output changed");
        }
        Ok(())
    };
    let mut payload = SimScriptPayload {
        overrides: initial.sparse_overrides.iter().copied().collect(),
        skew_overrides: initial.skew_events.iter().copied().collect(),
        use_explicit_skew_map: !initial.skew_events.is_empty(),
    };
    let mut expected_trace = initial.trace_digest.clone();
    if cfg.minimize {
        let deadline = Instant::now() + DEFAULT_MINIMIZE_BUDGET;
        let mut decisions = initial.decisions_len as u64;
        let mut steps = initial.step_count;
        let mut overrides = ddmin_reduce(
            initial.sparse_overrides.clone(),
            deadline,
            &mut |candidate| {
                payload.overrides = candidate.iter().copied().collect();
                let (outcome, cap) = replay(&payload)?;
                verify(&outcome, &cap).ok()?;
                expected_trace = cap.trace_digest;
                steps = cap.step_count;
                decisions = cap.decisions_len as u64;
                Some(decisions)
            },
            |(step, _), limit| *step < limit,
        );
        payload.overrides = overrides.iter().copied().collect();
        let mut skews = initial.skew_events.clone();
        skews.retain(|(step, _)| *step <= steps);
        skews = ddmin_reduce(
            skews,
            deadline,
            &mut |candidate| {
                payload.skew_overrides = candidate.iter().copied().collect();
                let (outcome, cap) = replay(&payload)?;
                verify(&outcome, &cap).ok()?;
                expected_trace = cap.trace_digest;
                decisions = cap.decisions_len as u64;
                steps = cap.step_count;
                Some(steps)
            },
            |(step, _), limit| *step <= limit,
        );
        overrides.retain(|(step, _)| *step < decisions);
        payload.overrides = overrides.into_iter().collect();
        payload.skew_overrides = skews
            .into_iter()
            .filter(|(step, _)| *step <= steps)
            .collect();
    }
    let token = SimScheduleToken {
        build_digest_short: ctx.build_digest_short.clone(),
        root_seed: ctx.root_seed,
        skew_mode: initial.skew_mode.clone(),
        payload,
    };
    let encoded = token.encode();
    let verified = SimScheduleToken::parse(&encoded)
        .ok()
        .filter(|decoded| decoded == &token)
        .and_then(|decoded| replay(&decoded.payload));
    match verified {
        Some((outcome, cap)) => {
            if let Err(reason) = verify(&outcome, &cap) {
                info.withheld_reason = Some(reason.into());
                if cap.participation != initial.participation {
                    info.rejected_participation = Some(cap.participation);
                }
            } else if cap.trace_digest != expected_trace {
                info.withheld_reason = Some("final trace diverged".into());
            } else {
                info.minimized = cfg.minimize;
                info.token = Some(encoded);
                info.override_count = token.payload.overrides.len();
                info.skew_count = token.payload.skew_overrides.len();
                info.minimized_preemptions = cap.preemptions;
                info.trace_digest = cap.trace_digest;
                info.interleaving = cap.interleaving;
            }
        }
        None => info.withheld_reason = Some("final replay could not be verified".into()),
    }
    Ok(Some(info))
}

pub(crate) fn ddmin_reduce<T: Clone>(
    mut items: Vec<T>,
    deadline: Instant,
    test_fn: &mut impl FnMut(&[T]) -> Option<u64>,
    keep_within: impl Fn(&T, u64) -> bool,
) -> Vec<T> {
    if items.is_empty() || Instant::now() >= deadline {
        return items;
    }
    if test_fn(&[]).is_some() {
        return Vec::new();
    }
    let mut n = 2usize.min(items.len());
    while items.len() > 1 && Instant::now() < deadline {
        let len = items.len();
        let chunk_size = len.div_ceil(n);
        let mut reduced = false;
        let mut start = 0usize;
        while start < len && Instant::now() < deadline {
            let end = (start + chunk_size).min(len);
            let mut candidate = Vec::with_capacity(len - (end - start));
            candidate.extend_from_slice(&items[..start]);
            candidate.extend_from_slice(&items[end..]);
            if let Some(horizon) = test_fn(&candidate) {
                candidate.retain(|item| keep_within(item, horizon));
                items = candidate;
                n = n.saturating_sub(1).max(2).min(items.len().max(1));
                reduced = true;
                break;
            }
            start = end;
        }
        if !reduced {
            if n >= len {
                break;
            }
            n = (n * 2).min(len);
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddmin_reduces_synthetic_schedule_to_minimal_critical_overrides() {
        let initial: Vec<(u64, u16)> = (0..40).map(|i| (i as u64, 1)).collect();
        let deadline = Instant::now() + Duration::from_secs(5);
        let minimized = ddmin_reduce(
            initial,
            deadline,
            &mut |cand| {
                let has_7 = cand.iter().any(|&(s, _)| s == 7);
                let has_23 = cand.iter().any(|&(s, _)| s == 23);
                (has_7 && has_23).then_some(25)
            },
            |&(step, _), limit| step < limit,
        );
        assert_eq!(minimized, vec![(7, 1), (23, 1)]);
    }

    #[test]
    fn ddmin_fast_path_clears_when_greedy_baseline_fails() {
        let initial: Vec<(u64, u16)> = (0..16).map(|i| (i as u64, 1)).collect();
        let deadline = Instant::now() + Duration::from_secs(5);
        let minimized = ddmin_reduce(
            initial,
            deadline,
            &mut |_| Some(100),
            |&(step, _), limit| step < limit,
        );
        assert!(minimized.is_empty());
    }
}
