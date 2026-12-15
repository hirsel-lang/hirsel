//! Filled target shell laws over the real x86-64 Linux shell. Run them with
//! `//tools/target-shell:fill-laws`, which supplies the shell as
//! `HIRSEL_TARGET_SHELL_X86_64`.
//!
//! A program is laid out over the shell through the Direct layout entry, and
//! the kernel and loader running the result are the independent observer of
//! its geometry. Every write the layout makes outside the shell's
//! authorized fields, appended loads and appended metadata is refused.

use crate::native_kit_shell_image_laws::{admitted, hex, shell_bytes};
use hirsel_core_driver::native::target_shell::{ShellLayoutStop, lay_out_on_shell};
use hirsel_core_layout::Target;
use hirsel_rt_host::native_kit::shell::filled::{FilledRefusal, verify_filled_image};
use hirsel_rt_host::native_kit::shell::image::read_shell_image;
use hirsel_rt_host::native_kit::shell::{ByteRange, ShellRefusal, TargetShellDescriptor};
use hirsel_rt_host::native_kit::{AdmittedKit, KitInput, digest};
use object::elf;
use object::write::{Object, Relocation, Symbol, SymbolSection};
use object::{
    Architecture, BinaryFormat, Endianness, RelocationFlags, SectionKind, SymbolFlags, SymbolKind,
    SymbolScope,
};
use std::sync::Arc;

const X86: Target = Target::X86_64Linux;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_GNU_EH_FRAME: u32 = 0x6474_e550;
const PT_GNU_RELRO: u32 = 0x6474_e552;
const PF_X: u32 = 1;
const PF_W: u8 = 2;
const DT_RELA: u64 = 7;
const R_X86_64_RELATIVE: u64 = 8;
/// The program's exit status when its code, relocated data and shell import
/// slot all hold what the layout promised.
const STARTED: i32 = 42;

/// `main` compares a relocated read-only pointer to itself with its own
/// address and checks the import slot of a shell export is relocated.
const CODE: [u8; 49] = [
    0x48, 0x8d, 0x05, 0, 0, 0, 0, // lea main(%rip), %rax
    0x48, 0x8b, 0x0d, 0, 0, 0, 0, // mov cell(%rip), %rcx
    0x48, 0x39, 0xc8, // cmp %rcx, %rax
    0x75, 0x12, // jne 37
    0x48, 0x8b, 0x15, 0, 0, 0, 0, // mov export@GOTPCREL(%rip), %rdx
    0x48, 0x85, 0xd2, // test %rdx, %rdx
    0x74, 0x0c, // je 43
    0xb8, 42, 0, 0, 0, 0xc3, // mov $42, %eax; ret
    0xb8, 1, 0, 0, 0, 0xc3, // 37: mov $1, %eax; ret
    0xb8, 2, 0, 0, 0, 0xc3, // 43: mov $2, %eax; ret
];

/// One common entry (`zR`, pc-relative sdata4 addresses, CFA = rsp + 8) and
/// one frame description of `main`, then the terminator.
const FRAMES: [u8; 48] = [
    20, 0, 0, 0, 0, 0, 0, 0, 1, b'z', b'R', 0, 1, 0x78, 16, 1, 0x1b, 0x0c, 7, 8, 0x90, 1, 0, 0, 20,
    0, 0, 0, 28, 0, 0, 0, 0, 0, 0, 0, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn program() -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let text = obj.add_section(Vec::new(), b".text.main".to_vec(), SectionKind::Text);
    obj.append_section_data(text, &CODE, 16);
    let rodata = obj.add_section(
        Vec::new(),
        b".rodata.cell".to_vec(),
        SectionKind::ReadOnlyData,
    );
    obj.append_section_data(rodata, &[0; 8], 8);
    let frames = obj.add_section(Vec::new(), b".eh_frame".to_vec(), SectionKind::ReadOnlyData);
    obj.append_section_data(frames, &FRAMES, 8);
    let symbol = |obj: &mut Object<'_>, name: &str, section, size, kind, scope| {
        obj.add_symbol(Symbol {
            name: name.as_bytes().to_vec(),
            value: 0,
            size,
            kind,
            scope,
            weak: false,
            section,
            flags: SymbolFlags::None,
        })
    };
    let main = symbol(
        &mut obj,
        "main",
        SymbolSection::Section(text),
        CODE.len() as u64,
        SymbolKind::Text,
        SymbolScope::Linkage,
    );
    let cell = symbol(
        &mut obj,
        "cell",
        SymbolSection::Section(rodata),
        8,
        SymbolKind::Data,
        SymbolScope::Compilation,
    );
    let export = symbol(
        &mut obj,
        "hirsel_core_main_error",
        SymbolSection::Undefined,
        0,
        SymbolKind::Unknown,
        SymbolScope::Unknown,
    );
    let relocations = [
        (text, 3, main, elf::R_X86_64_PC32, -4),
        (text, 10, cell, elf::R_X86_64_PC32, -4),
        (text, 22, export, elf::R_X86_64_REX_GOTPCRELX, -4),
        (rodata, 0, main, elf::R_X86_64_64, 0),
        (frames, 32, main, elf::R_X86_64_PC32, 0),
    ];
    for (section, offset, symbol, r_type, addend) in relocations {
        obj.add_relocation(
            section,
            Relocation {
                offset,
                symbol,
                addend,
                flags: RelocationFlags::Elf { r_type },
            },
        )
        .unwrap();
    }
    obj.write().unwrap()
}

struct Filled {
    shell: TargetShellDescriptor,
    kit: AdmittedKit,
    bytes: Vec<u8>,
    image: Vec<u8>,
}

fn filled() -> Filled {
    let bytes = shell_bytes();
    let shell = read_shell_image(X86, &bytes).unwrap();
    let kit = admitted(&shell);
    let (image, verified) =
        lay_out_on_shell(&shell, &kit, &bytes, vec![Arc::from(program())]).unwrap();
    assert_eq!(verified.shell(), kit.inputs[&KitInput::TargetShell]);
    assert_eq!(verified.segments(), 2);
    Filled {
        shell,
        kit,
        bytes,
        image,
    }
}

fn u16_at(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// Offsets of the image's program headers, read with the ELF64 layout.
fn program_headers(image: &[u8]) -> Vec<usize> {
    let at = usize::try_from(u64_at(image, 32)).unwrap();
    (0..u16_at(image, 56)).map(|i| at + 56 * i).collect()
}

fn program_header(image: &[u8], kind: u32) -> usize {
    let mut found = program_headers(image)
        .into_iter()
        .filter(|&at| u32_at(image, at) == kind);
    let at = found.next().unwrap();
    assert!(found.next().is_none());
    at
}

/// The byte runs where `after` differs from `before`.
fn changed(before: &[u8], after: &[u8]) -> Vec<ByteRange> {
    let mut runs: Vec<ByteRange> = Vec::new();
    for (at, _) in before
        .iter()
        .zip(after)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
    {
        let at = at as u64;
        match runs.last_mut() {
            Some(run) if run.start + run.len == at => run.len += 1,
            _ => runs.push(ByteRange { start: at, len: 1 }),
        }
    }
    runs
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:fill-laws"]
fn native_kit_shell_fill_the_laid_out_program_runs_and_writes_only_authorized_bytes() {
    let Filled {
        shell,
        bytes,
        image,
        ..
    } = filled();
    // The loader maps the appended loads, applies the added relocations,
    // protects the grown RELRO and enters the program through the patched
    // entry field.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("filled");
    std::fs::write(&path, &image).unwrap();
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&path, executable).unwrap();
    let status = std::process::Command::new(&path).status().unwrap();
    assert_eq!(status.code(), Some(STARTED));
    // Every shell byte the layout changed lies in a patchable or link field.
    let writes = changed(&bytes, &image);
    let fields: Vec<ByteRange> = shell
        .patchable
        .iter()
        .chain(&shell.link_fields)
        .copied()
        .collect();
    for write in &writes {
        assert!(
            fields.iter().any(|field| field.start <= write.start
                && write.start + write.len <= field.start + field.len),
            "{write:?} outside {fields:?}"
        );
    }
    eprintln!(
        "filled {} bytes sha256 {} over shell {}; shell writes {:?}; link fields {:?}",
        image.len(),
        hex(&digest(&image)),
        hex(&shell.image),
        writes,
        shell.link_fields,
    );
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:fill-laws"]
fn native_kit_shell_fill_the_unfilled_shell_does_not_qualify_as_a_layout() {
    let bytes = shell_bytes();
    let shell = read_shell_image(X86, &bytes).unwrap();
    let kit = admitted(&shell);
    assert_eq!(
        verify_filled_image(&shell, &kit, &bytes, &bytes),
        Err(FilledRefusal::Plan(ShellRefusal::UnresolvedImport(
            "hirsel_direct_entry".to_owned()
        )))
    );
    // A program the shell cannot resolve never reaches the writer's output.
    let unknown = program()
        .windows(22)
        .position(|w| w == b"hirsel_core_main_error")
        .unwrap();
    let mut renamed = program();
    renamed[unknown + 12..unknown + 16].copy_from_slice(b"MAIN");
    assert!(matches!(
        lay_out_on_shell(&shell, &kit, &bytes, vec![Arc::from(renamed)]),
        Err(ShellLayoutStop::Link(_) | ShellLayoutStop::Fill(_))
    ));
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:fill-laws"]
fn native_kit_shell_fill_unauthorized_writes_are_refused() {
    let Filled {
        shell,
        kit,
        bytes,
        image,
    } = filled();
    let verify = |copy: &[u8]| verify_filled_image(&shell, &kit, &bytes, copy);
    let edited = |edit: &dyn Fn(&mut Vec<u8>)| {
        let mut copy = image.clone();
        edit(&mut copy);
        verify(&copy)
    };
    let entry = usize::try_from(shell.patchable[0].start).unwrap();
    let end = |range: ByteRange| usize::try_from(range.start + range.len).unwrap();

    // A data byte past the program's data is the program's own: admitted.
    edited(&|b| b[end(shell.patchable[1]) - 1] = 0x5a).unwrap();

    // Shell code outside every field.
    let code = entry - 32;
    assert_eq!(
        edited(&|b| b[code] ^= 1),
        Err(FilledRefusal::Unauthorized(vec![ByteRange {
            start: code as u64,
            len: 1,
        }]))
    );
    // The shell's own program header table, left in place by the layout.
    assert_eq!(
        edited(&|b| b[64 + 4] ^= 1),
        Err(FilledRefusal::Unauthorized(vec![ByteRange {
            start: 68,
            len: 1
        }]))
    );
    // An entry jump into shell code instead of appended code.
    assert_eq!(
        edited(&|b| b[entry + 1..entry + 5].copy_from_slice(&(-64i32).to_le_bytes())),
        Err(FilledRefusal::Entry)
    );
    assert_eq!(edited(&|b| b[entry + 6] = 0x90), Err(FilledRefusal::Entry));

    // Program headers: a kept entry rewritten, RELRO past the reservation or
    // by part of a page, and an appended load writable and executable.
    let dynamic = program_header(&image, PT_DYNAMIC);
    let index = program_headers(&image)
        .iter()
        .position(|&at| at == dynamic)
        .unwrap();
    assert_eq!(
        edited(&|b| b[dynamic + 4] |= 1),
        Err(FilledRefusal::ProgramHeader { index })
    );
    let relro = program_header(&image, PT_GNU_RELRO) + 40;
    let grown = u64_at(&image, relro);
    for extra in [shell.geometry.relro_growth + shell.geometry.page_align, 8] {
        let memsz = grown + extra;
        let expected_growth = memsz - u64_at(&bytes, relro_in(&bytes));
        assert_eq!(
            edited(&|b| b[relro..relro + 8].copy_from_slice(&memsz.to_le_bytes())),
            Err(FilledRefusal::Plan(ShellRefusal::RelroGrowth(
                expected_growth
            )))
        );
    }
    let code_load = *program_headers(&image)
        .iter()
        .rfind(|&&at| u32_at(&image, at) == PT_LOAD && u32_at(&image, at + 4) & PF_X != 0)
        .unwrap();
    let loads = program_headers(&image).len() - 2;
    let segment = program_headers(&image)
        .iter()
        .position(|&at| at == code_load)
        .unwrap()
        - loads;
    assert_eq!(
        edited(&|b| b[code_load + 4] |= PF_W),
        Err(FilledRefusal::Plan(ShellRefusal::WritableExecutable {
            segment
        }))
    );

    // Relocations: a shell row retargeted, an added row outside the data
    // reservation, and an added row pointing into shell code.
    let rela_at = |b: &[u8]| {
        let dynamic = usize::try_from(u64_at(b, dynamic + 8)).unwrap();
        let mut at = dynamic;
        while u64_at(b, at) != DT_RELA {
            at += 16;
        }
        usize::try_from(u64_at(b, at + 8)).unwrap()
    };
    let rela = rela_at(&image);
    assert_eq!(
        edited(&|b| b[rela] ^= 8),
        Err(FilledRefusal::Relocation { row: 0 })
    );
    let lead = image[rela..]
        .chunks_exact(24)
        .take_while(|row| u64_at(row, 8) == R_X86_64_RELATIVE)
        .count();
    let shell_lead = shell_relative_rows(&bytes);
    assert!(
        lead > shell_lead,
        "the layout adds relative rows after the shell's"
    );
    let added = rela + 24 * shell_lead;
    let data_address = u64_at(&image, added);
    assert_eq!(
        edited(&|b| b[added..added + 8].copy_from_slice(&(data_address + 0x10_0000).to_le_bytes())),
        Err(FilledRefusal::Relocation { row: shell_lead })
    );
    let shell_code = u64_at(&bytes, 24);
    assert_eq!(
        edited(&|b| b[added + 16..added + 24].copy_from_slice(&shell_code.to_le_bytes())),
        Err(FilledRefusal::Relocation { row: shell_lead })
    );

    // Unwind: a shell entry rewritten, and an appended frame for other code.
    let header = program_header(&image, PT_GNU_EH_FRAME);
    let header = usize::try_from(u64_at(&image, header + 8)).unwrap();
    assert_eq!(
        edited(&|b| b[header + 16] ^= 8),
        Err(FilledRefusal::Unwind("shell entry rewritten"))
    );
    let frame = frame_of_program(&image, header);
    assert_eq!(
        edited(&|b| b[frame + 8] ^= 1),
        Err(FilledRefusal::Unwind("frame code address"))
    );

    // Section headers: a kept section's flags rewritten.
    let shoff = usize::try_from(u64_at(&image, 40)).unwrap();
    assert_eq!(
        edited(&|b| b[shoff + 64 + 8] ^= 1),
        Err(FilledRefusal::Section { index: 1 })
    );
    // A byte of padding between the shell and the appended loads.
    let tail = bytes.len();
    assert_eq!(
        edited(&|b| b[tail] = 1),
        Err(FilledRefusal::Stray { at: tail as u64 })
    );
    // Truncated before the appended section headers.
    assert!(matches!(
        verify(&image[..image.len() - 1]),
        Err(FilledRefusal::Truncated(_))
    ));
}

/// The file offset of the shell's own `PT_GNU_RELRO` memory size.
fn relro_in(bytes: &[u8]) -> usize {
    program_header(bytes, PT_GNU_RELRO) + 40
}

/// The leading relative rows of the shell's relocation table.
fn shell_relative_rows(bytes: &[u8]) -> usize {
    let shoff = usize::try_from(u64_at(bytes, 40)).unwrap();
    let names = shoff + 64 * u16_at(bytes, 62);
    let names = usize::try_from(u64_at(bytes, names + 24)).unwrap();
    let rela = (0..u16_at(bytes, 60))
        .map(|i| shoff + 64 * i)
        .find(|&at| {
            let name = names + u32_at(bytes, at) as usize;
            bytes[name..].starts_with(b".rela.dyn\0")
        })
        .unwrap();
    let (offset, size) = (u64_at(bytes, rela + 24), u64_at(bytes, rela + 32));
    bytes[usize::try_from(offset).unwrap()..][..usize::try_from(size).unwrap()]
        .chunks_exact(24)
        .take_while(|row| u64_at(row, 8) == R_X86_64_RELATIVE)
        .count()
}

/// The file offset of the program's frame description: the unwind header's
/// last entry, the highest code address.
fn frame_of_program(image: &[u8], header: usize) -> usize {
    let count = u32_at(image, header + 8) as usize;
    let last = header + 12 + 8 * (count - 1);
    let rel = i64::from(u32_at(image, last + 4) as i32);
    usize::try_from(header as i64 + rel).unwrap()
}
