use crate::host::spawn::open_beneath;
use rustix::fs::{AtFlags, FileType, Mode, OFlags};
use std::ffi::OsStr;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NAME_MAX: usize = 255;

#[derive(Clone)]
pub(crate) struct GroupDirs {
    root: Arc<OwnedFd>,
    path: PathBuf,
}

pub fn leaf(name: &str) -> io::Result<String> {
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
    pub fn open(state: &Path) -> io::Result<Self> {
        let path = state.join("groups");
        std::fs::create_dir_all(&path)?;
        let root = rustix::fs::open(
            &path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Self {
            root: Arc::new(root),
            path,
        })
    }

    pub fn path(&self, name: &str) -> io::Result<PathBuf> {
        Ok(self.path.join(leaf(name)?))
    }

    pub fn existing(&self, name: &str) -> io::Result<OwnedFd> {
        open_beneath(self.root.as_fd(), leaf(name)?)
    }

    pub(crate) fn policy_dir(&self, name: &str) -> Result<(Option<OwnedFd>, PathBuf), String> {
        let path = self.path(name).map_err(|why| why.to_string())?;
        match self.existing(name) {
            Ok(dir) => Ok((Some(dir), path)),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok((None, path)),
            Err(why) => Err(format!("the group's directory {}: {why}", path.display())),
        }
    }

    pub fn create(&self, name: &str) -> io::Result<OwnedFd> {
        Ok(self.open_or_create(name)?.0)
    }

    fn open_or_create(&self, name: &str) -> io::Result<(OwnedFd, bool)> {
        let leaf = leaf(name)?;
        let created =
            match rustix::fs::mkdirat(self.root.as_fd(), leaf.as_str(), Mode::from_raw_mode(0o700))
            {
                Ok(()) => true,
                Err(rustix::io::Errno::EXIST) => false,
                Err(e) => return Err(e.into()),
            };
        Ok((open_beneath(self.root.as_fd(), &leaf)?, created))
    }

    pub fn recordings(&self, name: &str) -> io::Result<PathBuf> {
        let dir = self.create(name)?;
        match rustix::fs::mkdirat(&dir, "recordings", Mode::from_raw_mode(0o700)) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
        Ok(self.path(name)?.join("recordings"))
    }

    pub(crate) fn create_store(&self, name: &str) -> io::Result<(OwnedFd, bool)> {
        let (dir, created) = self.open_or_create(name)?;
        let file = std::fs::File::from(dir);
        crate::host::wsl_storage::reject_opened(&self.path(name)?, "Store", &file)?;
        Ok((file.into(), created))
    }

    pub(super) fn root_fd(&self) -> BorrowedFd<'_> {
        self.root.as_fd()
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        let leaf = leaf(name)?;
        remove_entry(self.root.as_fd(), OsStr::new(&leaf))
    }
}

pub(in crate::launcher) fn remove_entry(dir: BorrowedFd<'_>, name: &OsStr) -> io::Result<()> {
    let stat = match rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(rustix::io::Errno::NOENT) => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if FileType::from_raw_mode(stat.st_mode as _) != FileType::Directory {
        return match rustix::fs::unlinkat(dir, name, AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => Ok(()),
            Err(e) => Err(e.into()),
        };
    }
    let child = open_beneath(dir, name)?;
    // A directory left read-only (an asset generation's tree, a child's module cache) is
    // made writable through its own descriptor before it is emptied.
    let owner = Mode::from_raw_mode(stat.st_mode as _);
    if !owner.contains(Mode::WUSR | Mode::XUSR) {
        rustix::fs::fchmod(&child, owner | Mode::RWXU)?;
    }
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(&child)? {
        let entry = entry?;
        let entry = entry.file_name().to_bytes();
        if entry != b"." && entry != b".." {
            names.push(OsStr::from_bytes(entry).to_owned());
        }
    }
    for entry in &names {
        remove_entry(child.as_fd(), entry)?;
    }
    match rustix::fs::unlinkat(dir, name, AtFlags::REMOVEDIR) {
        Ok(()) | Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
