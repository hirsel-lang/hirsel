use std::ffi::CString;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::launcher::spawn::{Prepared, pointers};

/// A child's pid, watched through a private kqueue carrying NOTE_EXIT.
pub(crate) struct ExitSource(libc::pid_t);

impl ExitSource {
    pub(crate) fn descriptor(self) -> io::Result<(RawFd, Option<OwnedFd>)> {
        // SAFETY: kqueue takes no arguments and returns a fresh descriptor.
        let raw = unsafe { libc::kqueue() };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a successful kqueue returns a descriptor nobody else owns.
        let queue = unsafe { OwnedFd::from_raw_fd(raw) };
        // SAFETY: fcntl on the owned queue.
        if unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let change = libc::kevent {
            ident: self.0 as libc::uintptr_t,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        // SAFETY: kevent reads one initialized change and writes no events.
        let rc = unsafe {
            libc::kevent(
                raw,
                &raw const change,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((raw, Some(queue)))
    }
}

#[cfg(test)]
pub(crate) const PENDING_EXEC: bool = false;

pub struct Spawned {
    pid: libc::pid_t,
}

impl Spawned {
    pub fn pid(&self) -> libc::pid_t {
        self.pid
    }

    pub fn signal(&self, signal: i32) -> io::Result<()> {
        let target = if signal == libc::SIGKILL {
            -self.pid
        } else {
            self.pid
        };
        // SAFETY: the child is unreaped, so its PID and group are still ours.
        if unsafe { libc::kill(target, signal) } != 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ESRCH) {
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn exited(&self) -> bool {
        // SAFETY: an all-zero siginfo is a valid output record.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: waitid writes one record and WNOWAIT leaves the child unreaped.
        let rc = unsafe {
            libc::waitid(
                libc::P_PID,
                self.pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        rc == 0 && info.si_pid == self.pid
    }

    pub(crate) fn exit_source(&self) -> ExitSource {
        ExitSource(self.pid)
    }
}

pub(crate) enum ExecPoll {
    Pending,
    Ready(Spawned),
    Failed(io::Error),
}

pub(crate) enum StartOutcome {
    Started(Spawned),
    #[allow(dead_code)]
    Pending(PendingSpawn),
}

pub(crate) struct PendingSpawn(std::convert::Infallible);

impl PendingSpawn {
    pub(crate) fn error_fd(&self) -> RawFd {
        match self.0 {}
    }

    pub(crate) fn exit_source(&self) -> ExitSource {
        match self.0 {}
    }

    pub fn signal(&self, _: i32) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn poll_exec(&mut self) -> ExecPoll {
        match self.0 {}
    }

    pub(crate) fn reap_until(&mut self, _deadline: std::time::Instant) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn leave_for_recovery(self) {
        match self.0 {}
    }

    pub(crate) fn kill_and_reap(self) {
        match self.0 {}
    }
}

pub(crate) fn open_cwd(path: &Path) -> io::Result<OwnedFd> {
    Ok(File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY)
        .open(path)?
        .into())
}

pub(crate) fn begin(
    prepared: &Prepared,
    cwd: BorrowedFd<'_>,
    cgroup: Option<&File>,
) -> io::Result<StartOutcome> {
    start(prepared, cwd, cgroup).map(StartOutcome::Started)
}

/// `posix_spawn*` calls return their errno rather than setting it.
fn spawned(rc: libc::c_int) -> io::Result<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc))
    }
}

/// Owned `posix_spawn_file_actions_t`, destroyed on drop.
struct Actions(libc::posix_spawn_file_actions_t);

impl Actions {
    fn new() -> io::Result<Self> {
        let mut actions = std::ptr::null_mut();
        // SAFETY: init allocates the opaque actions object.
        spawned(unsafe { libc::posix_spawn_file_actions_init(&mut actions) })?;
        Ok(Self(actions))
    }

    fn add_dup2(&mut self, source: RawFd, target: RawFd) -> io::Result<()> {
        // SAFETY: the actions object is initialized; recording the action does not read the fd.
        spawned(unsafe { libc::posix_spawn_file_actions_adddup2(&mut self.0, source, target) })
    }

    fn add_fchdir(&mut self, fd: RawFd) -> io::Result<()> {
        // SAFETY: the actions object is initialized; recording the action does not read the fd.
        spawned(unsafe { libc::posix_spawn_file_actions_addfchdir(&mut self.0, fd) })
    }
}

impl Drop for Actions {
    fn drop(&mut self) {
        // SAFETY: initialized in `new` and destroyed once.
        unsafe { libc::posix_spawn_file_actions_destroy(&mut self.0) };
    }
}

/// Owned `posix_spawnattr_t`: close every descriptor not named by an action,
/// start a new session, default every signal and clear the mask.
struct Attributes(libc::posix_spawnattr_t);

impl Attributes {
    fn new() -> io::Result<Self> {
        let mut attributes = std::ptr::null_mut();
        // SAFETY: init allocates the opaque attributes object.
        spawned(unsafe { libc::posix_spawnattr_init(&mut attributes) })?;
        let mut this = Self(attributes);
        let flags = libc::POSIX_SPAWN_CLOEXEC_DEFAULT
            | hirsel_core_ids::darwin_abi::POSIX_SPAWN_SETSID
            | libc::POSIX_SPAWN_SETSIGDEF
            | libc::POSIX_SPAWN_SETSIGMASK;
        // SAFETY: the sets are initialized before the attributes copy them.
        unsafe {
            let mut all: libc::sigset_t = std::mem::zeroed();
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigfillset(&mut all);
            libc::sigemptyset(&mut none);
            spawned(libc::posix_spawnattr_setflags(
                &mut this.0,
                flags as libc::c_short,
            ))?;
            spawned(libc::posix_spawnattr_setsigdefault(&mut this.0, &all))?;
            spawned(libc::posix_spawnattr_setsigmask(&mut this.0, &none))?;
        }
        Ok(this)
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: initialized in `new` and destroyed once.
        unsafe { libc::posix_spawnattr_destroy(&mut self.0) };
    }
}

pub(crate) fn start(
    prepared: &Prepared,
    cwd: BorrowedFd<'_>,
    cgroup: Option<&File>,
) -> io::Result<Spawned> {
    if cgroup.is_some() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let argv = pointers(&prepared.argv);
    let envp = pointers(&prepared.env);
    let mut actions = Actions::new()?;
    // Change directory before any target can overwrite its source.
    actions.add_fchdir(cwd.as_raw_fd())?;
    for (source, target) in prepared.layout.mappings() {
        actions.add_dup2(source, target)?;
    }
    let attributes = Attributes::new()?;
    let mut pid: libc::pid_t = 0;
    // SAFETY: the program, argv and envp are NUL-terminated and pinned through
    // the call; the referenced descriptors stay live through the spawn.
    spawned(unsafe {
        libc::posix_spawn(
            &mut pid,
            prepared.program.as_ptr(),
            &actions.0,
            &attributes.0,
            argv.as_ptr().cast(),
            envp.as_ptr().cast(),
        )
    })?;
    Ok(Spawned { pid })
}

pub(crate) fn open_beneath(
    dir: BorrowedFd<'_>,
    leaf: impl AsRef<std::ffi::OsStr>,
) -> io::Result<OwnedFd> {
    let name = CString::new(leaf.as_ref().as_bytes()).map_err(io::Error::other)?;
    // SAFETY: `dir` is an open descriptor and `name` a NUL-terminated string.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW_ANY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `openat` returned a new descriptor this call owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}
