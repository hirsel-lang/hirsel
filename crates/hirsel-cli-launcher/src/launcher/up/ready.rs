use super::{Error, READY_POLL_INTERVAL};
use crate::host::{ProcessLiveness, inspect_process};
use std::io;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub(super) struct MainProcess {
    pid: libc::pid_t,
    starttime: Option<u64>,
    unit: &'static str,
}

impl MainProcess {
    pub(super) fn from_pid(pid: libc::pid_t, unit: &'static str) -> Result<Self, Error> {
        match inspect_process(pid)? {
            ProcessLiveness::Alive { starttime } => Ok(Self {
                pid,
                starttime,
                unit,
            }),
            ProcessLiveness::Exited(state) => Err(Self::exited(pid, unit, state)),
        }
    }

    fn exited(pid: libc::pid_t, unit: &str, state: Option<char>) -> Error {
        let detail = state.map_or_else(String::new, |state| format!(" (state {state})"));
        format!("{unit} main process (PID {pid}) exited{detail} before becoming ready; inspect journalctl -u {unit}").into()
    }

    pub(super) fn check_alive(&self) -> Result<(), Error> {
        match inspect_process(self.pid)? {
            ProcessLiveness::Alive { starttime } => {
                if let (Some(initial), Some(current)) = (self.starttime, starttime)
                    && current != initial
                {
                    return Err(format!(
                        "{} main process (PID {}) exited (PID reused) before becoming ready; inspect journalctl -u {}",
                        self.unit, self.pid, self.unit
                    ).into());
                }
                Ok(())
            }
            ProcessLiveness::Exited(state) => Err(Self::exited(self.pid, self.unit, state)),
        }
    }
}

pub(super) fn wait_for_fleet_status(
    mut child: Child,
    main_process: Option<&MainProcess>,
) -> Result<bool, Error> {
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) => (),
            Err(err) => break Err(err.into()),
        }
        if let Some(main) = main_process
            && let Err(error) = main.check_alive()
        {
            break Err(error);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break Ok(false);
        }
        std::thread::sleep(remaining.min(READY_POLL_INTERVAL));
    };
    child.kill()?;
    child.wait()?;
    result
}

pub(super) fn ready_loop(
    state: &Path,
    main_process: Option<&MainProcess>,
    poll_interval: Duration,
    mut fleet_ready: impl FnMut(&Path) -> Result<bool, Error>,
) -> Result<(), Error> {
    use crate::operator::{self, Answer, Ask};
    if let Some(main) = main_process {
        main.check_alive()?;
    }
    let enrollment = state
        .join("fleet/enrollment")
        .try_exists()?
        .then(|| super::super::joining::Enrollment::read(state))
        .transpose()?;
    loop {
        if let Some(main) = main_process {
            main.check_alive()?;
        }
        if let Ok(mut conn) = operator::connect(state) {
            conn.set_read_timeout(Some(PROBE_TIMEOUT))?;
            if let Some(enrollment) = &enrollment {
                match enrollment.apply(&mut conn) {
                    Ok(()) => return Ok(()),
                    Err(err)
                        if err.downcast_ref::<io::Error>().is_some_and(|err| {
                            matches!(
                                err.kind(),
                                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                            )
                        }) =>
                    {
                        ()
                    }
                    Err(err) => {
                        if let Some(main) = main_process {
                            main.check_alive()?;
                        }
                        return Err(err);
                    }
                }
            } else if state.join("bucket/port.json").try_exists()? {
                if conn.send(&Ask::Node).is_ok()
                    && matches!(conn.recv(), Ok(Some(Answer::Node(node)))
                        if node.enrolled == Some(1) && node.journal_ready)
                    && fleet_ready(state)?
                {
                    return Ok(());
                }
            } else if conn.send(&Ask::Identify).is_ok()
                && matches!(conn.recv(), Ok(Some(Answer::Catalog(..))))
                && fleet_ready(state)?
            {
                return Ok(());
            }
            if let Some(main) = main_process {
                main.check_alive()?;
            }
        }
        std::thread::sleep(poll_interval);
    }
}
