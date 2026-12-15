//! A registration stores each runtime archive at `runtime/<target>/<digest>/`
//! (`installation::stage_product`). Only a runtime selected from that
//! registration carries an expected digest.
use super::{LinkRecipe, RuntimeSlots, Toolchain};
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

pub(crate) fn native_toolchain(
    options: &crate::native::NativeOptions,
) -> io::Result<(Toolchain, LinkRecipe)> {
    let (mut toolchain, recipe) = super::toolchain_for_runtime(
        &options.link,
        &options.target,
        &options.runtime,
        options.registered_runtime_digest,
    )?;
    if let RuntimeSlots::Split(twin) = &options.contained_runtime {
        let content = twin
            .as_ref()
            .map(|archive| {
                super::recorded_input(&archive.path, &super::recipes()?, archive.registered)
                    .map(|seen| seen.content)
            })
            .transpose()?;
        toolchain.contained = RuntimeSlots::Split(content);
        toolchain.image = ContentHash::of_parts(
            "hirsel.toolchain-runtime-pair.v1",
            [
                &toolchain.image.0[..],
                content.as_ref().map_or(&[][..], |hash| &hash.0[..]),
            ],
        );
    }
    Ok((toolchain, recipe))
}
