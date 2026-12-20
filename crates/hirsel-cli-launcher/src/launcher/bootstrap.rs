use crate::launcher::spawn::layout::Catalog;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use super::ready::{Readiness, Watch};
use super::telemetry::{self, Kind, Lease, Sinks};
use super::{above_launch_slots, spawn, wait_pid};
use hirsel_rt_reactor::ready::Event;

pub(super) const OPERATOR_FD: i32 = 3;

pub(crate) const OPERATOR_ENV: &str = "HIRSEL_OPERATOR_LISTEN";

/// The operator listener the host adopts, with the device and inode of its socket file.
pub(crate) struct Operator {
    listener: UnixListener,
    bound: (u64, u64),
}

impl Operator {
    /// Call while the listener's own address still resolves: a socket bound through
    /// `/proc/self/fd` names a directory descriptor the host never receives.
    pub(crate) fn new(listener: UnixListener) -> io::Result<Self> {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        let address = listener.local_addr()?;
        let path = address.as_pathname().ok_or(io::ErrorKind::InvalidInput)?;
        let meta = std::fs::symlink_metadata(path)?;
        if !meta.file_type().is_socket() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            listener,
            bound: (meta.dev(), meta.ino()),
        })
    }
}

const LINK_SOCKET: &str = "fleet-link.sock";

use crate::launch_settings::HostPolicy;

#[derive(Clone, Copy)]
pub(super) enum CatalogMode {
    Service,
    Development,
    PackageDev,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    After(Duration),
    Stop(i32),
}

pub struct RestartBackoff {
    policy: HostPolicy,
    next_delay: Duration,
}

impl RestartBackoff {
    pub(super) fn ended(&mut self, code: Option<i32>, ran: Duration) -> Next {
        if let Some(code @ (64 | 74)) = code {
            return Next::Stop(code);
        }
        Next::After(self.delay(ran))
    }

    pub fn new(policy: HostPolicy) -> Self {
        Self {
            policy,
            next_delay: Duration::ZERO,
        }
    }

    pub fn delay(&mut self, ran: Duration) -> Duration {
        if ran >= Duration::from_secs(self.policy.healthy_reset) {
            self.next_delay = Duration::ZERO;
        }
        let delay = self.next_delay;
        self.next_delay = if delay.is_zero() {
            Duration::from_secs(self.policy.backoff_first)
        } else {
            delay
                .saturating_mul(2)
                .min(Duration::from_secs(self.policy.max))
        };
        delay
    }
}

struct Running {
    process: spawn::Spawned,
    watch: Watch,
    since: Instant,
    _telemetry: Option<Lease>,
}

pub(super) struct Bootstrap {
    program: PathBuf,
    args: Vec<OsString>,
    cwd: PathBuf,
    operator: Option<Operator>,
    uid: u32,
    mode: CatalogMode,
    sinks: Option<Sinks>,
    schedule: RestartBackoff,
    running: Option<Running>,
    due: Option<Instant>,
    stopped: Option<i32>,
}

pub(super) fn command(
    program: &std::path::Path,
    operator: Option<(u32, (u64, u64))>,
    mode: CatalogMode,
) -> Command {
    let mut command =
        crate::child_env::platform_command(program, matches!(mode, CatalogMode::PackageDev));
    if let Some((uid, (dev, ino))) = operator {
        // SAFETY: getpid has no failure.
        let parent = unsafe { libc::getpid() };
        command.env(
            OPERATOR_ENV,
            format!("{parent}:{OPERATOR_FD}:{uid}:{dev}:{ino}"),
        );
    }
    command
}

impl Bootstrap {
    pub(super) fn new(
        program: PathBuf,
        args: Vec<OsString>,
        cwd: PathBuf,
        operator: Option<Operator>,
        policy: HostPolicy,
        sinks: Option<Sinks>,
        mode: CatalogMode,
    ) -> Self {
        // SAFETY: geteuid has no failure.
        let uid = unsafe { libc::geteuid() };
        Self {
            program,
            args,
            cwd,
            operator,
            uid,
            mode,
            sinks,
            schedule: RestartBackoff::new(policy),
            running: None,
            due: Some(Instant::now()),
            stopped: None,
        }
    }

    pub(super) fn pid(&self) -> Option<libc::pid_t> {
        self.running.as_ref().map(|r| r.process.pid())
    }

    pub(super) fn stopped(&self) -> Option<i32> {
        self.stopped
    }

    pub(super) fn timeout(&self) -> Option<Duration> {
        self.due
            .map(|at| at.saturating_duration_since(Instant::now()))
    }

    fn start(&mut self, poll: &Readiness) -> io::Result<()> {
        use std::os::unix::fs::FileTypeExt;
        let own_operator = self
            .operator
            .is_none()
            .then_some(hirsel_pkg::bundled::OPERATOR_SOCKET);
        for name in [
            Some(LINK_SOCKET),
            Some(super::journal::SOCKET),
            own_operator,
        ]
        .into_iter()
        .flatten()
        {
            let path = self.cwd.join(name);
            if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_socket()) {
                std::fs::remove_file(path)?;
            }
        }
        let mut command = command(
            &self.program,
            self.operator.as_ref().map(|o| (self.uid, o.bound)),
            self.mode,
        );
        command.args(&self.args);
        let null = File::options().read(true).open("/dev/null")?;
        let mut slots = vec![
            (above_launch_slots(null.as_raw_fd())?, Catalog::Stdin),
            (above_launch_slots(libc::STDOUT_FILENO)?, Catalog::Stdout),
            (above_launch_slots(libc::STDERR_FILENO)?, Catalog::Stderr),
        ];
        if let Some(operator) = &self.operator {
            slots.push((
                above_launch_slots(operator.listener.as_raw_fd())?,
                Catalog::Operator,
            ));
        }
        let lease = telemetry::inherit(
            self.sinks.as_ref(),
            Kind::CatalogHost,
            Catalog::Telemetry,
            "",
            &mut command,
            &mut slots,
        )?;
        let process = spawn::start(&command, &self.cwd, slots, None, false)?;
        let watch = match poll.watch_exit(&process) {
            Ok(watch) => watch,
            Err(error) => {
                let _ = process.signal(libc::SIGKILL);
                let _ = wait_pid(process.pid());
                return Err(error);
            }
        };
        self.running = Some(Running {
            process,
            watch,
            since: Instant::now(),
            _telemetry: lease,
        });
        Ok(())
    }

    pub(super) fn turn(&mut self, poll: &Readiness, events: &[Event]) -> io::Result<()> {
        if let Some(running) = &self.running
            && running.watch.fired(events)
        {
            let running = self.running.take().expect("checked above");
            drop(running.watch);
            let code = wait_pid(running.process.pid())?.code();
            drop(running.process);
            match self.schedule.ended(code, running.since.elapsed()) {
                Next::After(delay) => self.due = Some(Instant::now() + delay),
                Next::Stop(code) => {
                    self.due = None;
                    self.stopped = Some(code);
                }
            }
        }
        if self.running.is_none()
            && self.stopped.is_none()
            && self.due.is_some_and(|at| at <= Instant::now())
        {
            self.due = None;
            if let Err(error) = self.start(poll) {
                eprintln!("hirsel launcher: cannot start the platform host: {error}");
                let delay = match self.schedule.ended(None, Duration::ZERO) {
                    Next::After(delay) => delay,
                    Next::Stop(_) => unreachable!("a failed spawn has no exit code"),
                };
                self.due = Some(Instant::now() + delay);
            }
        }
        Ok(())
    }
}

impl Drop for Bootstrap {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            let _ = running.process.signal(libc::SIGKILL);
            let _ = wait_pid(running.process.pid());
        }
    }
}

pub(super) use hirsel_host_tools::peer_pid;
