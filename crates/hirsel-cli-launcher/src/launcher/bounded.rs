use super::super::session::{Failure, PublishChild, PublishLimit, PublishLimits};
use hirsel_rt_kernel::Joined;
use std::io::{self, Read};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(in crate::launcher) struct BoundedOutput {
    pub(in crate::launcher) status: ExitStatus,
    pub(super) peak_rss: u64,
    pub(in crate::launcher) stdout: Vec<u8>,
    pub(in crate::launcher) stderr: Vec<u8>,
}

pub(super) fn validate(limits: PublishLimits) -> Result<PublishLimits, Failure> {
    if limits.cpu_seconds == 0 {
        return Err(Failure::Invalid(
            "publish cpu_seconds limit must be positive".into(),
        ));
    }
    if limits.memory_bytes == 0 {
        return Err(Failure::Invalid(
            "publish memory_bytes limit must be positive".into(),
        ));
    }
    if limits.wall_ms == 0 {
        return Err(Failure::Invalid(
            "publish wall_ms limit must be positive".into(),
        ));
    }
    Ok(limits)
}

pub(super) fn omission(cap: usize) -> &'static str {
    if cap >= "[omitted]".len() {
        "[omitted]"
    } else {
        "~"
    }
}

pub(super) fn truncate_diagnostic(text: &mut String, cap: usize) {
    if text.len() > cap {
        let marker = omission(cap);
        text.truncate(text.floor_char_boundary(cap.saturating_sub(marker.len())));
        text.push_str(marker);
    }
}

fn spawn_pipe_reader(
    pipe: Option<Box<dyn Read + Send>>,
    cap: usize,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        if let Some(mut pipe) = pipe {
            let mut chunk = [0; 8192];
            let mut cut = false;
            while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                let room = cap.saturating_sub(kept.len());
                kept.extend_from_slice(&chunk[..n.min(room)]);
                cut |= n > room;
            }
            if cut {
                let marker = omission(cap).as_bytes();
                kept.truncate(cap.saturating_sub(marker.len()));
                kept.extend_from_slice(marker);
            }
        }
        kept
    })
}

fn reap_with_rusage(pid: libc::pid_t) -> io::Result<(ExitStatus, libc::rusage)> {
    let mut raw_status: libc::c_int = 0;
    // SAFETY: an all-zero rusage is valid output storage for wait4.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: `pid` is our own unreaped child.
        let got = unsafe { libc::wait4(pid, &mut raw_status, 0, &mut usage) };
        if got == pid {
            return Ok((ExitStatus::from_raw(raw_status), usage));
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn peak_rss(usage: &libc::rusage) -> u64 {
    let n = u64::try_from(usage.ru_maxrss).unwrap_or_default();
    match hirsel_core_driver::host::HOST_TARGET.os() {
        hirsel_core_layout::Os::Linux => n.saturating_mul(1024),
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => n,
    }
}

// The public BuildMemory reply carries only the configured limit. Log
// launcher measurements here, before projection, without the source label,
// law name or child stderr carried in the admission diagnostic.
pub(super) fn memory_refusal(
    child: PublishChild,
    allowed: u64,
    peak: u64,
    detail: String,
) -> Failure {
    eprintln!(
        "hirsel launcher: publication refused (BuildMemory, phase {child:?}, child peak RSS {peak} bytes, allowed {allowed} bytes by host.places.publish.memory_bytes)"
    );
    Failure::Limited(child, PublishLimit::Memory(allowed), detail)
}

fn rusage_cpu(usage: &libc::rusage) -> Duration {
    let timeval = |tv: libc::timeval| {
        let secs = u64::try_from(tv.tv_sec).unwrap_or(0);
        let micros = u64::try_from(tv.tv_usec).unwrap_or(0);
        Duration::from_secs(secs) + Duration::from_micros(micros)
    };
    timeval(usage.ru_utime) + timeval(usage.ru_stime)
}

fn drain_process_group(pgid: libc::pid_t) {
    let until = Instant::now() + Duration::from_millis(200);
    loop {
        // SAFETY: signal 0 only checks whether any member of `pgid` remains alive after
        // the pre-reap `SIGKILL` to `-pgid`.
        if unsafe { libc::kill(-pgid, 0) } != 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ESRCH) {
                return;
            }
        }
        if Instant::now() >= until {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn format_limit_detail(
    label: &str,
    child: PublishChild,
    reason: &str,
    stderr: &[u8],
    cap: usize,
) -> String {
    let stderr = String::from_utf8_lossy(stderr);
    let stderr = stderr.trim();
    let mut text = if stderr.is_empty() {
        format!("{label} ({}): {reason}", child.label())
    } else {
        format!("{label} ({}): {reason}: {stderr}", child.label())
    };
    truncate_diagnostic(&mut text, cap);
    text
}

#[expect(clippy::too_many_arguments, reason = "bounded child specification")]
pub(in crate::launcher) fn run(
    command: &mut Command,
    input: Option<std::fs::File>,
    child_kind: PublishChild,
    limits: PublishLimits,
    cancel: &AtomicBool,
    admission_deadline: Instant,
    stdout_cap: Option<usize>,
    stderr_cap: usize,
    label: &str,
) -> Option<Result<BoundedOutput, Failure>> {
    let limits = match validate(limits) {
        Ok(limits) => limits,
        Err(why) => return Some(Err(why)),
    };
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let now = Instant::now();
    let wall_deadline = now
        .checked_add(Duration::from_millis(limits.wall_ms))
        .unwrap_or(admission_deadline);
    let effective_deadline = wall_deadline.min(admission_deadline);
    let wall_detail = |elapsed: Duration| {
        let allowed = effective_deadline.saturating_duration_since(now);
        let source = if admission_deadline < wall_deadline {
            "host.operator.admission_ms remaining"
        } else {
            "host.places.publish.wall_ms"
        };
        format!(
            "{source}: elapsed {} ms, allowed {} ms (host.places.publish.wall_ms={} ms)",
            elapsed.as_millis(),
            allowed.as_millis(),
            limits.wall_ms
        )
    };
    if now >= effective_deadline {
        return Some(Err(Failure::Limited(
            child_kind,
            PublishLimit::Wall(limits.wall_ms),
            format_limit_detail(
                label,
                child_kind,
                &wall_detail(now.elapsed()),
                &[],
                stderr_cap,
            ),
        )));
    }
    // Compiler workers share the publisher's memory allowance. Use the
    // native emitter's 512 MiB per worker and respect narrower job caps.
    if matches!(child_kind, PublishChild::Build | PublishChild::Gate) {
        // Keep compilation in the process we limit and reap. A resident
        // retains incremental state while decoding prepared libraries and
        // its resource usage is invisible to the client's wait4 result.
        command.env("HIRSEL_NO_RESIDENT", "1");
        let workers = (limits.memory_bytes / (512 << 20)).max(1);
        let requested = command
            .get_envs()
            .find(|(name, _)| *name == "HIRSEL_JOBS")
            .and_then(|(_, value)| value);
        if requested.is_none_or(|value| {
            value
                .to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .is_some_and(|n| n > workers)
        }) {
            command.env("HIRSEL_JOBS", workers.to_string());
        }
    }
    command
        .env("HIRSEL_MEMORY_LIMIT", limits.memory_bytes.to_string())
        .process_group(0)
        .stdin(input.map_or_else(Stdio::null, Stdio::from))
        .stderr(Stdio::piped());
    if stdout_cap.is_some() {
        command.stdout(Stdio::piped());
    }
    let cpu = limits.cpu_seconds;
    // SAFETY: `confine_publish_child` invokes only async-signal-safe syscalls.
    unsafe {
        command.pre_exec(move || crate::host::spawn::confine_publish_child(cpu));
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Some(Err(Failure::Invalid(format!("{label}: {error}")))),
    };
    let stdout_reader = stdout_cap.map(|cap| {
        spawn_pipe_reader(
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
            cap,
        )
    });
    let stderr_reader = spawn_pipe_reader(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        stderr_cap,
    );
    let pid = child.id() as libc::pid_t;
    let mut late = false;
    let mut wait_error = None;
    while !cancel.load(Ordering::Relaxed) {
        if Instant::now() >= effective_deadline {
            late = true;
            break;
        }
        match crate::host::spawn::child_exited(pid) {
            Ok(true) => break,
            Ok(false) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                wait_error = Some(error);
                break;
            }
        }
    }
    // Kill the whole process group while the leader is unreaped so its PGID cannot be reused.
    // SAFETY: `process_group(0)` put the unreaped leader at the head of its own process group.
    unsafe { libc::kill(-pid, libc::SIGKILL) };
    let reaped = reap_with_rusage(pid);
    drop(child);
    let stdout = stdout_reader.map_or_else(Vec::new, Joined::joined);
    let stderr = stderr_reader.joined();
    drain_process_group(pid);

    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    if late {
        return Some(Err(Failure::Limited(
            child_kind,
            PublishLimit::Wall(limits.wall_ms),
            format_limit_detail(
                label,
                child_kind,
                &wall_detail(now.elapsed()),
                &stderr,
                stderr_cap,
            ),
        )));
    }
    if let Some(error) = wait_error {
        return Some(Err(Failure::Invalid(format!("{label}: {error}"))));
    }
    let (status, usage) = match reaped {
        Ok(pair) => pair,
        Err(error) => return Some(Err(Failure::Invalid(format!("{label}: {error}")))),
    };
    let cpu_used = rusage_cpu(&usage);
    if status.signal() == Some(libc::SIGXCPU)
        || (status.signal() == Some(libc::SIGKILL)
            && cpu_used >= Duration::from_secs(limits.cpu_seconds))
    {
        return Some(Err(Failure::Limited(
            child_kind,
            PublishLimit::Cpu(limits.cpu_seconds),
            format_limit_detail(
                label,
                child_kind,
                &format!(
                    "host.places.publish.cpu_seconds: used {:.6} s, allowed {} s",
                    cpu_used.as_secs_f64(),
                    limits.cpu_seconds
                ),
                &stderr,
                stderr_cap,
            ),
        )));
    }
    let peak_rss = peak_rss(&usage);
    // A one-shot compiler can also stop in the sealed Hirsel frontend
    // before the Rust allocator guard fires. Match the complete runtime
    // stop only on build/check, which never execute submitted tests.
    let compiler_stop = matches!(child_kind, PublishChild::Build | PublishChild::Gate)
        && command
            .get_args()
            .next()
            .is_some_and(|verb| verb == "build" || verb == "check")
        && status.code() == Some(102)
        && stderr == b"run stop: HostMemory\n";
    if status.code() == Some(hirsel_guard::EXIT_STATUS) || compiler_stop {
        let limit_source = if compiler_stop {
            "reached (HIRSEL_MEMORY_LIMIT)"
        } else {
            "(HIRSEL_MEMORY_LIMIT)"
        };
        return Some(Err(memory_refusal(
            child_kind,
            limits.memory_bytes,
            peak_rss,
            format_limit_detail(
                label,
                child_kind,
                &format!(
                    "host.places.publish.memory_bytes: guard exhausted, peak RSS {} bytes, allowed {} bytes {limit_source}",
                    peak_rss, limits.memory_bytes
                ),
                &stderr,
                stderr_cap,
            ),
        )));
    }
    Some(Ok(BoundedOutput {
        peak_rss,
        status,
        stdout,
        stderr,
    }))
}
