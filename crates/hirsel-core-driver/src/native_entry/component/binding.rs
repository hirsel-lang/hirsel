use super::{DATA_DECODE, check};
use crate::native::NativeOptions;
use hirsel_core_layout::Target;
use object::read::archive::ArchiveFile;
use sha2::{Digest, Sha256};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const TAG: &[u8] = b"HDWseal1";
pub(crate) const ARCHIVE: &str = "libhirsel_data_decode_component.a";

fn invalid(reason: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("data_decode component: {reason}"),
    )
}

fn binding(runtime: &[u8]) -> io::Result<&[u8]> {
    let archive = ArchiveFile::parse(runtime).map_err(invalid)?;
    let mut found = None;
    for member in archive.members() {
        let member = member.map_err(invalid)?;
        if member.name() != b"entry.c.pic.o" {
            continue;
        }
        let bytes = member.data(runtime).map_err(invalid)?;
        let mut offsets = bytes
            .windows(TAG.len())
            .enumerate()
            .filter_map(|(i, bytes)| (bytes == TAG).then_some(i + TAG.len()));
        let start = offsets.next().ok_or_else(|| invalid("missing seal"))?;
        if offsets.next().is_some() || found.is_some() {
            return Err(invalid("duplicate seal"));
        }
        found = Some(
            bytes
                .get(start..start + 96)
                .ok_or_else(|| invalid("truncated seal"))?,
        );
    }
    found.ok_or_else(|| invalid("missing entry"))
}

fn verify(target: &str, seal: &[u8], bytes: &[u8]) -> io::Result<()> {
    if seal[..32] != hirsel_core_check::validation::component_digest() {
        return Err(invalid("operation table mismatch"));
    }
    if seal[64..] != Sha256::digest(bytes)[..] {
        return Err(invalid("archive digest mismatch"));
    }
    let archive = ArchiveFile::parse(bytes).map_err(invalid)?;
    let mut members = archive.members();
    let member = members
        .next()
        .ok_or_else(|| invalid("empty archive"))?
        .map_err(invalid)?;
    if member.name() != b"hirsel_data_decode_component.o" || members.next().is_some() {
        return Err(invalid("expected one closed object"));
    }
    let object = member.data(bytes).map_err(invalid)?;
    if seal[32..64] != Sha256::digest(object)[..] {
        return Err(invalid("object digest mismatch"));
    }
    let target = Target::from_triple(target).ok_or_else(|| invalid("unknown target"))?;
    check(&DATA_DECODE, target, object).map_err(|why| invalid(format_args!("{why:?}")))
}

/// Installed runtime flavours share the component named by their seal.
/// Standalone build inputs carry the component beside the archive.
fn installed_target<'a>(runtime: &'a Path, target: &str) -> Option<&'a Path> {
    let directory = runtime.parent()?;
    let digest = hirsel_core_ids::hex::decode_lower_32(directory.file_name()?.to_str()?)?;
    let relative = hirsel_pkg::installed::registration::runtime_path(
        target,
        hirsel_core_ids::ContentHash(digest),
    );
    runtime.ends_with(relative).then_some(directory.parent()?)
}

fn shared_path(directory: &Path, digest: &[u8]) -> PathBuf {
    directory
        .join(hirsel_core_ids::hex::encode(digest))
        .join(ARCHIVE)
}

pub(crate) fn installed_path(directory: &Path, component: &[u8]) -> PathBuf {
    shared_path(directory, &Sha256::digest(component))
}

pub(crate) fn read(runtime: &Path, target: &str, bytes: &[u8]) -> io::Result<Vec<u8>> {
    let seal = binding(bytes)?;
    let path = match installed_target(runtime, target) {
        Some(directory) => shared_path(directory, &seal[64..]),
        None => runtime.with_file_name(ARCHIVE),
    };
    let component = std::fs::read(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    verify(target, seal, &component)?;
    Ok(component)
}

pub(crate) fn append(
    inputs: &mut Vec<PathBuf>,
    options: &NativeOptions,
) -> io::Result<Option<tempfile::NamedTempFile>> {
    let selected = options.linked_runtime()?;
    inputs.push(selected.to_owned());
    if installed_target(selected, &options.target).is_none()
        && !selected.with_file_name(ARCHIVE).try_exists()?
    {
        return Ok(None);
    }
    let runtime = crate::installation::read_runtime_archive(selected)?;
    let bytes = read(selected, &options.target, &runtime)?;
    // The linker must consume the exact bytes that passed verification.
    let mut file = tempfile::Builder::new().suffix(".a").tempfile()?;
    file.write_all(&bytes)?;
    inputs.push(file.path().to_owned());
    Ok(Some(file))
}
