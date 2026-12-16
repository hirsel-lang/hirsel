use super::Opt;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_ids::sim_token::{SimRunConfig, SimScheduleToken};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// The worker owns the option state. Keep the decoded replay payload on the
// host and project only its root seed and skew mode when needed.
#[derive(Default)]
pub(crate) struct SimCliFlags {
    state: Vec<u8>,
    replay: Option<SimScheduleToken>,
}

#[derive(Serialize)]
enum Setting {
    Skew(String),
    Strategy(String),
    Starvation,
    Minimize(bool),
    Replay,
    Drift,
    HostGrants,
}

#[derive(Serialize)]
enum Request<'a> {
    Set(Setting),
    Validate(bool, Option<u64>, bool, bool, Option<u64>),
    Runtime(bool, bool, bool, bool, Option<bool>, Option<&'a str>),
}

#[derive(Deserialize)]
enum Action {
    Explicit(String),
    Discover(String, Vec<String>),
    Finish(Option<SimRunConfig>, bool),
}

impl SimCliFlags {
    fn plan<T: serde::de::DeserializeOwned>(&self, request: Request<'_>) -> Result<T, String> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.sim-flags.v1",
            include_bytes!(concat!("../../../sim-flags.", "ir")),
            include_bytes!(concat!("../../../sim-flags.", "digest")),
            encode_fixed(&(&self.state, request)).map_err(|e| e.to_string())?,
        )?;
        read_fixed(&bytes).map_err(|e| e.to_string())?
    }

    pub(super) fn handle(&mut self, option: Opt) -> Result<(), String> {
        let setting = match option {
            Opt::SimSkew(v) => Setting::Skew(v),
            Opt::SimStrategy(v) => Setting::Strategy(v),
            Opt::SimFailOnStarvation => Setting::Starvation,
            Opt::SimMinimize => Setting::Minimize(true),
            Opt::NoSimMinimize => Setting::Minimize(false),
            Opt::SimReplay(v) => {
                let token = SimScheduleToken::parse(&v)?;
                self.state = self.plan(Request::Set(Setting::Replay))?;
                self.replay = Some(token);
                return Ok(());
            }
            Opt::AllowBuildDrift => Setting::Drift,
            Opt::AllowHostGrants => Setting::HostGrants,
            _ => unreachable!("only sim options are routed to SimCliFlags::handle"),
        };
        self.state = self.plan(Request::Set(setting))?;
        Ok(())
    }

    pub(crate) fn validate(
        &self,
        sim: bool,
        seed: &mut Option<u64>,
        seeds: Option<u64>,
        base: Option<u64>,
    ) -> Result<bool, String> {
        let (enabled, resolved) = self.plan(Request::Validate(
            sim,
            *seed,
            seeds.is_some(),
            base.is_some(),
            self.replay.as_ref().map(|t| t.root_seed),
        ))?;
        *seed = resolved;
        Ok(enabled)
    }
}

fn contains(path: &Path, marker: &str) -> bool {
    std::fs::read(path)
        .is_ok_and(|bytes| bytes.windows(marker.len()).any(|w| w == marker.as_bytes()))
}

fn discover(current: Option<&Path>, marker: &str, names: Vec<String>) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HIRSEL_CORE_RT_SIM_ARCHIVE").map(PathBuf::from)
        && path.is_file()
    {
        return Some(path);
    }
    let dir = current?.parent()?;
    names
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file() && contains(path, marker))
}

pub(crate) fn resolve_sim_world(
    flags: &SimCliFlags,
    providers: &hirsel_pkg::grant::SimProviders,
    eligible: bool,
    explicit: bool,
    runtime: &mut Option<PathBuf>,
) -> Result<(Option<SimRunConfig>, bool), String> {
    let plan = |found| {
        flags.plan(Request::Runtime(
            providers.net.is_some(),
            providers.fs.is_some(),
            eligible,
            explicit,
            found,
            flags.replay.as_ref().map(|t| t.skew_mode.as_str()),
        ))
    };
    let mut candidate = None;
    let found = match plan(None)? {
        Action::Finish(config, replace) => return Ok((config, replace)),
        Action::Explicit(marker) => runtime
            .as_deref()
            .is_some_and(|path| contains(path, &marker)),
        Action::Discover(marker, names) => {
            candidate = discover(runtime.as_deref(), &marker, names);
            candidate.is_some()
        }
    };
    let Action::Finish(config, replace) = plan(Some(found))? else {
        return Err("repeated sim runtime probe".into());
    };
    if replace {
        *runtime = candidate;
    }
    Ok((config, replace))
}

pub(crate) fn apply_sim_world(
    options: &mut hirsel_core_driver::native::NativeOptions,
    config: Option<SimRunConfig>,
    flags: &SimCliFlags,
) {
    if let Some(mut config) = config {
        config.replay = flags.replay.clone();
        options.sim_providers.sim_world = config.sim_world;
        options.standalone = true;
        options.sim_config = Some(config);
    }
}
