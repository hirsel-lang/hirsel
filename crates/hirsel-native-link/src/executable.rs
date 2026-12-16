use crate::module_link::{ExecutableAtoms, LinkMember};
use hirsel_core_layout::{Arch, Target};
use object::elf::{self, ProgramHeader64, SectionHeader64};
use object::pod::{bytes_of, bytes_of_slice};
use object::read::elf::ElfFile64;
use object::{LittleEndian as Le, Object as _, ObjectSection as _, ObjectSymbol as _};
use std::io::{self, Error};
use std::sync::Arc;
mod frames;
mod relocations;
mod sections;

const NAMES: &str = ".hirsel_host_names";
const IMPORTS: &str = "__hirsel_atom_host_imports";
const DATA: &str = ".hirsel_atom_data";
pub(crate) fn named_data(label: &str) -> bool {
    label == ".hirsel_launch" || label == hirsel_core_layout::source_positions::ELF_SECTION
}

/// This PROGBITS reservation starts at the end of the host RELRO. Each
/// application's immutable prefix can therefore extend that same protection.
pub const HOST_LAYOUT: &str = "SECTIONS { .hirsel_atom_data ALIGN(ADDR(.relro_padding) + SIZEOF(.relro_padding), CONSTANT(MAXPAGESIZE)) : { *(.hirsel_atom_data) } } INSERT AFTER .relro_padding;";

pub fn data_capacity(atoms: &ExecutableAtoms) -> usize {
    (atoms.image.imports.len() * 8 + atoms.image.data.len())
        .max(65536)
        .next_power_of_two()
}
const ENTRY: &str = ".hirsel_host_entry";
type Elf<'a> = ElfFile64<'a, Le>;
type Program = ProgramHeader64<Le>;
type Section = SectionHeader64<Le>;

pub fn host_object(
    target: Target,
    demands: &[&str],
    imports: &[String],
    capacity: usize,
    align: u64,
) -> io::Result<Vec<u8>> {
    use object::write::{Object, Relocation, Symbol, SymbolSection};
    use object::{
        Architecture, BinaryFormat, Endianness, RelocationFlags, SectionKind, SymbolFlags,
        SymbolKind, SymbolScope,
    };
    let (arch, pointer) = match target.arch() {
        Arch::X86_64 => (Architecture::X86_64, elf::R_X86_64_64),
        Arch::Aarch64 => (Architecture::Aarch64, elf::R_AARCH64_ABS64),
    };
    let mut obj = Object::new(BinaryFormat::Elf, arch, Endianness::Little);
    let code = obj.add_section(Vec::new(), ENTRY.into(), SectionKind::Text);
    obj.append_section_data(code, &[0; 16], 16);
    obj.add_symbol(Symbol {
        name: b"main".to_vec(),
        value: 0,
        size: 16,
        kind: SymbolKind::Text,
        scope: SymbolScope::Linkage,
        weak: false,
        section: SymbolSection::Section(code),
        flags: SymbolFlags::None,
    });
    let room = obj.add_section(Vec::new(), DATA.into(), SectionKind::Data);
    obj.section_mut(room).flags = object::SectionFlags::Elf {
        sh_type: elf::SHT_PROGBITS,
        sh_flags: elf::SHF_WRITE | elf::SHF_ALLOC | elf::SHF_GNU_RETAIN,
    };
    obj.append_section_data(room, &vec![0; capacity], align);
    let names = obj.add_section(Vec::new(), NAMES.into(), SectionKind::Other);
    obj.section_mut(names).flags = object::SectionFlags::Elf {
        sh_type: elf::SHT_PROGBITS,
        sh_flags: elf::SHF_GNU_RETAIN,
    };
    obj.append_section_data(names, imports.join("\0").as_bytes(), 1);
    let table = obj.add_section(
        Vec::new(),
        b".data.rel.ro.hirsel_host_imports".into(),
        SectionKind::Data,
    );
    obj.section_mut(table).flags = object::SectionFlags::Elf {
        sh_type: elf::SHT_PROGBITS,
        sh_flags: elf::SHF_WRITE | elf::SHF_ALLOC | elf::SHF_GNU_RETAIN,
    };
    obj.append_section_data(table, &vec![0; 8 * imports.len().max(1)], 8);
    obj.add_symbol(Symbol {
        name: IMPORTS.as_bytes().into(),
        value: 0,
        size: 8 * imports.len() as u64,
        kind: SymbolKind::Data,
        scope: SymbolScope::Compilation,
        weak: false,
        section: SymbolSection::Section(table),
        flags: SymbolFlags::None,
    });
    for &name in demands {
        let symbol = obj.add_symbol(Symbol {
            name: name.as_bytes().into(),
            value: 0,
            size: 0,
            kind: SymbolKind::Unknown,
            scope: SymbolScope::Unknown,
            weak: false,
            section: SymbolSection::Undefined,
            flags: SymbolFlags::None,
        });
        let Ok(i) = imports.binary_search_by(|import| import.as_str().cmp(name)) else {
            continue;
        };
        obj.add_relocation(
            table,
            Relocation {
                offset: 8 * i as u64,
                symbol,
                addend: 0,
                flags: RelocationFlags::Elf { r_type: pointer },
            },
        )
        .map_err(Error::other)?;
    }
    obj.write().map_err(Error::other)
}

fn segment(
    kind: elf::ProgramType,
    flags: elf::ProgramFlags,
    start: usize,
    len: usize,
    align: usize,
) -> Program {
    Program {
        p_type: object::U32::new(Le, kind),
        p_flags: object::U32::new(Le, flags),
        p_offset: object::U64::new(Le, start as u64),
        p_vaddr: object::U64::new(Le, start as u64),
        p_paddr: object::U64::new(Le, start as u64),
        p_filesz: object::U64::new(Le, len as u64),
        p_memsz: object::U64::new(Le, len as u64),
        p_align: object::U64::new(Le, align as u64),
    }
}
fn pad(out: &mut Vec<u8>, alignment: usize) {
    out.resize(out.len().next_multiple_of(alignment), 0);
}

/// The host entry's jump to the atom entry `delta` bytes past its first byte.
fn entry_jump(arch: Arch, delta: i64) -> Result<Vec<u8>, &'static str> {
    match arch {
        Arch::X86_64 => {
            let rel = delta
                .checked_sub(5)
                .and_then(|rel| i32::try_from(rel).ok())
                .ok_or("atom entry outside jump range")?;
            Ok([&[0xe9][..], &rel.to_le_bytes()].concat())
        }
        Arch::Aarch64 => {
            if delta % 4 != 0 {
                return Err("misaligned atom entry");
            }
            if !(-(1 << 27)..1 << 27).contains(&delta) {
                return Err("atom entry outside branch range");
            }
            Ok((0x1400_0000 | (delta >> 2) as u32 & 0x03ff_ffff)
                .to_le_bytes()
                .into())
        }
    }
}

/// Leave room for the moved program headers, at least one page of code,
/// and the first read-only byte before allocating the data backing.
fn after_data(
    offset: usize,
    len: usize,
    page: usize,
    table_len: usize,
    reach: u64,
) -> io::Result<usize> {
    offset
        .checked_add(len)
        .and_then(|end| end.checked_next_multiple_of(page))
        .filter(|&start| {
            start
                .checked_add(table_len)
                .and_then(|n| n.checked_next_multiple_of(page))
                .and_then(|n| n.checked_add(page))
                .is_some_and(|ro| (ro as u64) < reach)
        })
        .ok_or_else(|| Error::other("atom data exceeds shell address window"))
}

pub fn fill(
    host: &[u8],
    mut atoms: ExecutableAtoms,
    members: &[Arc<LinkMember>],
) -> io::Result<Vec<u8>> {
    let file = Elf::parse(host).map_err(Error::other)?;
    if file.elf_header().e_type.get(Le) != elf::ET_DYN
        || file.build_id().map_err(Error::other)?.is_some()
    {
        return Err(Error::other(
            "atom host requires a PIE with content-addressed debug identity",
        ));
    }
    let mut ph = file.elf_program_headers().to_vec();
    let mut loads = ph.iter().filter(|p| p.p_type.get(Le) == elf::PT_LOAD);
    let image = &mut atoms.image;
    let page = loads
        .clone()
        .map(|p| p.p_align.get(Le) as usize)
        .max()
        .unwrap_or(4096)
        .max(4096);
    let invalid = || Error::other("atom layout exceeds shell geometry");
    if !page.is_power_of_two() {
        return Err(invalid());
    }
    let end = loads
        .try_fold(host.len() as u64, |end, p| {
            p.p_vaddr
                .get(Le)
                .checked_add(p.p_memsz.get(Le))
                .map(|next| end.max(next))
        })
        .ok_or_else(invalid)?;
    let mut start = usize::try_from(end)
        .ok()
        .and_then(|n| n.checked_next_multiple_of(page))
        .ok_or_else(invalid)?;
    let table_len = (ph.len() + 2) * size_of::<Program>();
    if table_len > 65536 {
        return Err(invalid());
    }
    let room = file
        .section_by_name(DATA)
        .ok_or_else(|| Error::other("missing atom host data"))?;
    let d = room.address() as usize;
    let (data_file, capacity) = room
        .file_range()
        .ok_or_else(|| Error::other("empty atom host data"))?;
    let mut data_file = data_file as usize;
    let mut capacity = capacity as usize;
    // Every check on the entry and the reservation runs before a fixup or a
    // copy changes a byte.
    let entry = file
        .section_by_name(ENTRY)
        .ok_or_else(|| Error::other("missing atom host entry"))?;
    let at = entry
        .file_range()
        .ok_or_else(|| Error::other("missing host entry bytes"))?
        .0 as usize;
    let data_len = image
        .imports
        .len()
        .checked_mul(8)
        .and_then(|n| n.checked_add(image.data.len()))
        .ok_or_else(invalid)?;
    if !image.text_align.is_power_of_two()
        || !image.data_align.is_power_of_two()
        || d % image.data_align as usize != 0
        || atoms.protected > data_len as u64
        || atoms.protected % page as u64 != 0
    {
        return Err(invalid());
    }
    let reach = entry
        .address()
        .checked_add(match image.target.arch() {
            Arch::X86_64 => 5 + i32::MAX as u64,
            Arch::Aarch64 => 1 << 27,
        })
        .ok_or_else(invalid)?;
    if data_len > capacity {
        // Only a dedicated last load can be rebound. In particular a host
        // with globals or BSS following the reservation cannot grow here.
        let load = ph
            .iter_mut()
            .rfind(|p| p.p_type.get(Le) == elf::PT_LOAD)
            .ok_or_else(invalid)?;
        if load.p_flags.get(Le) != elf::PF_R | elf::PF_W
            || load.p_vaddr.get(Le) != room.address()
            || load.p_paddr.get(Le) != room.address()
            || load.p_offset.get(Le) != data_file as u64
            || load.p_filesz.get(Le) != capacity as u64
            || load.p_memsz.get(Le) != capacity as u64
            || load.p_align.get(Le) != page as u64
            || d % page != 0
        {
            return Err(Error::other("atom host data load is not growable"));
        }
        data_file = start;
        capacity = data_len;
        start = after_data(data_file, data_len, page, table_len, reach)?;
        load.p_offset.set(Le, data_file as u64);
        load.p_filesz.set(Le, data_len as u64);
        load.p_memsz.set(Le, data_len as u64);
    }
    let t = start
        .checked_add(table_len)
        .and_then(|n| n.checked_next_multiple_of(page.max(image.text_align as usize)))
        .ok_or_else(invalid)?;
    if t.checked_add(image.text.len())
        .is_none_or(|end| end as u64 >= reach)
        || data_file
            .checked_add(data_len)
            .is_none_or(|end| end > start)
        || image.entry as usize >= image.text.len()
    {
        return Err(invalid());
    }
    let delta = i64::try_from(t + image.entry as usize)
        .map_err(Error::other)?
        .checked_sub(i64::try_from(entry.address()).map_err(Error::other)?)
        .ok_or_else(invalid)?;
    let jump = entry_jump(image.target.arch(), delta).map_err(Error::other)?;
    let mut out = host.to_vec();
    out.try_reserve(t - host.len()).map_err(Error::other)?;
    out.resize(t, 0);
    let mut data = vec![0; image.imports.len() * 8];
    data.append(&mut image.data);
    hirsel_mod::fixup::apply(
        image.target.arch(),
        (&mut image.text, t as u64),
        (&mut data, d as u64),
        image.text_fixups.iter().copied(),
        image.data_fixups.iter().copied(),
    )
    .map_err(|at| Error::other(format!("executable atom fixup {at} out of range")))?;
    out[at..at + jump.len()].copy_from_slice(&jump);
    out.extend_from_slice(&image.text);
    out[data_file..data_file + data.len()].copy_from_slice(&data);
    pad(&mut out, page);
    let ro = out.len();
    let rela = relocations::write(&file, &mut out, image, &data, d)?;
    let unwind = frames::write(&file, &mut out, members, &atoms.sections, t)?;
    let meta_end = out.len();
    if meta_end as u64 > reach {
        return Err(invalid());
    }
    let mut has_phdr = false;
    let mut has_relro = false;
    for p in &mut ph {
        match p.p_type.get(Le) {
            elf::PT_PHDR => {
                *p = segment(elf::PT_PHDR, elf::PF_R, start, table_len, 8);
                has_phdr = true;
            }
            elf::PT_GNU_RELRO => {
                let size = p.p_memsz.get(Le);
                if p.p_vaddr.get(Le).checked_add(size) != Some(d as u64) {
                    return Err(Error::other("atom reserve does not follow host RELRO"));
                }
                p.p_memsz
                    .set(Le, size.checked_add(atoms.protected).ok_or_else(invalid)?);
                has_relro = true;
            }
            elf::PT_GNU_EH_FRAME => {
                *p = segment(
                    elf::PT_GNU_EH_FRAME,
                    elf::PF_R,
                    unwind.header.start,
                    unwind.header.len(),
                    4,
                );
            }
            _ => {}
        }
    }
    if !(has_phdr && has_relro) {
        return Err(Error::other("atom host lacks PHDR or RELRO"));
    }
    ph.push(segment(
        elf::PT_LOAD,
        elf::PF_R | elf::PF_X,
        start,
        t + image.text.len() - start,
        page,
    ));
    ph.push(segment(elf::PT_LOAD, elf::PF_R, ro, meta_end - ro, page));
    out[start..start + table_len].copy_from_slice(bytes_of_slice(&ph));
    let mut header = *file.elf_header();
    header.e_phnum.set(Le, ph.len() as u16);
    header.e_phoff.set(Le, start as u64);
    sections::finish(
        &file,
        host,
        &mut out,
        &mut header,
        members,
        &atoms.sections,
        t..t + image.text.len(),
        &room,
        data_file..data_file + capacity,
        rela,
        unwind,
    )?;
    out[..size_of_val(&header)].copy_from_slice(bytes_of(&header));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_growth_is_checked_before_allocation() {
        let start = 0x10_0000;
        for (page, reach) in [(4096, 1 << 31), (65536, 1 << 27)] {
            let max = reach - 3 * page - start;
            assert_eq!(
                after_data(start, max, page, 840, reach as u64).unwrap(),
                reach - 3 * page
            );
            for len in [max + 1, usize::MAX - start, usize::MAX] {
                assert!(after_data(start, len, page, 840, reach as u64).is_err());
            }
        }
    }

    #[test]
    fn the_entry_jump_reaches_both_signed_edges_and_refuses_past_them() {
        let b = |delta| entry_jump(Arch::Aarch64, delta);
        // B imm26 counts words: +2^25 - 1 words, -2^25 words, +1 word, -1 word.
        assert_eq!(b((1 << 27) - 4), Ok(0x15ff_ffffu32.to_le_bytes().into()));
        assert_eq!(b(-(1 << 27)), Ok(0x1600_0000u32.to_le_bytes().into()));
        assert_eq!(b(4), Ok(0x1400_0001u32.to_le_bytes().into()));
        assert_eq!(b(-4), Ok(0x17ff_ffffu32.to_le_bytes().into()));
        for delta in [1 << 27, -(1 << 27) - 4] {
            assert_eq!(b(delta), Err("atom entry outside branch range"), "{delta}");
        }
        for delta in [2, -1, (1 << 27) - 2, (1 << 27) + 2, -(1 << 27) - 2] {
            assert_eq!(b(delta), Err("misaligned atom entry"), "{delta}");
        }
        let jmp = |delta| entry_jump(Arch::X86_64, delta);
        // rel32 counts from the end of the five-byte JMP.
        assert_eq!(jmp(5), Ok(vec![0xe9, 0, 0, 0, 0]));
        assert_eq!(jmp(5 + 0x7fff_ffff), Ok(vec![0xe9, 0xff, 0xff, 0xff, 0x7f]));
        assert_eq!(jmp(5 - 0x8000_0000), Ok(vec![0xe9, 0, 0, 0, 0x80]));
        for delta in [6 + 0x7fff_ffff, 4 - 0x8000_0000, i64::MIN] {
            assert_eq!(jmp(delta), Err("atom entry outside jump range"), "{delta}");
        }
    }
}
