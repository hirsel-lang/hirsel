use std::{
    ffi::{CStr, OsStr, OsString},
    fs::File,
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{
            ffi::{OsStrExt, OsStringExt},
            net::UnixStream,
        },
    },
    path::{Path, PathBuf},
    process::Command,
};

pub const CGROUPS: bool = false;

/// Nothing to do: nothing in the driver forks on Darwin. Children start with
/// `posix_spawn` (the launcher with `POSIX_SPAWN_CLOEXEC_DEFAULT`, `Command`
/// with its own spawn), and every descriptor the driver opens is close-on-exec.
pub fn private_descriptors() -> io::Result<()> {
    Ok(())
}

#[cfg(any(test, feature = "launch"))]
pub(crate) fn guard_run_entry(command: &mut Command) {
    command.env("HIRSEL_HOST_PID", std::process::id().to_string());
}

#[cfg(any(test, feature = "launch"))]
pub(crate) fn errno_ptr() -> *mut libc::c_int {
    // SAFETY: libc returns this thread's errno cell.
    unsafe { libc::__error() }
}

const SOL_LOCAL: libc::c_int = 0;
const LOCAL_PEERPID: libc::c_int = 0x002;

pub fn peer_pid(stream: &UnixStream) -> Option<libc::pid_t> {
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: pid and len are live, sized for LOCAL_PEERPID.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            SOL_LOCAL,
            LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &mut len,
        )
    };
    (rc == 0).then_some(pid)
}

pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: getpeereid writes two IDs for a connected socket.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(uid)
}

fn close_on_exec(fd: RawFd) -> io::Result<()> {
    // SAFETY: fcntl on a live descriptor.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A pipe whose ends are both close-on-exec. Darwin has no `pipe2`; no fork
/// can copy the ends before the flag is set, since nothing here forks.
pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe fills two fresh descriptors.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both descriptors are fresh and owned here.
    let ends = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    close_on_exec(ends.0.as_raw_fd())?;
    close_on_exec(ends.1.as_raw_fd())?;
    Ok(ends)
}

/// `recvmsg` on `fd`, then every descriptor it received made close-on-exec.
/// Darwin has no `MSG_CMSG_CLOEXEC`.
/// # Safety
/// `header` describes live buffers, as `recvmsg` requires.
pub unsafe fn receive(fd: RawFd, header: &mut libc::msghdr) -> isize {
    // SAFETY: the caller's contract; the control walk stays inside the
    // buffer recvmsg filled.
    unsafe {
        let got = libc::recvmsg(fd, header, 0);
        if got > 0 {
            let mut cmsg = libc::CMSG_FIRSTHDR(header);
            while !cmsg.is_null() {
                if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                    let data = libc::CMSG_DATA(cmsg).cast::<RawFd>();
                    let n = ((*cmsg).cmsg_len as usize - libc::CMSG_LEN(0) as usize)
                        / std::mem::size_of::<RawFd>();
                    for i in 0..n {
                        let _ = close_on_exec(data.add(i).read_unaligned());
                    }
                }
                cmsg = libc::CMSG_NXTHDR(header, cmsg);
            }
        }
        got
    }
}

pub fn own_orphans() -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn fd_path(fd: &impl AsRawFd) -> io::Result<PathBuf> {
    let mut buffer = [0u8; libc::MAXPATHLEN as usize];
    // SAFETY: F_GETPATH writes at most MAXPATHLEN bytes, NUL included.
    if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let path = CStr::from_bytes_until_nul(&buffer).map_err(|_| io::ErrorKind::InvalidData)?;
    Ok(PathBuf::from(OsString::from_vec(path.to_bytes().to_vec())))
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
            libc::O_EVTONLY | libc::O_SYMLINK | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    })
}

pub fn open_parent(directory: &File) -> io::Result<File> {
    // SAFETY: directory is live and ".." is a static C string.
    owned(unsafe {
        libc::openat(
            directory.as_raw_fd(),
            c"..".as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    })
}

pub fn link_target(parent: &File, name: &CStr, _link: &File) -> io::Result<PathBuf> {
    let mut bytes = vec![0u8; 256];
    loop {
        // SAFETY: the output buffer is writable for the supplied length and
        // the descriptor and name stay live.
        let n = unsafe {
            libc::readlinkat(
                parent.as_raw_fd(),
                name.as_ptr(),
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

pub fn reopen(parent: &File, name: &CStr, _opened: &File) -> io::Result<File> {
    // SAFETY: the descriptor and the NUL-terminated component live through openat.
    owned(unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    })
}

pub fn cgroup_membership(_pid: Option<libc::pid_t>) -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Darwin has no cgroups",
    ))
}

pub fn mountinfo() -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Darwin has no cgroups",
    ))
}

pub fn child_pids(pid: libc::pid_t) -> io::Result<Vec<libc::pid_t>> {
    let mut children = vec![0 as libc::c_int; 4096];
    let bytes = (children.len() * size_of::<libc::c_int>()) as libc::c_int;
    // SAFETY: the buffer is live and writable for `bytes`.
    let got = unsafe { libc::proc_listchildpids(pid, children.as_mut_ptr().cast(), bytes) };
    if got < 0 {
        return Err(io::Error::last_os_error());
    }
    children.truncate(got as usize);
    children.retain(|child| *child > 0);
    Ok(children)
}

pub fn prefault_capture(_bytes: &mut [std::mem::MaybeUninit<u8>]) {}

/// The kernel path of the running compiler. dyld can report the installer
/// symlink, whose target can change when a different version is installed.
pub fn compiler_executable() -> io::Result<PathBuf> {
    let mut bytes = [0; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: proc_pidpath writes at most the supplied size into this buffer.
    let length = unsafe {
        libc::proc_pidpath(
            libc::getpid(),
            bytes.as_mut_ptr().cast(),
            bytes.len() as u32,
        )
    };
    if length <= 0 {
        let error = io::Error::last_os_error();
        return Err(if error.kind() == io::ErrorKind::NotFound {
            super::anonymous_compiler()
        } else {
            error
        });
    }
    let path = CStr::from_bytes_until_nul(&bytes).map_err(io::Error::other)?;
    Ok(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
}

pub(super) fn compiler_path_is_named(executable: &Path) -> io::Result<bool> {
    executable.try_exists()
}
