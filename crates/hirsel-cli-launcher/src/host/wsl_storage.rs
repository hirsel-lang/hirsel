use std::{fs::File, io, path::Path};

#[cfg(target_os = "linux")]
use std::os::{fd::AsFd, unix::fs::OpenOptionsExt};

#[cfg(target_os = "linux")]
fn inspect_destination(path: &Path) -> io::Result<Option<&'static str>> {
    for parent in path.ancestors() {
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        match File::options()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
            .open(parent)
        {
            Ok(dir) => return opened(&dir),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Ok(None),
        }
    }
    Ok(None)
}

#[cfg(not(target_os = "linux"))]
fn inspect_destination(_: &Path) -> io::Result<Option<&'static str>> {
    Ok(None)
}

#[cfg(target_os = "linux")]
fn opened(file: &File) -> io::Result<Option<&'static str>> {
    hirsel_rt_host::host::linux::wsl_mount::windows_backed(file.as_fd())
}

#[cfg(not(target_os = "linux"))]
fn opened(_: &File) -> io::Result<Option<&'static str>> {
    Ok(None)
}

pub fn reject_destination(path: &Path, use_for: &str) -> io::Result<()> {
    reject(path, use_for, inspect_destination(path)?)
}

pub fn reject_opened(path: &Path, use_for: &str, directory: &File) -> io::Result<()> {
    reject(path, use_for, opened(directory)?)
}

pub(crate) fn create_store_dir_all(path: &Path) -> io::Result<()> {
    use rustix::fs::{Mode, OFlags, open};

    reject_destination(path, "Store")?;
    std::fs::create_dir_all(path)?;
    let dir = open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    reject_opened(path, "Store", &File::from(dir))
}

fn reject(path: &Path, use_for: &str, mount: Option<&str>) -> io::Result<()> {
    if let Some(kind) = mount {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "Cannot write {use_for} at {} on a Windows-backed WSL mount ({kind}). Use a directory under ~/src on the distro filesystem.",
                path.display()
            ),
        ));
    }
    Ok(())
}
