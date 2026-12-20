use std::{
    ffi::{CStr, OsString},
    fs::File,
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{ffi::OsStringExt, net::UnixStream, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn runtime_root(uid: libc::uid_t) -> Option<PathBuf> {
    Some(Path::new("/run/user").join(uid.to_string()))
}

pub const CGROUPS: bool = true;

pub fn release_command(file: &File, executable: &Path) -> Command {
    let mut command = Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()));
    command.arg0(executable);
    command
}

pub fn reflink(to: &File, from: &File) -> bool {
    // SAFETY: FICLONE reads two descriptors, both open for the call. A failed
    // clone leaves the destination unchanged.
    unsafe { libc::ioctl(to.as_raw_fd(), libc::FICLONE, from.as_raw_fd()) == 0 }
}

pub fn private_descriptors() -> io::Result<()> {
    // Docker's default seccomp profile blocks unshare. Use the close_range
    // syscall directly for the glibc 2.28 ABI floor.
    // SAFETY: close_range takes no pointers. The empty range keeps open
    // descriptors while the kernel gives this thread a private table.
    if unsafe {
        libc::syscall(
            libc::SYS_close_range,
            u32::MAX,
            u32::MAX,
            libc::CLOSE_RANGE_UNSHARE,
        )
    } != 0
    {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::ENOSYS) {
            return Err(error);
        }
        // Kernels without close_range still support unshare.
        // SAFETY: CLONE_FILES takes no pointers and gives this thread a
        // private copy of the descriptor table.
        if unsafe { libc::unshare(libc::CLONE_FILES) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "launch"))]
pub(crate) fn guard_run_entry(command: &mut Command) {
    command.env_remove("HIRSEL_HOST_PID");
    let parent = std::process::id();
    // SAFETY: these syscalls only set this child's parent-death signal and
    // inspect its parent, and run between fork and exec.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

pub fn errno_ptr() -> *mut libc::c_int {
    // SAFETY: libc returns this thread's errno cell.
    unsafe { libc::__errno_location() }
}

fn peer_credentials(stream: &UnixStream) -> io::Result<libc::ucred> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: cred and len are live, sized for SO_PEERCRED.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    if rc == 0 {
        Ok(cred)
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn socket_option(set: io::Result<()>) -> io::Result<()> {
    set
}

pub fn peer_pid(stream: &UnixStream) -> Option<libc::pid_t> {
    peer_credentials(stream).ok().map(|cred| cred.pid)
}

pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    peer_credentials(stream).map(|cred| cred.uid)
}

pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 fills two fresh descriptors.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both descriptors are fresh and owned here.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// `recvmsg` on `fd`, every descriptor it receives close-on-exec from receipt.
/// # Safety
/// `header` describes live buffers, as `recvmsg` requires.
pub unsafe fn receive(fd: RawFd, header: &mut libc::msghdr) -> isize {
    // SAFETY: the caller's contract.
    unsafe { libc::recvmsg(fd, header, libc::MSG_CMSG_CLOEXEC) }
}

pub fn own_orphans() -> io::Result<()> {
    // SAFETY: this prctl only changes who adopts this process's descendants.
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn fd_path(fd: &impl AsRawFd) -> io::Result<PathBuf> {
    Ok(PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd())))
}

fn shared_path(fd: &impl AsRawFd) -> io::Result<PathBuf> {
    Ok(PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        fd.as_raw_fd()
    )))
}

pub struct SealedFile(File);

impl SealedFile {
    pub fn new(name: &CStr) -> io::Result<Self> {
        // SAFETY: the name is NUL-terminated and these flags take no other arguments.
        let fd = unsafe {
            libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING)
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: memfd_create returned a fresh owned descriptor.
        Ok(Self(unsafe { File::from_raw_fd(fd) }))
    }

    pub fn file(&self) -> &File {
        &self.0
    }

    pub fn file_mut(&mut self) -> &mut File {
        &mut self.0
    }

    pub fn seal(&mut self) -> io::Result<()> {
        let seals =
            libc::F_SEAL_WRITE | libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
        // SAFETY: the file is open and F_ADD_SEALS takes a single integer argument.
        if unsafe { libc::fcntl(self.0.as_raw_fd(), libc::F_ADD_SEALS, seals) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn path(&self) -> io::Result<PathBuf> {
        shared_path(&self.0)
    }
}

fn owned(fd: RawFd) -> io::Result<File> {
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call returned a new owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub fn open_child(parent: &File, name: &CStr) -> io::Result<File> {
    // SAFETY: the descriptor and the NUL-terminated component live through openat.
    owned(unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    })
}

pub fn open_parent(directory: &File) -> io::Result<File> {
    // SAFETY: directory is live and ".." is a static C string.
    owned(unsafe {
        libc::openat(
            directory.as_raw_fd(),
            c"..".as_ptr(),
            libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    })
}

pub fn link_target(_parent: &File, _name: &CStr, link: &File) -> io::Result<PathBuf> {
    let mut bytes = vec![0u8; 256];
    loop {
        // SAFETY: an empty name reads the opened link itself. The output buffer
        // is writable for the supplied length and the descriptor stays open.
        let n = unsafe {
            libc::readlinkat(
                link.as_raw_fd(),
                c"".as_ptr(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
            )
        };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        let n = n as usize;
        if n < bytes.len() {
            bytes.truncate(n);
            return Ok(OsString::from_vec(bytes).into());
        }
        bytes.resize(bytes.len() * 2, 0);
    }
}

pub fn reopen(_parent: &File, _name: &CStr, opened: &File) -> io::Result<File> {
    File::open(format!("/proc/self/fd/{}", opened.as_raw_fd())).map_err(|error| {
        match error.kind() {
            // No /proc: the path-only descriptor cannot be reopened here.
            io::ErrorKind::NotFound => io::ErrorKind::Unsupported.into(),
            _ => error,
        }
    })
}

pub fn cgroup_membership(pid: Option<libc::pid_t>) -> io::Result<String> {
    match pid {
        Some(pid) => std::fs::read_to_string(format!("/proc/{pid}/cgroup")),
        None => std::fs::read_to_string("/proc/self/cgroup"),
    }
}

pub fn mountinfo() -> io::Result<String> {
    std::fs::read_to_string("/proc/self/mountinfo")
}

pub fn child_pids(pid: libc::pid_t) -> io::Result<Vec<libc::pid_t>> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))?;
    text.split_whitespace()
        .map(|child| {
            child
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a child pid"))
        })
        .collect()
}

pub fn prefault_capture(bytes: &mut [std::mem::MaybeUninit<u8>]) {
    if bytes.len() < 64 << 10 {
        return;
    }
    // SAFETY: sysconf reads a process-wide constant and takes no pointers.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page <= 0 {
        return;
    }
    let page = page as usize;
    let start = bytes.as_mut_ptr().align_offset(page);
    let length = bytes.len().saturating_sub(start) / page * page;
    if length > 0 {
        // SAFETY: only complete pages inside this writable allocation are advised.
        // Older kernels fault them in during the read as usual.
        unsafe {
            libc::madvise(
                bytes.as_mut_ptr().add(start).cast(),
                length,
                libc::MADV_POPULATE_WRITE,
            )
        };
    }
}

pub use std::env::current_exe as compiler_executable;

pub(super) fn compiler_path_is_named(executable: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;

    // The kernel appends this suffix to an unlinked image. A real file can
    // have the same suffix, so compare it with the running inode if it exists.
    if !executable
        .as_os_str()
        .as_encoded_bytes()
        .ends_with(b" (deleted)")
    {
        return Ok(true);
    }
    let Ok(named) = executable.metadata() else {
        return Ok(false);
    };
    let running = compiler_executable_metadata(executable)?;
    Ok((named.dev(), named.ino()) == (running.dev(), running.ino()))
}

pub fn compiler_executable_metadata(_executable: &Path) -> io::Result<std::fs::Metadata> {
    std::fs::metadata("/proc/self/exe")
}
