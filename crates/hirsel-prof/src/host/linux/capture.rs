use std::fs::File;
use std::io;
use std::path::Path;
use std::process::ExitStatus;
use std::rc::Rc;

use super::launch::SuspendedLaunchedProcess;
use super::perf::{self, Event, PerfGroup, PerfSettings};
pub(crate) use crate::capture::{
    Capture, CaptureOptions, LIVE_EXACT, Launch, MemMode, ObservationOptions, Provenance,
    SymbolSource, cmdline, finish,
};
use crate::import::Import;
use crate::observation::{ImportOptions, Observation};
use crate::profile::{CaptureMode, ProfileWriter, Result};

/// Profile a just-built executable, starting its counters at successful exec.
pub fn run(
    launch: &Launch<'_>,
    options: &CaptureOptions<'_>,
    resolve: impl FnOnce(&Path, &[u8]) -> io::Result<SymbolSource>,
) -> Result<ExitStatus> {
    let mem = launch.observation.and_then(|options| options.mem);
    if mem == Some(MemMode::Exact) {
        return Err(LIVE_EXACT.into());
    }
    perf::validate_settings(options.freq, options.stack_bytes)?;
    let path = launch.executable.canonicalize()?;
    // A development slab script runs as `HOST SCRIPT ARGS...`, as Hirsel starts
    // every slab: the host is the executable and the script's image its text.
    let (program, mut arguments) = match hirsel_mod::slab::script_host_of(&path)? {
        Some(host) => {
            let script = path
                .to_str()
                .ok_or("a slab script path that is not UTF-8")?
                .to_owned();
            (host, vec![script])
        }
        None => (path.clone(), Vec::new()),
    };
    arguments.extend_from_slice(launch.arguments);
    let slab = crate::capture::slab(&path)?.map(Rc::new);
    let mut executable = File::open(&program)?;
    let provenance = Provenance::load(&program, &mut executable, resolve)?;
    let profile = ProfileWriter::create(options.out)?;
    // Validate an explicit event list even when the runtime stream can
    // carry on without perf.
    perf::events(options.pmu.unwrap_or("cycles"))?;
    let endpoint = launch
        .observation
        .filter(|o| o.tasks)
        .map(|_| crate::flight::Endpoint::bind())
        .transpose()?;
    let mut child = SuspendedLaunchedProcess::fork(
        &program,
        &arguments,
        launch.record,
        launch.observation,
        launch.stdio,
        endpoint.as_ref().map(|e| e.path.as_path()),
    )?;
    let pid = child.pid() as u32;
    let sampling = perf::online_cpus().and_then(|cpus| open_perf(pid, &cpus, options, true));
    let (mut group, event, fallback, kernel) = match sampling {
        Ok((group, events, fallback, kernel)) => (Some(group), events[0], fallback, kernel),
        Err(error) if launch.observation.is_some() => {
            let mut tracker = PerfGroup::new();
            match tracker.open_tracking(pid as i32) {
                Ok(()) => (Some(tracker), perf::RUNTIME, error.to_string(), false),
                Err(track) => (
                    None,
                    perf::RUNTIME,
                    format!("{error}; mapping tracking: {track}"),
                    false,
                ),
            }
        }
        Err(error) => return Err(error),
    };
    let start = perf::monotonic_ns()?;
    let producer = endpoint.map(|e| e.start(pid, start, false)).transpose()?;
    child
        .resume()
        .map_err(|err| format!("exec {}: {err}", program.display()))?;
    let mut import = Import::new(
        profile.connection(),
        pid,
        launch.source_roots.clone(),
        provenance.main.clone(),
        provenance.identity,
    );
    import.slab = slab;
    import.source_remarks()?;
    let status = loop {
        if let Some(group) = &mut group {
            for record in group.collect(false)? {
                import.record(record)?;
            }
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if let Some(group) = &group {
            group.wait()?;
        } else {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let end = perf::monotonic_ns()?;
    if let Some(observer) = producer {
        observer.store(profile.connection(), false)?;
    }
    if let Some(group) = &mut group {
        for record in group.collect(true)? {
            import.record(record)?;
        }
    }
    if let Some(options) = launch.observation {
        let observations = Observation::read(options.path)?;
        observations.import_into(
            &mut import,
            ImportOptions {
                seed_mappings: group.is_none(),
                runtime_samples: true,
                memory: mem.map(|mode| (mode, true, options.memory)),
                tasks: options.tasks,
            },
        )?;
    }
    import.close(end)?;
    let samples_lost = import.samples_lost;
    drop(import);
    if let Some(group) = &group {
        group.store_buffers(profile.connection(), options.stack_bytes, samples_lost)?;
    }
    finish(
        profile,
        Capture {
            mode: CaptureMode::Run,
            cmdline: cmdline(&path, launch.arguments)?,
            start,
            end,
            samples_lost,
            freq: options.freq,
            fallback,
            kernel_capture: Some(kernel_capture(options.kernel, kernel)),
            event,
            provenance,
        },
    )?;
    Ok(status)
}

pub(super) fn open_perf(
    pid: u32,
    cpus: &[i32],
    options: &CaptureOptions<'_>,
    enable_on_exec: bool,
) -> Result<(PerfGroup, Vec<Event>, String, bool)> {
    let mut events = perf::events(options.pmu.unwrap_or("cycles"))?;
    let open = |events: &[Event]| {
        let plan = perf::Plan::sampling(
            cpus.len(),
            events.len(),
            options.freq,
            options.stack_bytes.unwrap_or(perf::STACK_BYTES),
            enable_on_exec,
        )
        .map_err(|e| (e, events[0]))?;
        let open = |kernel| {
            let mut plan = plan;
            loop {
                let mut group = PerfGroup::new();
                group.plan = Some(plan);
                match open_rings(
                    &mut group,
                    pid,
                    cpus,
                    events,
                    options,
                    kernel,
                    enable_on_exec,
                ) {
                    Ok(()) => return Ok(group),
                    Err((ref err, _)) if plan.reduce(err) => continue,
                    Err(err) => return Err(err),
                }
            }
        };
        match open(options.kernel) {
            Ok(group) => Ok((group, String::new(), options.kernel)),
            Err((err, event))
                if options.kernel
                    && matches!(err.raw_os_error(), Some(libc::EACCES | libc::EPERM)) =>
            {
                let reason = format!(
                    "kernel samples unavailable ({})",
                    perf::open_error(err, event)
                );
                open(false).map(|group| (group, reason, false))
            }
            Err(err) => Err(err),
        }
    };
    match open(&events) {
        Ok((group, reason, kernel)) => Ok((group, events, reason, kernel)),
        Err((first, event))
            if options.pmu.is_none()
                && matches!(
                    first.raw_os_error(),
                    Some(libc::ENODEV | libc::ENOENT | libc::EOPNOTSUPP)
                ) =>
        {
            let reason = format!("{} unavailable: {first}", event.name);
            events[0] = perf::CPU_CLOCK;
            let (group, kernel_reason, kernel) = open(&events).map_err(|(err, event)| {
                format!("{reason}; fallback {}", perf::open_error(err, event))
            })?;
            let reason = if kernel_reason.is_empty() {
                reason
            } else {
                format!("{reason}. {kernel_reason}")
            };
            Ok((group, events, reason, kernel))
        }
        Err((err, event)) => Err(perf::open_error(err, event).into()),
    }
}

pub(super) fn kernel_capture(requested: bool, enabled: bool) -> &'static str {
    match (requested, enabled) {
        (_, true) => "enabled",
        (true, false) => "unavailable",
        (false, false) => "user_only",
    }
}

pub(super) fn open_rings(
    group: &mut PerfGroup,
    tid: u32,
    cpus: &[i32],
    events: &[Event],
    options: &CaptureOptions<'_>,
    kernel: bool,
    enable_on_exec: bool,
) -> std::result::Result<(), (io::Error, Event)> {
    for &cpu in cpus {
        for (index, &event) in events.iter().enumerate() {
            group
                .open(
                    tid as i32,
                    cpu,
                    event,
                    PerfSettings {
                        freq: options.freq,
                        stack_bytes: options.stack_bytes.unwrap_or(perf::STACK_BYTES),
                        kernel,
                        sideband: enable_on_exec && index == 0,
                        enable_on_exec,
                    },
                )
                .map_err(|err| (err, event))?;
        }
    }
    Ok(())
}
