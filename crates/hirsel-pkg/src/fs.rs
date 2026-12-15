use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

#[cfg(hirsel_fault_laws)]
mod lock_law;
#[cfg(hirsel_fault_laws)]
pub use lock_law::{arm_lock_faults, atomic_write_lock};

#[cfg(hirsel_fault_laws)]
pub(crate) enum WriteLaw<'a> {
    DevState(fn() -> io::Result<()>),
    PackageLock(&'a hirsel_test_platform::fault::Armed),
}

/// Replace `path` with `bytes` so that a crash or power loss at any point
/// leaves either the old file or the new one, and once this returns, the new
/// one. The steps follow POSIX: a fsync of the temporary file makes its bytes
/// durable before the rename names them. The rename replaces the entry
/// atomically, and only a fsync of the parent directory makes that entry
/// durable.
///
/// On Apple platforms both barriers use `fcntl(F_FULLFSYNC)`.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    atomic_write_with(
        path,
        |file| file.write_all(bytes),
        #[cfg(hirsel_fault_laws)]
        None,
    )
}

/// A failed atomic write.
#[derive(Debug)]
pub struct WriteError {
    pub error: io::Error,
    /// The rename succeeded before the step that failed, so the path names
    /// the new bytes, though the directory entry may not be durable. When
    /// false, the path was not replaced.
    pub renamed: bool,
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for WriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.error.source()
    }
}

impl From<WriteError> for io::Error {
    fn from(failure: WriteError) -> Self {
        failure.error
    }
}

#[cfg(hirsel_fault_laws)]
pub fn atomic_write_dev_state(
    path: &Path,
    bytes: &[u8],
    before_rename: fn() -> io::Result<()>,
) -> Result<(), WriteError> {
    atomic_write_with(
        path,
        |file| file.write_all(bytes),
        Some(WriteLaw::DevState(before_rename)),
    )
}

pub(crate) fn atomic_write_with(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    #[cfg(hirsel_fault_laws)] law: Option<WriteLaw<'_>>,
) -> Result<(), WriteError> {
    let before = |error: io::Error| WriteError {
        error,
        renamed: false,
    };
    let after = |error: io::Error| WriteError {
        error,
        renamed: true,
    };
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(before)?;
    write(file.as_file_mut()).map_err(before)?;
    #[cfg(hirsel_fault_laws)]
    if let Some(WriteLaw::PackageLock(controller)) = law {
        lock_law::sync_file(file.as_file(), controller).map_err(before)?;
    } else {
        durability_barrier(file.as_file()).map_err(before)?;
    }
    #[cfg(not(hirsel_fault_laws))]
    durability_barrier(file.as_file()).map_err(before)?;
    let temp = file.into_temp_path();
    #[cfg(hirsel_fault_laws)]
    if let Some(WriteLaw::DevState(before_rename)) = law {
        before_rename().map_err(before)?;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the staged file is synced above and the parent directory is synced below"
    )]
    fs::rename(&temp, path).map_err(before)?;
    temp.keep().map_err(|error| after(error.into()))?;
    let directory = File::open(parent).map_err(after)?;
    #[cfg(hirsel_fault_laws)]
    if let Some(WriteLaw::PackageLock(controller)) = law {
        return lock_law::sync_directory(&directory, path, controller).map_err(after);
    }
    durability_barrier(&directory).map_err(after)
}

#[cfg(target_vendor = "apple")]
fn durability_barrier(file: &File) -> io::Result<()> {
    rustix::io::retry_on_intr(|| rustix::fs::fcntl_fullfsync(file)).map_err(Into::into)
}

#[cfg(not(target_vendor = "apple"))]
fn durability_barrier(file: &File) -> io::Result<()> {
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A failure at the rename leaves the target as it was; a failure after
    /// it, here opening a parent without read permission for its barrier,
    /// leaves the new bytes in place and says so.
    #[test]
    fn a_failed_write_says_whether_its_rename_replaced_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let occupied = dir.path().join("occupied");
        fs::create_dir(&occupied).unwrap();
        fs::write(occupied.join("kept"), "kept").unwrap();
        let failure = atomic_write(&occupied, b"new").unwrap_err();
        assert!(!failure.renamed, "{failure:?}");
        assert_eq!(fs::read(occupied.join("kept")).unwrap(), b"kept");

        let parent = dir.path().join("parent");
        fs::create_dir(&parent).unwrap();
        let path = parent.join("file");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o300)).unwrap();
        let privileged = File::open(&parent).is_ok();
        let result = (!privileged).then(|| atomic_write(&path, b"new"));
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        // A privileged user opens the directory anyway, so nothing fails.
        let Some(result) = result else { return };
        let failure = result.unwrap_err();
        assert_eq!(failure.error.kind(), io::ErrorKind::PermissionDenied);
        assert!(failure.renamed, "{failure:?}");
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }
}
