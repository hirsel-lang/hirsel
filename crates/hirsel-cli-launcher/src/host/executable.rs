//! Files that are executed after they are written.
//!
//! Executing a file fails with ETXTBSY while any process holds it open for
//! writing. A writable descriptor opened in a multithreaded process is copied
//! into the child of every fork another thread makes before the child execs,
//! so a file written and then executed at once can be busy for a moment that
//! no `O_CLOEXEC` closes. The writer therefore runs on a thread with its own
//! descriptor table: no other thread's fork can copy its descriptor.
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub(crate) fn write(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                hirsel_host_tools::private_descriptors()?;
                let mut file = tempfile::NamedTempFile::new_in(parent)?;
                for chunk in bytes.chunks(256 << 10) {
                    file.write_all(chunk)?;
                }
                file.as_file()
                    .set_permissions(std::fs::Permissions::from_mode(mode))?;
                let (_, staged) = file.into_parts();
                hirsel_host_tools::durable_publish(&staged, path)?;
                staged.keep()?;
                Ok(())
            })
            .join()
            .map_err(|_| io::Error::other("the executable writer panicked"))?
    })
}
