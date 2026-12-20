use super::group_dir::GroupDirs;
use super::session::{Launch, Mode, Status};
use super::{above_launch_slots, cgroup, wait_pid, wait_pid_until};
use hirsel_core_ids::launch::SupervisionEvidence;
use std::collections::BTreeMap;
use std::ffi::{CString, OsStr};
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus};

use crate::host::spawn as platform;
pub(super) use crate::host::spawn::{ExecPoll, PendingSpawn, Spawned, StartOutcome};

pub mod layout;
use layout::{Application, Destination, FdTable};

/// The environment a child inherits from the launcher: runtime settings and
/// the temporary directory, nothing else.
const INHERITED: [&str; 3] = ["HIRSEL_NETWORK_SETTINGS", "HIRSEL_UNTIED", "TMPDIR"];

pub(crate) fn command(program: impl AsRef<OsStr>) -> Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one constructor of a child's command, which clears the environment next"
    )]
    let mut command = Command::new(program);
    command.env_clear();
    for (name, value) in std::env::vars_os() {
        if INHERITED.iter().any(|listed| name == *listed) {
            command.env(name, value);
        }
    }
    command
}

pub(super) fn launch_arguments(
    command: &mut Command,
    boundary: impl AsRef<OsStr>,
    arguments: &[String],
) {
    let prefix = arguments
        .iter()
        .take_while(|word| {
            matches!(
                word.split_once('=').map(|(key, _)| key),
                Some(
                    "--hirsel-set"
                        | "--hirsel-compiler-settings"
                        | "--hirsel-compiler-set"
                        | "--hirsel-exec"
                )
            )
        })
        .count();
    let (host, program) = arguments.split_at(prefix);
    command.args(host).arg(boundary).args(program);
}

pub(crate) struct Prepared {
    pub program: CString,
    pub layout: FdTable,
    pub argv: Vec<CString>,
    pub env: Vec<CString>,
}

fn cstring(word: &OsStr) -> io::Result<CString> {
    CString::new(word.as_encoded_bytes()).map_err(|_| io::ErrorKind::InvalidInput.into())
}

fn prepare(command: &Command, layout: FdTable) -> io::Result<Prepared> {
    let path = std::path::absolute(command.get_program())?;
    let program = cstring(path.as_os_str())?;
    let argv: Vec<_> = std::iter::once(Ok(program.clone()))
        .chain(command.get_args().map(cstring))
        .collect::<io::Result<_>>()?;
    let environment: BTreeMap<_, _> = command
        .get_envs()
        .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
        .collect();
    let env: Vec<_> = environment
        .into_iter()
        .map(|(mut key, value)| {
            key.push("=");
            key.push(value);
            cstring(&key)
        })
        .collect::<io::Result<_>>()?;
    Ok(Prepared {
        program,
        argv,
        env,
        layout,
    })
}

/// Prepares `command` with its interpreter resolved, so scripts start like binaries.
fn prepare_program<D: Destination>(
    command: &Command,
    slots: impl IntoIterator<Item = (OwnedFd, D)>,
) -> io::Result<Prepared> {
    let mut prepared = prepare(command, FdTable::new(slots)?)?;
    let script = Path::new(OsStr::from_bytes(prepared.program.as_bytes()));
    let host = hirsel_host_tools::launch::command(script)?;
    if host.get_program() != script.as_os_str() {
        prepared.program = cstring(host.get_program())?;
        prepared.argv.insert(0, prepared.program.clone());
    }
    Ok(prepared)
}

pub(crate) fn start<D: Destination>(
    command: &Command,
    workdir: &Path,
    slots: Vec<(OwnedFd, D)>,
    cgroup: Option<&File>,
) -> io::Result<Spawned> {
    let prepared = prepare_program(command, slots)?;
    platform::start(&prepared, platform::open_cwd(workdir)?.as_fd(), cgroup)
}

pub fn pointers(words: &[CString]) -> Vec<*const libc::c_char> {
    words
        .iter()
        .map(|word| word.as_ptr())
        .chain(std::iter::once(std::ptr::null()))
        .collect()
}

pub(super) struct RunningChild {
    pub(super) process: Spawned,
    pub(super) group: Option<cgroup::Group>,
    pub(super) status: Option<Status>,
    pub(super) oom_kills: Option<u64>,
}

impl RunningChild {
    pub(super) fn signal(&self, signal: i32) -> io::Result<()> {
        match (&self.group, signal, &self.status) {
            (Some(group), libc::SIGKILL, _) => group.kill(),
            (_, _, Some(_)) => Ok(()),
            _ => self.process.signal(signal),
        }
    }

    pub(super) fn terminate(mut self, deadline: std::time::Instant) -> io::Result<()> {
        if let Some(group) = self.group.take() {
            group.kill_and_wait_empty(deadline)?;
            self.wait_leader(Some(deadline))?;
            group.reap_and_remove(Some(deadline))
        } else {
            self.signal(libc::SIGKILL)?;
            self.wait_leader(Some(deadline))
        }
    }

    pub(super) fn wait_leader(&mut self, deadline: Option<std::time::Instant>) -> io::Result<()> {
        if self.status.is_none() {
            let pid = self.process.pid();
            let status = match deadline {
                Some(deadline) => wait_pid_until(pid, deadline),
                None => wait_pid(pid),
            }?;
            self.status = Some(status_of(status));
        }
        Ok(())
    }

    pub(super) fn reap_leader(&mut self) -> io::Result<()> {
        if self.status.is_none() {
            self.wait_leader(None)?;
            self.oom_kills = self.group.as_ref().and_then(cgroup::Group::oom_kills);
            if let Some(group) = &self.group {
                group.kill()?;
            }
        }
        Ok(())
    }

    pub(super) fn finish(self) -> io::Result<Status> {
        if let Some(group) = self.group {
            group.reap_and_remove(Some(cgroup::drain_deadline()))?;
        }
        Ok(self.status.expect("leader reaped"))
    }
}

fn status_of(status: ExitStatus) -> Status {
    match status.code() {
        Some(code) => Status::Code(code),
        None => Status::Signal(status.signal().unwrap_or(0)),
    }
}

pub(super) fn cleanup_cgroup(group: cgroup::Group) -> io::Result<()> {
    let deadline = cgroup::drain_deadline();
    group.kill_and_wait_empty(deadline)?;
    group.reap_and_remove(Some(deadline))
}

/// The launcher's ends of a child's control and Front sessions, held open for
/// the child's life, and the cgroup it runs in.
pub(super) struct PreparedChild {
    pub(super) _control: UnixStream,
    pub(super) _front: UnixStream,
    pub(super) cgroup: Option<cgroup::Group>,
}

pub(super) fn spawn_child(
    cgroup_root: Option<&Path>,
    groups: &GroupDirs,
    scratch: &Path,
    launch: &Launch,
    program: &Path,
    stream_listener: Option<OwnedFd>,
    supervision: Option<&SupervisionEvidence>,
) -> io::Result<(StartOutcome, PreparedChild)> {
    let Mode::Serving(generation, serve) = &launch.mode;
    let workdir = groups.create(&launch.group.name)?;
    let mut command = command(program);
    command
        .arg("--hirsel-wake")
        .arg(format!("--hirsel-generation={generation}"));
    launch_arguments(
        &mut command,
        format!("--hirsel-activation={}", serve.activation),
        &launch.args,
    );
    std::fs::create_dir_all(scratch)?;
    command
        .env(
            "HIRSEL_CONTROL_FD",
            Application::Control.number().to_string(),
        )
        .env("HIRSEL_SCRATCH", scratch)
        .env("HIRSEL_HOST_PID", std::process::id().to_string());
    let mut slots = Vec::new();
    layout::launch_files(&mut command, &mut slots, stream_listener, supervision)?;
    let (control, theirs) = UnixStream::pair()?;
    slots.push((
        above_launch_slots(theirs.as_raw_fd())?,
        Application::Control,
    ));
    let front = layout::front_session_pair(&mut slots, Application::Front)?;
    let null = File::options().read(true).write(true).open("/dev/null")?;
    for (source, target) in [
        (&null, Application::Stdin),
        (&null, Application::Stdout),
        (&null, Application::Stderr),
    ] {
        slots.push((above_launch_slots(source.as_raw_fd())?, target));
    }
    let prepared = prepare(&command, FdTable::new(slots)?)?;
    let group = cgroup_root
        .map(|root| cgroup::Group::create(root, &launch.child()))
        .transpose()?;
    let outcome = (|| {
        let directory = group.as_ref().map(cgroup::Group::directory).transpose()?;
        platform::begin(&prepared, workdir.as_fd(), directory.as_ref())
    })();
    match outcome {
        Ok(outcome) => Ok((
            outcome,
            PreparedChild {
                _control: control,
                _front: front,
                cgroup: group,
            },
        )),
        Err(error) => {
            if let Some(group) = group {
                cleanup_cgroup(group)?;
            }
            Err(error)
        }
    }
}

#[cfg(test)]
#[path = "spawn_laws.rs"]
mod tests;
