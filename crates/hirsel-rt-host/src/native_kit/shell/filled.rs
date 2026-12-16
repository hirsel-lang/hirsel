//! The independent reader of a filled target shell: the closed executable a
//! standalone Direct layout writes over the shell its target kit pins.
//!
//! [`verify_filled_image`] derives the layout plan the image actually carries
//! from its bytes, has [`validate_target_shell`] admit that plan, and accounts
//! for every byte the layout changed or appended:
//!
//! - shell bytes differ only inside the descriptor's patchable and link fields;
//! - the entry field holds one jump into appended code, the rest of its stub
//!   intact;
//! - the program header table keeps every shell entry, rewriting only
//!   `PT_PHDR` (to describe itself), `PT_GNU_RELRO` (grown into the data
//!   reservation), the dedicated data load (to its extended backing)
//!   and `PT_GNU_EH_FRAME` (to the layout's header), and appends
//!   only load segments;
//! - the relocation table keeps every shell row in place and adds only
//!   relative rows inside the data reservation, each pointing at a shell
//!   export, appended code or the data reservation;
//! - the unwind header keeps every shell entry and adds only entries for
//!   appended code whose frames lie in appended read-only bytes;
//! - the section header table keeps every shell section, moving only the
//!   tables the layout replaced, and adds only sections inside appended or
//!   reserved bytes; every other appended byte is zero.
//!
//! It shares no code with any ELF writer.

use super::image::{
    self, AARCH64_ENTRY_STUB, DIRECT_ENTRY, PF_R, PF_W, PF_X, PHENT, PT_GNU_EH_FRAME, PT_GNU_RELRO,
    PT_LOAD, PT_PHDR, Program, Reader, SHF_ALLOC, SHF_EXECINSTR, SHF_WRITE, SHT_NOBITS,
    SHT_PROGBITS, SHT_SYMTAB, ShellImageRefusal, ShellMap, X86_64_ENTRY_STUB,
};
use super::{
    AdmittedKit, ByteRange, LayoutGeometry, LoadSegment, Patch, Protection, ShellRefusal,
    TargetShellDescriptor, VerifiedShell, validate_target_shell,
};
use hirsel_core_layout::Arch;
use std::collections::BTreeSet;

const SHT_NOTE: u32 = 7;
const SHENT: u64 = 64;
const RELA: u64 = 24;

/// Why a filled image was refused. Nothing is published.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FilledRefusal {
    /// The unfilled shell bytes are not the bound shell.
    Shell(ShellImageRefusal),
    /// A header, table or record lies outside the image.
    Truncated(&'static str),
    /// Shell bytes changed outside every patchable and link field.
    Unauthorized(Vec<ByteRange>),
    /// The entry field holds anything but one jump into appended code.
    Entry,
    /// A program header differs from the shell's beyond the authorized
    /// rewrites, or an appended one is not a load segment.
    ProgramHeader { index: usize },
    /// The plan the image carries is refused by the shell.
    Plan(ShellRefusal),
    /// The relocation table is not the shell's rows with relative rows added.
    Relocations(&'static str),
    /// A shell relocation row is dropped or rewritten, or an added row lies
    /// outside the data reservation or points anywhere but a shell export,
    /// appended code or the data reservation.
    Relocation { row: usize },
    /// The unwind header drops or rewrites a shell entry, or indexes a frame
    /// that is not an appended frame of appended code.
    Unwind(&'static str),
    /// A section header differs from the shell's beyond the tables the layout
    /// replaced, or an appended section lies outside appended or reserved bytes.
    Section { index: usize },
    /// An appended byte outside every load segment and section is not zero.
    Stray { at: u64 },
}

impl From<ShellImageRefusal> for FilledRefusal {
    fn from(refusal: ShellImageRefusal) -> Self {
        match refusal {
            ShellImageRefusal::Truncated(what) => FilledRefusal::Truncated(what),
            other => FilledRefusal::Shell(other),
        }
    }
}

/// Admits `filled` as a standalone layout over `shell`, bound to the admitted
/// target kit, whose unfilled bytes are `shell_bytes`.
pub fn verify_filled_image(
    shell: &TargetShellDescriptor,
    kit: &AdmittedKit,
    shell_bytes: &[u8],
    filled: &[u8],
) -> Result<VerifiedShell, FilledRefusal> {
    let mut map = image::verified(shell, shell_bytes).map_err(FilledRefusal::Shell)?;
    if filled.len() < shell_bytes.len() {
        return Err(FilledRefusal::Truncated("shell"));
    }
    let patches = authorized_patches(shell, shell_bytes, filled)?;
    let f = Reader(filled);

    let (phoff, shoff) = (f.u64(32)?, f.u64(40)?);
    let shnum = u64::from(f.u16(60)?);
    let kept = map.programs.len();
    let phnum = f.u16(56)?;
    let count = usize::from(phnum);
    let needed = count
        .checked_sub(kept)
        .ok_or(FilledRefusal::ProgramHeader { index: count })?;
    let reserved = shell.geometry.reserved_program_headers;
    if needed > usize::from(reserved) {
        return Err(FilledRefusal::Plan(ShellRefusal::ProgramHeaders {
            needed,
            reserved,
        }));
    }
    let programs = (0..u64::from(phnum))
        .map(|i| Program::read(&f, phoff.checked_add(i * PHENT).ok_or(too_short())?))
        .collect::<Result<Vec<_>, _>>()?;
    let appended = &programs[kept..];
    for (index, load) in appended.iter().enumerate() {
        if load.kind != PT_LOAD || load.physical != load.address || load.align != map.page {
            return Err(FilledRefusal::ProgramHeader {
                index: kept + index,
            });
        }
        f.bytes(load.offset, load.file_size, "appended load")?;
    }
    let mut loads = Loads {
        appended,
        backing: None,
    };

    let mut relro_growth = 0;
    let mut header = None;
    for (index, (old, new)) in map.programs.iter().zip(&programs).enumerate() {
        let kind = old.kind == new.kind && old.flags == new.flags && old.align == new.align;
        let ok = match old.kind {
            PT_PHDR if phoff == map.phoff => needed == 0 && new == old,
            PT_PHDR => {
                kind && new.offset == phoff
                    && new.file_size == u64::from(phnum) * PHENT
                    && new.memory_size == new.file_size
                    && new.physical == new.address
                    && loads.any(new.address, new.file_size) == Some(phoff)
            }
            PT_LOAD if new != old && Some(index) == map.data_load => {
                let window = shell.geometry.addresses;
                let end = new.offset.checked_add(new.file_size);
                let valid = new.offset == window.start
                    && new.file_size > old.file_size
                    && new.file_size <= window.len
                    && new.file_size == new.memory_size
                    && Program {
                        offset: old.offset,
                        file_size: old.file_size,
                        memory_size: old.memory_size,
                        ..*new
                    } == *old
                    && end.is_some_and(|end| {
                        appended
                            .iter()
                            .all(|other| other.offset >= end && other.address >= end)
                    });
                if !valid {
                    return Err(FilledRefusal::ProgramHeader { index });
                }
                f.bytes(new.offset, new.file_size, "extended data")?;
                if let Some(at) = f
                    .bytes(old.offset, old.file_size, "old data")?
                    .iter()
                    .position(|&b| b != 0)
                {
                    return Err(FilledRefusal::Stray {
                        at: old.offset + at as u64,
                    });
                }
                map.data.offset = new.offset;
                map.data.size = new.file_size;
                loads.backing = Some(ByteRange {
                    start: new.offset,
                    len: new.file_size,
                });
                true
            }
            PT_GNU_RELRO => {
                relro_growth = new.memory_size.wrapping_sub(old.memory_size);
                kind && new.memory_size >= old.memory_size
                    && Program {
                        memory_size: old.memory_size,
                        ..*new
                    } == *old
            }
            PT_GNU_EH_FRAME if new != old => {
                header = Some(*new);
                kind && new.file_size == new.memory_size
                    && new.physical == new.address
                    && loads.read_only(new.address, new.file_size) == Some(new.offset)
            }
            _ => new == old,
        };
        if !ok {
            return Err(FilledRefusal::ProgramHeader { index });
        }
    }

    if relro_growth > map.data.size {
        return Err(FilledRefusal::Plan(ShellRefusal::RelroGrowth(relro_growth)));
    }
    let exports = entry(&map, filled, &loads)?;
    let (imports, rela) = relocations(&map, shell_bytes, &f, &loads)?;
    if let Some(header) = header {
        unwind(&map, shell_bytes, &f, &loads, header)?;
    }
    let tables = Tables {
        rela,
        header,
        shoff,
        shnum,
    };
    sections(&map, shell_bytes, &f, &loads, &tables)?;

    let plan = LayoutGeometry {
        target: shell.target,
        // The image carries no ABI digest; it is laid out against this shell's.
        abi: shell.abi,
        segments: appended
            .iter()
            .map(|load| LoadSegment {
                address: load.address,
                file_offset: load.offset,
                file_size: load.file_size,
                memory_size: load.memory_size,
                protection: Protection {
                    read: load.flags & PF_R != 0,
                    write: load.flags & PF_W != 0,
                    execute: load.flags & PF_X != 0,
                },
            })
            .collect(),
        other_program_headers: 0,
        patches,
        unwind_anchor: header.map(|_| map.eh_frame.offset),
        relro_growth,
        imports,
        exports,
    };
    validate_target_shell(shell, kit, &plan).map_err(FilledRefusal::Plan)
}

fn too_short() -> ShellImageRefusal {
    ShellImageRefusal::Truncated("program headers")
}

/// The patches the image applies to the shell: per field, the changed bytes.
/// Any changed byte outside every field refuses the image.
fn authorized_patches(
    shell: &TargetShellDescriptor,
    before: &[u8],
    after: &[u8],
) -> Result<Vec<Patch>, FilledRefusal> {
    let fields: Vec<ByteRange> = shell
        .patchable
        .iter()
        .chain(&shell.link_fields)
        .copied()
        .collect();
    let mut touched: Vec<Option<(u64, u64)>> = vec![None; fields.len()];
    let mut stray: Vec<ByteRange> = Vec::new();
    for (at, (old, new)) in before.iter().zip(after).enumerate() {
        if old == new {
            continue;
        }
        let at = u64::try_from(at).expect("an offset fits a u64");
        match fields
            .iter()
            .position(|field| field.start <= at && at - field.start < field.len)
        {
            Some(field) => touched[field].get_or_insert((at, at)).1 = at,
            None => match stray.last_mut() {
                Some(run) if run.start + run.len == at => run.len += 1,
                _ => stray.push(ByteRange { start: at, len: 1 }),
            },
        }
    }
    if !stray.is_empty() {
        return Err(FilledRefusal::Unauthorized(stray));
    }
    Ok(touched
        .into_iter()
        .flatten()
        .map(|(first, last)| Patch {
            field: ByteRange {
                start: first,
                len: last - first + 1,
            },
        })
        .collect())
}

/// The load segments the layout appends.
struct Loads<'p> {
    appended: &'p [Program],
    backing: Option<ByteRange>,
}

impl Loads<'_> {
    fn find(&self, address: u64, len: u64, keep: impl Fn(&Program) -> bool) -> Option<u64> {
        self.appended
            .iter()
            .filter(|load| keep(load))
            .find_map(|load| load.file_offset(address, len))
    }

    fn any(&self, address: u64, len: u64) -> Option<u64> {
        self.find(address, len, |_| true)
    }

    /// File offset of appended code at `address`.
    fn code(&self, address: u64, len: u64) -> Option<u64> {
        self.find(address, len, |load| load.flags & PF_X != 0)
    }

    /// File offset of appended read-only bytes at `address`.
    fn read_only(&self, address: u64, len: u64) -> Option<u64> {
        self.find(address, len, |load| load.flags == PF_R)
    }

    /// File bytes the appended loads end at.
    fn end(&self) -> u64 {
        self.appended
            .iter()
            .map(|load| load.offset + load.file_size)
            .max()
            .unwrap_or(0)
    }
}

/// The application symbols the entry field resolves: the direct entry when
/// it holds one jump into appended code, none while it still refuses.
fn entry(
    map: &ShellMap<'_>,
    filled: &[u8],
    loads: &Loads<'_>,
) -> Result<BTreeSet<String>, FilledRefusal> {
    let at = usize::try_from(map.entry.offset).expect("inside the shell");
    let field = &filled[at..at + 16];
    let (target, width) = match map.arch {
        Arch::X86_64 => {
            if field == X86_64_ENTRY_STUB {
                return Ok(BTreeSet::new());
            }
            if field[0] != 0xe9 || field[5..] != X86_64_ENTRY_STUB[5..] {
                return Err(FilledRefusal::Entry);
            }
            let rel = i32::from_le_bytes(field[1..5].try_into().expect("four bytes"));
            (map.entry.address.checked_add_signed(5 + i64::from(rel)), 1)
        }
        Arch::Aarch64 => {
            if field == AARCH64_ENTRY_STUB {
                return Ok(BTreeSet::new());
            }
            let instruction = u32::from_le_bytes(field[..4].try_into().expect("four bytes"));
            if instruction >> 26 != 0b000101 || field[4..] != AARCH64_ENTRY_STUB[4..] {
                return Err(FilledRefusal::Entry);
            }
            // B imm26 is signed, scaled by four, relative to the instruction.
            let delta = ((instruction << 6) as i32) >> 4;
            (map.entry.address.checked_add_signed(i64::from(delta)), 4)
        }
    };
    loads
        .code(target.ok_or(FilledRefusal::Entry)?, width)
        .ok_or(FilledRefusal::Entry)?;
    Ok([DIRECT_ENTRY.to_owned()].into())
}

fn rows(bytes: &[u8]) -> impl Iterator<Item = (u64, u64, u64)> + '_ {
    bytes.chunks_exact(24).map(|row| {
        let word = |i: usize| u64::from_le_bytes(row[i..i + 8].try_into().expect("eight bytes"));
        (word(0), word(8), word(16))
    })
}

/// Checks the relocation table and returns the shell exports its added rows
/// point at and the table's file range and address, when it moved.
fn relocations(
    map: &ShellMap<'_>,
    shell: &[u8],
    f: &Reader<'_>,
    loads: &Loads<'_>,
) -> Result<(BTreeSet<String>, Option<(u64, u64, u64)>), FilledRefusal> {
    let [address_at, size_at] = map.rela_fields;
    let (address, size) = (f.u64(address_at)?, f.u64(size_at)?);
    let old_rows = &shell[usize::try_from(map.rela.offset).expect("inside the shell")..]
        [..usize::try_from(map.rela.size).expect("inside the shell")];
    if (address, size) == (map.rela.address, map.rela.size) {
        return Ok((BTreeSet::new(), None));
    }
    if size % RELA != 0 || size < map.rela.size {
        return Err(FilledRefusal::Relocations("size"));
    }
    let offset = loads
        .read_only(address, size)
        .ok_or(FilledRefusal::Relocations(
            "outside appended read-only bytes",
        ))?;
    let new_rows = f.bytes(offset, size, "relocations")?;
    // The shell's leading relative rows stay first; added rows follow them.
    let lead = rows(old_rows)
        .take_while(|(_, info, _)| *info == map.relative)
        .count();
    let added = usize::try_from((size - map.rela.size) / RELA).expect("short");
    let (old_head, old_tail) = old_rows.split_at(lead * 24);
    let (new_head, rest) = new_rows.split_at(lead * 24);
    let (new_added, new_tail) = rest.split_at(added * 24);
    let first_change = |old: &[u8], new: &[u8], base: usize| {
        rows(old)
            .zip(rows(new))
            .position(|(a, b)| a != b)
            .map(|row| FilledRefusal::Relocation { row: base + row })
    };
    if let Some(refusal) = first_change(old_head, new_head, 0)
        .or_else(|| first_change(old_tail, new_tail, lead + added))
    {
        return Err(refusal);
    }
    let data = map.data.address..map.data.address + map.data.size;
    let mut sites = BTreeSet::new();
    let mut imports = BTreeSet::new();
    for (index, (site, info, addend)) in rows(new_added).enumerate() {
        let row = FilledRefusal::Relocation { row: lead + index };
        let inside = data.contains(&site) && site + 8 <= data.end;
        if info != map.relative || !inside || !sites.insert(site) {
            return Err(row);
        }
        if let Some(name) = map.exports.get(&addend) {
            imports.insert(name.clone());
        } else if loads.code(addend, 1).is_none() && !data.contains(&addend) {
            return Err(row);
        }
    }
    Ok((imports, Some((offset, address, size))))
}

/// An unwind header: the frame section it indexes and its sorted
/// `(code address, frame address)` entries.
fn header_entries(
    r: &Reader<'_>,
    offset: u64,
    address: u64,
    size: u64,
) -> Result<(u64, Vec<(u64, u64)>), FilledRefusal> {
    let bytes = r.bytes(offset, size, "unwind header")?;
    if bytes.len() < 12 || bytes[..4] != [1, 0x1b, 3, 0x3b] {
        return Err(FilledRefusal::Unwind("header encoding"));
    }
    let at = |i: usize, base: u64| {
        let rel = i32::from_le_bytes(bytes[i..i + 4].try_into().expect("four bytes"));
        base.checked_add_signed(i64::from(rel))
            .ok_or(FilledRefusal::Unwind("address"))
    };
    let frames = at(4, address + 4)?;
    let count = u64::from(u32::from_le_bytes(bytes[8..12].try_into().expect("four")));
    if size != 12 + 8 * count {
        return Err(FilledRefusal::Unwind("entry count"));
    }
    let mut entries = Vec::with_capacity(usize::try_from(count).expect("short"));
    for i in 0..usize::try_from(count).expect("short") {
        let pc = at(12 + 8 * i, address)?;
        let frame = at(16 + 8 * i, address)?;
        if entries.last().is_some_and(|(last, _)| *last >= pc) {
            return Err(FilledRefusal::Unwind("unsorted"));
        }
        entries.push((pc, frame));
    }
    Ok((frames, entries))
}

fn unwind(
    map: &ShellMap<'_>,
    shell: &[u8],
    f: &Reader<'_>,
    loads: &Loads<'_>,
    header: Program,
) -> Result<(), FilledRefusal> {
    let old = map.eh_frame;
    let (old_frames, old_entries) =
        header_entries(&Reader(shell), old.offset, old.address, old.file_size)?;
    let (frames, entries) = header_entries(f, header.offset, header.address, header.file_size)?;
    if frames != old_frames {
        return Err(FilledRefusal::Unwind("frame section"));
    }
    let mut kept = old_entries.iter().peekable();
    for &(pc, frame) in &entries {
        if kept.peek() == Some(&&(pc, frame)) {
            kept.next();
            continue;
        }
        if kept.peek().is_some_and(|(old_pc, _)| *old_pc <= pc) {
            return Err(FilledRefusal::Unwind("shell entry rewritten"));
        }
        loads
            .code(pc, 1)
            .ok_or(FilledRefusal::Unwind("code outside appended code"))?;
        appended_frame(f, loads, pc, frame)?;
    }
    if kept.next().is_some() {
        return Err(FilledRefusal::Unwind("shell entry dropped"));
    }
    Ok(())
}

/// An appended frame description for `pc`: wholly in appended read-only
/// bytes, naming an appended common entry, beginning at `pc`.
fn appended_frame(
    f: &Reader<'_>,
    loads: &Loads<'_>,
    pc: u64,
    frame: u64,
) -> Result<(), FilledRefusal> {
    let bad = FilledRefusal::Unwind("frame outside appended read-only bytes");
    let at = loads.read_only(frame, 12).ok_or(bad.clone())?;
    let length = u64::from(f.u32(at)?);
    if length < 8 || length == 0xffff_ffff {
        return Err(FilledRefusal::Unwind("frame length"));
    }
    loads.read_only(frame, 4 + length).ok_or(bad)?;
    let parent = u64::from(f.u32(at + 4)?);
    let cie = (frame + 4)
        .checked_sub(parent)
        .filter(|_| parent != 0)
        .and_then(|cie| loads.read_only(cie, 8))
        .ok_or(FilledRefusal::Unwind("common entry"))?;
    if f.u32(cie + 4)? != 0 {
        return Err(FilledRefusal::Unwind("common entry"));
    }
    let rel = i64::from(f.u32(at + 8)? as i32);
    if (frame + 8).checked_add_signed(rel) != Some(pc) {
        return Err(FilledRefusal::Unwind("frame code address"));
    }
    Ok(())
}

/// Where the layout moved the shell tables it replaced.
struct Tables {
    rela: Option<(u64, u64, u64)>,
    header: Option<Program>,
    shoff: u64,
    shnum: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Header {
    name: u32,
    kind: u32,
    flags: u64,
    address: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entry_size: u64,
}

impl Header {
    fn read(r: &Reader<'_>, at: u64) -> Result<Self, ShellImageRefusal> {
        r.bytes(at, SHENT, "section headers")?;
        Ok(Header {
            name: r.u32(at)?,
            kind: r.u32(at + 4)?,
            flags: r.u64(at + 8)?,
            address: r.u64(at + 16)?,
            offset: r.u64(at + 24)?,
            size: r.u64(at + 32)?,
            link: r.u32(at + 40)?,
            info: r.u32(at + 44)?,
            align: r.u64(at + 48)?,
            entry_size: r.u64(at + 56)?,
        })
    }

    fn moved(self, offset: u64, address: u64, size: u64) -> Self {
        Header {
            offset,
            address,
            size,
            ..self
        }
    }

    fn file(&self) -> Option<ByteRange> {
        (self.kind != SHT_NOBITS && self.size != 0).then_some(ByteRange {
            start: self.offset,
            len: self.size,
        })
    }
}

/// Checks the section header table and that every appended byte outside the
/// load segments and sections is zero.
fn sections(
    map: &ShellMap<'_>,
    shell: &[u8],
    f: &Reader<'_>,
    loads: &Loads<'_>,
    tables: &Tables,
) -> Result<(), FilledRefusal> {
    let s = Reader(shell);
    let extent = u64::try_from(shell.len()).expect("short");
    let trailing = loads.end().max(extent);
    let kept = map.sections.len();
    let shnum = usize::try_from(tables.shnum).expect("short");
    if shnum < kept {
        return Err(FilledRefusal::Section { index: shnum });
    }
    if tables.shoff == map.shoff {
        if shnum != kept || loads.backing.is_some() {
            return Err(FilledRefusal::Section { index: kept });
        }
        return zero_padding(f, extent, loads, Vec::new());
    }
    if tables.shoff < trailing {
        return Err(FilledRefusal::Section { index: 0 });
    }
    let headers = (0..tables.shnum)
        .map(|i| Header::read(f, tables.shoff + i * SHENT))
        .collect::<Result<Vec<_>, _>>()?;
    let olds = (0..kept as u64)
        .map(|i| Header::read(&s, map.shoff + i * SHENT))
        .collect::<Result<Vec<_>, _>>()?;
    let shstrndx = usize::from(s.u16(62)?);
    let symtab = map
        .sections
        .iter()
        .position(|section| section.kind == SHT_SYMTAB);
    let strtab = symtab.map(|i| map.sections[i].link as usize);
    let mut metadata = vec![ByteRange {
        start: tables.shoff,
        len: tables.shnum * SHENT,
    }];
    let mut described = 0;
    for (index, (old, new)) in olds.iter().zip(&headers).enumerate() {
        let refuse = FilledRefusal::Section { index };
        let name = map.sections[index].name;
        let expected = if name == b".rela.dyn" {
            tables.rela.map_or(*old, |(offset, address, size)| {
                old.moved(offset, address, size)
            })
        } else if name == b".eh_frame_hdr" {
            tables.header.map_or(*old, |header| {
                old.moved(header.offset, header.address, header.file_size)
            })
        } else if name == map.data.name {
            if new.size > map.data.size {
                return Err(refuse);
            }
            described = new.size;
            old.moved(map.data.offset, map.data.address, new.size)
        } else if Some(index) == symtab || Some(index) == strtab || index == shstrndx {
            let (offset, size) = (new.offset, new.size);
            if offset < trailing || size < old.size {
                return Err(refuse);
            }
            let content = f.bytes(offset, size, "section contents")?;
            let before = s.bytes(old.offset, old.size, "section contents")?;
            let keeps = if Some(index) == symtab {
                size % 24 == 0 && subsequence(before, content)
            } else {
                content.starts_with(before)
            };
            if !keeps {
                return Err(refuse);
            }
            metadata.push(ByteRange {
                start: offset,
                len: size,
            });
            let info = if Some(index) == symtab {
                new.info
            } else {
                old.info
            };
            Header {
                info,
                ..old.moved(offset, old.address, size)
            }
        } else {
            *old
        };
        if *new != expected {
            return Err(refuse);
        }
    }
    let names = headers[shstrndx].size;
    let data = map.data.address..map.data.address + map.data.size;
    for (index, header) in headers.iter().enumerate().skip(kept) {
        let refuse = FilledRefusal::Section { index };
        let placed = if header.flags & SHF_ALLOC == 0 {
            header.address == 0 && header.offset >= trailing && header.kind != SHT_NOBITS
        } else if header.flags & SHF_EXECINSTR != 0 {
            header.flags & SHF_WRITE == 0
                && loads.code(header.address, header.size) == Some(header.offset)
        } else if data.contains(&header.address) {
            // Named program sections split the prefix. They must cover the
            // rest of its backing exactly, with no gaps or duplicate bytes.
            let next = header.address - data.start;
            if next != described || header.size > data.end - header.address {
                return Err(refuse);
            }
            described += header.size;
            header.offset == map.data.offset + next
        } else {
            header.flags & SHF_WRITE == 0
                && loads.read_only(header.address, header.size) == Some(header.offset)
        };
        if !matches!(header.kind, SHT_PROGBITS | SHT_NOTE)
            || !placed
            || u64::from(header.name) >= names
        {
            return Err(refuse);
        }
        if header.flags & SHF_ALLOC == 0 {
            metadata.extend(header.file());
        }
    }
    if described != map.data.size {
        return Err(FilledRefusal::Section { index: kept });
    }
    zero_padding(f, extent, loads, metadata)
}

/// Refuses a nonzero byte past the shell outside the appended loads and
/// `metadata`.
fn zero_padding(
    f: &Reader<'_>,
    extent: u64,
    loads: &Loads<'_>,
    metadata: Vec<ByteRange>,
) -> Result<(), FilledRefusal> {
    let mut covered: Vec<ByteRange> = loads
        .appended
        .iter()
        .map(|load| ByteRange {
            start: load.offset,
            len: load.file_size,
        })
        .chain(loads.backing)
        .chain(metadata)
        .collect();
    covered.sort_by_key(|range| range.start);
    let mut at = extent;
    let end = u64::try_from(f.0.len()).expect("short");
    for range in covered
        .into_iter()
        .chain([ByteRange { start: end, len: 0 }])
    {
        if range.start > at {
            let gap = f.bytes(at, range.start - at, "padding")?;
            if let Some(i) = gap.iter().position(|b| *b != 0) {
                return Err(FilledRefusal::Stray { at: at + i as u64 });
            }
        }
        at = at.max(range.start.saturating_add(range.len));
    }
    Ok(())
}

/// Whether every 24-byte symbol of `old` appears in `new` in order.
fn subsequence(old: &[u8], new: &[u8]) -> bool {
    let mut new = new.chunks_exact(24);
    old.chunks_exact(24)
        .all(|symbol| new.any(|candidate| candidate == symbol))
}
