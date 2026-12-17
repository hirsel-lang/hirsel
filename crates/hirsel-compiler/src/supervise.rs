//! Own the worker and its pipes until the reply is complete or its budget ends.
use crate::{Limit, Refusal, admission::Seat, unavailable};
use std::io::{self, BufWriter, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) struct Input<'a> {
    buffer: BufWriter<&'a mut dyn Write>,
    control: InputControl<'a>,
}

impl Write for Input<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.write(bytes)
    }

    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.buffer.write_all(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.buffer.flush()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct InputControl<'a> {
    worker_stdin: RawFd,
    deadline: Instant,
    abort: &'a AtomicBool,
}

impl<'a> Input<'a> {
    pub(crate) fn control(&self) -> InputControl<'a> {
        self.control
    }
}

impl InputControl<'_> {
    /// Only the input producer uses this control, while its stdin is open.
    /// A closed worker pipe interrupts a source that has no data ready.
    pub(crate) fn wait(&self, source: RawFd, events: libc::c_short) -> io::Result<()> {
        let mut fds = [
            libc::pollfd {
                fd: self.worker_stdin,
                events: 0,
                revents: 0,
            },
            libc::pollfd {
                fd: source,
                events,
                revents: 0,
            },
        ];
        loop {
            if self.abort.load(Ordering::Acquire) || Instant::now() >= self.deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            poll(&mut fds, self.deadline);
            if fds[0].revents != 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if fds[1].revents != 0 {
                return Ok(());
            }
        }
    }
}

pub(crate) struct Reply {
    pub(crate) status: ExitStatus,
    pub(crate) bytes: Vec<u8>,
    pub(crate) diagnostics: Vec<u8>,
}

// The reaper owns a worker whose termination might outlast the deadline.
// It also reports resource stops, so a blocked log cannot hold admission.
enum Reap {
    Unfinished(Child, Seat, Option<(Limit, Duration)>),
    Limited(Limit, Duration, Duration),
}

pub(crate) struct Usage {
    cpu: Duration,
    elapsed: Duration,
    reap: mpsc::Sender<Reap>,
}

impl Usage {
    pub(crate) fn limited(self, limit: Limit) -> Refusal {
        let _ = self.reap.send(Reap::Limited(limit, self.elapsed, self.cpu));
        Refusal::Limit(limit)
    }
}

struct Process {
    child: Option<Child>,
    reap: mpsc::Sender<Reap>,
    stop: Option<(Limit, Duration)>,
    seat: Seat,
}

impl Process {
    fn try_wait(&mut self) -> io::Result<Option<(ExitStatus, Duration)>> {
        let result = collect(self.child.as_ref().unwrap(), libc::WNOHANG);
        if matches!(&result, Ok(Some(_)))
            || matches!(&result, Err(error) if error.raw_os_error() == Some(libc::ECHILD))
        {
            self.child = None;
        }
        result
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let Some(child) = &mut self.child else { return };
        // SAFETY: this is our unreaped child and it leads its own process group.
        unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
        let _ = child.kill();
        if self.stop.is_none() {
            let _ = self.try_wait();
        }
        if let Some(child) = self.child.take() {
            let _ = self
                .reap
                .send(Reap::Unfinished(child, self.seat.clone(), self.stop));
        }
    }
}

// Use the individual worker's usage, even with concurrent checks or a
// leader that exited before its descendants closed the last pipe.
fn collect(child: &Child, flags: i32) -> io::Result<Option<(ExitStatus, Duration)>> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    let mut status = 0;
    loop {
        // SAFETY: we alone own this unreaped child. wait4 initializes
        // status and usage when it returns the requested pid.
        let result = unsafe {
            libc::wait4(
                child.id() as libc::pid_t,
                &mut status,
                flags,
                usage.as_mut_ptr(),
            )
        };
        if result == 0 {
            return Ok(None);
        }
        if result > 0 {
            // SAFETY: wait4 returned the requested child.
            let usage = unsafe { usage.assume_init() };
            let time = |value: libc::timeval| {
                Duration::from_secs(value.tv_sec as u64)
                    + Duration::from_micros(value.tv_usec as u64)
            };
            return Ok(Some((
                ExitStatus::from_raw(status),
                time(usage.ru_utime) + time(usage.ru_stime),
            )));
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn report(job: Reap, stage: &str, caps: crate::Caps) {
    let (limit, elapsed, cpu) = match job {
        Reap::Limited(limit, elapsed, cpu) => (limit, elapsed, Some(cpu)),
        Reap::Unfinished(mut child, seat, stop) => {
            let cpu = match collect(&child, 0) {
                Ok(Some((_, cpu))) => Some(cpu),
                _ => {
                    let _ = child.wait();
                    None
                }
            };
            drop(seat);
            let Some((limit, elapsed)) = stop else { return };
            (limit, elapsed, cpu)
        }
    };
    let _ = writeln!(
        io::stderr(),
        "{}",
        diagnostic(stage, limit, caps, cpu, elapsed)
    );
}

fn diagnostic(
    stage: &str,
    limit: Limit,
    caps: crate::Caps,
    cpu: Option<Duration>,
    elapsed: Duration,
) -> String {
    let cpu = cpu.map_or_else(|| "unavailable".into(), |t| t.as_millis().to_string());
    let prefix = match stage {
        "workspace" | "check-app" | "check-library" | "read-source" => "host.registry.check.",
        _ => "",
    };
    format!(
        "compiler worker stage={stage} limit={limit:?} cpu_ms={cpu} elapsed_ms={} {prefix}cpu_seconds={} {prefix}wall_ms={} {prefix}memory_bytes={}",
        elapsed.as_millis(),
        caps.cpu_seconds,
        caps.wall_ms,
        caps.memory_bytes
    )
}

#[test]
fn workspace_limit_diagnostic_distinguishes_cpu_and_elapsed_time() {
    let caps = crate::Caps {
        cpu_seconds: 3,
        wall_ms: 800,
        memory_bytes: 4096,
        input_bytes: 256,
        output_bytes: 256,
        diagnostics_bytes: 256,
    };
    let message = diagnostic(
        "workspace",
        Limit::Wall,
        caps,
        Some(Duration::from_millis(27)),
        Duration::from_millis(801),
    );
    assert_eq!(
        message,
        "compiler worker stage=workspace limit=Wall cpu_ms=27 elapsed_ms=801 host.registry.check.cpu_seconds=3 host.registry.check.wall_ms=800 host.registry.check.memory_bytes=4096"
    );
}

const POLL: Duration = Duration::from_millis(1);

fn poll(fds: &mut [libc::pollfd], deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let timeout = remaining.min(POLL).as_millis() as libc::c_int;
    // SAFETY: the slice owns the initialized pollfd array for the call.
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
}

fn nonblocking<T: AsRawFd>(pipe: T) -> io::Result<T> {
    let fd = pipe.as_raw_fd();
    // SAFETY: the pipe keeps fd open throughout both calls.
    let result = unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags == -1 {
            flags
        } else {
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK)
        }
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(pipe)
}

struct Writer<'a, T> {
    pipe: T,
    deadline: Instant,
    abort: &'a AtomicBool,
}

impl<T: Write + AsRawFd> Write for Writer<'_, T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut fd = libc::pollfd {
            fd: self.pipe.as_raw_fd(),
            events: libc::POLLOUT,
            revents: 0,
        };
        loop {
            if self.abort.load(Ordering::Acquire) || Instant::now() >= self.deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            match self.pipe.write(bytes) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    poll(std::slice::from_mut(&mut fd), self.deadline);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                result => return result,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.pipe.flush()
    }
}

/// Consume stdout incrementally under the caller's independent bounds.
/// Completion runs only after EOF, child status and resource accounting.
pub(crate) trait Capture {
    fn append(&mut self, out: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Refusal>;
    fn complete(&mut self, _reply: &Reply) -> Result<(), Refusal> {
        Ok(())
    }
}

pub(crate) struct Bounded(pub usize);

impl Capture for Bounded {
    fn append(&mut self, out: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Refusal> {
        if chunk.len() > self.0 - out.len() {
            return Err(Refusal::Limit(Limit::Output));
        }
        out.extend_from_slice(chunk);
        Ok(())
    }
}

struct Output<T> {
    pipe: Option<T>,
    bytes: Vec<u8>,
}

impl<T: Read + AsRawFd> Output<T> {
    fn new(pipe: Option<T>) -> io::Result<Self> {
        Ok(Self {
            pipe: pipe.map(nonblocking).transpose()?,
            bytes: Vec::new(),
        })
    }

    fn read(
        &mut self,
        append: impl FnOnce(&mut Vec<u8>, &[u8]) -> Result<(), Refusal>,
    ) -> Result<bool, Refusal> {
        let Some(pipe) = &mut self.pipe else {
            return Ok(false);
        };
        let mut chunk = [0; 8192];
        match pipe.read(&mut chunk) {
            Ok(0) => {
                self.pipe = None;
                Ok(true)
            }
            Ok(count) => {
                append(&mut self.bytes, &chunk[..count])?;
                Ok(true)
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(unavailable(error)),
        }
    }

    fn pollfd(&self) -> libc::pollfd {
        libc::pollfd {
            fd: self.pipe.as_ref().map_or(-1, AsRawFd::as_raw_fd),
            events: libc::POLLIN,
            revents: 0,
        }
    }
}

pub(crate) fn run(
    command: &mut Command,
    seat: &Seat,
    stage: &'static str,
    caps: crate::Caps,
    capture: &mut dyn Capture,
    diagnostics_limit: usize,
    cancelled: &AtomicBool,
    write: impl FnOnce(&mut Input<'_>) -> io::Result<()> + Send,
) -> Result<(Reply, Usage), Refusal> {
    let (reap, pending) = mpsc::channel();
    // Set up reap custody before spawning, so thread creation failure cannot
    // leave a child without an owner.
    thread::Builder::new()
        .spawn(move || {
            if let Ok(job) = pending.recv() {
                report(job, stage, caps);
            }
        })
        .map_err(unavailable)?;
    let start = Instant::now();
    let deadline = start + Duration::from_millis(caps.wall_ms);
    let mut process = Process {
        child: Some(command.spawn().map_err(unavailable)?),
        reap: reap.clone(),
        stop: None,
        seat: seat.clone(),
    };
    let child = process.child.as_mut().unwrap();
    let stdin = child
        .stdin
        .take()
        .map(nonblocking)
        .transpose()
        .map_err(unavailable)?;
    let mut output = Output::new(child.stdout.take()).map_err(unavailable)?;
    let mut diagnostics = Output::new(child.stderr.take()).map_err(unavailable)?;
    let abort = AtomicBool::new(false);
    let (status, cpu) = thread::scope(|scope| -> Result<_, Refusal> {
        let abort = &abort;
        let writer = stdin
            .map(|pipe| {
                thread::Builder::new().spawn_scoped(scope, move || {
                    let mut pipe = Writer {
                        pipe,
                        deadline,
                        abort,
                    };
                    let control = InputControl {
                        worker_stdin: pipe.pipe.as_raw_fd(),
                        deadline,
                        abort,
                    };
                    let mut input = Input {
                        buffer: BufWriter::with_capacity(64 << 10, &mut pipe as &mut dyn Write),
                        control,
                    };
                    let result = write(&mut input).and_then(|()| input.flush());
                    // Dropping BufWriter would retry sending pending bytes after
                    // an input error, even if those bytes failed verification.
                    let _ = input.buffer.into_parts();
                    result
                })
            })
            .transpose()
            .map_err(unavailable)?;
        let result = (|| {
            loop {
                if Instant::now() >= deadline {
                    return Err(Refusal::Limit(Limit::Wall));
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err(unavailable("cancelled"));
                }
                let output_progress = output.read(|out, chunk| capture.append(out, chunk))?;
                let diagnostics_progress = diagnostics.read(|out, chunk| {
                    // Drain diagnostics even after their retained prefix fills.
                    let room = diagnostics_limit - out.len();
                    out.extend_from_slice(&chunk[..chunk.len().min(room)]);
                    Ok(())
                })?;
                // Keep the leader unreaped while a descendant might still
                // hold a pipe open. The leader pins the process group ID.
                if output.pipe.is_none()
                    && diagnostics.pipe.is_none()
                    && writer.as_ref().is_none_or(|writer| writer.is_finished())
                    && let Some(status) = process.try_wait().map_err(unavailable)?
                {
                    return Ok(status);
                }
                if !output_progress && !diagnostics_progress {
                    poll(&mut [output.pollfd(), diagnostics.pollfd()], deadline);
                }
            }
        })();
        abort.store(true, Ordering::Release);
        if let Err(Refusal::Limit(limit)) = &result {
            process.stop = Some((*limit, start.elapsed()));
        }
        let (status, cpu) = result?;
        if let Some(writer) = writer {
            let written = writer
                .join()
                .map_err(|_| Refusal::Internal("worker input producer panicked".into()))?;
            // A worker can refuse before it has consumed its input. Preserve
            // its status in that case, even if closing stdin broke the pipe.
            if status.success() {
                written.map_err(|error| unavailable(format!("worker input: {error}")))?;
            }
        }
        Ok((status, cpu))
    })?;
    Ok((
        Reply {
            status,
            bytes: output.bytes,
            diagnostics: diagnostics.bytes,
        },
        Usage {
            cpu,
            elapsed: start.elapsed(),
            reap,
        },
    ))
}
