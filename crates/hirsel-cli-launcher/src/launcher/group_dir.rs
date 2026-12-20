use crate::host::spawn::open_beneath;
use rustix::fs::{Mode, OFlags};
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};

const NAME_MAX: usize = 255;

pub(crate) struct GroupDirs {
    root: OwnedFd,
    path: PathBuf,
}

fn leaf(name: &str) -> io::Result<String> {
    if name.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a group directory needs a group name",
        ));
    }
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' {
            out.push(char::from(b));
        } else {
            out.push('=');
            out.push_str(&format!("{b:02x}"));
        }
    }
    if out.len() > NAME_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the group name {name:?} is too long for a directory name"),
        ));
    }
    Ok(out)
}

impl GroupDirs {
    pub(crate) fn open(state: &Path) -> io::Result<Self> {
        let path = state.join("groups");
        std::fs::create_dir_all(&path)?;
        let root = rustix::fs::open(
            &path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Self { root, path })
    }

    pub(crate) fn path(&self, name: &str) -> io::Result<PathBuf> {
        Ok(self.path.join(leaf(name)?))
    }

    pub(crate) fn create(&self, name: &str) -> io::Result<OwnedFd> {
        let leaf = leaf(name)?;
        match rustix::fs::mkdirat(self.root.as_fd(), leaf.as_str(), Mode::from_raw_mode(0o700)) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
        open_beneath(self.root.as_fd(), &leaf)
    }
}
