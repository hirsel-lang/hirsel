//! Durable file replacement.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

/// Replace `path` with `bytes` so that a crash or power loss at any point
/// leaves either the old file or the new one, and once this returns, the new
/// one. The steps follow POSIX: a fsync of the temporary file makes its bytes
/// durable before the rename names them. The rename replaces the entry
/// atomically, and only a fsync of the parent directory makes that entry
/// durable.
///
/// `sync_all` is `fsync` on Linux. On Darwin it is `fcntl(F_FULLFSYNC)` on the
/// file and on the directory, the durability point the runtime's Darwin seam
/// (`hirsel-core-rt` `host/darwin/sync.rs`) uses.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write_with(
        path,
        |file| file.write_all(bytes),
        #[cfg(hirsel_fault_laws)]
        None,
    )
}

#[cfg(hirsel_fault_laws)]
pub fn atomic_write_dev_state(
    path: &Path,
    bytes: &[u8],
    before_rename: fn() -> io::Result<()>,
) -> io::Result<()> {
    atomic_write_with(path, |file| file.write_all(bytes), Some(before_rename))
}

pub(crate) fn atomic_write_with(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    #[cfg(hirsel_fault_laws)] before_dev_rename: Option<fn() -> io::Result<()>>,
) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    write(file.as_file_mut())?;
    file.as_file().sync_all()?;
    let temp = file.into_temp_path();
    #[cfg(hirsel_fault_laws)]
    if let Some(before_rename) = before_dev_rename {
        before_rename()?;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the staged file is synced above and the parent directory is synced below"
    )]
    fs::rename(&temp, path)?;
    temp.keep()?;
    File::open(parent)?.sync_all()
}
