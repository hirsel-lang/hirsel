//! Build a position-independent unit once. Its internal linker runs before
//! qualification. The application linker receives no internal relocations.
use crate::module_link::{self, Root};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::{Arch, ObjectFormat, Target};
use hirsel_mod::{Header, Kind};
use object::{Object, ObjectSegment, ObjectSymbol, SegmentFlags};

mod aarch64;

pub const ALIGN: usize = 4096;
pub const ENTRY: &str = "hirsel_protected_kernel";
const ROW: usize = 160;
const MAGIC: &[u8] = b"HIRSEL-PRIVATE\x00\x01";

pub fn build(header: Header, object: &[u8], row: &[u8], contract: &str) -> Result<Vec<u8>, String> {
    if row.len() != ROW || row[72..96] != [0; 24] {
        return Err("invalid protected input row".into());
    }
    let file = object::File::parse(object).map_err(|e| e.to_string())?;
    for symbol in file.symbols() {
        if symbol.is_undefined() && !symbol.name_bytes().map_err(|e| e.to_string())?.is_empty() {
            return Err(format!(
                "undefined protected reference {}",
                symbol.name().unwrap_or("?")
            ));
        }
    }
    let root = Root {
        role: hirsel_mod::EntryRole::Program,
        identity: ContentHash(row[128..].try_into().unwrap()),
        signature: header.abi,
        symbol: ENTRY,
        descriptor: None,
        waits: false,
    };
    let mut image = module_link::link_component(header, object, root)?;
    if !image.imports.is_empty()
        || image.header.text_align as usize > ALIGN
        || image.header.data_align as usize > ALIGN
        || image.entries.len() != 1
        || image.entries[0].text as usize >= image.text.len()
        || image.data_fixups.iter().any(|f| f.kind != Kind::Rel64Text)
        || image
            .text_fixups
            .iter()
            .any(|f| f.addend < hirsel_mod::SLOTS as i64)
    {
        return Err(format!(
            "unclosed protected component ({} imports, alignments {}/{}, {} entries, absolute data {:?}, external slot {:?})",
            image.imports.len(),
            image.header.text_align,
            image.header.data_align,
            image.entries.len(),
            image.data_fixups.iter().find(|f| f.kind != Kind::Rel64Text),
            image
                .text_fixups
                .iter()
                .find(|f| f.addend < hirsel_mod::SLOTS as i64)
        ));
    }
    let text_at = (ROW + MAGIC.len() + contract.len() + 1).next_multiple_of(ALIGN);
    let data_at = (text_at + image.text.len()).next_multiple_of(ALIGN);
    let mut data = vec![0; hirsel_mod::SLOTS];
    data.extend_from_slice(&image.data);
    hirsel_mod::fixup::apply(
        header.target.arch(),
        (&mut image.text, text_at as u64),
        (&mut data, data_at as u64),
        image.text_fixups.into_iter(),
        image.data_fixups.into_iter(),
    )
    .map_err(|n| format!("unresolved protected reference {n}"))?;
    let entry = text_at + image.entries[0].text as usize;
    let size = data_at + data.len();
    let mut unit = Vec::with_capacity(size);
    unit.extend_from_slice(&row[..72]);
    unit.extend_from_slice(&(size as u64).to_le_bytes());
    unit.extend_from_slice(&(entry as u64).to_le_bytes());
    unit.extend_from_slice(&row[88..]);
    unit.extend_from_slice(MAGIC);
    unit.extend_from_slice(contract.as_bytes());
    unit.push(b'\n');
    unit.resize(text_at, 0);
    unit.extend_from_slice(&image.text);
    unit.resize(data_at, 0);
    unit.extend_from_slice(&data);
    Ok(unit)
}

fn rx(flags: SegmentFlags) -> bool {
    match flags {
        SegmentFlags::Elf { p_flags, .. } => p_flags.0 & 7 == 5,
        SegmentFlags::MachO { initprot, .. } => {
            initprot.contains(object::macho::VM_PROT_READ)
                && initprot.contains(object::macho::VM_PROT_EXECUTE)
                && !initprot.contains(object::macho::VM_PROT_WRITE)
        }
        _ => false,
    }
}

/// The row and invocation addresses must come from the binding being
/// checked. A matching copy elsewhere in the image is irrelevant.
pub fn verify_mapping(
    target: Target,
    image: &[u8],
    unit: &[u8],
    row: u64,
    invocation: u64,
) -> Result<(), String> {
    let file = object::File::parse(image).map_err(|e| e.to_string())?;
    match target {
        Target::Aarch64Linux | Target::Aarch64Darwin => aarch64::validate(&file)?,
        Target::X86_64Linux | Target::Aarch64Ios | Target::Aarch64IosSim => {}
    }
    mapping(&file, target, unit, row, invocation)
}

fn mapping(
    file: &object::File<'_>,
    target: Target,
    unit: &[u8],
    row: u64,
    invocation: u64,
) -> Result<(), String> {
    let bad = "invalid protected invocation or mapping";
    let arch = match target.arch() {
        Arch::X86_64 => object::Architecture::X86_64,
        Arch::Aarch64 => object::Architecture::Aarch64,
    };
    let format = match target.object_format() {
        ObjectFormat::Elf => object::BinaryFormat::Elf,
        ObjectFormat::MachO => object::BinaryFormat::MachO,
    };
    if !file.is_64()
        || !file.is_little_endian()
        || file.architecture() != arch
        || file.format() != format
        || unit.len() < ROW
        || !row.is_multiple_of(ALIGN as u64)
        || unit[88..96] != [0; 8]
    {
        return Err(bad.into());
    }
    let length = u64::from_le_bytes(unit[72..80].try_into().unwrap());
    let offset = u64::from_le_bytes(unit[80..88].try_into().unwrap());
    if length > 64 * 1024 * 1024
        || length != unit.len() as u64
        || !(ALIGN as u64..length).contains(&offset)
        || row.checked_add(offset) != Some(invocation)
    {
        return Err(bad.into());
    }
    match target.arch() {
        Arch::Aarch64
            if !invocation.is_multiple_of(4)
                || length - offset < 4
                || !unit[ROW..].starts_with(MAGIC) =>
        {
            return Err(bad.into());
        }
        Arch::Aarch64 | Arch::X86_64 => {}
    }
    if rx_bytes(file, row, length)? != unit {
        return Err(bad.into());
    }
    Ok(())
}

fn rx_bytes<'a>(file: &object::File<'a>, address: u64, length: u64) -> Result<&'a [u8], String> {
    let bad = "invalid protected invocation or mapping";
    let end = address.checked_add(length).ok_or(bad)?;
    let mut found = None;
    for segment in file.segments() {
        let start = segment.address();
        let limit = start.checked_add(segment.size()).ok_or(bad)?;
        if end <= start || limit <= address {
            continue;
        }
        if found.is_some() || !rx(segment.flags()) || address < start || end > limit {
            return Err(bad.into());
        }
        found = segment
            .data_range(address, length)
            .map_err(|e| e.to_string())?;
        if found.is_none() {
            return Err(bad.into());
        }
    }
    if file
        .dynamic_relocations()
        .is_some_and(|mut relocs| relocs.any(|(at, _)| at < end && at.saturating_add(8) > address))
    {
        return Err(bad.into());
    }
    found.ok_or_else(|| bad.into())
}

/// Verify a retained call-site address against the selected unit after finalization.
/// This checks linked bytes only. Target admission and evidence selection belong to the driver.
pub fn verify_call_for(
    target: Target,
    image: &[u8],
    site: u64,
    host: u64,
    unit: &[u8],
) -> Result<(), String> {
    match target {
        Target::X86_64Linux => verify_call(image, site, host, unit),
        Target::Aarch64Linux | Target::Aarch64Darwin => {
            aarch64::verify(target, image, site, host, unit)
        }
        Target::Aarch64Ios | Target::Aarch64IosSim => {
            Err("unsupported protected executable".into())
        }
    }
}

/// Follow the actual x86-64 call, then the SysV sret thunk's row operand
/// and tail jump. Only the original relocation owner and host need symbols
/// before stripping. No address is inferred from a search for component bytes.
pub fn verify_call(image: &[u8], site: u64, host: u64, unit: &[u8]) -> Result<(), String> {
    let bad = "invalid protected call binding";
    let file = object::File::parse(image).map_err(|e| e.to_string())?;
    let relative = |ip: u64, len: u64, field: &[u8]| {
        let delta = i32::from_le_bytes(field.try_into().unwrap());
        ip.checked_add(len)
            .and_then(|next| next.checked_add_signed(i64::from(delta)))
            .ok_or(bad)
    };
    let call = rx_bytes(&file, site, 5)?;
    if call[0] != 0xe8 {
        return Err(bad.into());
    }
    let thunk = relative(site, 5, &call[1..])?;
    let code = rx_bytes(&file, thunk, 12)?;
    if code[..3] != [0x48, 0x8d, 0x15]
        || code[7] != 0xe9
        || relative(thunk, 12, &code[8..])? != host
    {
        return Err(bad.into());
    }
    rx_bytes(&file, host, 1)?;
    let row = relative(thunk, 7, &code[3..7])?;
    let offset = u64::from_le_bytes(unit.get(80..88).ok_or(bad)?.try_into().unwrap());
    verify_mapping(
        Target::X86_64Linux,
        image,
        unit,
        row,
        row.checked_add(offset).ok_or(bad)?,
    )
}

/// Require an exact, duplicate-free set of components in the loaded bands.
/// The host separately authenticates the argument before it computes and
/// calls the sole entry, including on a stripped image.
pub fn verify_set(target: Target, image: &[u8], units: &[&[u8]]) -> Result<(), String> {
    let bad = "missing, duplicate or unaccounted protected mapping";
    let mut missing = std::collections::BTreeMap::new();
    for &unit in units {
        if unit.len() < ROW + MAGIC.len()
            || !unit[ROW..].starts_with(MAGIC)
            || missing.insert(&unit[96..ROW], unit).is_some()
        {
            return Err(bad.into());
        }
    }
    let mut scan =
        |data: &[u8], base: u64, slab: Option<&hirsel_mod::slab::Image>| -> Result<(), String> {
            let first = (0u64.wrapping_sub(base) & 7) as usize;
            for at in (first..data.len().saturating_sub(ROW + MAGIC.len() - 1)).step_by(8) {
                if !data[at + ROW..].starts_with(MAGIC) {
                    continue;
                }
                let unit = missing.remove(&data[at + 96..at + ROW]).ok_or(bad)?;
                let address = base.checked_add(at as u64).ok_or(bad)?;
                let end = at.checked_add(unit.len()).ok_or(bad)?;
                if data.get(at..end) != Some(unit) || !address.is_multiple_of(ALIGN as u64) {
                    return Err(bad.into());
                }
                let length = u64::from_le_bytes(unit[72..80].try_into().unwrap());
                let offset = u64::from_le_bytes(unit[80..88].try_into().unwrap());
                if length != unit.len() as u64
                    || length > 64 * 1024 * 1024
                    || !(ALIGN as u64..length).contains(&offset)
                    || unit[88..96] != [0; 8]
                {
                    return Err(bad.into());
                }
                if let Some(slab) = slab {
                    if slab.text_fixups.iter().any(|f| {
                        (f.site as usize) < end && f.site as usize + f.kind.width() as usize > at
                    }) {
                        return Err("load-time fixup touches protected slab text".into());
                    }
                } else {
                    verify_mapping(
                        target,
                        image,
                        unit,
                        address,
                        address.checked_add(offset).ok_or(bad)?,
                    )?;
                }
            }
            Ok(())
        };
    if let Some(start) = hirsel_mod::slab::image_start(image) {
        let slab = hirsel_mod::slab::Image::parse(&image[start..])?;
        if slab.target != target
            || slab.text_align < ALIGN as u32
            || slab.data.windows(MAGIC.len()).any(|w| w == MAGIC)
        {
            return Err(bad.into());
        }
        scan(&slab.text, 0, Some(&slab))?;
    } else {
        let file = object::File::parse(image).map_err(|e| e.to_string())?;
        for segment in file.segments() {
            scan(
                segment.data().map_err(|e| e.to_string())?,
                segment.address(),
                None,
            )?;
        }
    }
    if !missing.is_empty() {
        return Err(bad.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use object::write::{Object, Symbol, SymbolSection};
    use object::{
        Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
    };
    fn build_unit(undefined: bool) -> Result<Vec<u8>, String> {
        let mut object = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
        let text = object.add_section(vec![], b".text".to_vec(), SectionKind::Text);
        object.append_section_data(text, &[0x31, 0xc0, 0xc3], 16);
        let mut define = |name: &str, section| {
            object.add_symbol(Symbol {
                name: name.as_bytes().to_vec(),
                value: 0,
                size: 3,
                kind: SymbolKind::Text,
                scope: SymbolScope::Linkage,
                weak: false,
                section,
                flags: SymbolFlags::None,
            })
        };
        define(ENTRY, SymbolSection::Section(text));
        if undefined {
            define("unreviewed", SymbolSection::Undefined);
        }
        let id = ContentHash([1; 32]);
        let header = Header {
            target: Target::X86_64Linux,
            backend: hirsel_mod::Backend::Llvm,
            policy: 0,
            abi: id,
            compiler: id,
            coreir: id,
            text_align: 0,
            data_align: 0,
            density: hirsel_mod::Density::Packed,
        };
        build(header, &object.write().unwrap(), &[0; ROW], "synthetic")
    }
    fn stripped(unit: &[u8], address: u64) -> Vec<u8> {
        let mut image = vec![0; ALIGN];
        image[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        for (i, v) in [(16, 2u16), (18, 62), (52, 64), (54, 56), (56, 1), (58, 64)] {
            image[i..i + 2].copy_from_slice(&v.to_le_bytes());
        }
        for (i, v) in [(20, 1u32), (64, 1), (68, 5)] {
            image[i..i + 4].copy_from_slice(&v.to_le_bytes());
        }
        for (i, v) in [
            (32, 64),
            (72, ALIGN as u64),
            (80, address),
            (96, unit.len() as u64),
            (104, unit.len() as u64),
            (112, ALIGN as u64),
        ] {
            image[i..i + 8].copy_from_slice(&v.to_le_bytes());
        }
        image.extend_from_slice(unit);
        image
    }

    #[test]
    fn stripped_mappings_move_as_one_and_bind_the_actual_entry() {
        let unit = build_unit(false).unwrap();
        let delta = u64::from_le_bytes(unit[80..88].try_into().unwrap());
        assert_eq!(
            &unit[delta as usize..delta as usize + 3],
            &[0x31, 0xc0, 0xc3]
        );
        let target = Target::X86_64Linux;
        for address in [0x10000, 0x80000] {
            let mut image = stripped(&unit, address);
            image[200] = 123;
            verify_set(target, &image, &[&unit]).unwrap();
            assert!(verify_mapping(target, &image, &unit, address, address + delta + 1).is_err());
            assert!(
                verify_mapping(
                    target,
                    &image,
                    &unit,
                    address + ALIGN as u64,
                    address + delta
                )
                .is_err()
            );
            assert!(verify_set(Target::Aarch64Linux, &image, &[&unit]).is_err());
            image[68] = 7;
            assert!(verify_set(target, &image, &[&unit]).is_err());
            image[68] = 5;
            image[ALIGN + delta as usize] ^= 1;
            image.extend_from_slice(&unit);
            assert!(verify_set(target, &image, &[&unit]).is_err());
        }
    }
    #[test]
    fn stripped_calls_cannot_exchange_two_present_components() {
        let first = build_unit(false).unwrap();
        let mut second = first.clone();
        second[96] = 1;
        let base = 0x10000_u64;
        let mut text = vec![0xcc; ALIGN];
        let first_at = text.len();
        text.extend_from_slice(&first);
        text.resize(text.len().next_multiple_of(ALIGN), 0);
        let second_at = text.len();
        text.extend_from_slice(&second);
        let host = 128;
        text[host] = 0xc3;
        let rel = |text: &mut [u8], at: usize, target: usize| {
            let displacement = (target as i32 - at as i32 - 4).to_le_bytes();
            text[at..at + 4].copy_from_slice(&displacement);
        };
        for (site, thunk, row) in [(0, 64, first_at), (16, 80, second_at)] {
            text[site] = 0xe8;
            rel(&mut text, site + 1, thunk);
            text[thunk..thunk + 3].copy_from_slice(&[0x48, 0x8d, 0x15]);
            rel(&mut text, thunk + 3, row);
            text[thunk + 7] = 0xe9;
            rel(&mut text, thunk + 8, host);
        }
        let verify = |text: &[u8], valid: bool| {
            let image = stripped(text, base);
            verify_set(Target::X86_64Linux, &image, &[&first, &second]).unwrap();
            for (offset, unit) in [(0, &first), (16, &second)] {
                let result = verify_call(&image, base + offset, base + host as u64, unit);
                if valid {
                    result.unwrap();
                } else {
                    assert_eq!(
                        result.unwrap_err(),
                        "invalid protected invocation or mapping"
                    );
                }
            }
        };
        verify(&text, true);
        let mut swapped = text.clone();
        rel(&mut swapped, 1, 80);
        rel(&mut swapped, 17, 64);
        verify(&swapped, false);
        let mut operands = text.clone();
        rel(&mut operands, 67, second_at);
        rel(&mut operands, 83, first_at);
        verify(&operands, false);
        for at in [0, 64, 66, 71, 72] {
            let mut changed = text.clone();
            changed[at] ^= 1;
            assert_eq!(
                verify_call(&stripped(&changed, base), base, base + host as u64, &first)
                    .unwrap_err(),
                "invalid protected call binding"
            );
        }
    }

    #[test]
    fn unaccounted_reference_is_refused_at_toolchain_link() {
        assert_eq!(
            build_unit(true).unwrap_err(),
            "undefined protected reference unreviewed"
        );
    }
}
