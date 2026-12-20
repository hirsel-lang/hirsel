use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::launcher::spawn::{Prepared, pointers};
use crate::launcher::{duplicate_from, wait_pid};

#[cfg(test)]
pub(crate) const PENDING_EXEC: bool = true;

/// A child's pidfd, which reads as ready once the process exits.
pub(crate) struct ExitSource(RawFd);

impl ExitSource {
    pub(crate) fn descriptor(self) -> io::Result<(RawFd, Option<OwnedFd>)> {
        Ok((self.0, None))
    }
}

pub struct Spawned {
    pid: libc::pid_t,
    pidfd: OwnedFd,
}

impl Spawned {
    pub fn pid(&self) -> libc::pid_t {
        self.pid
    }

    pub fn signal(&self, signal: i32) -> io::Result<()> {
        send(&self.pidfd, signal)
    }

    pub fn exited(&self) -> bool {
        let mut record = libc::pollfd {
            fd: self.pidfd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll borrows one initialized record and does not wait.
        unsafe { libc::poll(&raw mut record, 1, 0) > 0 && record.revents & libc::POLLIN != 0 }
    }

    pub(crate) fn exit_source(&self) -> ExitSource {
        ExitSource(self.pidfd.as_raw_fd())
    }
}

fn send(pidfd: &OwnedFd, signal: i32) -> io::Result<()> {
    // SAFETY: a pidfd signal reaches only the process it pins.
    let rc = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            pidfd.as_raw_fd(),
            signal,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
    if rc != 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::ESRCH) {
            return Err(error);
        }
    }
    Ok(())
}

fn pidfd(pid: u32) -> io::Result<OwnedFd> {
    // SAFETY: pidfd_open pins a kernel process identity, with no signal.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as RawFd;
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful pidfd_open returns a fresh owned descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

pub(crate) enum ExecPoll {
    Pending,
    Ready(Spawned),
    Failed(io::Error),
}

pub(crate) enum StartOutcome {
    #[allow(dead_code)]
    Started(Spawned),
    Pending(PendingSpawn),
}

pub(crate) struct PendingSpawn {
    pid: libc::pid_t,
    pidfd: Option<OwnedFd>,
    errors: File,
    buf: [u8; size_of::<i32>()],
    len: usize,
}

impl PendingSpawn {
    pub(crate) fn error_fd(&self) -> RawFd {
        self.errors.as_raw_fd()
    }

    pub(crate) fn exit_source(&self) -> ExitSource {
        ExitSource(self.pidfd.as_ref().expect("pending pidfd").as_raw_fd())
    }

    pub fn signal(&self, signal: i32) -> io::Result<()> {
        match &self.pidfd {
            Some(pidfd) => send(pidfd, signal),
            None => Ok(()),
        }
    }

    pub(crate) fn poll_exec(&mut self) -> ExecPoll {
        loop {
            match self.errors.read(&mut self.buf[self.len..]) {
                Ok(0) => {
                    if self.len == 0 {
                        let pidfd = self.pidfd.take().expect("pending pidfd");
                        return ExecPoll::Ready(Spawned {
                            pid: self.pid,
                            pidfd,
                        });
                    }
                    return ExecPoll::Failed(io::Error::from(io::ErrorKind::UnexpectedEof));
                }
                Ok(n) => {
                    self.len += n;
                    if self.len == self.buf.len() {
                        return ExecPoll::Failed(io::Error::from_raw_os_error(i32::from_ne_bytes(
                            self.buf,
                        )));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    return ExecPoll::Pending;
                }
                Err(error) => {
                    let _ = self.signal(libc::SIGKILL);
                    return ExecPoll::Failed(error);
                }
            }
        }
    }

    pub(crate) fn kill_and_reap(mut self) {
        if let Some(pidfd) = self.pidfd.take() {
            let _ = send(&pidfd, libc::SIGKILL);
            let _ = wait_pid(self.pid);
        }
    }

    pub(crate) fn reap_until(&mut self, deadline: std::time::Instant) -> io::Result<()> {
        crate::launcher::wait_pid_until(self.pid, deadline)?;
        self.pidfd.take();
        Ok(())
    }

    pub(crate) fn leave_for_recovery(mut self) {
        let _ = self.signal(libc::SIGKILL);
        self.pidfd.take();
    }

    pub fn wait(mut self) -> io::Result<Spawned> {
        loop {
            match self.poll_exec() {
                ExecPoll::Ready(spawned) => return Ok(spawned),
                ExecPoll::Failed(error) => return Err(error),
                ExecPoll::Pending => {
                    let mut record = libc::pollfd {
                        fd: self.errors.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    // SAFETY: poll borrows one initialized record.
                    if unsafe { libc::poll(&raw mut record, 1, -1) } < 0 {
                        let error = io::Error::last_os_error();
                        if error.kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        self.kill_and_reap();
                        return Err(error);
                    }
                }
            }
        }
    }
}

impl Drop for PendingSpawn {
    fn drop(&mut self) {
        if let Some(pidfd) = self.pidfd.take() {
            let _ = send(&pidfd, libc::SIGKILL);
            let _ = wait_pid(self.pid);
        }
    }
}

#[cfg(test)]
fn test_exec_delay_ms(program: &CString) -> u64 {
    let Ok(text) = program.to_str() else {
        return 0;
    };
    let name = Path::new(text)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    name.rsplit_once("-delay-")
        .and_then(|(_, rest)| rest.strip_suffix("ms"))
        .and_then(|digits| digits.parse::<u64>().ok())
        .unwrap_or(0)
}

pub(crate) fn open_cwd(path: &Path) -> io::Result<OwnedFd> {
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
        .open(path)?
        .into())
}

pub(crate) fn begin(
    prepared: &Prepared,
    cwd: BorrowedFd<'_>,
    cgroup: Option<&File>,
) -> io::Result<StartOutcome> {
    launch(prepared, cwd, cgroup)
}

/// The slot above every destination that carries the child's exec error report.
fn report_slot(prepared: &Prepared) -> RawFd {
    prepared
        .layout
        .mappings()
        .map(|(_, target)| target)
        .max()
        .unwrap_or(2)
        .max(2)
        + 1
}

fn launch(
    prepared: &Prepared,
    cwd: BorrowedFd<'_>,
    cgroup: Option<&File>,
) -> io::Result<StartOutcome> {
    let program = &prepared.program;
    #[cfg(test)]
    let delay_ms = test_exec_delay_ms(program);
    let arguments = pointers(&prepared.argv);
    let envp = pointers(&prepared.env);
    let fds: Vec<_> = prepared.layout.mappings().collect();
    let parent = std::process::id() as libc::pid_t;
    let report_slot = report_slot(prepared);
    let (errors, report) = error_pipe(report_slot)?;
    let mut child_fd = -1;
    const CLONE_INTO_CGROUP: u64 = 0x2_0000_0000;
    // Linux clone_args version 2 ends with the cgroup directory descriptor.
    let mut args = [0u64; 11];
    args[0] = libc::CLONE_PIDFD as u64;
    args[1] = (&raw mut child_fd) as u64;
    args[4] = libc::SIGCHLD as u64;
    if let Some(cgroup) = cgroup {
        args[0] |= CLONE_INTO_CGROUP;
        args[10] = cgroup.as_raw_fd() as u64;
    }
    // SAFETY: these flags give the child private memory and descriptors.
    // The child calls only syscalls on already prepared data before exec.
    let mut child = unsafe {
        libc::syscall(
            libc::SYS_clone3,
            args.as_ptr(),
            std::mem::size_of_val(&args),
        ) as libc::pid_t
    };
    if child < 0 {
        let error = io::Error::last_os_error();
        if cgroup.is_some() || !matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EPERM)) {
            return Err(error);
        }
        // SAFETY: fork has the same child-side constraints as clone3 above.
        child = unsafe { libc::fork() };
        if child < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    if child == 0 {
        // SAFETY: only this fork's descriptors, memory and signal state change.
        unsafe {
            exec(
                program,
                &arguments,
                &envp,
                &fds,
                cwd.as_raw_fd(),
                report.as_raw_fd(),
                report_slot,
                parent,
                #[cfg(test)]
                delay_ms,
            )
        }
    }
    drop(report);
    let fd = if child_fd < 0 {
        pidfd(child as u32).inspect_err(|_| {
            // SAFETY: this unreaped PID belongs to our fork.
            unsafe { libc::kill(child, libc::SIGKILL) };
            let _ = wait_pid(child);
        })?
    } else {
        // SAFETY: CLONE_PIDFD installed a new descriptor in the parent.
        unsafe { OwnedFd::from_raw_fd(child_fd) }
    };
    Ok(StartOutcome::Pending(PendingSpawn {
        pid: child,
        pidfd: Some(fd),
        errors,
        buf: [0; size_of::<i32>()],
        len: 0,
    }))
}

pub(crate) fn start(
    prepared: &Prepared,
    cwd: BorrowedFd<'_>,
    cgroup: Option<&File>,
) -> io::Result<Spawned> {
    match begin(prepared, cwd, cgroup)? {
        StartOutcome::Started(spawned) => Ok(spawned),
        StartOutcome::Pending(pending) => pending.wait(),
    }
}

fn error_pipe(source_floor: RawFd) -> io::Result<(File, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 initializes two descriptors and neither survives exec.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the pipe ends are fresh descriptors.
    let (read, write) = unsafe { (File::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    // The parent polls the read end nonblocking; the child's write end stays blocking.
    // SAFETY: fcntl on an owned descriptor.
    if unsafe { libc::fcntl(read.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((read, duplicate_from(write.as_raw_fd(), source_floor)?))
}

#[allow(clippy::too_many_arguments)]
unsafe fn exec(
    program: &CString,
    argv: &[*const libc::c_char],
    env: &[*const libc::c_char],
    fds: &[(RawFd, RawFd)],
    cwd: RawFd,
    report: RawFd,
    report_slot: RawFd,
    parent: libc::pid_t,
    #[cfg(test)] delay_ms: u64,
) -> ! {
    // SAFETY: this runs after clone in the child. The pointers and fd sources
    // were prepared by the parent. Every operation here is async-signal-safe.
    unsafe {
        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0
            || libc::setsid() < 0
            || libc::fchdir(cwd) != 0
            // sigpipe-child-pre-exec: the child restores the default disposition before execve.
            || libc::signal(libc::SIGPIPE, libc::SIG_DFL) == libc::SIG_ERR
        {
            failed(report, *libc::__errno_location());
        }
        if libc::getppid() != parent {
            failed(report, libc::ESRCH);
        }
        for &(source, target) in fds {
            if libc::dup2(source, target) < 0 {
                failed(report, *libc::__errno_location());
            }
        }
        if report != report_slot && libc::dup3(report, report_slot, libc::O_CLOEXEC) < 0 {
            failed(report, *libc::__errno_location());
        }
        for fd in 3..report_slot {
            if !fds.iter().any(|&(_, target)| target == fd) {
                libc::close(fd);
            }
        }
        if libc::syscall(
            libc::SYS_close_range,
            (report_slot + 1) as u32,
            u32::MAX,
            0u32,
        ) < 0
        {
            failed(report_slot, *libc::__errno_location());
        }
        #[cfg(test)]
        if delay_ms > 0 {
            let ts = libc::timespec {
                tv_sec: (delay_ms / 1000) as libc::time_t,
                tv_nsec: ((delay_ms % 1000) * 1_000_000) as libc::c_long,
            };
            libc::nanosleep(&ts, std::ptr::null_mut());
        }
        libc::execve(program.as_ptr(), argv.as_ptr(), env.as_ptr());
        failed(report_slot, *libc::__errno_location());
    }
}

unsafe fn failed(report: RawFd, errno: i32) -> ! {
    let bytes = errno.to_ne_bytes();
    // SAFETY: the report pipe is live and the four-byte write is atomic.
    unsafe {
        while libc::write(report, bytes.as_ptr().cast(), bytes.len()) < 0
            && *libc::__errno_location() == libc::EINTR
        {}
        libc::_exit(127);
    }
}

pub(crate) fn open_beneath(
    dir: BorrowedFd<'_>,
    leaf: impl AsRef<std::ffi::OsStr>,
) -> io::Result<OwnedFd> {
    use rustix::fs::{Mode, OFlags, ResolveFlags};
    Ok(rustix::fs::openat2(
        dir,
        leaf.as_ref(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )?)
}
