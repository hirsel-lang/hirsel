use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use hirsel_cli_args::{
    AttachOption, CompilerOption, ProfileExportOption, ProfileQueryOption, Request,
};
use hirsel_core_ids::prof_job::{self, By, Group, Job, Outcome, Query};
use hirsel_core_ids::prof_settings::{self as prof, MemMode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

use crate::launch_settings::{Assignments, merge};

const LINUX_SAMPLER: bool = match hirsel_core_driver::host::HOST_TARGET.os() {
    hirsel_core_layout::Os::Linux => true,
    hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => false,
};

struct Sampling {
    memory: prof::Memory,
    out: PathBuf,
    freq: u64,
    pmu: Option<String>,
    kernel: bool,
    stack_bytes: Option<u32>,
    rolling: Option<prof_job::Rolling>,
}

#[derive(Clone, Copy, PartialEq)]
enum Observer {
    Run,
    Replay,
    Attach,
}

impl Default for Sampling {
    fn default() -> Self {
        Self {
            out: "profile.hprof".into(),
            freq: prof::CPU_HZ.default,
            memory: Default::default(),
            pmu: None,
            kernel: false,
            stack_bytes: None,
            rolling: None,
        }
    }
}

impl Sampling {
    fn bind(
        &mut self,
        mut cli: Assignments,
        observer: Observer,
        mem: Option<MemMode>,
    ) -> Result<()> {
        if std::env::var_os("HIRSEL_PROFILE_MEM_ENTRIES").is_some() {
            return Err("unknown observation setting HIRSEL_PROFILE_MEM_ENTRIES".into());
        }
        let replay = observer == Observer::Replay;
        self.rolling = self.bind_rolling(&mut cli, observer, mem)?;
        let rolling = self.rolling.is_some();
        let sampled = !replay && (!rolling || cli.keys().any(|key| key == prof::CPU_HZ.key));
        let config = hirsel_config_schema::user_config::load()?;
        let file = config
            .as_ref()
            .and_then(|c| c.host.as_ref())
            .and_then(|h| h.prof.as_ref());
        let mut read = |field: hirsel_core_ids::setting::Field,
                        file: Option<u64>,
                        applies: bool|
         -> Result<Option<u64>> {
            let value = cli
                .take(field.key)
                .map(|text| {
                    text.parse::<u64>()
                        .map_err(|_| format!("{} requires a u64", field.key))
                })
                .transpose()?;
            let value = merge(field.key, value, file)?;
            if value.is_some() && !applies {
                return Err(format!("{} is unavailable for this observer", field.key).into());
            }
            Ok(value.map(|n| field.check(n)).transpose()?)
        };
        self.freq = read(prof::CPU_HZ, file.and_then(|f| f.cpu_hz), sampled)?
            .unwrap_or(if rolling { 0 } else { prof::CPU_HZ.default });
        self.stack_bytes = read(
            prof::STACK_BYTES,
            file.and_then(|f| f.stack_bytes),
            sampled && LINUX_SAMPLER,
        )?
        .map(|n| n as u32);
        if self.stack_bytes.is_some_and(|n| !n.is_multiple_of(8)) {
            return Err("host.prof.stack_bytes must be a multiple of eight".into());
        }
        let live = !replay && mem == Some(MemMode::Sampled) && LINUX_SAMPLER;
        let budgets = replay && mem.is_some();
        let rss_ms =
            read(prof::RSS_MS, file.and_then(|f| f.rss_ms), live)?.unwrap_or(prof::RSS_MS.default);
        let entries = read(
            prof::MEM_ENTRIES,
            file.and_then(|f| f.mem_entries),
            mem.is_some(),
        )?
        .unwrap_or(prof::MEM_ENTRIES.default);
        let near = read(prof::NEAR_MISSES, file.and_then(|f| f.near_misses), budgets)?
            .unwrap_or(prof::NEAR_MISSES.default.min(entries));
        let threshold = read(prof::THRESHOLD, file.and_then(|f| f.threshold), budgets)?
            .unwrap_or(prof::THRESHOLD.default);
        self.memory = prof::Memory {
            rss_ms,
            near_misses: near,
            threshold,
            mem_entries: entries,
        }
        .check()?;
        cli.finish()?;
        Ok(())
    }

    fn bind_rolling(
        &self,
        cli: &mut Assignments,
        observer: Observer,
        mem: Option<MemMode>,
    ) -> Result<Option<prof_job::Rolling>> {
        let mut read = |field: hirsel_core_ids::setting::Field| -> Result<Option<u64>> {
            cli.take(field.key)
                .map(|text| {
                    let value = text
                        .parse::<u64>()
                        .map_err(|_| format!("{} requires a u64", field.key))?;
                    Ok(field.check(value)?)
                })
                .transpose()
        };
        let recorder_bytes = read(prof::RECORDER_BYTES)?;
        let snapshot_after_ns = read(prof::SNAPSHOT_AFTER_NS)?;
        let Some(recorder_bytes) = recorder_bytes else {
            if snapshot_after_ns.is_some() {
                return Err(format!(
                    "{} requires {}",
                    prof::SNAPSHOT_AFTER_NS.key,
                    prof::RECORDER_BYTES.key
                )
                .into());
            }
            return Ok(None);
        };
        let refusal = match observer {
            Observer::Replay => Some("prof replay"),
            Observer::Attach => Some("prof attach"),
            Observer::Run if mem.is_some() => Some("--mem"),
            Observer::Run if self.pmu.is_some() => Some("--pmu"),
            Observer::Run if self.kernel => Some("--kernel"),
            Observer::Run => None,
        };
        if let Some(refusal) = refusal {
            return Err(
                format!("{} is unavailable with {refusal}", prof::RECORDER_BYTES.key).into(),
            );
        }
        Ok(Some(prof_job::Rolling {
            recorder_bytes,
            snapshot_after_ns,
        }))
    }

    fn job(&self) -> prof_job::Sampling {
        prof_job::Sampling {
            out: self.out.clone().into_os_string(),
            freq: self.freq,
            pmu: self.pmu.clone(),
            kernel: self.kernel,
            stack_bytes: self.stack_bytes,
        }
    }
}

pub(crate) struct Run {
    sampling: Sampling,
    source_root: PathBuf,
    tasks: bool,
    mem: Option<MemMode>,
    replay: bool,
    replay_executable: Cell<Option<tempfile::TempDir>>,
}

impl Run {
    pub(crate) fn read(invocation: &mut Request<CompilerOption>) -> Result<Self> {
        let mut run = Self {
            sampling: Sampling::default(),
            source_root: invocation.positional.as_deref().unwrap_or(".").into(),
            tasks: false,
            mem: None,
            replay: invocation.command.name == "prof replay",
            replay_executable: Cell::new(None),
        };
        let mut settings = Assignments::default();
        use CompilerOption::*;
        for option in invocation.options.extract_if(.., |option| {
            matches!(option, Setting(s) if s.starts_with("host.prof."))
                || matches!(
                    option,
                    ProfTasks | ProfMem(_) | ProfOut(_) | ProfPmu(_) | ProfKernel
                )
        }) {
            match option {
                ProfTasks => run.tasks = true,
                ProfMem(mode) => run.mem = Some(mode),
                ProfOut(value) => run.sampling.out = value.into(),
                Setting(value) => settings.insert(&value)?,
                ProfPmu(value) => run.sampling.pmu = Some(value),
                ProfKernel => run.sampling.kernel = true,
                _ => unreachable!("only profiling options are extracted"),
            }
        }
        let observer = if run.replay {
            Observer::Replay
        } else {
            Observer::Run
        };
        run.sampling.bind(settings, observer, run.mem)?;
        if run.sampling.rolling.is_some() && !run.tasks {
            return Err(format!("{} requires --tasks", prof::RECORDER_BYTES.key).into());
        }
        if run.replay {
            invocation.positional.get_or_insert_with(|| ".".into());
            if !invocation
                .options
                .iter()
                .any(|option| matches!(option, Output(_)))
            {
                let scratch = tempfile::tempdir()?;
                let executable = scratch.path().join("program");
                let executable = executable
                    .to_str()
                    .ok_or("temporary executable path is not UTF-8")?;
                invocation.options.push(Output(executable.to_owned()));
                run.replay_executable.set(Some(scratch));
            }
            invocation.command = hirsel_cli_args::named("tape replay")?;
        } else {
            invocation.command = hirsel_cli_args::named("run")?;
        }
        Ok(run)
    }

    pub(crate) fn cleanup(&self) {
        drop(self.replay_executable.take());
    }

    fn mode(&self) -> prof_job::Mode {
        match self.sampling.rolling {
            _ if self.replay => prof_job::Mode::Replay(self.sampling.out.clone().into()),
            Some(rolling) => prof_job::Mode::Rolling(rolling),
            None => prof_job::Mode::Run,
        }
    }

    pub(crate) fn observes(&self) -> bool {
        self.tasks || self.replay || self.mem.is_some()
    }

    pub(crate) fn capture(
        &self,
        executable: &Path,
        arguments: &[String],
        record: Option<&str>,
        stdio: Option<&[File; 2]>,
    ) -> Result<ExitStatus> {
        let raw = (self.tasks || self.mem.is_some())
            .then(|| raw_observation_file(&self.sampling.out))
            .transpose()?;
        let mut sources = source_roots(&self.source_root, Some(self.source_root.clone()));
        sources.foreign = Some(self.source_root.clone().into_os_string());
        let outcome = tempfile::NamedTempFile::new()?;
        let job = Job::Capture {
            launch: prof_job::Launch {
                executable: executable.as_os_str().to_owned(),
                arguments: arguments.to_vec(),
                record: record.map(OsString::from),
                observation: raw.as_ref().map(|file| prof_job::Observation {
                    path: file.path().as_os_str().to_owned(),
                    tasks: self.tasks,
                    mem: self.mem,
                    memory: self.sampling.memory,
                }),
                sources,
            },
            mode: self.mode(),
            sampling: self.sampling.job(),
            outcome: outcome.path().as_os_str().to_owned(),
        };
        let (_helper_fd, mut profiler) = profiler(&job)?;
        // The profiler passes its environment and inherited descriptors to the
        // program, so the program gets the services its image declares, as under
        // `hirsel run`.
        hirsel_launch::services(executable)?.direct(&mut profiler)?;
        if let Some([stdout, stderr]) = stdio {
            profiler
                .stdout(Stdio::from(stdout.try_clone()?))
                .stderr(Stdio::from(stderr.try_clone()?));
        }
        let ended = profiler.status()?;
        let status = match serde_json::from_slice(&std::fs::read(outcome.path())?) {
            Ok(Outcome::Exited(status)) => ExitStatus::from_raw(status),
            Ok(Outcome::Failed(error)) => return Err(error.into()),
            Err(_) => {
                return Err(format!(
                    "the profiler ended without an outcome ({})",
                    hirsel_launch::outcome_text(ended)
                )
                .into());
            }
        };
        if !self.replay || status.success() {
            eprintln!("hirsel: wrote {}", self.sampling.out.display());
        }
        Ok(status)
    }
}

pub(crate) fn attach(invocation: Request<AttachOption>) -> Result<()> {
    let pid = invocation
        .positional
        .as_deref()
        .ok_or("prof attach requires a PID")?
        .parse()?;
    let mut sampling = Sampling::default();
    let mut settings = Assignments::default();
    let mut debug: Option<PathBuf> = None;
    let mut source_root = None;
    let mut duration = None;
    for option in invocation.options {
        match option {
            AttachOption::ProfDuration(value) => {
                let parsed = Duration::try_from_secs_f64(value.parse()?)?;
                if parsed.is_zero() {
                    return Err("--duration must be positive".into());
                }
                duration = Some(parsed);
            }
            AttachOption::ProfDebug(value) => debug = Some(value.into()),
            AttachOption::ProfSourceRoot(value) => source_root = Some(value.into()),
            AttachOption::ProfOut(value) => sampling.out = value.into(),
            AttachOption::Setting(value) => settings.insert(&value)?,
            AttachOption::ProfPmu(value) => sampling.pmu = Some(value),
            AttachOption::ProfKernel => sampling.kernel = true,
        }
    }
    sampling.bind(settings, Observer::Attach, None)?;
    hand_off(&Job::Attach {
        pid,
        duration,
        sampling: sampling.job(),
        debug: debug.map(PathBuf::into_os_string),
        sources: source_roots(&std::env::current_dir()?, source_root),
    })
}

#[cfg(test)]
fn helper_command(path: PathBuf) -> Command {
    Command::new(path)
}

fn profiler(job: &Job) -> Result<(Option<File>, Command)> {
    // The request test harness is no installation; its parent passes the
    // built profiler.
    #[cfg(test)]
    let (keep, mut command) = (
        None,
        helper_command(PathBuf::from(
            std::env::var_os("HIRSEL_PROF_HELPER").expect("the profiler helper"),
        )),
    );
    #[cfg(not(test))]
    let (keep, mut command) = {
        let helper = crate::installed_helper(
            &crate::toolchain::require_installation(
                &hirsel_host_tools::compiler_executable()?,
                "prof",
                "",
            )?,
            "prof",
            "profiler",
        )?;
        let command = helper.command();
        (helper.file, command)
    };
    command.arg(serde_json::to_string(job)?);
    Ok((keep, command))
}

const MAX_PANIC_LOG_BYTES: u64 = 64 * 1024;

fn prof_image(request: &str, arguments: &[&OsStr]) -> Result<(Option<File>, Command)> {
    #[cfg(test)]
    let _ = request;
    #[cfg(test)]
    let (keep, mut command) = (
        None,
        helper_command(PathBuf::from(
            std::env::var_os("HIRSEL_PROF_IMAGE_HELPER").expect("the profile reader helper"),
        )),
    );
    #[cfg(not(test))]
    let (keep, mut command) = {
        let helper = crate::installed_helper(
            &crate::toolchain::require_installation(
                &hirsel_host_tools::compiler_executable()?,
                request,
                "",
            )?,
            "prof-image",
            "profile reader",
        )?;
        let command = helper.command();
        (helper.file, command)
    };
    command.args(arguments).stdin(Stdio::null());
    Ok((keep, command))
}

fn read_bounded_panic_log(path: &Path) -> Result<String> {
    let file = File::open(path)?;
    let recorded_len = file.metadata().ok().map(|meta| meta.len());
    let mut bytes = Vec::new();
    file.take(MAX_PANIC_LOG_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PANIC_LOG_BYTES {
        let reported = recorded_len
            .filter(|&len| len > MAX_PANIC_LOG_BYTES)
            .unwrap_or(bytes.len() as u64);
        return Err(
            format!("panic log exceeds {MAX_PANIC_LOG_BYTES} bytes ({reported} bytes)").into(),
        );
    }
    let text = String::from_utf8(bytes).map_err(|_| "panic log is not valid UTF-8")?;
    if text.contains('\0') {
        return Err("panic log contains a NUL byte".into());
    }
    Ok(text)
}

/// Snapshot the bounded panic log into an anonymous, unlinked, rewound file so
/// raw log bytes never enter argv/env and the helper sees one fixed input.
fn stage_bounded_panic_log(path: &Path) -> Result<File> {
    let text = read_bounded_panic_log(path)?;
    let mut private = tempfile::tempfile()?;
    private.write_all(text.as_bytes())?;
    private.seek(SeekFrom::Start(0))?;
    Ok(private)
}

fn hand_off(job: &Job) -> Result<()> {
    let (_helper_fd, mut command) = profiler(job)?;
    let error = command.exec();
    Err(format!("cannot start the profiler: {error}").into())
}

fn source_roots(directory: &Path, explicit: Option<PathBuf>) -> prof_job::Sources {
    use hirsel_pkg::package_workspace::Workspace;
    let workspace = Workspace::discover_for(directory, false)
        .ok()
        .flatten()
        .map_or_else(Default::default, |workspace| {
            workspace
                .members
                .into_iter()
                .map(|(id, member)| {
                    let id = id.compiler_id();
                    (
                        format!("{}@{}", id.name, id.version),
                        workspace.directory.join(member.directory).into_os_string(),
                    )
                })
                .collect()
        });
    prof_job::Sources {
        explicit: explicit.map(PathBuf::into_os_string),
        workspace,
        foreign: None,
    }
}

pub(crate) fn snapshot(out: Option<&str>) -> Result<()> {
    let out = out.ok_or("prof snapshot requires the running capture's --out profile")?;
    hand_off(&Job::Snapshot { out: out.into() })
}

pub(crate) fn symbolize(trace: Option<&str>, arguments: &[String]) -> Result<()> {
    let trace_path = trace.ok_or("prof symbolize requires a panic log file")?;
    let executable = arguments
        .first()
        .ok_or("prof symbolize requires an executable")?;
    let exec_path = Path::new(executable);
    let exec_name = exec_path
        .file_name()
        .ok_or("prof symbolize executable must be a file path")?;
    let exec_dir = raw_observation_dir(exec_path);
    let trace_input = stage_bounded_panic_log(Path::new(trace_path))?;
    let (_helper_fd, mut command) = prof_image(
        "prof symbolize",
        &[OsStr::new("symbolize-stdin"), exec_name],
    )?;
    command
        .current_dir(exec_dir)
        .stdin(Stdio::from(trace_input));
    let error = command.exec();
    Err(format!("cannot start the profile reader: {error}").into())
}

pub(crate) fn query(invocation: Request<ProfileQueryOption>) -> Result<()> {
    let command = invocation.command.name;
    let path = invocation
        .positional
        .as_deref()
        .ok_or("prof query requires a profile file")?;
    let operand = || {
        invocation
            .arguments
            .first()
            .cloned()
            .ok_or("prof query is missing its second argument")
    };
    let mut by = By::SelfCost;
    let mut group = Group::DefPath;
    let mut event = None;
    let mut filter = None;
    let mut limit = match command {
        "prof timeline" | "prof view" => 1024,
        _ => 20,
    };
    let (mut start_ns, mut end_ns, mut incident, mut html) = (None, None, None, None);
    let mut depth = 5;
    let mut min_delta_pct = 1.0;
    let mut json = false;
    for option in invocation.options {
        match option {
            ProfileQueryOption::ProfStartNs(value) => start_ns = Some(value.parse()?),
            ProfileQueryOption::ProfEndNs(value) => end_ns = Some(value.parse()?),
            ProfileQueryOption::ProfIncident(value) => incident = Some(value),
            ProfileQueryOption::Output(value) => html = Some(value.into()),
            ProfileQueryOption::Json => json = true,
            ProfileQueryOption::ProfBy(value) => {
                by = match value.as_str() {
                    "self" => By::SelfCost,
                    "inclusive" => By::Inclusive,
                    _ => return Err("--by requires self or inclusive".into()),
                }
            }
            ProfileQueryOption::ProfGroup(value) => {
                group = match value.as_str() {
                    "def_path" => Group::DefPath,
                    "instance" => Group::Instance,
                    _ => return Err("--group requires def_path or instance".into()),
                }
            }
            ProfileQueryOption::ProfEvent(value) => event = Some(value),
            ProfileQueryOption::ProfFilter(value) => filter = Some(value),
            ProfileQueryOption::ProfRows(value) => limit = value.as_str().parse()?,
            ProfileQueryOption::ProfDepth(value) => depth = value.as_str().parse()?,
            ProfileQueryOption::ProfMinDeltaPct(value) => min_delta_pct = value.as_str().parse()?,
        }
    }
    if matches!(command, "prof timeline" | "prof view") {
        if command == "prof view" && html.is_none() {
            return Err("prof view requires -o FILE.html".into());
        }
        return hand_off(&Job::Timeline {
            profile: path.into(),
            selection: prof_job::Selection {
                start_ns,
                end_ns,
                incident,
                limit,
            },
            html,
        });
    }
    let request = match command {
        "prof summary" => Query::Summary,
        "prof tail" => Query::Tail,
        "prof schema" => Query::Schema,
        "prof top" => Query::Top {
            by,
            event,
            group,
            filter,
        },
        "prof annotate" => Query::Annotate { target: operand()? },
        "prof peak-mem" => Query::PeakMem,
        "prof stages" => Query::Stages,
        "prof units" => Query::Units,
        "prof losses" => Query::Losses,
        "prof callers" => Query::Callers {
            target: operand()?,
            depth,
        },
        "prof callees" => Query::Callees {
            target: operand()?,
            depth,
        },
        "prof diff" => Query::Diff {
            head: operand()?.into(),
            by,
            group,
            min_delta_pct,
        },
        _ => unreachable!("profile command catalog"),
    };
    hand_off(&Job::Query {
        profile: path.into(),
        query: request,
        limit,
        json,
    })
}

pub(crate) fn export(invocation: Request<ProfileExportOption>) -> Result<()> {
    let input = invocation
        .positional
        .as_deref()
        .ok_or("prof export requires a .hprof file")?;
    let mut format = None;
    let mut out = None;
    for option in invocation.options {
        match option {
            ProfileExportOption::ProfFormat(value) => format = Some(value),
            ProfileExportOption::ProfOut(value) => out = Some(value),
        }
    }
    if format.as_deref() != Some("pprof") {
        return Err("prof export requires --format pprof".into());
    }
    let out = out.ok_or("prof export requires --out PATH")?;
    let input_path = Path::new(input);
    let input_name = input_path
        .file_name()
        .ok_or("prof export input must be a file path")?;
    let input_dir = raw_observation_dir(input_path);
    let out_path = Path::new(&out);
    let scratch = tempfile::NamedTempFile::new_in(raw_observation_dir(out_path))?;
    let stdout_file = scratch.as_file().try_clone()?;
    let (_helper_fd, mut command) =
        prof_image("prof export", &[OsStr::new("export-pprof"), input_name])?;
    command
        .current_dir(input_dir)
        .stdout(Stdio::from(stdout_file));
    let status = command.status()?;
    if !status.success() {
        return Err(format!(
            "prof export failed ({})",
            hirsel_launch::outcome_text(status)
        )
        .into());
    }
    hirsel_durable_publish::durable_publish_new(&scratch.into_temp_path(), out_path)?;
    Ok(())
}

fn raw_observation_dir(out: &Path) -> &Path {
    out.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn raw_observation_file(out: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    tempfile::NamedTempFile::new_in(raw_observation_dir(out))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hirsel_cli_args::{Action, Invocation, ProfileQueryOption, parse};
    use hirsel_core_ids::prof_job::Mode;

    use super::{
        MAX_PANIC_LOG_BYTES, Run, attach, raw_observation_dir, raw_observation_file,
        read_bounded_panic_log, stage_bounded_panic_log,
    };

    fn invoke(args: &[&str]) -> Invocation {
        let Action::Invoke(invocation) = parse(args.iter().map(|arg| (*arg).to_owned()))
            .unwrap_or_else(|error| panic!("parse {args:?}: {error}"))
        else {
            panic!("expected an invocation for {args:?}");
        };
        invocation
    }

    fn read_run(args: &[&str]) -> Result<Run, String> {
        let Invocation::Compiler(mut request) = invoke(args) else {
            panic!("expected a compiler request for {args:?}");
        };
        Run::read(&mut request).map_err(|error| error.to_string())
    }

    #[test]
    fn rolling_capture_refuses_everything_it_cannot_record() {
        const ROLLING: &str = "host.prof.recorder_bytes=1048576";
        for (args, expected) in [
            (&["prof", "run", "--set", ROLLING][..], "requires --tasks"),
            (
                &[
                    "prof",
                    "run",
                    "--tasks",
                    "--set",
                    "host.prof.snapshot_after_ns=5",
                ],
                "host.prof.snapshot_after_ns requires host.prof.recorder_bytes",
            ),
            (
                &[
                    "prof",
                    "run",
                    "--tasks",
                    "--set",
                    "host.prof.recorder_bytes=1048575",
                ],
                "expected 1048576 through",
            ),
            (
                &[
                    "prof",
                    "run",
                    "--tasks",
                    "--set",
                    "host.prof.recorder_bytes=9223372036854775808",
                ],
                "expected 1048576 through 9223372036854775807",
            ),
            (
                &[
                    "prof",
                    "run",
                    "--tasks",
                    "--set",
                    ROLLING,
                    "--set",
                    "host.prof.snapshot_after_ns=0",
                ],
                "expected 1 through",
            ),
            (
                &["prof", "run", "--tasks", "--mem", "--set", ROLLING],
                "--mem",
            ),
            (
                &["prof", "run", "--tasks", "--kernel", "--set", ROLLING],
                "--kernel",
            ),
            (
                &[
                    "prof", "run", "--tasks", "--pmu", "cycles", "--set", ROLLING,
                ],
                "--pmu",
            ),
            (
                &[
                    "prof",
                    "run",
                    "--tasks",
                    "--set",
                    ROLLING,
                    "--set",
                    "host.prof.stack_bytes=4096",
                ],
                "host.prof.stack_bytes is unavailable",
            ),
            (
                &[
                    "prof", "replay", "--tape", "t.htape", "--tasks", "--set", ROLLING,
                ],
                "prof replay",
            ),
        ] {
            let error = read_run(args)
                .err()
                .unwrap_or_else(|| panic!("accepted {args:?}"));
            assert!(error.contains(expected), "{args:?}: {error}");
        }
        let Invocation::Attach(request) = invoke(&["prof", "attach", "1", "--set", ROLLING]) else {
            panic!("expected an attach request");
        };
        let error = attach(request).unwrap_err().to_string();
        assert!(error.contains("prof attach"), "{error}");

        let run = read_run(&[
            "prof",
            "run",
            "--tasks",
            "--set",
            ROLLING,
            "--set",
            "host.prof.snapshot_after_ns=250000000",
        ])
        .unwrap();
        let Mode::Rolling(rolling) = run.mode() else {
            panic!("expected a rolling capture");
        };
        assert_eq!(run.sampling.job().freq, 0);
        let sampled = read_run(&[
            "prof",
            "run",
            "--tasks",
            "--set",
            ROLLING,
            "--set",
            "host.prof.cpu_hz=99",
        ])
        .unwrap();
        assert_eq!(sampled.sampling.job().freq, 99);
        assert_eq!(rolling.recorder_bytes, 1_048_576);
        assert_eq!(rolling.snapshot_after_ns, Some(250_000_000));
        assert!(matches!(
            read_run(&["prof", "run", "--tasks"]).unwrap().mode(),
            Mode::Run
        ));
    }

    #[test]
    fn prof_query_subcommands_parse_limit_and_json() {
        for subcommand in ["stages", "units", "losses", "timeline"] {
            let args = vec![
                "prof".to_owned(),
                subcommand.to_owned(),
                "run.hprof".to_owned(),
                "--limit".to_owned(),
                "42".to_owned(),
                "--json".to_owned(),
            ];
            let Action::Invoke(Invocation::ProfileQuery(req)) =
                parse(args).expect("parse prof subcommand")
            else {
                panic!("expected ProfileQuery for prof {subcommand}");
            };
            assert_eq!(req.command.name, format!("prof {subcommand}"));
            assert_eq!(req.positional.as_deref(), Some("run.hprof"));
            assert!(req.options.contains(&ProfileQueryOption::Json));
            assert!(
                req.options
                    .contains(&ProfileQueryOption::ProfRows("42".to_owned()))
            );
        }
    }

    #[test]
    fn raw_observation_dir_uses_output_parent_instead_of_system_temp() {
        assert_eq!(
            raw_observation_dir(Path::new("profile.hprof")),
            Path::new(".")
        );
        assert_eq!(
            raw_observation_dir(Path::new("captures/profile.hprof")),
            Path::new("captures")
        );
        assert_eq!(
            raw_observation_dir(Path::new("/var/data/captures/profile.hprof")),
            Path::new("/var/data/captures")
        );
    }

    #[test]
    fn raw_observation_file_stages_in_output_dir_and_cleans_up_on_drop() {
        let root = tempfile::tempdir().expect("tempdir");
        let output_dir = root.path().join("captures");
        std::fs::create_dir(&output_dir).expect("create output dir");
        let output_path = output_dir.join("profile.hprof");

        let raw = raw_observation_file(&output_path).expect("stage raw observation file");
        let staged_path = raw.path().to_path_buf();
        assert_eq!(staged_path.parent(), Some(output_dir.as_path()));
        assert_ne!(staged_path.parent(), Some(std::env::temp_dir().as_path()));
        assert!(staged_path.exists());

        drop(raw);
        assert!(!staged_path.exists());
    }

    #[test]
    fn prof_export_requires_pprof_format_and_output_path() {
        for (args, expected) in [
            (
                &["prof", "export", "run.hprof", "--out", "out.pb"][..],
                "prof export requires --format pprof",
            ),
            (
                &[
                    "prof",
                    "export",
                    "run.hprof",
                    "--format",
                    "json",
                    "--out",
                    "out.pb",
                ],
                "prof export requires --format pprof",
            ),
            (
                &["prof", "export", "run.hprof", "--format", "pprof"],
                "prof export requires --out PATH",
            ),
        ] {
            let Invocation::ProfileExport(request) = invoke(args) else {
                panic!("expected ProfileExport for {args:?}");
            };
            let error = super::export(request).unwrap_err().to_string();
            assert!(error.contains(expected), "{args:?}: {error}");
        }
    }

    #[test]
    fn panic_log_reader_enforces_size_utf8_and_nul_bounds() {
        let dir = tempfile::tempdir().expect("tempdir");

        let exact = dir.path().join("exact.log");
        let exact_bytes = vec![b'a'; MAX_PANIC_LOG_BYTES as usize];
        std::fs::write(&exact, &exact_bytes).expect("write exact log");
        assert_eq!(
            read_bounded_panic_log(&exact)
                .expect("64 KiB log fits")
                .len(),
            MAX_PANIC_LOG_BYTES as usize
        );
        let mut staged = stage_bounded_panic_log(&exact).expect("stage 64 KiB log");
        let mut rewound = Vec::new();
        std::io::Read::read_to_end(&mut staged, &mut rewound).expect("read rewound snapshot");
        assert_eq!(rewound, exact_bytes);

        let too_big = dir.path().join("oversized.log");
        std::fs::write(&too_big, vec![b'a'; MAX_PANIC_LOG_BYTES as usize + 1])
            .expect("write oversized log");
        let err = read_bounded_panic_log(&too_big).expect_err("oversized log refused");
        assert!(
            err.to_string().contains(&format!(
                "exceeds {MAX_PANIC_LOG_BYTES} bytes (65537 bytes)"
            )),
            "{err}"
        );

        let nul = dir.path().join("nul.log");
        std::fs::write(&nul, b"stack backtrace:\0").expect("write nul log");
        let err = read_bounded_panic_log(&nul).expect_err("NUL log refused");
        assert!(err.to_string().contains("NUL byte"), "{err}");

        let bad_utf8 = dir.path().join("bad-utf8.log");
        std::fs::write(&bad_utf8, [0xff, 0xfe]).expect("write invalid utf8");
        let err = read_bounded_panic_log(&bad_utf8).expect_err("invalid UTF-8 refused");
        assert!(err.to_string().contains("valid UTF-8"), "{err}");
    }
}
