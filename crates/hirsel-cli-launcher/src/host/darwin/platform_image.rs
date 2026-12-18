//! The Darwin platform image: the embedded host section staged as an executable in a
//! private directory that lives as long as the image.

use std::io;
use std::os::fd::BorrowedFd;
use std::path::{Path, PathBuf};

use super::spawn::Spawned;
use crate::launcher::spawn::Prepared;

/// The section's bytes in a private directory, executed by path.
pub(crate) struct PlatformImage {
    _directory: tempfile::TempDir,
    program: PathBuf,
}

impl PlatformImage {
    /// The staged executable a child command names.
    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    /// Starts `prepared`, which names the staged executable, by path.
    pub(crate) fn start(&self, prepared: Prepared, cwd: BorrowedFd<'_>) -> io::Result<Spawned> {
        super::spawn::start(&prepared, cwd, None, false)
    }
}

/// The host section of the running executable, or `None` when it has none.
pub(crate) fn stage() -> io::Result<Option<PlatformImage>> {
    use object::{Object as _, ObjectSection as _, read::ReadCache};
    let image = ReadCache::new(hirsel_core_ids::launch::running_image()?);
    let image = object::File::parse(&image).map_err(io::Error::other)?;
    let section = match image.format() {
        object::BinaryFormat::Elf => ".hirsel_host",
        object::BinaryFormat::MachO => "__hirsel_host",
        _ => return Ok(None),
    };
    let Some(section) = image.section_by_name(section) else {
        return Ok(None);
    };
    let directory = tempfile::Builder::new()
        .prefix("hirsel-platform-")
        .tempdir()?;
    let program = directory.path().join("platform_main");
    hirsel_core_driver::executable::write(
        &program,
        section.data().map_err(io::Error::other)?,
        0o500,
    )?;
    Ok(Some(PlatformImage {
        _directory: directory,
        program,
    }))
}
