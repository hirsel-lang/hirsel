use super::launch::ReplayView;
use hirsel_cli_args::{CompilerOption as Opt, ReplayExport};
use hirsel_core_driver::installation::Flavour;
use hirsel_core_driver::native::Backend;
use hirsel_core_ids::{
    ContentHash,
    encoding::{encode_fixed, read_fixed},
    launch::TestSweep,
};
use hirsel_core_layout::OutputKind;
use hirsel_test_runner::test_run::Engine;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

#[path = "flags/compiler_settings.rs"]
pub(crate) mod compiler_settings;
#[path = "flags/sim_worker.rs"]
pub(super) mod sim;
#[cfg(test)]
#[path = "flags/tests.rs"]
mod tests;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.compiler-flags-plan.v1",
                include_bytes!(concat!("../../compiler-flags-plan.", "ir")),
                include_bytes!(concat!("../../compiler-flags-plan.", "digest")),
            )
            .expect("sealed compiler flags plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("compiler flags input");
    read_fixed(&PROGRAM(bytes).expect("compiler flags worker"))
        .expect("sealed compiler flags reply")
}

#[derive(Deserialize)]
struct ReadPlan {
    debug_report_bytes: Option<u64>,
    test_sweep: u8,
    seed_base: Option<u64>,
    test_seeds: Option<u64>,
    test_seed: Option<u64>,
    test_jobs: Option<u64>,
    test_timeout: Option<u64>,
    debug_lines: Option<bool>,
    fixtures: Vec<(String, String)>,
    schema_limits: Option<(u64, u64)>,
    root_limit: Option<u64>,
    workers: Option<u32>,
    instance_limit: u64,
    n_place: Option<u64>,
    stack_reserve_bytes: Option<u64>,
    place_timeout_ms: u64,
    recording_build: Option<bool>,
}

#[derive(Default)]
pub(super) struct CompilerFlags {
    pub(super) compiler_args: Vec<String>,
    pub(super) libraries: Option<PathBuf>,
    pub(super) store: Option<PathBuf>,
    pub(super) manifest: Option<PathBuf>,
    pub(super) metrics: Option<PathBuf>,
    pub(super) profile_front: bool,
    pub(super) image_path: Option<PathBuf>,
    pub(super) install_root: Option<PathBuf>,
    pub(super) exec_helper: Option<PathBuf>,
    pub(super) link_kit: Option<PathBuf>,
    pub(super) consumer_compiler: Option<PathBuf>,
    pub(super) consumer_llvm: Option<PathBuf>,
    pub(super) core_product: Option<PathBuf>,
    pub(super) source_core: bool,
    pub(super) source_std: bool,
    pub(super) product_name: Option<String>,
    pub(super) entry: Option<String>,
    pub(super) recipe_root: Option<ContentHash>,
    pub(super) code_store: Option<PathBuf>,
    pub(super) release_manifest: Option<PathBuf>,
    pub(super) n_place: Option<u64>,
    pub(super) place_timeout: Duration,
    pub(super) test_fixtures: BTreeMap<String, String>,
    pub(super) test_filter: Vec<String>,
    pub(super) test_exact: Vec<String>,
    pub(super) test_jobs: Option<std::num::NonZeroUsize>,
    pub(super) test_timeout: Option<Duration>,
    pub(super) test_sim: bool,
    pub(super) corpus_path: Option<PathBuf>,
    pub(super) test_seeds: Option<u64>,
    pub(super) test_seed: Option<u64>,
    pub(super) sim_flags: sim::SimCliFlags,
    pub(super) backend: Option<Backend>,
    pub(super) release: bool,
    pub(super) opt_goal: Option<hirsel_core_ids::CodegenProfile>,
    pub(super) debug_lines: Option<bool>,
    pub(super) no_debug_bundle: bool,
    pub(super) runtime: Option<PathBuf>,
    pub(super) explicit_runtime: bool,
    pub(super) explicit_target: bool,
    pub(super) logical_charge_report: Option<PathBuf>,
    pub(super) output_path: Option<PathBuf>,
    pub(super) root_limit: Option<u64>,
    pub(super) schema_limits: Option<hirsel_config_schema::SchemaLimits>,
    pub(super) stack_reserve: Option<u64>,
    pub(super) workers: Option<u32>,
    pub(super) instance_limit: usize,
    pub(super) emulator: Option<PathBuf>,
    pub(super) sysroot: Option<PathBuf>,
    pub(super) target: String,
    pub(super) cc: Option<PathBuf>,
    pub(super) recording_build: Option<bool>,
    pub(super) additional_runtimes: BTreeMap<Flavour, PathBuf>,
    pub(super) record_path: Option<String>,
    pub(super) replay_view: ReplayView,
    pub(super) replay_tape: Option<String>,
    pub(super) test_replay: bool,
    pub(super) test_laws: bool,
    pub(super) test_rerun: bool,
    pub(super) test_schedule: super::test_command::Schedule,
    pub(super) test_explain: bool,
    pub(super) test_since: Option<String>,
    pub(super) test_cache: super::test_command::PassStore,
    pub(super) coverage: hirsel_test_runner::test_run::Flags,
    pub(super) seed_base: Option<u64>,
    pub(super) expect_verdict: Option<String>,
    pub(super) diagnose: bool,
    pub(super) grants: hirsel_pkg::package_dir::Grants,
    pub(super) remote_build: bool,
    pub(super) json: bool,
}

impl CompilerFlags {
    pub(super) fn read(
        mut options: Vec<Opt>,
        command: &str,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut compiler_file = None;
        let mut assignments = Vec::new();
        let mut raw: Vec<(u8, String)> = Vec::new();
        let mut flags = Self {
            target: hirsel_core_driver::host::HOST_TARGET.triple().to_owned(),
            ..Self::default()
        };
        flags.replay_view.output = ReplayExport::take(&mut options)?;
        let mut replay_telemetry = false;
        for option in options {
            match option {
                Opt::AppName(_)
                | Opt::AppVersion(_)
                | Opt::SignerKey(_)
                | Opt::SignerAgentKey(_) => {
                    return Err("signing requires an explicit app.hirsel".into());
                }
                Opt::Emit(_) => unreachable!("request validates and removes --emit"),
                Opt::Json => flags.json = true,
                Opt::Remote(_) => flags.remote_build = true,
                Opt::Recipe(v) => {
                    flags.recipe_root = Some(hirsel_code_admission::parse_root(&v)?);
                }
                Opt::CodeStore(v) => flags.code_store = Some(PathBuf::from(v)),
                Opt::ReleaseManifest(v) => flags.release_manifest = Some(PathBuf::from(v)),
                Opt::SettingsFile(path) => {
                    if compiler_file
                        .replace(std::fs::canonicalize(path)?)
                        .is_some()
                    {
                        raw.push((13, String::new()));
                    }
                }
                Opt::Setting(v)
                    if matches!(command, "run" | "test") && compiler_settings::accepts(&v) =>
                {
                    assignments.push(v);
                }
                Opt::Setting(v) => raw.push((14, v)),
                Opt::EmbedRuntime(v) => {
                    flags
                        .additional_runtimes
                        .insert(Flavour::EMBEDDED, PathBuf::from(v));
                }
                Opt::ExecHelper(v) => flags.exec_helper = Some(PathBuf::from(v)),
                Opt::RecordingRuntime(v) => {
                    flags
                        .additional_runtimes
                        .insert(Flavour::RECORDING, PathBuf::from(v));
                }
                Opt::ProfRuntime(v) => {
                    flags
                        .additional_runtimes
                        .insert(Flavour::PROF, PathBuf::from(v));
                }
                Opt::ProfRecordingRuntime(v) => {
                    flags
                        .additional_runtimes
                        .insert(Flavour::PROF_RECORDING, PathBuf::from(v));
                }
                Opt::ObservedRuntime(v) => {
                    flags
                        .additional_runtimes
                        .insert(Flavour::OBSERVED, PathBuf::from(v));
                }
                Opt::ObservedRecordingRuntime(v) => {
                    flags
                        .additional_runtimes
                        .insert(Flavour::OBSERVED_RECORDING, PathBuf::from(v));
                }
                Opt::Record(v) => flags.record_path = Some(v),
                Opt::Candidate(_) => raw.push((10, String::new())),
                Opt::ReplayOutputs(_)
                | Opt::ReplayOutputsMaxBytes(_)
                | Opt::ReplayOutputsMaxFiles(_) => unreachable!("export options were extracted"),
                Opt::ReplayTelemetry => replay_telemetry = true,
                Opt::Tape(v) => flags.replay_tape = Some(v),
                Opt::ReplayUnit(_) => raw.push((11, String::new())),
                Opt::Replay => flags.test_replay = true,
                Opt::Laws => flags.test_laws = true,
                Opt::TestDoc => flags.test_schedule.doc = true,
                Opt::TestDebug => flags.test_schedule.debug = true,
                Opt::DebugReportBytes(v) => raw.push((1, v)),
                Opt::Rerun => flags.test_rerun = true,
                Opt::TestFailed => flags.test_schedule.failed = true,
                Opt::FailFast => flags.test_schedule.fail_fast = true,
                Opt::FailEach(v) => raw.push((2, v)),
                Opt::ListTests => flags.test_schedule.list = true,
                Opt::TestOutputs(v) => flags.test_schedule.outputs = Some(PathBuf::from(v)),
                Opt::LinkOnly
                | Opt::RebindDir(_)
                | Opt::AppImageAsset(_)
                | Opt::AppImageCeiling(_)
                | Opt::CheckAgainst(_) => {}
                Opt::ExplainTests => flags.test_explain = true,
                Opt::TestSince(v) => flags.test_since = Some(v),
                Opt::TestCache(v) => {
                    flags.test_cache.dir = Some(PathBuf::from(v));
                    flags.test_cache.explicit = true;
                }
                Opt::NoCacheWrite => flags.test_cache.no_write = true,
                Opt::Coverage => flags.coverage.on = true,
                Opt::CoverageOut(v) => flags.coverage.out = Some(PathBuf::from(v)),
                Opt::CoverageBase(v) => flags.coverage.base = Some(PathBuf::from(v)),
                Opt::CoverageTargets(v) => flags.coverage.targets = Some(PathBuf::from(v)),
                Opt::CoverageRuns => flags.coverage.runs = true,
                Opt::SeedBase(v) => raw.push((3, v)),
                Opt::Sim => flags.test_sim = true,
                Opt::PropertyCorpus(v) => flags.corpus_path = Some(PathBuf::from(v)),
                Opt::SimSeeds(v) => raw.push((4, v)),
                Opt::SimSeed(v) => raw.push((5, v)),
                opt @ (Opt::SimSkew(_)
                | Opt::SimStrategy(_)
                | Opt::SimFailOnStarvation
                | Opt::SimMinimize
                | Opt::NoSimMinimize
                | Opt::SimReplay(_)
                | Opt::AllowBuildDrift
                | Opt::AllowHostGrants) => flags.sim_flags.handle(opt)?,
                Opt::ExpectVerdict(v) => flags.expect_verdict = Some(v),
                Opt::Diagnose => flags.diagnose = true,
                Opt::Install(v) => flags.install_root = Some(PathBuf::from(v)),
                Opt::LinkKit(v) => flags.link_kit = Some(PathBuf::from(v)),
                Opt::ConsumerCompiler(v) => flags.consumer_compiler = Some(PathBuf::from(v)),
                Opt::ConsumerLlvm(v) => flags.consumer_llvm = Some(PathBuf::from(v)),
                Opt::SourceCore => flags.source_core = true,
                Opt::SourceStd => flags.source_std = true,
                Opt::Name(v) => flags.product_name = Some(v),
                Opt::CoreProduct(v) => flags.core_product = Some(PathBuf::from(v)),
                Opt::Dir(v) => flags
                    .grants
                    .directories
                    .push(hirsel_core_ids::launch::dir_slot(&v)?),
                Opt::Grant(v) => flags.grants.grant(&v)?,
                Opt::TestFixture(v) => raw.push((6, v)),
                Opt::Filter(v) => flags.test_filter.push(v),
                Opt::TestExact(v) => flags.test_exact.push(v),
                Opt::TestJobs(v) => raw.push((7, v)),
                Opt::TestTimeout(v) => raw.push((8, v)),
                Opt::OptGoal(v) => flags.opt_goal = Some(v.parse()?),
                Opt::Release => flags.release = true,
                Opt::NoDebugBundle => flags.no_debug_bundle = true,
                Opt::DebugLines(v) => raw.push((9, v)),
                Opt::Backend(v) => flags.backend = Some(v.parse::<Backend>()?),
                Opt::TestBackend(v) => {
                    let engines = Engine::list(&v)?;
                    flags.backend = engines.iter().find_map(|engine| match engine {
                        Engine::Native(backend) => Some(*backend),
                        Engine::Eval => None,
                    });
                    flags.test_schedule.engines = engines;
                }
                Opt::Runtime(v) => {
                    flags.explicit_runtime = true;
                    flags.runtime = Some(PathBuf::from(v));
                }
                Opt::LogicalChargeReport(v) => flags.logical_charge_report = Some(PathBuf::from(v)),
                Opt::Cc(v) => flags.cc = Some(PathBuf::from(v)),
                Opt::Target(v) => {
                    flags.explicit_target = true;
                    flags.target = v;
                }
                Opt::Emulator(v) => flags.emulator = Some(PathBuf::from(v)),
                Opt::Sysroot(v) => flags.sysroot = Some(PathBuf::from(v)),
                Opt::Output(v) => flags.output_path = Some(PathBuf::from(v)),
                Opt::Entry(v) if command == "test" => flags.test_exact.push(v),
                Opt::Entry(v) => flags.entry = Some(v),
                Opt::Libraries(v) => flags.libraries = Some(PathBuf::from(v)),
                Opt::Store(v) => flags.store = Some(PathBuf::from(v)),
                Opt::Inputs(v) => flags.manifest = Some(PathBuf::from(v)),
                Opt::Metrics(v) => flags.metrics = Some(PathBuf::from(v)),
                Opt::ProfileFront => flags.profile_front = true,
                Opt::Image(v) => flags.image_path = Some(PathBuf::from(v)),
                Opt::ComputeState(_) => raw.push((12, String::new())),
                // A package build selects its product before reading native
                // flags; only an App build can still carry it here.
                Opt::Product(_) => {
                    return Err("--product selects a package build product, not an App's".into());
                }
                Opt::DebugOut(_)
                | Opt::Dependents(_)
                | Opt::FixMaybe
                | Opt::FixPlaceholder
                | Opt::FixDryRun
                | Opt::FleetHosts(_)
                | Opt::FleetPartitions(_)
                | Opt::FleetPlacement
                | Opt::FleetPlaces(_)
                | Opt::FleetRounds(_)
                | Opt::FleetScript(_)
                | Opt::ForeignAbi(_)
                | Opt::ForeignHeader(_)
                | Opt::Frozen
                | Opt::HostState(_)
                | Opt::InspectCore
                | Opt::InspectDriver
                | Opt::InspectFilter(_)
                | Opt::InspectLibrary
                | Opt::InspectModule(_)
                | Opt::InspectStd
                | Opt::Interface
                | Opt::Locked
                | Opt::DevMember(_)
                | Opt::Offline
                | Opt::PackageStore(_)
                | Opt::ClosedExample(_)
                | Opt::ProfKernel
                | Opt::ProfMem(_)
                | Opt::ProfOut(_)
                | Opt::ProfPmu(_)
                | Opt::ProfTasks
                | Opt::ReplayAt(_)
                | Opt::ReplayEntry(_)
                | Opt::ReplayRelease(_)
                | Opt::ReplayCandidate(_)
                | Opt::ShowSettings
                | Opt::Watch
                | Opt::Transitive
                | Opt::Unused
                | Opt::Workspace => unreachable!("CLI early command option"),
            }
        }
        flags.compiler_args = compiler_settings::arguments(compiler_file.as_deref(), assignments)?;
        let bits = [
            flags.consumer_llvm.is_some(),
            flags.consumer_compiler.is_some(),
            flags.image_path.is_some(),
            flags.install_root.is_some(),
            flags.store.is_some(),
            flags.explicit_target,
            flags.test_since.is_some(),
            flags.test_explain,
            flags.replay_tape.is_some(),
            flags.test_replay,
            flags.test_sim,
            flags.test_schedule.debug,
            flags.expect_verdict.is_some(),
            flags.corpus_path.is_some(),
            flags.test_schedule.failed,
            flags.test_schedule.list,
            flags.test_schedule.fail_fast,
            flags.test_laws,
            flags.coverage.on(),
            flags.release,
            flags.logical_charge_report.is_some(),
            flags.emulator.is_some(),
            flags.test_schedule.engines.contains(&Engine::Eval),
            flags.test_schedule.engines.len() > 1,
            flags.test_schedule.engines == [Engine::Eval],
            flags.recipe_root.is_some(),
            flags.test_schedule.doc,
        ];
        let mask = bits
            .into_iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (u32::from(b) << i));
        let plan: ReadPlan = call::<Result<ReadPlan, String>>((0u8, command, raw, mask))?;
        flags.test_schedule.debug_report_bytes = plan.debug_report_bytes;
        flags.test_schedule.test_sweep = match plan.test_sweep {
            1 => Some(TestSweep::Admission),
            2 => Some(TestSweep::Io),
            _ => None,
        };
        flags.seed_base = plan.seed_base;
        flags.test_seeds = plan.test_seeds;
        flags.test_seed = plan.test_seed;
        flags.test_jobs = plan
            .test_jobs
            .map(|n| std::num::NonZeroUsize::new(n as usize).expect("positive job count"));
        flags.test_timeout = plan.test_timeout.map(Duration::from_secs);
        flags.debug_lines = plan.debug_lines;
        for (name, path) in plan.fixtures {
            let directory = std::fs::canonicalize(&path)?;
            if !directory.is_dir() {
                return Err(format!("test fixture {name}: {path} is not a directory").into());
            }
            let slot = hirsel_core_ids::launch::read_only_dir_slot(
                directory.to_str().ok_or("fixture path is not UTF-8")?,
            )?;
            flags.test_fixtures.insert(name, slot);
        }
        if command == "test" {
            use hirsel_core_ids::launch::{read_only_dir_path, read_only_dir_slot, xdg_slot};
            for slot in &mut flags.grants.directories {
                let read_only = read_only_dir_path(slot);
                if read_only.is_none() && xdg_slot(slot.as_bytes()).is_some()
                    || hirsel_core_ids::launch::installed_dir_path(slot).is_some()
                {
                    continue;
                }
                let path = std::path::absolute(read_only.unwrap_or(slot))?
                    .into_os_string()
                    .into_string()
                    .map_err(|_| "directory path is not UTF-8")?;
                *slot = if read_only.is_some() {
                    read_only_dir_slot(&path)?
                } else {
                    path
                };
            }
            flags.test_schedule.tape = flags.replay_tape.take().map(PathBuf::from);
        }
        if let Some((nodes, depth)) = plan.schema_limits {
            flags.schema_limits = Some(hirsel_config_schema::SchemaLimits::new(nodes, depth)?);
        }
        flags.root_limit = plan.root_limit;
        flags.workers = plan.workers;
        flags.instance_limit = plan.instance_limit as usize;
        flags.n_place = plan.n_place;
        flags.stack_reserve = plan
            .stack_reserve_bytes
            .map(|bytes| stack_reserve(bytes, &flags.target))
            .transpose()?;
        flags.place_timeout = Duration::from_millis(plan.place_timeout_ms);
        flags.recording_build = plan.recording_build;
        flags.replay_view.tape = flags.replay_tape.as_deref().map(PathBuf::from);
        if replay_telemetry {
            flags.replay_view.telemetry = flags.replay_tape.as_deref().map(PathBuf::from);
        }
        Ok(flags)
    }
}

pub(super) fn remote_cache(
    cache: Option<hirsel_config_schema::user_v1::Remote>,
    options: &[Opt],
) -> Option<hirsel_config_schema::user_v1::Remote> {
    let unsigned = options.contains(&Opt::NoCacheWrite);
    cache.map(|cache| hirsel_config_schema::user_v1::Remote {
        signing_key: cache.signing_key.filter(|_| !unsigned),
        write_auth: cache.write_auth.filter(|_| !unsigned),
        ..cache
    })
}

pub(super) fn remote_session(
    transport: &hirsel_pkg::package_store::Transport,
    cache: Option<hirsel_config_schema::user_v1::Remote>,
    options: &[Opt],
    settings: hirsel_config_schema::launch::Assignments,
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Result<
    (
        Option<std::sync::Arc<hirsel_core_driver::remote::Remote>>,
        std::sync::Arc<BTreeMap<String, u64>>,
    ),
    String,
> {
    let no_write = options.contains(&Opt::NoCacheWrite);
    let cache = remote_cache(cache, options);
    let epochs = std::sync::Arc::new(hirsel_core_driver::remote::verdict_epochs(cache.as_ref())?);
    let store = options.iter().find_map(|opt| match opt {
        Opt::Store(path) => Some(Path::new(path)),
        _ => None,
    });
    let remote = hirsel_core_driver::remote::for_request(
        transport, cache, settings, compiler, store,
    )?
    .map(|remote| match no_write {
        true => std::sync::Arc::new(remote.without_cache_writes()),
        false => remote,
    });
    Ok((remote, epochs))
}

pub(super) fn bind_native_request(
    options: &mut hirsel_core_driver::native::NativeOptions,
    remote: &Option<std::sync::Arc<hirsel_core_driver::remote::Remote>>,
    verdict_epochs: &BTreeMap<String, u64>,
    instance_limit: usize,
) {
    options.remote = remote.clone();
    options.verdict_epochs = verdict_epochs.clone();
    options.instance_limit = instance_limit;
}

fn stack_reserve(bytes: u64, target: &str) -> Result<u64, String> {
    let page = crate::toolchain::native_target(target)?.page_log2();
    crate::launch_settings::stack_reserve(Some(bytes), 1 << page)
}

pub(super) fn refuse_for_recipes(
    emit_recipe: bool,
    output_kind: OutputKind,
    recording_build: Option<bool>,
    stack_reserve: Option<u64>,
) -> Result<(), String> {
    call((
        1u8,
        emit_recipe,
        output_kind == OutputKind::StaticLibrary,
        recording_build,
        stack_reserve.is_some(),
    ))
}

pub(super) fn workers(
    command: &str,
    app: &Option<hirsel_pkg::package_dir::PackageDir>,
    workers: Option<u32>,
    emit_recipe: bool,
    output_kind: OutputKind,
) -> Result<Option<u32>, String> {
    call((
        2u8,
        command,
        app.is_some(),
        app.as_ref().and_then(|a| a.launch.workers).map(u64::from),
        workers.map(u64::from),
        emit_recipe,
        output_kind == OutputKind::Executable,
    ))
}

pub(super) fn foreign_arguments(
    request: &mut hirsel_cli_args::Request<Opt>,
    file: Option<&hirsel_config_schema::user_v1::ForeignSettings>,
) -> Result<(), String> {
    let raw: Vec<String> = request
        .options
        .extract_if(
            ..,
            |o| matches!(o, Opt::Setting(s) if s.starts_with("host.foreign.")),
        )
        .filter_map(|o| match o {
            Opt::Setting(s) => Some(s),
            _ => None,
        })
        .collect();
    let prefix: Vec<String> = call::<Result<Vec<String>, String>>((
        3u8,
        raw,
        file.and_then(|s| s.helper_width),
        file.and_then(|s| s.helper_stack),
        file.and_then(|s| s.wasm_stack),
    ))?;
    request.arguments.splice(..0, prefix);
    Ok(())
}

pub(super) fn tape_path(path: String) -> Result<String, Box<dyn std::error::Error>> {
    if Path::new(&path).is_absolute() {
        return Ok(path);
    }
    std::env::current_dir()?
        .join(path)
        .into_os_string()
        .into_string()
        .map_err(|_| "tape path is not UTF-8".into())
}

pub(super) fn replay_plan(
    tape: Option<String>,
    diagnose: bool,
    grants: &hirsel_pkg::package_dir::Grants,
    args: &[String],
) -> Result<hirsel_core_driver::native::ReplayPlan, Box<dyn std::error::Error>> {
    let path: String =
        call::<Result<String, String>>((4u8, grants.is_empty(), tape, args.is_empty()))?;
    Ok(hirsel_core_driver::native::ReplayPlan {
        path: tape_path(path)?,
        diagnose,
    })
}

pub(super) fn foreign_replay(
    plan: Option<&hirsel_core_driver::native::ReplayPlan>,
    request: &hirsel_core_driver::CheckRequest,
    root_limit: &mut Option<u64>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let Some(plan) = plan else { return Ok(false) };
    let foreign = request
        .inputs
        .packages
        .iter()
        .any(|package| package.sources.iter().any(|s| s.foreign.is_some()));
    if !foreign {
        let header = crate::tape_cli::header(Path::new(&plan.path))?;
        root_limit.get_or_insert(header.limit);
    }
    Ok(foreign)
}

pub(super) fn accepted_native(
    prepared: Option<Result<hirsel_core_driver::native::NativeOptions, Box<dyn std::error::Error>>>,
    accepted: bool,
    coverage: Option<&hirsel_core_driver::CheckProduct>,
) -> Result<Option<hirsel_core_driver::native::NativeOptions>, Box<dyn std::error::Error>> {
    if !accepted {
        return Ok(None);
    }
    let mut options = prepared.expect("a native command prepares its options")?;
    options.coverage = coverage.map(hirsel_test_runner::test_run::Session::scope);
    if options.logical_charge_report.is_some() {
        eprintln!(
            "observation build: root peak reservation includes bound, task and grant reservations (MEM-19); timings are not performance samples"
        );
    }
    Ok(Some(options))
}

pub(super) fn run_grants(
    command: &str,
    grants: &hirsel_pkg::package_dir::Grants,
    compiler_args: Vec<String>,
    run_args: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    let has_grant = grants.mask() & hirsel_core_ids::launch::GrantKind::Compiler.bit() != 0;
    let mode: u8 =
        call::<Result<u8, String>>((5u8, command, !compiler_args.is_empty(), has_grant))?;
    if mode == 0 {
        return Ok(compiler_args);
    }
    if mode == 1 {
        crate::launcher::spawn::check_program_arguments(run_args)?;
        run_args.splice(
            ..0,
            grants
                .exec
                .iter()
                .map(hirsel_pkg::exec_binding::ExecBinding::argument),
        );
    }
    if !compiler_args.is_empty() {
        run_args.splice(..0, compiler_args);
    }
    Ok(Vec::new())
}

pub(super) fn runner(
    emulator: Option<PathBuf>,
    sysroot: Option<PathBuf>,
    target: &str,
) -> Result<hirsel_test_runner::test_run::Runner, Box<dyn std::error::Error>> {
    Ok(match (emulator, sysroot) {
        (None, None) => hirsel_test_runner::test_run::Runner::Native,
        (Some(emulator), Some(sysroot)) => {
            hirsel_test_runner::test_run::Runner::qemu(&emulator, &sysroot, target)?
        }
        _ => return Err("--emulator and --sysroot must be supplied together".into()),
    })
}

pub(super) fn package_launch<'a>(
    command: &str,
    check_sizing: bool,
    app: Option<&'a hirsel_pkg::package_dir::PackageDir>,
    (root_limit, n_place, recording): (&mut Option<u64>, &mut Option<u64>, &mut Option<bool>),
) -> Result<(Option<hirsel_core_ids::DefPath>, Option<&'a Path>), String> {
    let (use_sizing, use_manifest, merged_root, merged_place, merged_rec): (
        bool,
        bool,
        Option<u64>,
        Option<u64>,
        Option<bool>,
    ) = call::<Result<_, String>>((
        6u8,
        command,
        check_sizing,
        app.is_some(),
        app.is_some_and(|a| a.launch.sizing.is_some()),
        *root_limit,
        app.and_then(|a| a.launch.root_limit),
        *n_place,
        app.and_then(|a| a.launch.n_place),
        *recording,
        app.and_then(|a| a.launch.recording),
    ))?;
    *root_limit = merged_root;
    *n_place = merged_place;
    *recording = merged_rec;
    let sizing = use_sizing
        .then(|| app.and_then(|a| a.launch.sizing.clone()))
        .flatten();
    let root_manifest = use_manifest
        .then(|| app.and_then(|a| a.manifest.as_deref()))
        .flatten();
    Ok((sizing, root_manifest))
}

pub(super) fn place_root(
    command: &str,
    release: bool,
    root_limit: Option<u64>,
    n_place: Option<u64>,
    root_manifest: Option<&Path>,
) -> Result<Option<u64>, hirsel_cli_output::Failure> {
    let manifest_path = root_manifest.map(|dir| {
        dir.join(hirsel_pkg::package_dir::MANIFEST)
            .display()
            .to_string()
    });
    match call::<Result<Option<u64>, (String, u64, u64)>>((
        7u8,
        command,
        release,
        root_limit,
        n_place,
        manifest_path,
    )) {
        Ok(default) => Ok(default),
        Err((message, amount, limit)) => {
            let knob = crate::launch_settings::BUILD_ROOT.key;
            let mut failure = hirsel_cli_output::Failure::budget(
                knob,
                message,
                Some(knob),
                amount.into(),
                limit,
                "bytes",
            );
            if let Some((site, edit)) =
                root_manifest.and_then(|dir| root_budget_edit(dir, amount, limit))
            {
                let diagnostic = &mut failure.diagnostics[0];
                diagnostic.primary = Some(site);
                diagnostic.fixes.push(edit.clone());
                failure.next.push(hirsel_cli_output::NextAction::Edit {
                    fix: edit,
                    summary: Some(format!("Raise {knob} to {amount}")),
                });
            }
            Err(failure)
        }
    }
}

fn root_budget_edit(
    directory: &Path,
    amount: u64,
    limit: u64,
) -> Option<(hirsel_envelope::SourceSite, hirsel_envelope::Fix)> {
    use hirsel_config_schema::PathPart::{Field, Index};
    use hirsel_config_schema::{Config, Limits, pkg_v1};
    use hirsel_envelope::{Applicability, Edit, Fix};
    let path = directory.join(hirsel_pkg::package_dir::MANIFEST);
    let bytes = hirsel_config_schema::read_bounded(std::fs::File::open(&path).ok()?).ok()?;
    let limits = Limits::default();
    let document =
        hirsel_config_schema::decode(&bytes, &[pkg_v1::Package::schema()], limits).ok()?;
    let field = [
        Field("build".into()),
        Index(0),
        Field("root_limit".into()),
        Index(0),
    ];
    let old = document.literal(&field)?;
    if document.at(&field)?.as_str()?.parse::<u64>().ok()? != limit {
        return None;
    }
    let edit = document
        .replace(&field, &amount.to_string(), limits)
        .ok()??;
    let site = hirsel_core_driver::new_source_site(
        path.display().to_string(),
        hirsel_core_syntax::Span {
            start: edit.span.start,
            end: edit.span.end,
        },
        Some(&bytes),
    );
    let fix = Fix {
        verified: None,
        applicability: Applicability::Maybe,
        signature: None,
        edits: vec![Edit {
            module: site.module.clone(),
            span: site.span,
            line: site.line,
            column: site.column,
            end_line: site.end_line,
            end_column: site.end_column,
            old: old.into(),
            text: edit.replacement,
        }],
    };
    Some((site, fix))
}
