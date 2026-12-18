//! Operations on a pinned directory and exactly one byte name.
use crate::host::path::Refuse;
use crate::os::{metadata::file_stat, path, syscall};
use std::{
    ffi::CString,
    io,
    os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
    sync::Arc,
};

pub use hirsel_core_ids::dir_rights::DirRights;

fn denied() -> io::Error {
    io::Error::from_raw_os_error(libc::EACCES)
}

#[cfg(target_vendor = "apple")]
fn deny_symlink(error: io::Error) -> io::Error {
    if error.raw_os_error() == Some(libc::ELOOP) {
        denied()
    } else {
        error
    }
}

pub fn valid_component(name: &[u8]) -> bool {
    name.len() <= hirsel_core_ids::dir_port::ENTRY_NAME_MAX
        && !name.contains(&b'/')
        && hirsel_core_net::valid_relative_path(name)
}

fn component(name: &[u8]) -> io::Result<CString> {
    if !valid_component(name) {
        return Err(denied());
    }
    CString::new(name).map_err(|_| denied())
}

#[derive(Debug)]
pub enum LinkError {
    NoSpace,
    Io(io::Error),
}

#[derive(Debug)]
pub enum CreateError {
    Before(io::Error),
    Created(io::Error),
}

pub struct DirView {
    directory: Arc<OwnedFd>,
    rights: DirRights,
}

impl DirView {
    pub fn new(directory: OwnedFd, rights: DirRights, read_only: bool) -> io::Result<Self> {
        if read_only && rights != rights.read_only() {
            return Err(denied());
        }
        if file_stat(directory.as_fd())?.st_mode & libc::S_IFMT != libc::S_IFDIR {
            return Err(denied());
        }
        Ok(Self {
            directory: Arc::new(directory),
            rights,
        })
    }

    pub fn read_only(&self) -> Self {
        Self {
            directory: self.directory.clone(),
            rights: self.rights.read_only(),
        }
    }

    pub fn child(&self, name: &[u8], requested: DirRights) -> io::Result<Self> {
        let rights = self.rights.restrict(requested).ok_or_else(denied)?;
        let name = component(name)?;
        let fd = path::open_directory(self.directory.as_raw_fd(), name.as_bytes())?;
        Ok(Self {
            directory: Arc::new(fd),
            rights,
        })
    }

    pub fn read_link(&self, name: &[u8], out: &mut [u8]) -> Result<usize, LinkError> {
        if !self.rights.read_link_data() {
            return Err(LinkError::Io(denied()));
        }
        let name = component(name).map_err(LinkError::Io)?;
        let room = out.len().saturating_add(1).min(libc::PATH_MAX as usize + 1);
        let mut bytes = vec![0u8; room];
        // SAFETY: the single name and directory are pinned, and bytes has room writable bytes.
        let n = syscall(unsafe {
            libc::readlinkat(
                self.directory.as_raw_fd(),
                name.as_ptr(),
                bytes.as_mut_ptr().cast(),
                room,
            )
        })
        .map_err(LinkError::Io)? as usize;
        if n > out.len() {
            return Err(LinkError::NoSpace);
        }
        if n == room {
            return Err(LinkError::Io(io::Error::from_raw_os_error(
                libc::ENAMETOOLONG,
            )));
        }
        out[..n].copy_from_slice(&bytes[..n]);
        Ok(n)
    }

    pub fn create_link(&self, name: &[u8], target: &[u8]) -> io::Result<()> {
        if !self.rights.create_link() {
            return Err(denied());
        }
        let name = component(name)?;
        if !hirsel_core_ids::dir_rights::valid_link_target(target) {
            return Err(denied());
        }
        let target = CString::new(target)?;
        // SAFETY: only the validated basename is resolved. Both C strings live through the call.
        syscall(unsafe {
            libc::symlinkat(target.as_ptr(), self.directory.as_raw_fd(), name.as_ptr())
        } as isize)
        .map(drop)
    }

    pub fn create_executable(&self, name: &[u8]) -> Result<OwnedFd, CreateError> {
        self.create_verified(name, |fd| {
            // SAFETY: the exclusive create owns this descriptor until verification ends.
            syscall(unsafe { libc::fchmod(fd.as_raw_fd(), 0o700) } as isize).map(drop)
        })
    }

    #[cfg(feature = "unit-check")]
    pub fn create_with_mode(
        &self,
        name: &[u8],
        set: impl FnOnce(BorrowedFd<'_>) -> io::Result<()>,
    ) -> Result<OwnedFd, CreateError> {
        self.create_verified(name, set)
    }

    fn create_verified(
        &self,
        name: &[u8],
        set: impl FnOnce(BorrowedFd<'_>) -> io::Result<()>,
    ) -> Result<OwnedFd, CreateError> {
        if !self.rights.create_executable() {
            return Err(CreateError::Before(denied()));
        }
        let name = component(name).map_err(CreateError::Before)?;
        let fd = path::open_beneath(
            self.directory.as_raw_fd(),
            name.as_bytes(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
            Refuse::Symlinks,
        )
        .map_err(CreateError::Before)?;
        set(fd.as_fd()).map_err(CreateError::Created)?;
        let mode = file_stat(fd.as_fd()).map_err(CreateError::Created)?.st_mode;
        if mode & (libc::S_IFMT | 0o7777) != (libc::S_IFREG | 0o700) {
            return Err(CreateError::Created(denied()));
        }
        Ok(fd)
    }

    pub fn open_regular(&self, name: &[u8]) -> io::Result<Regular> {
        #[cfg(target_os = "linux")]
        return self.pin_regular(name)?.open();
        #[cfg(target_vendor = "apple")]
        {
            let name = component(name)?;
            let dir_fd = self.directory.as_raw_fd();
            // Pin without opening for data so FIFOs, sockets, and terminals are rejected first.
            let pin = path::open_beneath(
                dir_fd,
                name.as_bytes(),
                crate::host::path::LEAF_HANDLE,
                Refuse::Symlinks,
            )
            .map_err(deny_symlink)?;
            let pin_stat = file_stat(pin.as_fd())?;
            if pin_stat.st_mode & libc::S_IFMT != libc::S_IFREG {
                return Err(denied());
            }
            let fd = path::open_beneath(
                dir_fd,
                name.as_bytes(),
                libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY,
                Refuse::Symlinks,
            )
            .map_err(deny_symlink)?;
            let st = file_stat(fd.as_fd())?;
            if st.st_mode & libc::S_IFMT != libc::S_IFREG
                || (st.st_dev, st.st_ino) != (pin_stat.st_dev, pin_stat.st_ino)
            {
                return Err(denied());
            }
            Ok(Regular {
                fd,
                classify: self.rights.classify_executable(),
            })
        }
    }

    #[cfg(target_os = "linux")]
    pub fn pin_regular(&self, name: &[u8]) -> io::Result<RegularPin> {
        let name = component(name)?;
        let fd = path::open_beneath(
            self.directory.as_raw_fd(),
            name.as_bytes(),
            crate::host::path::LEAF_HANDLE,
            Refuse::Symlinks,
        )?;
        let stat = file_stat(fd.as_fd())?;
        if stat.st_mode & libc::S_IFMT != libc::S_IFREG {
            return Err(denied());
        }
        Ok(RegularPin {
            fd,
            identity: (stat.st_dev, stat.st_ino),
            classify: self.rights.classify_executable(),
        })
    }
}

pub struct Regular {
    fd: OwnedFd,
    classify: bool,
}

impl Regular {
    pub fn executable(&self) -> io::Result<bool> {
        if !self.classify {
            return Err(denied());
        }
        Ok(file_stat(self.fd.as_fd())?.st_mode & 0o111 != 0)
    }

    pub fn into_fd(self) -> OwnedFd {
        self.fd
    }
}

#[cfg(target_os = "linux")]
pub struct RegularPin {
    fd: OwnedFd,
    identity: (libc::dev_t, libc::ino_t),
    classify: bool,
}

#[cfg(target_os = "linux")]
impl RegularPin {
    pub fn open(self) -> io::Result<Regular> {
        let fd = crate::host::path::reopen_regular(self.fd.as_fd(), self.identity)?;
        Ok(Regular {
            fd,
            classify: self.classify,
        })
    }
}
