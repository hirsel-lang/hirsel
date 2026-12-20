use std::{fs::File, io, path::Path};

#[cfg(target_os = "linux")]
use std::os::fd::AsFd;

#[cfg(target_os = "linux")]
fn opened(file: &File) -> io::Result<Option<&'static str>> {
    hirsel_rt_host::host::linux::wsl_mount::windows_backed(file.as_fd())
}

#[cfg(not(target_os = "linux"))]
fn opened(_: &File) -> io::Result<Option<&'static str>> {
    Ok(None)
}

pub fn reject_opened(path: &Path, use_for: &str, directory: &File) -> io::Result<()> {
    reject(path, use_for, opened(directory)?)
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
