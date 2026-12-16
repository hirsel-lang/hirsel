//! Filled target shell laws over the real x86-64 and AArch64 Linux shells. Run them with
//! `//tools/target-shell:fill-laws`, which supplies both target kits.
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
    let bytes = shell_bytes(X86);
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
    let bytes = shell_bytes(X86);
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
    let grown_count = u16::try_from(u16_at(&image, 56) + 1).unwrap();
    assert_eq!(
        edited(&|b| b[56..58].copy_from_slice(&grown_count.to_le_bytes())),
        Err(FilledRefusal::Plan(ShellRefusal::ProgramHeaders {
            needed: 3,
            reserved: 2
        }))
    );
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
    let shell_lead = shell_relative_rows(&bytes, R_X86_64_RELATIVE);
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
fn shell_relative_rows(bytes: &[u8], relative: u64) -> usize {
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
        .take_while(|row| u64_at(row, 8) == relative)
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

/// AArch64 main loads an imported address through its GOT slot and returns 42.
fn arm_program() -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::Aarch64, Endianness::Little);
    let text = obj.add_section(Vec::new(), b".text.main".to_vec(), SectionKind::Text);
    let code = [
        0x9000_0000u32, // adrp x0, :got:export
        0xf940_0000,    // ldr x0, [x0, :got_lo12:export]
        0xb400_0040,    // cbz x0, ret (return zero for a missing pointer)
        0x5280_0540,    // mov w0, #42
        0xd65f_03c0,    // ret
    ];
    obj.append_section_data(text, &code.map(u32::to_le_bytes).concat(), 4);
    obj.add_symbol(Symbol {
        name: b"main".to_vec(),
        value: 0,
        size: std::mem::size_of_val(&code) as u64,
        kind: SymbolKind::Text,
        scope: SymbolScope::Linkage,
        weak: false,
        section: SymbolSection::Section(text),
        flags: SymbolFlags::None,
    });
    let symbol = obj.add_symbol(Symbol {
        name: b"hirsel_core_main_error".to_vec(),
        value: 0,
        size: 0,
        kind: SymbolKind::Unknown,
        scope: SymbolScope::Unknown,
        weak: false,
        section: SymbolSection::Undefined,
        flags: SymbolFlags::None,
    });
    for (offset, r_type) in [
        (0, elf::R_AARCH64_ADR_GOT_PAGE),
        (4, elf::R_AARCH64_LD64_GOT_LO12_NC),
    ] {
        obj.add_relocation(
            text,
            Relocation {
                offset,
                symbol,
                addend: 0,
                flags: RelocationFlags::Elf { r_type },
            },
        )
        .unwrap();
    }
    obj.write().unwrap()
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:fill-laws"]
fn native_kit_shell_fill_cross_checks_arm_branch_and_relative_relocation() {
    let bytes = shell_bytes(Target::Aarch64Linux);
    let shell = read_shell_image(Target::Aarch64Linux, &bytes).unwrap();
    let kit = admitted(&shell);
    let (image, verified) =
        lay_out_on_shell(&shell, &kit, &bytes, vec![Arc::from(arm_program())]).unwrap();
    assert_eq!(verified.shell(), kit.inputs[&KitInput::TargetShell]);
    assert_eq!(verified.segments(), 2);
    let root = std::path::Path::new("../..");
    let qemu = root
        .join(std::env::var_os("HIRSEL_TOOLCHAIN_QEMU").unwrap())
        .join("qemu-aarch64");
    let sysroot = root
        .join(std::env::var_os("HIRSEL_TOOLCHAIN_ARM").unwrap())
        .join("aarch64-none-linux-gnu/libc");
    let dir = tempfile::tempdir().unwrap();
    let executable = dir.path().join("arm");
    for (program, expected) in [(&bytes, 103), (&image, STARTED)] {
        std::fs::write(&executable, program).unwrap();
        std::fs::set_permissions(
            &executable,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let result = std::process::Command::new(&qemu)
            .arg("-L")
            .arg(&sysroot)
            .arg(&executable)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(expected), "{result:?}");
    }
    let verify = |copy: &[u8]| verify_filled_image(&shell, &kit, &bytes, copy);
    let entry = usize::try_from(shell.patchable[0].start).unwrap();
    assert_eq!(u32_at(&image, entry) >> 26, 0b000101);
    for (offset, mask) in [(3, 0x80), (4, 1)] {
        // BL instead of B, or a clobbered stub tail
        let mut bad = image.clone();
        bad[entry + offset] ^= mask;
        assert_eq!(verify(&bad), Err(FilledRefusal::Entry));
    }
    // B .-4, the largest positive displacement, and -128 MiB (also
    // what a truncated +128 MiB displacement would encode).
    for instruction in [0x17ff_ffffu32, 0x15ff_ffff, 0x1600_0000] {
        let mut bad = image.clone();
        bad[entry..entry + 4].copy_from_slice(&instruction.to_le_bytes());
        assert_eq!(verify(&bad), Err(FilledRefusal::Entry));
    }

    let row = shell_relative_rows(&bytes, u64::from(elf::R_AARCH64_RELATIVE.0));
    let dynamic = program_header(&image, PT_DYNAMIC);
    let mut at = usize::try_from(u64_at(&image, dynamic + 8)).unwrap();
    while u64_at(&image, at) != DT_RELA {
        at += 16;
    }
    let info = usize::try_from(u64_at(&image, at + 8)).unwrap() + row * 24 + 8;
    assert_eq!(u64_at(&image, info), u64::from(elf::R_AARCH64_RELATIVE.0));
    let mut bad = image.clone();
    bad[info..info + 8].copy_from_slice(&R_X86_64_RELATIVE.to_le_bytes());
    assert_eq!(verify(&bad), Err(FilledRefusal::Relocation { row }));
}

/// Resolve a pointer at the far end of immutable data, edit the writable
/// bytes it names and write them to stdout. Both referenced cells are live.
pub(crate) fn effect_program(padding: usize) -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let code = [
        0x48, 0x8b, 0x35, 0, 0, 0, 0, // mov pointer(%rip), %rsi
        0xc6, 0x06, b'O', // movb $'O', (%rsi)
        0xb8, 1, 0, 0, 0, // write
        0xbf, 1, 0, 0, 0, // stdout
        0xba, 3, 0, 0, 0, // three bytes
        0x0f, 0x05, // syscall
        0xb8, 42, 0, 0, 0, 0xc3, // return 42
    ];
    let mut define = |name: &[u8], kind, bytes: &[u8], value| {
        let section = obj.add_section(Vec::new(), name.to_vec(), kind);
        obj.append_section_data(section, bytes, 8);
        let text = kind == SectionKind::Text;
        let symbol = obj.add_symbol(Symbol {
            name: if text {
                b"main".to_vec()
            } else {
                name[1..].to_vec()
            },
            value,
            size: bytes.len() as u64 - value,
            kind: if text {
                SymbolKind::Text
            } else {
                SymbolKind::Data
            },
            scope: if text {
                SymbolScope::Linkage
            } else {
                SymbolScope::Compilation
            },
            weak: false,
            section: SymbolSection::Section(section),
            flags: SymbolFlags::None,
        });
        (section, symbol)
    };
    let (text, _) = define(b".text.main", SectionKind::Text, &code, 0);
    let (ro, pointer) = define(
        b".rodata.pointer",
        SectionKind::ReadOnlyData,
        &vec![0; padding + 8],
        padding as u64,
    );
    let (_, message) = define(b".data.message", SectionKind::Data, b"?K\n", 0);
    for (section, offset, symbol, r_type, addend) in [
        (text, 3, pointer, elf::R_X86_64_PC32, -4),
        (ro, padding as u64, message, elf::R_X86_64_64, 0),
    ] {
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

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:fill-laws"]
fn standalone_reuses_one_kit_across_data_growth_and_publishes_only_verified_images() {
    use crate::native_kit::{NativeOutcome, NativeRun, NativeRunRefusal, run_with_kits};
    use crate::native_kit_laws::{Provider, edge, listing};
    use crate::native_kit_shell_image_laws::inventory;
    use hirsel_rt_host::native_kit::batch::BatchRefusal;
    use hirsel_rt_host::native_kit::shell::image::ShellImageRefusal;
    use hirsel_rt_host::native_kit::{Grant, GrantSet, KitRefusal, Role, Side};
    let role = Role::DirectLayout { standalone: true };
    let producer = inventory(role, Side::Producer, X86);
    let target = inventory(role, Side::Target, X86);
    let pins = edge(role, &producer, &target);
    let bytes = shell_bytes(X86);
    let shell = read_shell_image(X86, &bytes).unwrap();
    let kit = admitted(&shell);
    let capacity = shell.patchable[1].len;
    assert_eq!(capacity, 65536);
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    let request = |padding| NativeRun {
        role,
        host: X86,
        output: X86,
        edge: &pins,
        request: 1,
        sequence: 0,
        settings: [0; 32],
        output_limit: 4 * 1024 * 1024,
        items: vec![effect_program(padding)],
    };
    let dispatch = |run, kit, shell| {
        let mut provider = Provider::honest();
        let result = run_with_kits(run, &producer, kit, shell, &mut provider, out);
        assert!(provider.calls.is_empty());
        result
    };
    let run = |run| dispatch(run, Some(&target), Some(bytes.as_slice()));
    assert!(matches!(
        dispatch(request(0), None, Some(&bytes)),
        Err(NativeRunRefusal::Kit(KitRefusal::MissingKit {
            side: Side::Target
        }))
    ));
    for missing in [None, Some(&[][..])] {
        assert!(matches!(
            dispatch(request(0), Some(&target), missing),
            Err(NativeRunRefusal::Kit(KitRefusal::MissingInput {
                side: Side::Target,
                input: KitInput::TargetShell
            }))
        ));
    }
    let mut unsupported = target.clone();
    unsupported.target = Target::Aarch64Darwin;
    let unsupported_pins = edge(role, &producer, &unsupported);
    assert!(matches!(
        dispatch(NativeRun {
            output: unsupported.target,
            edge: &unsupported_pins,
            ..request(0)
        }, Some(&unsupported), Some(&bytes)),
        Err(NativeRunRefusal::Layout(ShellLayoutStop::Shell(
            ShellImageRefusal::UnsupportedTarget(target)
        ))) if target == unsupported.target
    ));
    let mut no_publish = pins.clone();
    no_publish.producer.grants = GrantSet::of(&[Grant::ArtifactRead]);
    let NativeOutcome::Results(private) = run(NativeRun {
        edge: &no_publish,
        ..request(0)
    })
    .unwrap() else {
        panic!()
    };
    assert!(listing(out).is_empty());
    let path = out.join("item-0");
    for padding in [0, capacity as usize, 2 * capacity as usize] {
        assert_eq!(
            run(request(padding)).unwrap(),
            NativeOutcome::Published(vec![path.clone()])
        );
        let image = std::fs::read(&path).unwrap();
        let result = std::process::Command::new(&path).output().unwrap();
        assert_eq!(result.status.code(), Some(STARTED), "{result:?}");
        assert_eq!(result.stdout, b"OK\n");
        assert!(result.stderr.is_empty());
        let verify = |b: &[u8]| verify_filled_image(&shell, &kit, &bytes, b);
        let verified = verify(&image).unwrap();
        let relro = u64_at(&image, relro_in(&image)) - u64_at(&bytes, relro_in(&bytes));
        eprintln!(
            "Direct x86 padding={padding} relro={relro} image={} sha256={} stdout=OK exit=42",
            image.len(),
            hex(&digest(&image))
        );
        if padding == 0 {
            assert_eq!(private[0], image);
            continue;
        }
        assert!(relro > capacity);
        let (index, load) = program_headers(&image)
            .into_iter()
            .enumerate()
            .find(|&(_, p)| {
                u32_at(&image, p) == PT_LOAD
                    && u64_at(&image, p + 8) == shell.geometry.addresses.start
            })
            .unwrap();
        let extent = u64_at(&image, load + 32);
        assert!(extent >= relro + 3 && extent < relro + shell.geometry.page_align);
        assert_eq!(u64_at(&image, load + 40), extent);
        let mut edited = image.clone();
        for field in [4, 8, 16, 24, 32, 40, 48] {
            edited[load + field] ^= 1;
            assert_eq!(verify(&edited), Err(FilledRefusal::ProgramHeader { index }));
            edited[load + field] ^= 1;
            assert_eq!(verify(&edited), Ok(verified.clone()));
        }
        for field in [32, 40] {
            edited[load + field..load + field + 8]
                .copy_from_slice(&(shell.geometry.addresses.len + 1).to_le_bytes());
        }
        assert_eq!(verify(&edited), Err(FilledRefusal::ProgramHeader { index }));
        let limit = image.len() as u64 - 1;
        assert!(
            matches!(run(NativeRun { output_limit: limit, ..request(padding) }),
            Err(NativeRunRefusal::Reply(BatchRefusal::OutputLimit { limit: actual })) if actual == limit)
        );
        assert_eq!(std::fs::read(&path).unwrap(), image);
        assert_eq!(listing(out), ["item-0".to_owned()].into());
    }
}
