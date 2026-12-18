use crate::{Fixup, Kind};
use hirsel_core_layout::Arch;

/// `base + addend`, when it is inside a section of `length` bytes or one past its end.
fn inside(base: u64, length: usize, addend: i64) -> Option<u64> {
    (0..=length as i64)
        .contains(&addend)
        .then(|| base + addend as u64)
}

fn word(bytes: &mut [u8], site: usize) -> Option<&mut [u8; 4]> {
    bytes.get_mut(site..)?.first_chunk_mut()
}

/// Text bytes `[origin, origin + bytes.len())` of a section `logical` bytes long
/// that will run at `at + origin`. A whole section is the window at origin 0.
pub struct TextWindow<'a> {
    pub bytes: &'a mut [u8],
    pub origin: usize,
    pub logical: usize,
    pub at: u64,
}

#[inline]
fn in_text(arch: Arch, text: &mut TextWindow<'_>, d: u64, data: usize, fixup: Fixup) -> Option<()> {
    let to = inside(d, data, fixup.addend)?;
    let site = fixup.site as usize;
    let local = site.checked_sub(text.origin)?;
    let p = text.at + site as u64;
    match arch {
        Arch::X86_64 => match fixup.kind {
            Kind::Rel32Data => {
                let bias = usize::from(fixup.bias);
                // The field follows a ModRM byte that names `[rip + disp32]`.
                let form = local.checked_sub(1).and_then(|at| text.bytes.get(at))? & 0xc7 == 0x05;
                if !(4..=8).contains(&bias) || site + bias > text.logical || !form {
                    return None;
                }
                let value = i32::try_from(to as i64 - (p as i64 + bias as i64)).ok()?;
                *word(text.bytes, local)? = value.to_le_bytes();
            }
            Kind::Abs64Text
            | Kind::Abs64Data
            | Kind::Rel64Text
            | Kind::PageData
            | Kind::Low12AddData
            | Kind::Low12LoadData => return None,
        },
        Arch::Aarch64 => {
            if fixup.bias != 0 || site % 4 != 0 {
                return None;
            }
            let field = word(text.bytes, local)?;
            let old = u32::from_le_bytes(*field);
            let new = fixup.kind.patch_aarch64(old, p, to)?;
            *field = new.to_le_bytes();
        }
    }
    Some(())
}

/// The bytes a text fixup at `site` reads or writes besides its own field start:
/// x86 checks the ModRM byte before its 4-byte field. A window boundary inside
/// `[site - before, site + 4)` cannot be cut.
pub fn text_footprint(arch: Arch, site: u32) -> std::ops::Range<u64> {
    let before = match arch {
        Arch::X86_64 => 1,
        Arch::Aarch64 => 0,
    };
    u64::from(site).saturating_sub(before)..u64::from(site) + 4
}

#[inline]
fn in_data(data: &mut [u8], t: u64, d: u64, text: usize, fixup: Fixup) -> Option<()> {
    let value = match fixup.kind {
        Kind::Abs64Text => inside(t, text, fixup.addend)?,
        Kind::Abs64Data => inside(d, data.len(), fixup.addend)?,
        Kind::Rel64Text => {
            inside(t, text, fixup.addend)?.wrapping_sub(d.wrapping_add(u64::from(fixup.site)))
        }
        Kind::Rel32Data | Kind::PageData | Kind::Low12AddData | Kind::Low12LoadData => return None,
    };
    if fixup.bias != 0 {
        return None;
    }
    let field: &mut [u8; 8] = data.get_mut(fixup.site as usize..)?.first_chunk_mut()?;
    *field = value.to_le_bytes();
    Some(())
}

/// Patch the text window for data at `d` of `data` bytes with `fixups`, each named
/// by its index in the text table. The first refused fixup is returned.
pub fn apply_text(
    arch: Arch,
    mut text: TextWindow<'_>,
    (d, data): (u64, usize),
    fixups: impl Iterator<Item = (u32, Fixup)>,
) -> Result<(), u32> {
    for (index, fixup) in fixups {
        in_text(arch, &mut text, d, data, fixup).ok_or(index)?;
    }
    Ok(())
}

/// Patch `data`, which will sit at `d`, for text of `text` bytes at `t`. Its
/// fixups are named from `first`, the text table's length.
pub fn apply_data(
    (data, d): (&mut [u8], u64),
    (t, text): (u64, usize),
    data_fixups: impl Iterator<Item = Fixup>,
    first: u32,
) -> Result<(), u32> {
    for (index, fixup) in (first..).zip(data_fixups) {
        in_data(data, t, d, text, fixup).ok_or(index)?;
    }
    Ok(())
}

/// Patch `text`, which will run at address `t`, and `data`, which will sit at `d`. A
/// refused fixup is named by its index, the text table's records first.
pub fn apply(
    arch: Arch,
    (text, t): (&mut [u8], u64),
    (data, d): (&mut [u8], u64),
    text_fixups: impl Iterator<Item = Fixup>,
    data_fixups: impl Iterator<Item = Fixup>,
) -> Result<(), u32> {
    let logical = text.len();
    let mut count = 0u32;
    let indexed = text_fixups.map(|fixup| {
        count += 1;
        (count - 1, fixup)
    });
    let window = TextWindow {
        bytes: text,
        origin: 0,
        logical,
        at: t,
    };
    apply_text(arch, window, (d, data.len()), indexed)?;
    apply_data((data, d), (t, logical), data_fixups, count)
}
