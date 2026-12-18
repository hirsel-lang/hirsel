use crate::protected::{
    ALIGN, ENTRY, MAGIC, ROW, build, verify_call_for, verify_mapping, verify_set,
};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::Target;
use hirsel_mod::Header;
use object::{
    Object, ObjectSection, ObjectSegment, ObjectSymbol, RelocationFlags, RelocationTarget, elf,
    macho,
};
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tool(name: &str) -> Command {
    Command::new(
        PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").unwrap())
            .join("bin")
            .join(name),
    )
}

fn run(root: &Path, command: &mut Command) {
    let output = command.current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "{command:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assemble(root: &Path, target: Target, name: &str, code: &str) -> Vec<u8> {
    let source = format!("{name}.s");
    let object = format!("{name}.o");
    fs::write(root.join(&source), code).unwrap();
    run(
        root,
        tool("clang")
            .arg(format!("--target={}", target.llvm_triple()))
            .args(["-c", &source, "-o", &object]),
    );
    fs::read(root.join(object)).unwrap()
}

fn unit(root: &Path, target: Target, value: u8) -> Vec<u8> {
    let symbol = format!("{}{ENTRY}", target.symbol_prefix());
    let object = assemble(
        root,
        target,
        "kernel",
        &format!(".text\n.globl {symbol}\n{symbol}:\nmov w0, #{value}\nret\n"),
    );
    let id = ContentHash([value; 32]);
    let header = Header {
        target,
        backend: hirsel_mod::Backend::Llvm,
        policy: 0,
        abi: id,
        compiler: id,
        coreir: id,
        text_align: 0,
        data_align: 0,
        density: hirsel_mod::Density::Packed,
    };
    let mut row = [0; ROW];
    row[96..].fill(value);
    let bytes = build(header, &object, &row, "synthetic").unwrap();
    assert!(bytes[ROW..].starts_with(MAGIC));
    bytes
}

fn caller(root: &Path, target: Target, size: usize) -> [u64; 2] {
    // The control host compares every byte with a separate complemented copy.
    // Only the two kernel entries return 17 and 29.
    let code = format!(
        r#"
.text
.globl _start, _host
_start:
    adr x0, expected_a
    bl _call_a
    cmp w0, #17
    b.ne wrong_result
    adr x0, expected_b
    bl _call_b
    cmp w0, #29
    b.ne wrong_result
    mov x0, #0
    b finish
wrong_result:
    mov x0, #72
    b finish
refused:
    mov x0, #71
finish:
    mov x8, #93
    svc #0
_host:
    mov x2, #{size}
1:
    sub x2, x2, #1
    ldrb w3, [x0, x2]
    ldrb w4, [x1, x2]
    eor w3, w3, w4
    cmp w3, #255
    b.ne refused
    cbnz x2, 1b
    ldr x2, [x1, #80]
    add x2, x1, x2
    br x2
expected_a:
    .incbin "a.ref"
expected_b:
    .incbin "b.ref"
"#
    );
    let object = assemble(root, target, "caller", &code);
    let file = object::File::parse(&*object).unwrap();
    let mut sites = [None; 2];
    for section in file.sections() {
        for (at, reloc) in section.relocations() {
            let RelocationTarget::Symbol(index) = reloc.target() else {
                continue;
            };
            let symbol = file.symbol_by_index(index).unwrap();
            let i = match symbol.name().unwrap() {
                "_call_a" => 0,
                "_call_b" => 1,
                _ => continue,
            };
            assert!(symbol.is_undefined());
            assert_eq!(reloc.addend(), 0);
            assert!(matches!(
                reloc.flags(),
                RelocationFlags::Elf {
                    r_type: elf::R_AARCH64_CALL26
                } | RelocationFlags::MachO {
                    r_type: macho::ARM64_RELOC_BRANCH26,
                    r_length: 2,
                    r_pcrel: true
                }
            ));
            assert_eq!(
                &section.data().unwrap()[at as usize..][..4],
                &0x94000000u32.to_le_bytes()
            );
            assert!(
                sites[i]
                    .replace(
                        at + section.address() - file.symbol_by_name("_start").unwrap().address()
                    )
                    .is_none()
            );
        }
    }
    sites.map(Option::unwrap)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Form {
    Direct,
    Relaxed,
    Veneer,
    Got,
}

fn thunks(root: &Path, target: Target, form: Form) {
    let apple = target.apple().is_some();
    let mut code = String::new();
    for id in ["a", "b"] {
        let pair = match (apple, form) {
            (false, Form::Got) => "adrp x1, :got:_row_ID\nldr x1, [x1, :got_lo12:_row_ID]",
            (false, _) => "adrp x1, _row_ID\nadd x1, x1, :lo12:_row_ID",
            (true, Form::Got) => "adrp x1, _slot_ID@PAGE\nldr x1, [x1, _slot_ID@PAGEOFF]",
            (true, _) => "adrp x1, _row_ID@PAGE\nadd x1, x1, _row_ID@PAGEOFF",
        };
        code.push_str(&format!(".text\n.globl _call_{id}\n_call_{id}:\n"));
        let veneer = |to: &str| {
            if apple {
                format!("adrp x16, {to}@PAGE\nadd x16, x16, {to}@PAGEOFF\nbr x16\n")
            } else {
                format!("adrp x16, {to}\nadd x16, x16, :lo12:{to}\nbr x16\n")
            }
        };
        if form == Form::Veneer {
            code.push_str(&veneer(&format!("_thunk_{id}")));
            code.push_str(&format!("_thunk_{id}:\n"));
        }
        code.push_str(&pair.replace("ID", id));
        if form == Form::Veneer {
            code.push_str("\nb 1f\n1:\n");
            code.push_str(&veneer("_host"));
        } else {
            code.push_str("\nb _host\n");
        }
        if apple && form == Form::Got {
            code.push_str(&format!(
                ".section __DATA_CONST,__const\n.p2align 3\n_slot_{id}: .quad _row_{id}\n"
            ));
        }
    }
    let bytes = assemble(root, target, "thunks", &code);
    let file = object::File::parse(&*bytes).unwrap();
    let relocs = file
        .sections()
        .flat_map(|s| s.relocations().map(|(_, r)| r.flags()))
        .collect::<Vec<_>>();
    let types: Vec<_> = relocs
        .iter()
        .map(|flags| match flags {
            RelocationFlags::MachO { r_type, .. } => u32::from(r_type.0),
            RelocationFlags::Elf { r_type } => r_type.0,
            _ => panic!("unexpected relocation"),
        })
        .collect();
    let expected = match (apple, form) {
        (false, Form::Got) => [
            elf::R_AARCH64_ADR_GOT_PAGE.0,
            elf::R_AARCH64_LD64_GOT_LO12_NC.0,
        ],
        (false, _) => [
            elf::R_AARCH64_ADR_PREL_PG_HI21.0,
            elf::R_AARCH64_ADD_ABS_LO12_NC.0,
        ],
        (true, _) => [
            macho::ARM64_RELOC_PAGE21.0.into(),
            macho::ARM64_RELOC_PAGEOFF12.0.into(),
        ],
    };
    assert!(
        expected
            .iter()
            .all(|t| types.iter().filter(|v| *v == t).count() >= 2)
    );
    eprintln!("{target:?} {form:?} {relocs:?}");
    let section = if apple {
        ".section __TEXT,__hirsel_private,regular,pure_instructions"
    } else {
        ".section .hirsel.protected,\"ax\",@progbits"
    };
    assemble(
        root,
        target,
        "rows",
        &format!(
            "{section}\n.p2align 12\n.globl _row_a, _row_b\n_row_a: .incbin \"a.unit\"\n.p2align 12\n_row_b: .incbin \"b.unit\"\n"
        ),
    );
}

fn link(root: &Path, target: Target, form: Form) -> ([u64; 6], Vec<u8>) {
    let mut ld = tool("ld.lld");
    if let Some(apple) = target.apple() {
        ld.arg0("ld64.lld")
            .args(["-arch", "arm64"])
            .args(apple.platform_version_args())
            .args([
                "-fixup_chains",
                "-no_exported_symbols",
                "-no_adhoc_codesign",
            ]);
    } else if form == Form::Got {
        ld.args([
            "-pie",
            "--dynamic-linker",
            "/lib/ld-linux-aarch64.so.1",
            "-z",
            "relro",
            "--no-relax",
        ]);
    } else if form != Form::Relaxed {
        ld.args(["-static", "--no-relax"]);
    } else {
        ld.arg("-static");
    }
    run(
        root,
        ld.args([
            "-e", "_start", "caller.o", "thunks.o", "rows.o", "-o", "linked",
        ]),
    );
    let bytes = fs::read(root.join("linked")).unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let names = ["_start", "_host", "_call_a", "_call_b", "_row_a", "_row_b"];
    let addresses = names.map(|s| file.symbol_by_name(s).unwrap().address());
    run(
        root,
        tool("llvm-objcopy").args(["--strip-all", "linked", "stripped"]),
    );
    let image = fs::read(root.join("stripped")).unwrap();
    let stripped = object::File::parse(&*image).unwrap();
    assert!(names.iter().all(|s| stripped.symbol_by_name(s).is_none()));
    (addresses, image)
}

fn offset(image: &[u8], address: u64) -> usize {
    object::File::parse(image)
        .unwrap()
        .segments()
        .find_map(|s| {
            s.data_range(address, 1)
                .unwrap()
                .map(|_| (s.file_range().0 + (address - s.address())) as usize)
        })
        .unwrap()
}

fn qemu(root: &Path, target: Target, image: &[u8], expected: i32) {
    if target.apple().is_some() {
        return;
    }
    let Some(runner) = std::env::var_os("HIRSEL_QEMU_AARCH64") else {
        return;
    };
    fs::write(root.join("stripped"), image).unwrap();
    let status = Command::new(runner)
        .current_dir(root)
        .arg("-L")
        .arg(std::env::var_os("HIRSEL_AARCH64_SYSROOT").unwrap())
        .arg("stripped")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(expected));
    eprintln!("QEMU exit {expected}");
}

fn loader_refusals(target: Target, image: &[u8], site: u64, host: u64, unit: &[u8], form: Form) {
    use object::read::elf::ProgramHeader;
    let file = object::File::parse(image).unwrap();
    let refuse = |field: *const u8, mask| {
        let mut changed = image.to_vec();
        changed[field.addr() - image.as_ptr().addr()] ^= mask;
        assert!(verify_call_for(target, &changed, site, host, unit).is_err());
    };
    match file {
        object::File::Elf64(f) => {
            let ph = |kind| {
                f.elf_program_headers()
                    .iter()
                    .find(|p| {
                        p.p_type(f.endian()) == kind
                            && (kind != elf::PT_LOAD || p.p_flags(f.endian()).contains(elf::PF_X))
                    })
                    .unwrap()
            };
            refuse(std::ptr::from_ref(&ph(elf::PT_LOAD).p_flags).cast(), 2);
            if form == Form::Got {
                refuse(std::ptr::from_ref(&ph(elf::PT_GNU_RELRO).p_type).cast(), 1);
                let mut changed = image.to_vec();
                let rela = f
                    .section_by_name(".rela.dyn")
                    .unwrap()
                    .file_range()
                    .unwrap()
                    .0 as usize;
                changed[rela..rela + 8].copy_from_slice(&site.to_le_bytes());
                assert_eq!(
                    verify_call_for(target, &changed, site, host, unit).unwrap_err(),
                    super::FIXUP
                );
            }
        }
        object::File::MachO64(f) => {
            let segment = |name| {
                f.segments()
                    .find(|s| s.name().unwrap() == Some(name))
                    .unwrap()
                    .macho_segment()
            };
            refuse(std::ptr::from_ref(&segment("__TEXT").initprot).cast(), 2);
            if form == Form::Got {
                refuse(
                    std::ptr::from_ref(&segment("__DATA_CONST").flags).cast(),
                    16,
                );
                let mut changed = image.to_vec();
                let slot = f
                    .section_by_name("__const")
                    .unwrap()
                    .file_range()
                    .unwrap()
                    .0 as usize;
                changed[slot + 7] |= 0x80;
                assert!(verify_call_for(target, &changed, site, host, unit).is_err());
            }
        }
        _ => panic!("unexpected format"),
    }
}

fn check(target: Target, form: Form) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let a = unit(root, target, 17);
    let b = unit(root, target, 29);
    let units = [&a[..], &b[..]];
    assert_eq!(a.len(), b.len());
    for (id, unit) in [("a", &a), ("b", &b)] {
        fs::write(root.join(format!("{id}.unit")), unit).unwrap();
        fs::write(
            root.join(format!("{id}.ref")),
            unit.iter().map(|b| !b).collect::<Vec<_>>(),
        )
        .unwrap();
    }
    let offsets = caller(root, target, a.len());
    thunks(root, target, form);
    let ([start, host, ta, tb, ra, rb], image) = link(root, target, form);
    let sites = offsets.map(|offset| start + offset);
    let verify = |image: &[u8], i: usize| verify_call_for(target, image, sites[i], host, units[i]);
    verify_set(target, &image, &units).unwrap();
    for i in 0..2 {
        verify(&image, i).unwrap();
        assert!(verify_call_for(target, &image, sites[i], host, units[1 - i]).is_err());
    }
    let site = sites[0];
    assert!(verify_call_for(Target::Aarch64Ios, &image, site, host, &a).is_err());
    assert!(verify_call_for(target, &image, site + 1, host, &a).is_err());
    assert!(verify_call_for(target, &image, site, host + 4, &a).is_err());
    assert!(verify_mapping(target, &image, &a, ra, rb + ALIGN as u64).is_err());
    let other = if target.apple().is_some() {
        Target::Aarch64Linux
    } else {
        Target::Aarch64Darwin
    };
    assert!(verify_call_for(other, &image, site, host, &a).is_err());
    let file = object::File::parse(&*image).unwrap();
    let instruction = super::word(&file, ta).unwrap();
    match form {
        Form::Relaxed => assert_eq!(instruction, super::NOP),
        Form::Veneer => assert_eq!(instruction & 0x9f00001f, 0x90000010),
        Form::Direct | Form::Got => assert_eq!(instruction & 0x9f00001f, 0x90000001),
    }
    loader_refusals(target, &image, site, host, &a, form);
    qemu(root, target, &image, 0);
    let mut swapped = image.clone();
    for (at, to) in [(site, tb), (sites[1], ta)] {
        let bl = 0x94000000 | ((to.wrapping_sub(at) >> 2) as u32 & 0x03ffffff);
        let pos = offset(&image, at);
        swapped[pos..pos + 4].copy_from_slice(&bl.to_le_bytes());
    }
    verify_set(target, &swapped, &units).unwrap();
    for i in 0..2 {
        assert_eq!(
            verify(&swapped, i).unwrap_err(),
            "invalid protected invocation or mapping"
        );
        verify_call_for(target, &swapped, sites[i], host, units[1 - i]).unwrap();
    }
    qemu(root, target, &swapped, 71);
    if matches!(form, Form::Direct | Form::Got) {
        let mut operands = image.clone();
        let (first, second) = if form == Form::Direct {
            assert_eq!(ta >> 12, tb >> 12);
            (offset(&image, ta), offset(&image, tb))
        } else if target.apple().is_some() {
            let at = file
                .section_by_name("__const")
                .unwrap()
                .file_range()
                .unwrap()
                .0 as usize;
            (at, at + 8)
        } else {
            let at = file
                .section_by_name(".rela.dyn")
                .unwrap()
                .file_range()
                .unwrap()
                .0 as usize;
            (at + 16, at + 40)
        };
        // Exchange only target bits, preserving the Mach-O chain's next links.
        for j in 0..4 {
            operands.swap(first + j, second + j);
        }
        verify_set(target, &operands, &units).unwrap();
        for i in 0..2 {
            assert_eq!(
                verify(&operands, i).unwrap_err(),
                "invalid protected invocation or mapping"
            );
            verify_call_for(target, &operands, sites[i], host, units[1 - i]).unwrap();
        }
        qemu(root, target, &operands, 71);
    }
    for address in [
        site + 3,
        ta,
        ta + 4,
        ta + 8,
        ra + 80,
        ra + 512,
        ra + ALIGN as u64,
    ] {
        let mut changed = image.clone();
        changed[offset(&image, address)] ^= 1;
        assert!(
            verify(&changed, 0).is_err(),
            "{target:?} {form:?} {address:#x}"
        );
        if address >= ra {
            assert!(verify_set(target, &changed, &units).is_err());
            qemu(root, target, &changed, 71);
        }
    }
}

#[test]
fn stripped_elf_calls_bind_exact_components() {
    for form in [Form::Direct, Form::Relaxed, Form::Got, Form::Veneer] {
        check(Target::Aarch64Linux, form);
    }
}

#[test]
fn stripped_macho_calls_bind_exact_components() {
    for form in [Form::Direct, Form::Got, Form::Veneer] {
        check(Target::Aarch64Darwin, form);
    }
}
