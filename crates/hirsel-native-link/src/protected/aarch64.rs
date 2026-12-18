use super::{mapping, rx_bytes};
use hirsel_core_layout::Target;
use object::{File, Object, ObjectKind, ObjectSegment};

mod elf;
mod macho;
#[cfg(test)]
mod tests;

const BAD: &str = "invalid protected AArch64 call binding";
const FIXUP: &str = "unsupported protected load-time fixup";
const NOP: u32 = 0xd503201f;

fn object_error(e: object::Error) -> String {
    e.to_string()
}

pub(super) fn validate(file: &File<'_>) -> Result<(), String> {
    if !file.is_little_endian() || file.architecture() != object::Architecture::Aarch64 {
        return Err(BAD.into());
    }
    let page_mask = match file {
        File::Elf64(_) => 4095,
        File::MachO64(_) => 16383,
        _ => return Err(BAD.into()),
    };
    let mut ranges = Vec::new();
    for segment in file.segments() {
        let start = segment.address();
        let end = start.checked_add(segment.size()).ok_or(BAD)?;
        let (offset, len) = segment.file_range();
        if len > segment.size() || (len != 0 && (offset ^ start) & page_mask != 0) {
            return Err(BAD.into());
        }
        if start != end {
            ranges.push((start & !page_mask, end));
        }
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|w| w[0].1 > w[1].0) {
        return Err(BAD.into());
    }
    match (file, file.kind()) {
        (File::Elf64(f), ObjectKind::Executable | ObjectKind::Dynamic) if file.entry() != 0 => {
            elf::inspect(f, None).map(|_| ())
        }
        (File::MachO64(f), ObjectKind::Executable) => macho::inspect(f, None).map(|_| ()),
        _ => Err(BAD.into()),
    }
}

fn word(file: &File<'_>, pc: u64) -> Result<u32, String> {
    if !pc.is_multiple_of(4) {
        return Err(BAD.into());
    }
    Ok(u32::from_le_bytes(
        rx_bytes(file, pc, 4)?.try_into().unwrap(),
    ))
}

fn relative(pc: u64, bits: u32, width: u32, scale: u32) -> Result<u64, String> {
    let signed = ((bits << (32 - width)) as i32) >> (32 - width);
    pc.checked_add_signed(i64::from(signed) << scale)
        .ok_or_else(|| BAD.into())
}

fn adr(pc: u64, insn: u32, page: bool) -> Result<u64, String> {
    let bits = ((insn >> 3) & 0x1ffffc) | ((insn >> 29) & 3);
    if page {
        relative(pc & !4095, bits, 21, 12)
    } else {
        relative(pc, bits, 21, 0)
    }
}

fn address(file: &File<'_>, pc: u64, register: u32) -> Result<u64, String> {
    let first = word(file, pc)?;
    let next = pc.checked_add(4).ok_or(BAD)?;
    let second = word(file, next)?;
    if first == NOP && second & 0x9f00001f == 0x10000000 | register {
        return adr(next, second, false);
    }
    if first & 0x9f00001f != 0x90000000 | register {
        return Err(BAD.into());
    }
    let base = adr(pc, first, true)?;
    let imm = u64::from((second >> 10) & 4095);
    let operands = register << 5 | register;
    if second & 0xffc003ff == 0x91000000 | operands {
        return base.checked_add(imm).ok_or_else(|| BAD.into());
    }
    if second & 0xffc003ff != 0xf9400000 | operands {
        return Err(BAD.into());
    }
    let slot = Some(base.checked_add(imm * 8).ok_or(BAD)?);
    match file {
        File::Elf64(f) => elf::inspect(f, slot),
        File::MachO64(f) => macho::inspect(f, slot),
        _ => Err(BAD.into()),
    }?
    .ok_or_else(|| FIXUP.into())
}

// Only an IP0 range-extension veneer is transparent at an AAPCS64 call boundary.
fn branch(file: &File<'_>, pc: u64, host: Option<u64>) -> Result<u64, String> {
    let insn = word(file, pc)?;
    if insn >> 26 != if host.is_none() { 0b100101 } else { 0b000101 } {
        return Err(BAD.into());
    }
    let to = relative(pc, insn, 26, 2)?;
    if Some(to) != host && word(file, to)? & 0x9f00001f == 0x90000010 {
        if word(file, to.checked_add(8).ok_or(BAD)?)? != 0xd61f0200 {
            return Err(BAD.into());
        }
        return address(file, to, 16);
    }
    Ok(to)
}

pub(super) fn verify(
    target: Target,
    image: &[u8],
    site: u64,
    host: u64,
    unit: &[u8],
) -> Result<(), String> {
    let file = File::parse(image).map_err(object_error)?;
    validate(&file)?;
    let thunk = branch(&file, site, None)?;
    let row = address(&file, thunk, 1)?;
    if branch(&file, thunk.checked_add(8).ok_or(BAD)?, Some(host))? != host {
        return Err(BAD.into());
    }
    word(&file, host)?;
    let offset = u64::from_le_bytes(unit.get(80..88).ok_or(BAD)?.try_into().unwrap());
    mapping(
        &file,
        target,
        unit,
        row,
        row.checked_add(offset).ok_or(BAD)?,
    )
}
