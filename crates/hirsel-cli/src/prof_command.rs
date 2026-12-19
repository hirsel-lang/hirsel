use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use hirsel_cli_args::{
    AttachOption, CompilerOption, ProfileExportOption, ProfileQueryOption, Request,
};
use hirsel_core_ids::prof_job::{self, Job, Outcome};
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
        let mem_rate = read(
            prof::MEM_RATE,
            file.and_then(|f| f.mem_rate),
            mem == Some(MemMode::Sampled),
        )?
        .unwrap_or(prof::MEM_RATE.default);
        let near = read(prof::NEAR_MISSES, file.and_then(|f| f.near_misses), budgets)?
            .unwrap_or(prof::NEAR_MISSES.default.min(entries));
        let threshold = read(prof::THRESHOLD, file.and_then(|f| f.threshold), budgets)?
            .unwrap_or(prof::THRESHOLD.default);
        self.memory = prof::Memory {
            rss_ms,
            near_misses: near,
            threshold,
            mem_entries: entries,
            mem_rate,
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
        let (prof_image_keep, prof_image_spec) = inherit_prof_image("prof run")?;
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
            prof_image: prof_image_spec,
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
        drop(prof_image_keep);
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
    // The duplicated descriptor stays open across the profiler's exec.
    let (_prof_image_keep, prof_image) = inherit_prof_image("prof attach")?;
    hand_off(&Job::Attach {
        pid,
        duration,
        sampling: sampling.job(),
        debug: debug.map(PathBuf::into_os_string),
        sources: source_roots(&std::env::current_dir()?, source_root),
        prof_image,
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

/// Resolve `prof-image` via generation inventory verification and duplicate any
/// verified descriptor without `FD_CLOEXEC` so the child profiler execs that
/// exact descriptor without re-resolving its path.
fn inherit_prof_image(request: &str) -> Result<(Option<OwnedFd>, prof_job::ProfImageHelper)> {
    #[cfg(test)]
    {
        let _ = request;
        let path = std::env::var_os("HIRSEL_PROF_IMAGE_HELPER").expect("the profile reader helper");
        return Ok((None, prof_job::ProfImageHelper { path, fd: None }));
    }
    #[cfg(not(test))]
    {
        let helper = crate::installed_helper(
            &crate::toolchain::require_installation(
                &hirsel_host_tools::compiler_executable()?,
                request,
                "",
            )?,
            "prof-image",
            "profile reader",
        )?;
        let path = helper.path.into_os_string();
        let Some(file) = helper.file else {
            return Ok((None, prof_job::ProfImageHelper { path, fd: None }));
        };
        // SAFETY: `dup` copies the valid open descriptor without `O_CLOEXEC`.
        let raw_fd = unsafe { libc::dup(file.as_raw_fd()) };
        if raw_fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        // SAFETY: `raw_fd` is a freshly duplicated owned descriptor.
        let owned = unsafe { OwnedFd::from_raw_fd(raw_fd) };
        Ok((
            Some(owned),
            prof_job::ProfImageHelper {
                path,
                fd: Some(raw_fd),
            },
        ))
    }
}

fn sibling_path(out: &Path, suffix: &str) -> PathBuf {
    let mut name = out.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn request_rolling_snapshot(out: &Path) -> Result<PathBuf> {
    let target = std::fs::read_link(sibling_path(out, ".control").join("manual"))?;
    let mut stream = UnixStream::connect(target)?;
    let mut reply = [0u8; 8];
    stream.read_exact(&mut reply)?;
    match u64::from_le_bytes(reply) {
        0 => Err("another snapshot is in progress".into()),
        u64::MAX => Err("snapshot failed before publication".into()),
        n => Ok(sibling_path(out, &format!(".{n}.hprof"))),
    }
}

pub(crate) fn snapshot(out: Option<&str>) -> Result<()> {
    let out = out.ok_or("prof snapshot requires the running capture's --out profile")?;
    let out_path = Path::new(out);
    let saved = request_rolling_snapshot(out_path).map_err(|error| {
        format!(
            "no snapshot of the rolling capture writing {}: {error}",
            out_path.display()
        )
    })?;
    let saved_name = saved
        .file_name()
        .ok_or("rolling snapshot path must have a file name")?;
    let saved_dir = raw_observation_dir(&saved);
    let (_helper_fd, mut command) =
        prof_image("prof snapshot", &[OsStr::new("report-capture"), saved_name])?;
    command.current_dir(saved_dir);
    let status = command.status()?;
    if !status.success() {
        return Err(format!("prof snapshot report failed with status {status}").into());
    }
    println!("{}", saved.display());
    Ok(())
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
    let mut by = "self";
    let mut group = "def_path";
    let mut event = None;
    let mut filter = None;
    let mut limit = match command {
        "prof timeline" | "prof view" => 1024,
        _ => 20,
    };
    let mut start_ns: Option<u64> = None;
    let mut end_ns: Option<u64> = None;
    let mut incident: Option<String> = None;
    let mut html: Option<OsString> = None;
    let mut depth: u32 = 5;
    let mut min_delta_pct: f64 = 1.0;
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
                    "self" => "self",
                    "inclusive" => "inclusive",
                    _ => return Err("--by requires self or inclusive".into()),
                }
            }
            ProfileQueryOption::ProfGroup(value) => {
                group = match value.as_str() {
                    "def_path" => "def_path",
                    "instance" => "instance",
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
        let input_path = Path::new(path);
        let input_name = input_path
            .file_name()
            .ok_or("prof timeline input must be a file path")?;
        let input_dir = raw_observation_dir(input_path);
        let sub = if command == "prof view" {
            "view"
        } else {
            "timeline"
        };
        let mut owned_args: Vec<OsString> = Vec::new();
        owned_args.push(OsString::from(sub));
        owned_args.push(input_name.to_os_string());
        owned_args.push(OsString::from("--limit"));
        owned_args.push(OsString::from(limit.to_string()));
        if let Some(v) = start_ns {
            owned_args.push(OsString::from("--start-ns"));
            owned_args.push(OsString::from(v.to_string()));
        }
        if let Some(v) = end_ns {
            owned_args.push(OsString::from("--end-ns"));
            owned_args.push(OsString::from(v.to_string()));
        }
        if let Some(inc) = incident {
            owned_args.push(OsString::from("--incident"));
            owned_args.push(OsString::from(inc));
        }
        let arg_refs: Vec<&OsStr> = owned_args.iter().map(OsString::as_os_str).collect();
        let (_helper_fd, mut cmd) = prof_image(command, &arg_refs)?;
        cmd.current_dir(&input_dir);
        let output = cmd.output().map_err(|error| {
            format!("failed to start the installed prof-image executable: {error}")
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr
                .trim()
                .strip_prefix("hirsel: ")
                .unwrap_or_else(|| stderr.trim());
            let detail = if msg.is_empty() {
                format!("prof-image exited with {}", output.status)
            } else {
                msg.to_owned()
            };
            return Err(detail.into());
        }
        if let Some(out) = html {
            let out_path = Path::new(&out);
            let parent = raw_observation_dir(out_path);
            let mut file = tempfile::NamedTempFile::new_in(parent)?;
            file.write_all(&output.stdout)?;
            hirsel_durable_publish::durable_publish_new(&file.into_temp_path(), out_path)?;
        } else {
            let text = String::from_utf8(output.stdout)
                .map_err(|_| "prof-image emitted invalid UTF-8 timeline JSON")?;
            print!("{text}");
        }
        return Ok(());
    }
    let subcommand = command
        .strip_prefix("prof ")
        .ok_or("unexpected profile query command")?;
    let input_path = Path::new(path);
    let input_name = input_path
        .file_name()
        .ok_or("prof query input must be a file path")?;
    let input_dir = raw_observation_dir(input_path);
    let mut staged_diff: Option<tempfile::TempDir> = None;
    let mut base_arg: OsString = input_name.to_os_string();
    let mut owned_args: Vec<OsString> = Vec::new();
    let limit_str = limit.to_string();
    owned_args.push(OsString::from("--limit"));
    owned_args.push(OsString::from(limit_str));
    match command {
        "prof summary" | "prof tail" | "prof schema" | "prof peak-mem" | "prof stages"
        | "prof units" | "prof losses" => {}
        "prof top" => {
            owned_args.push(OsString::from("--by"));
            owned_args.push(OsString::from(by));
            owned_args.push(OsString::from("--group"));
            owned_args.push(OsString::from(group));
            if let Some(ev) = event {
                owned_args.push(OsString::from("--event"));
                owned_args.push(OsString::from(ev));
            }
            if let Some(flt) = filter {
                owned_args.push(OsString::from("--filter"));
                owned_args.push(OsString::from(flt));
            }
        }
        "prof annotate" => {
            owned_args.push(OsString::from("--"));
            owned_args.push(OsString::from(operand()?));
        }
        "prof callers" | "prof callees" => {
            owned_args.push(OsString::from("--depth"));
            owned_args.push(OsString::from(depth.to_string()));
            owned_args.push(OsString::from("--"));
            owned_args.push(OsString::from(operand()?));
        }
        "prof diff" => {
            if !min_delta_pct.is_finite() || min_delta_pct < 0.0 {
                return Err("--min-delta-pct must be non-negative".into());
            }
            let head_raw = operand()?;
            let head_path = Path::new(&head_raw);
            let head_name = head_path
                .file_name()
                .ok_or("prof diff head must be a file path")?;
            let head_arg = if raw_observation_dir(head_path) == input_dir && head_name != input_name
            {
                head_name.to_os_string()
            } else {
                let scratch = tempfile::tempdir()?;
                std::fs::copy(input_path, scratch.path().join("base.hprof"))?;
                std::fs::copy(head_path, scratch.path().join("head.hprof"))?;
                base_arg = OsString::from("base.hprof");
                staged_diff = Some(scratch);
                OsString::from("head.hprof")
            };
            owned_args.push(OsString::from("--by"));
            owned_args.push(OsString::from(by));
            owned_args.push(OsString::from("--group"));
            owned_args.push(OsString::from(group));
            owned_args.push(OsString::from("--min-delta-pct"));
            owned_args.push(OsString::from(format!("{min_delta_pct:.2}")));
            owned_args.push(OsString::from("--"));
            owned_args.push(head_arg);
        }
        _ => unreachable!("profile command catalog"),
    }
    let work_dir = staged_diff
        .as_ref()
        .map_or(input_dir, tempfile::TempDir::path);
    let mut argv: Vec<&OsStr> = Vec::with_capacity(3 + owned_args.len());
    argv.push(OsStr::new("query"));
    argv.push(OsStr::new(subcommand));
    argv.push(base_arg.as_os_str());
    for arg in &owned_args {
        argv.push(arg.as_os_str());
    }
    let (_helper_fd, mut command_proc) = prof_image(command, &argv)?;
    command_proc.current_dir(work_dir);
    let output = command_proc.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        let detail = detail.strip_prefix("hirsel: ").unwrap_or(detail);
        if detail.is_empty() {
            return Err(format!(
                "{command} failed ({})",
                hirsel_launch::outcome_text(output.status)
            )
            .into());
        }
        return Err(detail.to_owned().into());
    }
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    if json {
        let mut env = hirsel_envelope::Envelope::ok(
            command,
            hirsel_envelope::ContractMode::Read,
            Some(report),
        );
        env.outcome = hirsel_envelope::Outcome::observed();
        env.normalize();
        println!("{}", serde_json::to_string(&env)?);
    } else {
        let quality = report
            .get("quality")
            .and_then(serde_json::Value::as_object)
            .ok_or("profile query output is missing quality object")?;
        let result = report
            .get("result")
            .ok_or("profile query output is missing result value")?;
        for (key, value) in quality {
            println!("{key} = {value}");
        }
        println!();
        println!("{result:#}");
    }
    Ok(())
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
    let helper_command = match format.as_deref() {
        Some("pprof") => "export-pprof",
        Some("folded") => "export-folded",
        _ => return Err("prof export requires --format pprof|folded".into()),
    };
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
        prof_image("prof export", &[OsStr::new(helper_command), input_name])?;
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
