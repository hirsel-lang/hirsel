mod cgroup;
mod cli;
mod group_dir;
#[cfg(test)]
#[path = "../host/linux/launcher_laws.rs"]
mod laws;
pub(crate) mod ready;
mod reaping;
pub(crate) use reaping::{wait_pid, wait_pid_until};
pub(crate) mod session;
pub(crate) mod spawn;
mod supervision;
#[cfg(test)]
mod supervision_laws;

pub(crate) use cgroup::Lifecycle;

use ready::{Readiness, ReadyEvent};
use session::{Child, Event, Request, Status};
use std::fs::File;
use std::io;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};
use std::time::Duration;
use supervision::{ChildNotice, ChildSupervisor, StartCheck};

pub(crate) fn private_dir(path: PathBuf) -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(&path) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error),
    }
    let meta = std::fs::symlink_metadata(&path)?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "host directory must be private",
        ));
    }
    path.canonicalize()
}

/// Resolves a launch's assembly to the program that serves it.
pub(crate) trait Images {
    fn resolve(&self, assembly: [u8; 32]) -> Result<PathBuf, String>;
}

pub(crate) struct Launcher<I> {
    poll: Readiness,
    supervisor: ChildSupervisor,
    images: I,
    events: Vec<Event>,
    _lock: File,
}

fn lock(state: &Path) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("launcher.lock"))?;
    file.try_lock().map_err(|_| {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            "another launcher holds this state directory",
        )
    })?;
    Ok(file)
}

fn readable(fd: RawFd) -> bool {
    let mut record = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: poll borrows one initialized record and does not wait.
    unsafe { libc::poll(&raw mut record, 1, 0) > 0 && record.revents & libc::POLLIN != 0 }
}

pub(crate) fn above_launch_slots(fd: RawFd) -> io::Result<OwnedFd> {
    duplicate_from(fd, hirsel_core_ids::launch::INGRESS_TELEMETRY_SINK_FD + 1)
}

pub(crate) fn duplicate_from(fd: RawFd, minimum: RawFd) -> io::Result<OwnedFd> {
    // SAFETY: fcntl returns a fresh close-on-exec descriptor at or above minimum.
    let raw = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, minimum) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor is fresh and owned.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

impl<I: Images> Launcher<I> {
    pub(crate) fn new(
        state: &Path,
        lifecycle: Lifecycle,
        open: impl FnOnce() -> io::Result<I>,
    ) -> io::Result<Self> {
        Self::new_with(state, lifecycle, open, cgroup::delegated)
    }

    fn new_with(
        state: &Path,
        lifecycle: Lifecycle,
        open: impl FnOnce() -> io::Result<I>,
        delegate: impl FnOnce(&Path) -> io::Result<PathBuf>,
    ) -> io::Result<Self> {
        let lock = lock(state)?;
        let cgroup_root = match lifecycle {
            Lifecycle::Leader => None,
            Lifecycle::Managed if !hirsel_host_tools::CGROUPS => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "managed launcher requires a delegated cgroup v2 subtree",
                ));
            }
            Lifecycle::Managed => Some(delegate(state)?),
        };
        if let Some(root) = &cgroup_root {
            cgroup::recover(root)?;
            hirsel_host_tools::own_orphans()?;
        }
        let poll = Readiness::new()?;
        let images = open()?;
        let scratch = state.join("scratch");
        private_dir(scratch.clone())?;
        let groups = group_dir::GroupDirs::open(state)?;
        Ok(Self {
            supervisor: ChildSupervisor::new(
                &poll,
                cgroup_root,
                state.canonicalize()?,
                scratch,
                groups,
            )?,
            poll,
            images,
            events: Vec::new(),
            _lock: lock,
        })
    }

    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// The first start answer for `child`: its launch, its refusal or an
    /// unconfirmed end.
    pub(crate) fn wait_start_reply(&mut self, child: &Child) -> Event {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(pos) = self.events.iter().position(|event| {
                matches!(
                    event,
                    Event::Launched(c, _)
                        | Event::Refused(c, _)
                        | Event::Ended(c, session::End { status: Status::Unconfirmed, .. })
                        if c == child
                )
            }) {
                return self.events.remove(pos);
            }
            assert!(
                std::time::Instant::now() < end,
                "timed out waiting for start {child:?}"
            );
            self.turn(Duration::from_millis(20)).unwrap();
        }
    }

    pub(crate) fn has_pending_starts(&self) -> bool {
        self.supervisor.has_pending_starts()
    }

    pub(crate) fn has_cgroup_root(&self) -> bool {
        self.supervisor.has_cgroup_root()
    }

    pub(crate) fn listener_addr(&self, group: &session::Group) -> Option<std::net::SocketAddr> {
        self.supervisor.listener_addr(group)
    }

    fn apply_notices(&mut self, notices: Vec<ChildNotice>) {
        for notice in notices {
            match notice {
                ChildNotice::Event(event) => {
                    if let Event::Refused(child, _) = &event {
                        self.supervisor.record_refusal(child);
                    }
                    self.events.push(event);
                }
                ChildNotice::ClaimReleased(child) => self.supervisor.release_claim(&child),
            }
        }
    }

    pub(crate) fn handle(&mut self, request: Request) {
        match request {
            Request::Hello => {
                if let Some((children, cold)) = self.supervisor.inventory_for_hello() {
                    self.events.push(Event::Inventory(children, cold));
                }
            }
            Request::Bind(group, address, stream) => {
                let event = self.supervisor.bind(&self.poll, group, &address, &stream);
                self.events.push(event);
            }
            Request::Close(group) => {
                let event = self.supervisor.close(group);
                self.events.push(event);
            }
            Request::Start(launch) => {
                let child = launch.child();
                match self.supervisor.check_start(&launch, &self.images) {
                    StartCheck::Existing(phase) => self.events.push(Event::Launched(child, phase)),
                    StartCheck::Pending => {}
                    StartCheck::Refused(why) => self.events.push(Event::Refused(child, why)),
                    StartCheck::Ready(program) => {
                        let mut notices = Vec::new();
                        self.supervisor
                            .start_reserved(&self.poll, launch, program, &mut notices);
                        self.apply_notices(notices);
                    }
                }
            }
            Request::Kill(child) => self.supervisor.signal(&child, libc::SIGKILL),
            Request::Acknowledge(child) => self.supervisor.acknowledge(&child),
        }
    }

    pub(crate) fn turn(&mut self, timeout: Duration) -> io::Result<()> {
        let mut events = [ReadyEvent::EMPTY; 64];
        let timeout = [Some(timeout), self.supervisor.cleanup_timeout()]
            .into_iter()
            .flatten()
            .min();
        self.supervisor.check_control(&[])?;
        let count = self.poll.wait(timeout, &mut events)?;
        let events = &events[..count];
        self.supervisor.check_control(events)?;
        let mut notices = Vec::new();
        self.supervisor.step(&self.poll, events, &mut notices)?;
        self.apply_notices(notices);
        Ok(())
    }
}
