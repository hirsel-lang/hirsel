//! The macOS capture provider. No counter reaches another process without
//! `task_for_pid`, which an ad-hoc signed `hirsel` is not granted, so `run`
//! asks the Hirsel runtime to sample its own threads: it walks each running
//! thread's frame-pointer chain and writes the stacks into its observation
//! stream with the mappings of its images. The `prof-image` builder
//! symbolizes them against the same image the way Linux perf samples are, so
//! the profile, queries and exports are the shared ones.
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::{Command, ExitStatus};

use crate::Result;
use crate::capture::{
    Capture, CaptureOptions, Launch, MemMode, ObservationImport, ObservationOptions, Stage,
    SymbolSource, cmdline,
};
use crate::prof_image::ProfImageExec;
use crate::record::{CPU_CLOCK, Identity, Mapping};

pub(crate) const TARGET: &str = "aarch64-apple-darwin";
/// The runtime's monotonic clock on Darwin, which stamps its samples.
pub(crate) const CLOCK: &str = "CLOCK_UPTIME_RAW";
const FREQUENCIES: std::ops::RangeInclusive<u64> = 1..=1_000_000;

/// Profile a just-built Hirsel executable: its runtime samples its own
/// threads at `host.prof.cpu_hz` on the CPU clock.
pub fn run(
    launch: &Launch<'_>,
    options: &CaptureOptions<'_>,
    prof_image: &ProfImageExec,
    resolve: impl FnOnce(&Path, &[u8]) -> io::Result<SymbolSource>,
) -> Result<ExitStatus> {
    if options.kernel {
        return Err("--kernel is available only on Linux".into());
    }
    if let Some(mode) = launch.observation.and_then(|options| options.mem) {
        return Err(match mode {
            MemMode::Exact => crate::capture::LIVE_EXACT.into(),
            MemMode::Sampled => {
                "hirsel prof run --mem is not available on macOS; record a tape and use 'hirsel prof replay --mem=exact'".into()
            }
        });
    }
    if let Some(pmu) = options.pmu.filter(|pmu| pmu.trim() != CPU_CLOCK.name) {
        return Err(format!(
            "--pmu {pmu}: macOS has no hardware counter for another process; it samples cpu-clock only"
        )
        .into());
    }
    if options.stack_bytes.is_some() {
        return Err("host.prof.stack_bytes is not available on macOS: the runtime walks frame pointers and copies no stack".into());
    }
    if !FREQUENCIES.contains(&options.freq) {
        return Err("host.prof.cpu_hz must be between 1 and 1000000 on macOS".into());
    }
    let path = launch.executable.canonicalize()?;
    let mut executable = File::open(&path)?;
    // The runtime writes its samples into the observation stream, so a run
    // that asked for no task observations still needs one.
    let scratch = match launch.observation {
        Some(_) => None,
        None => {
            let directory = options
                .out
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            Some(tempfile::NamedTempFile::new_in(directory)?)
        }
    };
    let observation = launch.observation.unwrap_or_else(|| ObservationOptions {
        path: scratch.as_ref().unwrap().path(),
        tasks: false,
        mem: None,
        memory: Default::default(),
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "the profiled program runs in the caller's own session, less the observation names"
    )]
    let mut command = std::process::Command::new(&path);
    command.args(launch.arguments);
    for key in ObservationOptions::KEYS {
        command.env_remove(key);
    }
    if let Some(record) = launch.record {
        command.env("HIRSEL_RECORD", record);
    }
    command.envs(observation.environment(false)?);
    command.env(ObservationOptions::KEYS[3], options.freq.to_string());
    let endpoint = observation
        .tasks
        .then(crate::flight::Endpoint::bind)
        .transpose()?;
    if let Some(e) = &endpoint {
        command.env("HIRSEL_PROFILE_EVENTS", &e.path);
    }
    let start = monotonic_ns()?;
    let cpu = crate::capture::process_cpu_ns()?;
    launch.redirect(&mut command)?;
    let mut child = command.spawn()?;
    let pid = child.id();
    let producer = endpoint.map(|e| e.start(pid, start, false)).transpose()?;
    let staged = Stage::new(
        prof_image,
        options.out,
        pid,
        &path,
        &mut executable,
        resolve,
    );
    let status = child.wait()?;
    let end = monotonic_ns()?;
    let mut stage = staged?;
    let flight = producer
        .map(|observer| observer.snapshot(false))
        .transpose()?;
    let profiler_cpu_ns = crate::capture::process_cpu_ns()?.saturating_sub(cpu);
    stage.events(&[CPU_CLOCK]);
    // The runtime's CPU samples carry its own losses as gaps, which the
    // builder counts as the profile's lost samples.
    stage
        .observations(
            observation,
            ObservationImport {
                seed_mappings: true,
                runtime_samples: true,
                live: false,
            },
        )
        .map_err(|error| {
            format!(
                "{}: no runtime samples ({error}); profile a Hirsel program built with the profiling runtime",
                path.display()
            )
        })?;
    stage.build(
        launch.source_roots,
        Capture {
            mode: "run",
            cmdline: cmdline(&path, launch.arguments)?,
            start,
            end,
            freq: options.freq,
            fallback: String::new(),
            kernel_capture: None,
            events: vec![CPU_CLOCK],
            flight,
            perf_buffers: None,
            profiler_cpu_ns,
        },
    )?;
    Ok(status)
}

/// Refused: sampling a process this one did not launch needs
/// `task_for_pid`, which an ad-hoc signed `hirsel` is not granted.
pub fn attach(
    _pid: u32,
    _duration: Option<std::time::Duration>,
    _options: &CaptureOptions<'_>,
    _sources: &crate::SourceRoots,
    _prof_image: &ProfImageExec,
    _resolve: impl FnOnce(&Path, &[u8]) -> io::Result<SymbolSource>,
) -> Result<()> {
    Err("hirsel prof attach is not available on macOS: sampling another process needs task_for_pid, which an ad-hoc signed hirsel is not granted; use 'hirsel prof run'".into())
}

pub(crate) fn monotonic_ns() -> io::Result<u64> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid writable timespec for a host clock.
    if unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut now) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64)
}

pub(crate) fn kernel_address(_pc: u64) -> bool {
    false
}

/// macOS publishes no kernel symbols to a user process, and its samples
/// hold no kernel PCs.
pub(crate) fn kallsyms() -> Option<Vec<u8>> {
    None
}

/// The file a mapping names, refused when it is no longer the mapped image.
pub(crate) fn mapped_debug(_pid: u32, _path: &Path, _image: &[u8]) -> Option<SymbolSource> {
    None
}

pub(crate) fn mapped_file(_pid: u32, mapping: &Mapping) -> Result<File> {
    if !mapping.path.is_absolute() {
        return Err("mapping has no file".into());
    }
    let file = File::open(&mapping.path)?;
    if let Some(expected) = Identity::mapping(mapping)
        && Identity::read(&file)? != expected
    {
        return Err("mapped image identity changed".into());
    }
    Ok(file)
}

pub(crate) fn vdso(_pid: u32, _mapping: &Mapping) -> Result<Vec<u8>> {
    Err("macOS has no vDSO".into())
}

#[expect(
    clippy::disallowed_methods,
    reason = "spawns the inventory-verified prof-image helper with Stdio::null()"
)]
pub(crate) fn helper_command(path: &OsStr, _fd: Option<&OwnedFd>) -> Command {
    Command::new(path)
}
