use hirsel_tape_format::ReadError;
use std::{fs::File, io, path::Path};

#[path = "tape_portable.rs"]
pub mod portable;

fn damaged(error: impl std::fmt::Debug) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("tape: {error:?}"))
}
pub fn block_error(error: ReadError<io::Error>) -> io::Error {
    match error {
        ReadError::Source(e) => e,
        ReadError::Format(stop) => damaged(stop),
    }
}

fn write_staged_noclobber<T, E: From<io::Error>>(
    destination: &Path,
    write: impl FnOnce(&mut File) -> Result<T, E>,
) -> Result<T, E> {
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    let result = write(staged.as_file_mut())?;
    let (_, staged) = staged.into_parts();
    hirsel_host_tools::durable_publish_new(&staged, destination)?;
    staged.keep().map_err(io::Error::from)?;
    Ok(result)
}
