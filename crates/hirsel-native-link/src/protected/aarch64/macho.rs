use super::{BAD, FIXUP, object_error};
use object::macho::*;
use object::read::macho::{Fixup, MachOFile64};
use object::{Object, ObjectSegment};

pub(super) fn inspect(file: &MachOFile64<'_>, slot: Option<u64>) -> Result<Option<u64>, String> {
    let endian = file.endian();
    let mut base = None;
    for segment in file.segments() {
        let raw = segment.macho_segment();
        let executable = raw.initprot.get(endian).contains(VM_PROT_EXECUTE);
        if segment.name().map_err(object_error)? == Some("__TEXT") {
            if !executable
                || raw.maxprot.get(endian).contains(VM_PROT_WRITE)
                || segment.file_range().0 != 0
                || base.replace(segment.address()).is_some()
            {
                return Err(BAD.into());
            }
        } else if executable {
            return Err(BAD.into());
        }
    }
    let base = base.ok_or(BAD)?;
    let mut macos = false;
    let mut chained = false;
    let mut resolved = None;
    for command in file.macho_load_commands().map_err(object_error)? {
        let command = command.map_err(object_error)?;
        if let Some((version, _)) = command.build_version(endian).map_err(object_error)? {
            if macos || version.platform.get(endian) != PLATFORM_MACOS {
                return Err(BAD.into());
            }
            macos = true;
        }
        if let Some(info) = command.dyld_info().map_err(object_error)?
            && [
                info.rebase_size,
                info.bind_size,
                info.weak_bind_size,
                info.lazy_bind_size,
            ]
            .iter()
            .any(|size| size.get(endian) != 0)
        {
            return Err(FIXUP.into());
        }
        if let Some(table) = command.dysymtab().map_err(object_error)?
            && (table.nextrel.get(endian) != 0 || table.nlocrel.get(endian) != 0)
        {
            return Err(FIXUP.into());
        }
        let Some(data) = command.dyld_chained_fixups().map_err(object_error)? else {
            continue;
        };
        if chained {
            return Err(FIXUP.into());
        }
        chained = true;
        let chains = data
            .chained_fixups(endian, file.data())
            .map_err(object_error)?;
        for chain in chains.segments(endian).map_err(object_error)? {
            let chain = chain.map_err(object_error)?;
            let segment = file.segments().nth(chain.index() as usize).ok_or(FIXUP)?;
            let raw = segment.macho_segment();
            if raw.initprot.get(endian).contains(VM_PROT_EXECUTE)
                || base.checked_add(chain.header().segment_offset.get(endian))
                    != Some(segment.address())
            {
                return Err(FIXUP.into());
            }
            let bytes = segment.data().map_err(object_error)?;
            for fixup in chain.fixups(endian, base, bytes) {
                let (offset, action) = fixup.map_err(object_error)?;
                let at = segment.address().checked_add(offset).ok_or(FIXUP)?;
                if let Some(slot) = slot
                    && at.abs_diff(slot) < 8
                {
                    let Fixup::Rebase(pointer) = action else {
                        return Err(FIXUP.into());
                    };
                    if at != slot
                        || resolved.is_some()
                        || pointer.auth.is_some()
                        || segment.name().map_err(object_error)? != Some("__DATA_CONST")
                        || !raw.flags.get(endian).contains(SG_READ_ONLY)
                    {
                        return Err(FIXUP.into());
                    }
                    resolved = Some(base.checked_add(pointer.target_offset).ok_or(FIXUP)?);
                }
            }
        }
    }
    if !macos {
        return Err(BAD.into());
    }
    Ok(resolved)
}
