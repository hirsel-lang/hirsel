use super::{BAD, FIXUP, object_error};
use object::elf::*;
use object::read::elf::{Dyn, ElfFile64, ProgramHeader};
use object::{Object, ObjectKind, ObjectSegment};
use std::collections::BTreeMap;

fn bytes<'a>(file: &ElfFile64<'a>, address: u64, length: u64) -> Result<&'a [u8], String> {
    address.checked_add(length).ok_or(FIXUP)?;
    for segment in file.segments() {
        if let Some(bytes) = segment.data_range(address, length).map_err(object_error)? {
            return Ok(bytes);
        }
    }
    Err(FIXUP.into())
}

// The loader uses PT_DYNAMIC even when the section table has been stripped.
pub(super) fn inspect(file: &ElfFile64<'_>, slot: Option<u64>) -> Result<Option<u64>, String> {
    let endian = file.endian();
    let mut tags = BTreeMap::new();
    let mut dynamic = false;
    let mut relro = false;
    let mut interpreter = false;
    for ph in file.elf_program_headers() {
        let start = ph.p_vaddr(endian);
        let end = start.checked_add(ph.p_memsz(endian)).ok_or(BAD)?;
        match ph.p_type(endian) {
            PT_INTERP => interpreter = true,
            PT_GNU_RELRO => {
                relro |= slot.is_some_and(|at| (start..(end & !4095)).contains(&at));
            }
            PT_DYNAMIC => {
                if dynamic
                    || ph.data(endian, file.data()).map_err(|_| BAD)?
                        != bytes(file, start, ph.p_filesz(endian))?
                {
                    return Err(FIXUP.into());
                }
                dynamic = true;
                for d in ph
                    .dynamic(endian, file.data())
                    .map_err(object_error)?
                    .ok_or(FIXUP)?
                {
                    let tag = d.d_tag(endian);
                    match tag {
                        DT_NULL => break,
                        DT_TEXTREL | DT_REL | DT_RELR | DT_ANDROID_REL | DT_ANDROID_RELA
                        | DT_ANDROID_RELR => return Err(FIXUP.into()),
                        DT_RELA | DT_RELASZ | DT_RELAENT | DT_JMPREL | DT_PLTREL | DT_PLTRELSZ => {
                            if tags.insert(tag.0, d.d_val(endian)).is_some() {
                                return Err(FIXUP.into());
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let mut resolved = None;
    for (table, size, kind, expected) in [
        (DT_RELA, DT_RELASZ, DT_RELAENT, 24),
        (DT_JMPREL, DT_PLTRELSZ, DT_PLTREL, DT_RELA.0 as u64),
    ] {
        let (Some(&base), Some(&len)) = (tags.get(&table.0), tags.get(&size.0)) else {
            if tags.contains_key(&table.0) || tags.contains_key(&size.0) {
                return Err(FIXUP.into());
            }
            continue;
        };
        if tags.get(&kind.0) != Some(&expected) || len % 24 != 0 {
            return Err(FIXUP.into());
        }
        for r in bytes(file, base, len)?.chunks_exact(24) {
            let at = u64::from_le_bytes(r[..8].try_into().unwrap());
            let info = u64::from_le_bytes(r[8..16].try_into().unwrap());
            let width = match info as u32 {
                t if t == R_AARCH64_TLSDESC.0 => 16,
                t if t == R_AARCH64_COPY.0 => return Err(FIXUP.into()),
                _ => 8,
            };
            let end = at.checked_add(width).ok_or(FIXUP)?;
            if !file.segments().any(|s| {
                s.address() <= at
                    && end <= s.address() + s.size()
                    && s.elf_program_header().p_flags(endian).0 & 3 == 2
            }) {
                return Err(FIXUP.into());
            }
            if let Some(slot) = slot
                && slot < end
                && at < slot.saturating_add(8)
            {
                if slot != at
                    || info != u64::from(R_AARCH64_RELATIVE.0)
                    || resolved.is_some()
                    || !interpreter
                {
                    return Err(FIXUP.into());
                }
                resolved = Some(u64::from_le_bytes(r[16..].try_into().unwrap()));
            }
        }
    }
    if let Some(at) = slot {
        let raw = bytes(file, at, 8)?;
        let immutable = file.segments().any(|s| {
            (s.address()..s.address() + s.size()).contains(&at)
                && s.elf_program_header().p_flags(endian).0 & 7 == 4
        });
        if !(immutable || relro && interpreter) {
            return Err(FIXUP.into());
        }
        if resolved.is_none() && file.kind() == ObjectKind::Executable {
            resolved = Some(u64::from_le_bytes(raw.try_into().unwrap()));
        }
    }
    Ok(resolved)
}
