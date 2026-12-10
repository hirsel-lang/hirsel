//! A registration stores each runtime archive at `runtime/<target>/<digest>/`
//! (`installation::stage_product`). Only a runtime selected from that
//! registration carries an expected digest.
use hirsel_core_ids::ContentHash;
use std::io;
use std::path::Path;

pub(super) fn require(
    path: &Path,
    expected: Option<ContentHash>,
    found: ContentHash,
) -> io::Result<()> {
    if let Some(registered) = expected
        && registered != found
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "installed runtime archive {} digest mismatch: registered {registered}, found {found}",
                path.display(),
            ),
        ));
    }
    Ok(())
}

pub(crate) fn check(path: &Path, expected: ContentHash) -> io::Result<()> {
    super::recorded_input(path, &super::recipes()?, Some(expected)).map(drop)
}
