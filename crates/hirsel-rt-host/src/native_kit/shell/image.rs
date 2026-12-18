//! The independent reader of a linked target shell image.
//!
//! [`read_shell_image`] derives a [`ShellImage`] from the shell's
//! own bytes and refuses any image that is not an unfilled shell: the entry
//! field must still hold its refusing stub, the data reservation must be
//! zero, callable exports must relocate into code and the optional Exec
//! slot must relocate to the exact protected operations object.
//! It shares no code with any ELF writer. [`verify_shell_image`] repeats the
//! derivation on every use, so substituted bytes never pass for a bound
//! descriptor.

use super::{
    ByteRange, ExecBinding, ShellGeometry, ShellImage, TargetShellDescriptor, put_len, put_symbols,
    put_u64,
};
use crate::native_kit::{Digest, batch::target_tag, digest};
use hirsel_core_layout::{Arch, Target};
use std::collections::BTreeSet;

/// The application entry a standalone layout supplies: the target of the
/// jump it patches into the shell's entry field.
pub const DIRECT_ENTRY: &str = "hirsel_direct_entry";

/// The x86-64 entry field before a layout patches it:
/// `mov $103, %eax; ret` (HIRSEL_CORE_NOT_STARTED), then `int3` padding.
pub const X86_64_ENTRY_STUB: [u8; 16] = [
    0xb8, 0x67, 0, 0, 0, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
];

/// AArch64: mov w0, #103; ret; brk #0; brk #0.
pub const AARCH64_ENTRY_STUB: [u8; 16] = [
    0xe0, 0x0c, 0x80, 0x52, 0xc0, 3, 0x5f, 0xd6, 0, 0, 0x20, 0xd4, 0, 0, 0x20, 0xd4,
];

const PHENT: u64 = 56;
/// Linux load_elf_phdrs limits the entire table to 64 KiB.
const MAX_PHDR_BYTES: u64 = 65536;

/// Load segments a standalone layout appends: its code and its read-only
/// relocation and unwind metadata. The program header table is rewritten
/// with exactly these two entries added.
const APPENDED_LOADS: u16 = 2;

const ENTRY: &str = ".hirsel_host_entry";
const DATA: &str = ".hirsel_atom_data";
/// The shell's local symbol naming its export table.
const TABLE: &[u8] = b"__hirsel_atom_host_imports";
const NAMES: &str = ".hirsel_host_names";

const MARKER: &str = ".hirsel_exec_binding";
const EXEC_ABI: &[u8] = b"v1:relro-object:hirsel_core_os_exec_ops";
const SLOT: &[u8] = b"__hirsel_atom_exec_binding";
const OBJECT: &[u8] = b"hirsel_core_os_exec_ops";
const TASK_ABI: &str = ".hirsel_task_abi";
const BASE_NAMES: &[u8] =
    b"hirsel_core_main_error\0hirsel_core_os_run_output_streams\0hirsel_core_os_run_without_digest";
/// SHA-256 of .hirsel_host_names, a NUL and .hirsel_task_abi, in that order.
/// Both Linux psABIs share the v2 declarations in tools/target-shell/shell.bzl.
/// The existing ABI digest distinguishes the two surfaces and targets. The
/// image digest also pins every signature, layout, offset and relocation.
const LIVE_TASKS_V2: Digest = [
    0x3a, 0x08, 0x99, 0xe4, 0x0c, 0x40, 0x97, 0x1a, 0xb6, 0x98, 0x75, 0x63, 0x65, 0xa2, 0xdc, 0x68,
    0x8f, 0x86, 0x87, 0x2d, 0x8c, 0xe6, 0x4d, 0x95, 0x38, 0x2e, 0x52, 0x1e, 0xd2, 0x1c, 0xe7, 0x2d,
];

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_PHDR: u32 = 6;
const PT_GNU_EH_FRAME: u32 = 0x6474_e550;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PT_GNU_RELRO: u32 = 0x6474_e552;
const PF_R: u32 = 4;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHT_DYNAMIC: u32 = 6;
const DT_NULL: u64 = 0;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_RELAENT: u64 = 9;
const DT_REL: u64 = 17;
const DT_PLTREL: u64 = 20;
const DT_JMPREL: u64 = 23;
const DT_PLTRELSZ: u64 = 2;
const DT_RELACOUNT: u64 = 0x6fff_fff9;
const DT_RELR: u64 = 36;
const SHF_GNU_RETAIN: u64 = 0x20_0000;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;
const R_X86_64_RELATIVE: u64 = 8;
const R_AARCH64_RELATIVE: u64 = 1027;
const STB_GLOBAL: u8 = 1;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;

/// Why a shell image was refused. No descriptor is produced.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShellImageRefusal {
    /// No reader exists for this target's shells.
    UnsupportedTarget(Target),
    /// A header, table or named range lies outside the image.
    Truncated(&'static str),
    /// Not a little-endian ELF64 position-independent executable for the target.
    Header(&'static str),
    /// The program header table cannot grow by the reserved entries.
    HeaderReservation,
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
pub fn shell_abi(
    target: Target,
    exports: &BTreeSet<String>,
    imports: &BTreeSet<String>,
    binding: Option<ExecBinding>,
) -> Digest {
    let mut out = b"hirsel-target-shell-abi\0".to_vec();
    out.push(target_tag(target));
    let contract: &[u8] = match target {
        Target::X86_64Linux => b"sysv-x86_64;elf64-pie;glibc-2.28;entry-jmp-rel32;not-started-103",
        Target::Aarch64Linux => b"aapcs64;elf64-pie;glibc-2.28;entry-b-imm26;not-started-103",
        Target::Aarch64Darwin | Target::Aarch64Ios | Target::Aarch64IosSim => b"",
    };
    put_len(&mut out, contract.len());
    out.extend(contract);
    put_symbols(&mut out, exports);
    put_symbols(&mut out, imports);
    if let Some(binding) = binding {
        put_len(&mut out, EXEC_ABI.len());
        out.extend(EXEC_ABI);
        put_u64(&mut out, 8);
        put_u64(&mut out, 8);
        put_u64(&mut out, binding.relative);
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
    physical: u64,
    file_size: u64,
    memory_size: u64,
    align: u64,
}

impl Program {
    fn read(r: &Reader<'_>, at: u64) -> Result<Self, ShellImageRefusal> {
        r.bytes(at, 56, "program headers")?;
        Ok(Program {
            kind: r.u32(at)?,
            flags: r.u32(at + 4)?,
            offset: r.u64(at + 8)?,
            address: r.u64(at + 16)?,
            physical: r.u64(at + 24)?,
            file_size: r.u64(at + 32)?,
            memory_size: r.u64(at + 40)?,
            align: r.u64(at + 48)?,
        })
    }

    /// The file offset holding the loaded byte at `address`, when this
    /// segment's file bytes hold `len` bytes from it.
    fn file_offset(&self, address: u64, len: u64) -> Option<u64> {
        let skip = address.checked_sub(self.address)?;
        (skip.checked_add(len)? <= self.file_size).then(|| self.offset + skip)
    }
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
    entsize: u64,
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
    section: usize,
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
    if table.entsize != 24 || table.size % 24 != 0 {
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
                section: usize::from(r.u16(at + 6)?),
                address: r.u64(at + 8)?,
                size: r.u64(at + 16)?,
            })
        })
        .collect()
}

/// Derives the descriptor of the unfilled shell `bytes` for `target`.
pub fn read_shell_image(target: Target, bytes: &[u8]) -> Result<ShellImage, ShellImageRefusal> {
    let (machine, interpreter, stub, relative, reach): (_, &[u8], _, _, _) = match target {
        Target::X86_64Linux => (
            62,
            b"/lib64/ld-linux-x86-64.so.2\0",
            X86_64_ENTRY_STUB,
            R_X86_64_RELATIVE,
            5 + i32::MAX as u64,
        ),
        Target::Aarch64Linux => (
            183,
            b"/lib/ld-linux-aarch64.so.1\0",
            AARCH64_ENTRY_STUB,
            R_AARCH64_RELATIVE,
            1 << 27,
        ),
        Target::Aarch64Darwin | Target::Aarch64Ios | Target::Aarch64IosSim => {
            return Err(ShellImageRefusal::UnsupportedTarget(target));
        }
    };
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
    if r.u16(18)? != machine {
        return Err(ShellImageRefusal::Header("machine"));
    }
    let entry_point = r.u64(24)?;
    let (phoff, shoff) = (r.u64(32)?, r.u64(40)?);
    let (phentsize, phnum) = (r.u16(54)?, r.u16(56)?);
    let (shentsize, shnum, shstrndx) = (r.u16(58)?, r.u16(60)?, r.u16(62)?);
    if u64::from(phentsize) != PHENT || shentsize != 64 {
        return Err(ShellImageRefusal::Header("header entry size"));
    }
    // The writer moves the table into an appended load. Its reservation is
    // capacity for additional entries, not slack at the old file offset.
    let table_size = u64::from(phnum) * PHENT;
    let grown_size = table_size + u64::from(APPENDED_LOADS) * PHENT;
    if grown_size > MAX_PHDR_BYTES {
        return Err(ShellImageRefusal::HeaderReservation);
    }
    let programs = (0..u64::from(phnum))
        .map(|i| {
            let at = phoff
                .checked_add(i * PHENT)
                .ok_or(ShellImageRefusal::Truncated("program headers"))?;
            Program::read(&r, at)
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
            entsize: r.u64(shoff + i * 64 + 56)?,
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
    let phdr = one(PT_PHDR, "PT_PHDR")?;
    let interp = one(PT_INTERP, "PT_INTERP")?;
    if r.bytes(interp.offset, interp.file_size, "interpreter")? != interpreter {
        return Err(ShellImageRefusal::Header("interpreter"));
    }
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
        let aligned = match target.arch() {
            Arch::X86_64 => load.align.is_power_of_two(),
            Arch::Aarch64 => load.align == 65536,
        };
        let bad = !aligned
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
    if phdr.offset != phoff
        || phdr.file_size != table_size
        || phdr.memory_size != table_size
        || !loads
            .iter()
            .any(|load| load.file_offset(phdr.address, table_size) == Some(phoff))
    {
        return Err(ShellImageRefusal::Header("PT_PHDR"));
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
    let entry_alignment = match target.arch() {
        Arch::X86_64 => 1,
        Arch::Aarch64 => 4,
    };
    if entry.kind != SHT_PROGBITS
        || entry.flags & (SHF_ALLOC | SHF_EXECINSTR) != SHF_ALLOC | SHF_EXECINSTR
        || entry.size != 16
        || entry.address % entry_alignment != 0
        || !loads.iter().any(|load| {
            load.flags & PF_X != 0
                && load.file_offset(entry.address, entry.size) == Some(entry.offset)
        })
    {
        return Err(ShellImageRefusal::Section(ENTRY));
    }
    if r.bytes(entry.offset, entry.size, "entry field")? != stub {
        return Err(ShellImageRefusal::EntryNotInitial);
    }

    // The data reservation: writable, zero, directly after the RELRO.
    let data = named(DATA)?;
    if data.kind != SHT_PROGBITS
        || data.flags & (SHF_ALLOC | SHF_WRITE | SHF_EXECINSTR) != SHF_ALLOC | SHF_WRITE
        || data.size == 0
        || !loads.iter().any(|load| {
            load.flags & PF_W != 0 && load.file_offset(data.address, data.size) == Some(data.offset)
        })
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
    let protected = ByteRange {
        start: relro.address,
        len: relro.memory_size,
    };
    let functions = ByteRange {
        start: table.address,
        len: table.size,
    };
    if !protected.contains(functions) || table.address % 8 != 0 {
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
                    && symbol.section != 0
            });
            match (found.next(), found.next()) {
                (Some(symbol), None) if executable(symbol.address) => Some(symbol.address),
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    let has_exec = sections.iter().any(|s| s.name == MARKER.as_bytes())
        || symbols.iter().any(|s| s.name == SLOT || s.name == OBJECT);
    let mapped = |s: Section<'_>| {
        s.flags & SHF_ALLOC != 0
            && loads.iter().any(|load| {
                load.flags & PF_R != 0 && load.file_offset(s.address, s.size) == Some(s.offset)
            })
    };
    let dynamic = named(".dynamic")?;
    let loader = one(PT_DYNAMIC, "PT_DYNAMIC")?;
    let bad_dynamic = ShellImageRefusal::Section(".dynamic");
    if dynamic.kind != SHT_DYNAMIC
        || dynamic.entsize != 16
        || dynamic.size % 16 != 0
        || !mapped(dynamic)
        || loader.offset != dynamic.offset
        || loader.address != dynamic.address
        || loader.file_size != dynamic.size
        || loader.memory_size != dynamic.size
    {
        return Err(bad_dynamic);
    }
    let mut tags = std::collections::BTreeMap::new();
    for at in (dynamic.offset..dynamic.offset + dynamic.size).step_by(16) {
        let tag = r.u64(at)?;
        match tag {
            DT_RELR | DT_REL => return Err(bad_dynamic),
            DT_NULL | DT_RELA | DT_RELASZ | DT_RELAENT | DT_JMPREL | DT_PLTREL | DT_PLTRELSZ
            | DT_RELACOUNT => {
                if tags.insert(tag, at + 8).is_some() {
                    return Err(bad_dynamic);
                }
                if tag == DT_NULL {
                    break;
                }
            }
            _ => {}
        }
    }
    let value = |tag| tags.get(&tag).map(|&at| r.u64(at)).transpose();
    if !tags.contains_key(&DT_NULL) || value(DT_RELAENT)? != Some(24) {
        return Err(bad_dynamic);
    }
    let (Some(&rela_at), Some(&rela_size_at)) = (tags.get(&DT_RELA), tags.get(&DT_RELASZ)) else {
        return Err(ShellImageRefusal::Missing("DT_RELA"));
    };
    let relocations = |name, ptr, len| {
        let s = named(name)?;
        if s.kind != SHT_RELA
            || s.entsize != 24
            || s.size % 24 != 0
            || !mapped(s)
            || value(ptr)? != Some(s.address)
            || value(len)? != Some(s.size)
        {
            return Err(ShellImageRefusal::Section(name));
        }
        Ok(s)
    };
    let rela = relocations(".rela.dyn", DT_RELA, DT_RELASZ)?;
    let relative_count = value(DT_RELACOUNT)?.unwrap_or(0);
    if relative_count > rela.size / 24 {
        return Err(bad_dynamic);
    }
    let plt = match (value(DT_JMPREL)?, value(DT_PLTREL)?, value(DT_PLTRELSZ)?) {
        (None, None, None) => None,
        (Some(_), Some(DT_RELA), Some(_)) => {
            Some(relocations(".rela.plt", DT_JMPREL, DT_PLTRELSZ)?)
        }
        _ => return Err(bad_dynamic),
    };

    // Geometry: appended segments start past every shell byte and page, and
    // end at the target entry branch's reach.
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
    if has_exec
        && occupied
            .windows(2)
            .any(|pair| pair[0].end().is_none_or(|end| end > pair[1].start))
    {
        return Err(ShellImageRefusal::Relro);
    }
    let file_extent = u64::try_from(bytes.len()).expect("an image fits a u64");
    let start = occupied
        .iter()
        .filter_map(|range| range.end())
        .chain([file_extent])
        .max()
        .and_then(|end| page_ceil(end, page))
        .ok_or(ShellImageRefusal::Window)?;
    let reach = entry
        .address
        .checked_add(reach)
        .ok_or(ShellImageRefusal::Window)?;
    if start
        .checked_add(grown_size)
        .and_then(|end| page_ceil(end, page))
        .is_none_or(|code| code >= reach)
    {
        return Err(ShellImageRefusal::Window);
    }
    // Older shells share this load with mutable runtime globals. They can
    // use their original reservation but cannot rebind the load or extend it.
    let dedicated_data = loads.last().is_some_and(|load| {
        load.address == data.address
            && load.physical == data.address
            && load.offset == data.offset
            && load.file_size == data.size
            && load.memory_size == data.size
            && load.flags == PF_R | PF_W
            && load.align == page
            && data.address % page == 0
            && occupied[..occupied.len() - 1]
                .iter()
                .all(|range| range.end().is_some_and(|end| end <= data.address))
    });
    let relro_growth = if dedicated_data {
        // The backing begins at start. Leave space for the moved PHDR,
        // at least one page of code, and the read-only tables.
        let code_and_headers = page_ceil(grown_size, page)
            .and_then(|n| n.checked_add(page))
            .ok_or(ShellImageRefusal::Window)?;
        page_floor((reach - start - 1).saturating_sub(code_and_headers), page)
            .max(page_floor(data.size, page))
    } else {
        page_floor(data.size, page)
    };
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
    // The header table fields (e_phoff, e_shoff, e_phnum, e_shnum) and the
    // two relocation table values.
    let mut link_fields = vec![
        ByteRange { start: 32, len: 8 },
        ByteRange { start: 40, len: 8 },
        ByteRange { start: 56, len: 2 },
        ByteRange { start: 60, len: 2 },
        ByteRange {
            start: rela_at,
            len: 8,
        },
        ByteRange {
            start: rela_size_at,
            len: 8,
        },
    ];
    link_fields.sort_by_key(|range| range.start);
    let invalid = ShellImageRefusal::Section(MARKER);
    let exec_binding = if has_exec {
        let marker = named(MARKER).map_err(|_| invalid.clone())?;
        if marker.kind != SHT_PROGBITS
            || marker.flags != SHF_GNU_RETAIN
            || r.bytes(marker.offset, marker.size, MARKER)? != EXEC_ABI
            || data.size < page
            || !dedicated_data
        {
            return Err(invalid);
        }
        let storage = named(".data.rel.ro").map_err(|_| invalid.clone())?;
        if storage.kind != SHT_PROGBITS
            || !mapped(storage)
            || storage.flags & (SHF_WRITE | SHF_EXECINSTR) != SHF_WRITE
        {
            return Err(invalid);
        }
        let pointer = |name: &[u8], info| {
            let mut found = symbols.iter().filter(|s| s.name == name);
            let symbol = found.next()?;
            let range = ByteRange {
                start: symbol.address,
                len: 8,
            };
            let file = ByteRange {
                start: storage
                    .offset
                    .checked_add(symbol.address.checked_sub(storage.address)?)?,
                len: 8,
            };
            let region = ByteRange {
                start: storage.address,
                len: storage.size,
            };
            if found.next().is_some()
                || symbol.info != info
                || symbol.size != 8
                || sections.get(symbol.section)?.name != storage.name
                || symbol.address % 8 != 0
                || !region.contains(range)
                || !protected.contains(range)
                || functions.overlaps(range)
                || patchable
                    .iter()
                    .chain(&link_fields)
                    .any(|p| p.overlaps(file))
                || !loads.iter().any(|load| {
                    load.flags == PF_R | PF_W
                        && load.file_offset(symbol.address, 8) == Some(file.start)
                })
            {
                return None;
            }
            Some(symbol.address)
        };
        let slot = pointer(SLOT, STT_OBJECT).ok_or_else(|| invalid.clone())?;
        let object =
            pointer(OBJECT, STB_GLOBAL << 4 | STT_OBJECT).ok_or_else(|| invalid.clone())?;
        if slot == object || functions.end() != Some(slot) {
            return Err(invalid);
        }
        Some(ExecBinding {
            slot,
            relative,
            object,
        })
    } else {
        None
    };

    let entry_range = ByteRange {
        start: entry.address,
        len: entry.size,
    };
    let (global_data, jump_slot) = match target.arch() {
        Arch::X86_64 => (6, 7),
        Arch::Aarch64 => (1025, 1026),
    };
    let mut relocated = vec![false; exports.len()];
    let mut seen = [false; 2];
    for (is_plt, section) in [(false, Some(rela)), (true, plt)] {
        let Some(section) = section else { continue };
        for at in (section.offset..section.offset + section.size).step_by(24) {
            let place = r.u64(at)?;
            let info = r.u64(at + 8)?;
            let addend = r.u64(at + 16)?;
            let write = ByteRange {
                start: place,
                len: 8,
            };
            if let Some(binding) = exec_binding {
                for (i, start) in [binding.slot, binding.object].into_iter().enumerate() {
                    if !write.overlaps(ByteRange { start, len: 8 }) {
                        continue;
                    }
                    let correct = if i == 0 {
                        addend == binding.object
                    } else {
                        executable(addend)
                            && addend % entry_alignment == 0
                            && !entry_range.contains(ByteRange {
                                start: addend,
                                len: 1,
                            })
                    };
                    if is_plt || seen[i] || place != start || info != relative || !correct {
                        return Err(invalid);
                    }
                    seen[i] = true;
                }
                // Other relocation kinds can write more than one word.
                let kind = info & 0xffff_ffff;
                let supported = if is_plt {
                    kind == jump_slot
                } else {
                    info == relative || kind == global_data
                };
                if !supported {
                    return Err(bad_dynamic);
                }
            }
            if !is_plt && (at - section.offset) / 24 < relative_count && info != relative {
                return Err(bad_dynamic);
            }
            if write.end().is_none() {
                return Err(bad_dynamic);
            }
            if write.overlaps(functions) {
                let diff = place.saturating_sub(table.address);
                let slot = usize::try_from(diff / 8).expect("small");
                if is_plt
                    || place < table.address
                    || diff % 8 != 0
                    || info != relative
                    || targets[slot] != Some(addend)
                    || relocated[slot]
                {
                    return Err(ShellImageRefusal::Relocation { slot });
                }
                relocated[slot] = true;
            }
        }
    }
    if exec_binding.is_some() && seen != [true, true] {
        return Err(invalid);
    }
    if let Some(slot) = relocated.iter().position(|done| !done) {
        return Err(ShellImageRefusal::Relocation { slot });
    }
    // A standalone base shell cannot satisfy task imports. Every other
    // surface needs the complete live inventory, even on first admission
    // before a kit digest exists. Do not infer a grant from its presence.
    let surface = r.bytes(names.offset, names.size, NAMES)?;
    if has_exec || surface != BASE_NAMES || sections.iter().any(|s| s.name == TASK_ABI.as_bytes()) {
        let abi = named(TASK_ABI)?;
        if abi.kind != SHT_PROGBITS || abi.flags & SHF_ALLOC != 0 {
            return Err(ShellImageRefusal::Section(TASK_ABI));
        }
        let mut inventory = surface.to_vec();
        inventory.push(0);
        inventory.extend(r.bytes(abi.offset, abi.size, TASK_ABI)?);
        if digest(&inventory) != LIVE_TASKS_V2 {
            return Err(ShellImageRefusal::Section(TASK_ABI));
        }
    }

    let imports: BTreeSet<String> = [DIRECT_ENTRY.to_owned()].into();
    Ok(ShellImage {
        exec_binding,
        descriptor: TargetShellDescriptor {
            target,
            abi: shell_abi(target, &exports, &imports, exec_binding),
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
                relro_growth,
            },
            patchable,
            link_fields,
            unwind_anchors: [eh_frame.offset].into(),
        },
    })
}

/// Refuses `bytes` unless they are exactly the image `shell` describes,
/// re-derived by [`read_shell_image`].
pub fn verify_shell_image(shell: &ShellImage, bytes: &[u8]) -> Result<(), ShellImageRefusal> {
    if digest(bytes) != shell.image || read_shell_image(shell.target, bytes)? != *shell {
        return Err(ShellImageRefusal::Substituted);
    }
    Ok(())
}
