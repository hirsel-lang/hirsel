//! The independent reader of a linked target shell image.
//!
//! [`read_shell_image`] derives a [`TargetShellDescriptor`] from the shell's
//! own bytes and refuses any image that is not an unfilled shell: the entry
//! field must still hold its refusing stub, the data reservation must be
//! zero, every exported runtime pointer must be a load-time relocation into
//! the shell's code, and no load segment may be writable and executable.
//! It shares no code with any ELF writer. [`verify_shell_image`] repeats the
//! derivation on every use, so substituted bytes never pass for a bound
//! descriptor.

use super::{ByteRange, ShellGeometry, TargetShellDescriptor};
use crate::native_kit::{Digest, batch::target_tag, digest};
use hirsel_core_layout::Target;
use std::collections::BTreeSet;

/// The application entry a standalone layout supplies: the target of the
/// jump it patches into the shell's entry field.
pub const DIRECT_ENTRY: &str = "hirsel_direct_entry";

/// The x86-64 entry field before a layout patches it:
/// `mov $103, %eax; ret` (HIRSEL_CORE_NOT_STARTED), then `int3` padding.
pub const X86_64_ENTRY_STUB: [u8; 16] = [
    0xb8, 0x67, 0, 0, 0, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
];

/// Load segments a standalone layout appends: its code and its read-only
/// relocation and unwind metadata. The program header table is rewritten
/// with exactly these two entries added.
const APPENDED_LOADS: u16 = 2;

const ENTRY: &str = ".hirsel_host_entry";
const DATA: &str = ".hirsel_atom_data";
/// The shell's local symbol naming its export table.
const TABLE: &[u8] = b"__hirsel_atom_host_imports";
const NAMES: &str = ".hirsel_host_names";

const PT_LOAD: u32 = 1;
const PT_INTERP: u32 = 3;
const PT_PHDR: u32 = 6;
const PT_GNU_EH_FRAME: u32 = 0x6474_e550;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PT_GNU_RELRO: u32 = 0x6474_e552;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;
const R_X86_64_RELATIVE: u32 = 8;
const STB_GLOBAL: u8 = 1;
const STT_FUNC: u8 = 2;

/// Why a shell image was refused. No descriptor is produced.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShellImageRefusal {
    /// No reader exists for this target's shells.
    UnsupportedTarget(Target),
    /// A header, table or named range lies outside the image.
    Truncated(&'static str),
    /// Not a little-endian ELF64 x86-64 position-independent executable.
    Header(&'static str),
    /// A load segment is malformed: misaligned, smaller in memory than in
    /// the file, or writable and executable.
    Load { index: usize },
    /// A required program header or section is absent or duplicated.
    Missing(&'static str),
    /// The stack is executable.
    ExecutableStack,
    /// The image carries a build identifier, which a layout cannot keep
    /// content-addressed.
    BuildId,
    /// A shell section has the wrong type, flags or size.
    Section(&'static str),
    /// The entry field is not the refusing stub: a prior program's jump or
    /// other bytes are embedded.
    EntryNotInitial,
    /// The data reservation holds a prior program's bytes.
    DataNotZero,
    /// The data reservation does not start where the shell's RELRO ends.
    Relro,
    /// The export names are empty, unsorted, duplicated or not UTF-8, or do
    /// not match the export table's length.
    Names,
    /// An export table slot lacks exactly one load-time relocation to the
    /// shell's own definition of the slot's name.
    Relocation { slot: usize },
    /// The shell's address window leaves no room the entry jump can reach.
    Window,
    /// The bytes are not the image the descriptor binds.
    Substituted,
}

/// The digest of the target ABI a shell implements: its target, the psABI
/// and loader contract, the entry protocol and the exact runtime surface.
/// A layout computes it from the same inventories, so a shell that exports
/// a different surface implements a different ABI.
pub fn shell_abi(target: Target, exports: &BTreeSet<String>, imports: &BTreeSet<String>) -> Digest {
    let mut out = b"hirsel-target-shell-abi\0".to_vec();
    out.push(target_tag(target));
    let contract: &[u8] = match target {
        Target::X86_64Linux => b"sysv-x86_64;elf64-pie;glibc-2.28;entry-jmp-rel32;not-started-103",
        Target::Aarch64Linux
        | Target::Aarch64Darwin
        | Target::Aarch64Ios
        | Target::Aarch64IosSim => b"",
    };
    out.extend(u64::try_from(contract.len()).expect("short").to_le_bytes());
    out.extend(contract);
    for set in [exports, imports] {
        out.extend(u64::try_from(set.len()).expect("short").to_le_bytes());
        for symbol in set {
            out.extend(u64::try_from(symbol.len()).expect("short").to_le_bytes());
            out.extend(symbol.as_bytes());
        }
    }
    digest(&out)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&self, at: u64, len: u64, what: &'static str) -> Result<&'a [u8], ShellImageRefusal> {
        let start = usize::try_from(at).map_err(|_| ShellImageRefusal::Truncated(what))?;
        let len = usize::try_from(len).map_err(|_| ShellImageRefusal::Truncated(what))?;
        start
            .checked_add(len)
            .and_then(|end| self.0.get(start..end))
            .ok_or(ShellImageRefusal::Truncated(what))
    }

    fn u16(&self, at: u64) -> Result<u16, ShellImageRefusal> {
        let b = self.bytes(at, 2, "header")?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&self, at: u64) -> Result<u32, ShellImageRefusal> {
        let b = self.bytes(at, 4, "header")?;
        Ok(u32::from_le_bytes(b.try_into().expect("four bytes")))
    }

    fn u64(&self, at: u64) -> Result<u64, ShellImageRefusal> {
        let b = self.bytes(at, 8, "header")?;
        Ok(u64::from_le_bytes(b.try_into().expect("eight bytes")))
    }
}

#[derive(Clone, Copy)]
struct Program {
    kind: u32,
    flags: u32,
    offset: u64,
    address: u64,
    file_size: u64,
    memory_size: u64,
    align: u64,
}

#[derive(Clone, Copy)]
struct Section<'a> {
    name: &'a [u8],
    kind: u32,
    link: u32,
    flags: u64,
    address: u64,
    offset: u64,
    size: u64,
}

fn page_floor(value: u64, page: u64) -> u64 {
    value - value % page
}

fn page_ceil(value: u64, page: u64) -> Option<u64> {
    value.checked_next_multiple_of(page)
}

#[derive(Clone, Copy)]
struct Symbol<'a> {
    name: &'a [u8],
    info: u8,
    defined: bool,
    address: u64,
    size: u64,
}

/// The entries of the image's static symbol table.
fn symbols<'a>(
    r: &Reader<'a>,
    sections: &[Section<'a>],
) -> Result<Vec<Symbol<'a>>, ShellImageRefusal> {
    let mut tables = sections.iter().filter(|s| s.kind == SHT_SYMTAB);
    let table = match (tables.next(), tables.next()) {
        (Some(table), None) => *table,
        _ => return Err(ShellImageRefusal::Missing(".symtab")),
    };
    let strings = usize::try_from(table.link)
        .ok()
        .and_then(|link| sections.get(link))
        .ok_or(ShellImageRefusal::Missing(".strtab"))?;
    let strings = r.bytes(strings.offset, strings.size, "symbol names")?;
    if table.size % 24 != 0 {
        return Err(ShellImageRefusal::Section(".symtab"));
    }
    (table.offset..table.offset + table.size)
        .step_by(24)
        .map(|at| {
            let name = usize::try_from(r.u32(at)?)
                .ok()
                .and_then(|start| strings.get(start..))
                .and_then(|rest| rest.split(|b| *b == 0).next())
                .ok_or(ShellImageRefusal::Truncated("symbol name"))?;
            let info = r.bytes(at + 4, 1, "symbol")?[0];
            Ok(Symbol {
                name,
                info,
                defined: r.u16(at + 6)? != 0,
                address: r.u64(at + 8)?,
                size: r.u64(at + 16)?,
            })
        })
        .collect()
}

/// Derives the descriptor of the unfilled shell `bytes` for `target`.
pub fn read_shell_image(
    target: Target,
    bytes: &[u8],
) -> Result<TargetShellDescriptor, ShellImageRefusal> {
    match target {
        Target::X86_64Linux => {}
        Target::Aarch64Linux
        | Target::Aarch64Darwin
        | Target::Aarch64Ios
        | Target::Aarch64IosSim => {
            return Err(ShellImageRefusal::UnsupportedTarget(target));
        }
    }
    let r = Reader(bytes);
    let ident = r.bytes(0, 16, "identification")?;
    if ident[..4] != *b"\x7fELF" {
        return Err(ShellImageRefusal::Header("magic"));
    }
    if ident[4] != 2 || ident[5] != 1 || ident[6] != 1 {
        return Err(ShellImageRefusal::Header("class, data or version"));
    }
    if r.u16(16)? != 3 {
        return Err(ShellImageRefusal::Header(
            "not a position-independent executable",
        ));
    }
    if r.u16(18)? != 62 {
        return Err(ShellImageRefusal::Header("machine"));
    }
    let entry_point = r.u64(24)?;
    let (phoff, shoff) = (r.u64(32)?, r.u64(40)?);
    let (phentsize, phnum) = (r.u16(54)?, r.u16(56)?);
    let (shentsize, shnum, shstrndx) = (r.u16(58)?, r.u16(60)?, r.u16(62)?);
    if phentsize != 56 || shentsize != 64 {
        return Err(ShellImageRefusal::Header("header entry size"));
    }
    let programs = (0..u64::from(phnum))
        .map(|i| {
            let at = phoff
                .checked_add(i * 56)
                .ok_or(ShellImageRefusal::Truncated("program headers"))?;
            r.bytes(at, 56, "program headers")?;
            Ok(Program {
                kind: r.u32(at)?,
                flags: r.u32(at + 4)?,
                offset: r.u64(at + 8)?,
                address: r.u64(at + 16)?,
                file_size: r.u64(at + 32)?,
                memory_size: r.u64(at + 40)?,
                align: r.u64(at + 48)?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let section_at = |i: u64| -> Result<(u32, u32, u64, u64, u64, u64, u32), ShellImageRefusal> {
        let at = shoff
            .checked_add(i * 64)
            .ok_or(ShellImageRefusal::Truncated("section headers"))?;
        r.bytes(at, 64, "section headers")?;
        Ok((
            r.u32(at)?,
            r.u32(at + 4)?,
            r.u64(at + 8)?,
            r.u64(at + 16)?,
            r.u64(at + 24)?,
            r.u64(at + 32)?,
            r.u32(at + 40)?,
        ))
    };
    let (_, _, _, _, names_at, names_len, _) = section_at(u64::from(shstrndx))?;
    let strings = r.bytes(names_at, names_len, "section names")?;
    let mut sections = Vec::with_capacity(usize::from(shnum));
    for i in 0..u64::from(shnum) {
        let (name, kind, flags, address, offset, size, link) = section_at(i)?;
        let name = usize::try_from(name)
            .ok()
            .and_then(|start| strings.get(start..))
            .and_then(|rest| rest.split(|b| *b == 0).next())
            .ok_or(ShellImageRefusal::Truncated("section name"))?;
        if kind != SHT_NOBITS {
            r.bytes(offset, size, "section contents")?;
        }
        sections.push(Section {
            name,
            kind,
            link,
            flags,
            address,
            offset,
            size,
        });
    }
    let named = |name: &'static str| -> Result<Section<'_>, ShellImageRefusal> {
        let mut found = sections.iter().filter(|s| s.name == name.as_bytes());
        match (found.next(), found.next()) {
            (Some(section), None) => Ok(*section),
            _ => Err(ShellImageRefusal::Missing(name)),
        }
    };
    if sections.iter().any(|s| s.name == b".note.gnu.build-id") {
        return Err(ShellImageRefusal::BuildId);
    }

    // Load segments, stack and loader contract.
    let one = |kind: u32, what: &'static str| -> Result<Program, ShellImageRefusal> {
        let mut found = programs.iter().filter(|p| p.kind == kind);
        match (found.next(), found.next()) {
            (Some(program), None) => Ok(*program),
            _ => Err(ShellImageRefusal::Missing(what)),
        }
    };
    one(PT_PHDR, "PT_PHDR")?;
    let interp = one(PT_INTERP, "PT_INTERP")?;
    r.bytes(interp.offset, interp.file_size, "interpreter")?;
    if one(PT_GNU_STACK, "PT_GNU_STACK")?.flags & PF_X != 0 {
        return Err(ShellImageRefusal::ExecutableStack);
    }
    let relro = one(PT_GNU_RELRO, "PT_GNU_RELRO")?;
    let eh_frame = one(PT_GNU_EH_FRAME, "PT_GNU_EH_FRAME")?;
    r.bytes(eh_frame.offset, eh_frame.file_size, "unwind header")?;
    let loads: Vec<Program> = programs
        .iter()
        .copied()
        .filter(|p| p.kind == PT_LOAD)
        .collect();
    if loads.is_empty() {
        return Err(ShellImageRefusal::Missing("PT_LOAD"));
    }
    let mut page = 4096;
    for (index, load) in loads.iter().enumerate() {
        let bad = !load.align.is_power_of_two()
            || load.address % load.align != load.offset % load.align
            || load.memory_size < load.file_size
            || load.flags & (PF_W | PF_X) == PF_W | PF_X
            || r.bytes(load.offset, load.file_size, "load segment")
                .is_err();
        if bad {
            return Err(ShellImageRefusal::Load { index });
        }
        page = page.max(load.align);
    }
    let executable = |address: u64| {
        loads.iter().any(|load| {
            load.flags & PF_X != 0
                && load.address <= address
                && address - load.address < load.file_size
        })
    };
    if !executable(entry_point) {
        return Err(ShellImageRefusal::Header("entry point outside code"));
    }

    // The entry field: allocated code, exactly the refusing stub.
    let entry = named(ENTRY)?;
    if entry.kind != SHT_PROGBITS
        || entry.flags & (SHF_ALLOC | SHF_EXECINSTR) != SHF_ALLOC | SHF_EXECINSTR
        || entry.size != 16
        || !executable(entry.address)
    {
        return Err(ShellImageRefusal::Section(ENTRY));
    }
    if r.bytes(entry.offset, entry.size, "entry field")? != X86_64_ENTRY_STUB {
        return Err(ShellImageRefusal::EntryNotInitial);
    }

    // The data reservation: writable, zero, directly after the RELRO.
    let data = named(DATA)?;
    if data.kind != SHT_PROGBITS
        || data.flags & (SHF_ALLOC | SHF_WRITE | SHF_EXECINSTR) != SHF_ALLOC | SHF_WRITE
        || data.size == 0
    {
        return Err(ShellImageRefusal::Section(DATA));
    }
    if r.bytes(data.offset, data.size, "data reservation")?
        .iter()
        .any(|b| *b != 0)
    {
        return Err(ShellImageRefusal::DataNotZero);
    }
    if relro.address.checked_add(relro.memory_size) != Some(data.address) {
        return Err(ShellImageRefusal::Relro);
    }

    // The exported runtime surface: sorted names and one relocated pointer each.
    let names = named(NAMES)?;
    if names.flags & SHF_ALLOC != 0 {
        return Err(ShellImageRefusal::Section(NAMES));
    }
    let mut exports = BTreeSet::new();
    let mut previous: Option<&str> = None;
    for name in r
        .bytes(names.offset, names.size, "export names")?
        .split(|b| *b == 0)
    {
        let name = std::str::from_utf8(name).map_err(|_| ShellImageRefusal::Names)?;
        if name.is_empty() || previous.is_some_and(|previous| previous >= name) {
            return Err(ShellImageRefusal::Names);
        }
        previous = Some(name);
        exports.insert(name.to_owned());
    }
    let symbols = symbols(&r, &sections)?;
    let mut tables = symbols.iter().filter(|symbol| symbol.name == TABLE);
    let table = match (tables.next(), tables.next()) {
        (Some(table), None) => *table,
        _ => return Err(ShellImageRefusal::Missing("export table")),
    };
    if table.size != 8 * u64::try_from(exports.len()).expect("short") {
        return Err(ShellImageRefusal::Names);
    }
    let in_relro =
        |address: u64| relro.address <= address && address - relro.address < relro.memory_size;
    if !in_relro(table.address) || !in_relro(table.address + table.size - 1) {
        return Err(ShellImageRefusal::Relro);
    }
    // Each name's own global function definition, which its slot must hold.
    let targets = exports
        .iter()
        .map(|name| {
            let mut found = symbols.iter().filter(|symbol| {
                symbol.name == name.as_bytes()
                    && symbol.info >> 4 == STB_GLOBAL
                    && symbol.info & 0xf == STT_FUNC
                    && symbol.defined
            });
            match (found.next(), found.next()) {
                (Some(symbol), None) if executable(symbol.address) => Some(symbol.address),
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    let mut relocated = vec![0usize; exports.len()];
    for section in &sections {
        if section.kind != SHT_RELA || section.flags & SHF_ALLOC == 0 {
            continue;
        }
        if section.size % 24 != 0 {
            return Err(ShellImageRefusal::Section(".rela"));
        }
        for at in (section.offset..section.offset + section.size).step_by(24) {
            let place = r.u64(at)?;
            let info = r.u64(at + 8)?;
            let addend = r.u64(at + 16)?;
            if place < table.address || place - table.address >= table.size {
                continue;
            }
            let slot = usize::try_from((place - table.address) / 8).expect("small");
            let relative = info & 0xffff_ffff == u64::from(R_X86_64_RELATIVE) && info >> 32 == 0;
            if (place - table.address) % 8 != 0 || !relative || targets[slot] != Some(addend) {
                return Err(ShellImageRefusal::Relocation { slot });
            }
            relocated[slot] += 1;
        }
    }
    if let Some(slot) = relocated.iter().position(|count| *count != 1) {
        return Err(ShellImageRefusal::Relocation { slot });
    }

    // Geometry: appended segments start past every shell byte and page, and
    // end where the entry field's rel32 jump stops reaching.
    let occupied = loads
        .iter()
        .map(|load| {
            let start = page_floor(load.address, page);
            let end = load
                .address
                .checked_add(load.memory_size)
                .and_then(|end| page_ceil(end, page))
                .ok_or(ShellImageRefusal::Window)?;
            Ok(ByteRange {
                start,
                len: end - start,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let file_extent = u64::try_from(bytes.len()).expect("an image fits a u64");
    let start = occupied
        .iter()
        .filter_map(|range| range.end())
        .chain([file_extent])
        .max()
        .and_then(|end| page_ceil(end, page))
        .ok_or(ShellImageRefusal::Window)?;
    let reach = entry.address + 5 + u64::try_from(i32::MAX).expect("positive");
    if reach <= start {
        return Err(ShellImageRefusal::Window);
    }
    let mut patchable = vec![
        ByteRange {
            start: entry.offset,
            len: entry.size,
        },
        ByteRange {
            start: data.offset,
            len: data.size,
        },
    ];
    patchable.sort_by_key(|range| range.start);
    let imports: BTreeSet<String> = [DIRECT_ENTRY.to_owned()].into();
    Ok(TargetShellDescriptor {
        target,
        abi: shell_abi(target, &exports, &imports),
        image: digest(bytes),
        exports,
        imports,
        geometry: ShellGeometry {
            max_load_segments: APPENDED_LOADS,
            reserved_program_headers: APPENDED_LOADS,
            page_align: page,
            addresses: ByteRange {
                start,
                len: reach - start,
            },
            occupied,
            file_extent,
        },
        patchable,
        unwind_anchors: [eh_frame.offset].into(),
    })
}

/// Refuses `bytes` unless they are exactly the image `shell` describes,
/// re-derived by [`read_shell_image`].
pub fn verify_shell_image(
    shell: &TargetShellDescriptor,
    bytes: &[u8],
) -> Result<(), ShellImageRefusal> {
    if digest(bytes) != shell.image {
        return Err(ShellImageRefusal::Substituted);
    }
    if read_shell_image(shell.target, bytes)? != *shell {
        return Err(ShellImageRefusal::Substituted);
    }
    Ok(())
}
