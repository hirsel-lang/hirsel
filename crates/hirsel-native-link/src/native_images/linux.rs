use super::*;
use hirsel_rt_host::native_kit::shell::image::read_shell_image;
use object::elf::*;
use object::read::elf::{ElfFile64, FileHeader, ProgramHeader};
use std::os::unix::fs::PermissionsExt;

const ARM: Target = Target::Aarch64Linux;
const ALIGN: u64 = 65536;

// Use the actual target-shell entry, import table and data reservation.
// The synthetic host needs only the interpreter and exit. Its three unused
// exports trap if called. The layout script places data before TLS.
const START: &str = r#"
.text
.global _start
_start:
.cfi_startproc
 bl main
 mov x8, #93
 svc #0
.cfi_endproc
.macro export name
 .globl \name
 .type \name,%function
\name:
 brk #0
.endm
export hirsel_core_main_error
export hirsel_core_os_run_output_streams
export hirsel_core_os_run_without_digest
.section .tdata,"awT",%progbits
.quad 0
"#;

fn shell(dir: &Path) -> Vec<u8> {
    let inputs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/target-shell");
    let source = fs::read_to_string(inputs.join("aarch64-unknown-linux-gnu.s")).unwrap();
    let object = compile(dir, ARM, "shell.s", &format!("{START}{source}"));
    let layout = inputs.join("shell.ld");
    let path = dir.join("shell");
    let result = tool("ld.lld")
        .args([
            "-pie",
            "--eh-frame-hdr",
            "-z",
            "common-page-size=65536",
            "--dynamic-linker",
            "/lib/ld-linux-aarch64.so.1",
        ])
        .arg(object)
        .arg(layout)
        .arg("-o")
        .arg(&path)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    fs::read(path).unwrap()
}

fn inspect(bytes: &[u8]) -> u64 {
    let file = ElfFile64::<Le>::parse(bytes).unwrap();
    let header = file.elf_header();
    assert_eq!(header.e_type(Le), ET_DYN);
    assert_eq!(header.e_machine(Le), EM_AARCH64);
    let entry = header.e_entry(Le);
    let ph = file.elf_program_headers();
    let mut relro = ph.iter().filter(|p| p.p_type(Le) == PT_GNU_RELRO);
    let ro = relro.next().unwrap();
    assert!(relro.next().is_none());
    assert_eq!(ro.p_flags(Le), PF_R);
    assert!(ro.p_memsz(Le) > 0);
    let end = ro.p_vaddr(Le) + ro.p_memsz(Le);
    assert_eq!(end % ALIGN, 0);
    let mut code = false;
    let mut writable = false;
    let mut previous_end = 0;
    for load in ph.iter().filter(|p| p.p_type(Le) == PT_LOAD) {
        let start = load.p_vaddr(Le);
        let offset = load.p_offset(Le);
        let size = load.p_filesz(Le);
        assert_eq!(load.p_align(Le), ALIGN);
        assert_eq!(start % ALIGN, offset % ALIGN);
        assert!(size <= load.p_memsz(Le) && offset + size <= bytes.len() as u64);
        assert!(start >= previous_end, "load segments share a page");
        previous_end = (start + load.p_memsz(Le)).next_multiple_of(4096);
        let flags = load.p_flags(Le);
        assert_ne!(flags & (PF_W | PF_X), PF_W | PF_X);
        code |= flags == PF_R | PF_X && (start..start + size).contains(&entry);
        writable |= flags == PF_R | PF_W && start + size > end;
    }
    assert!(code && writable);
    end
}

fn execute(path: &Path, expected: i32) {
    match TARGET {
        Target::Aarch64Linux => run(&mut Command::new(path), expected),
        Target::X86_64Linux => {
            match (
                std::env::var_os("HIRSEL_QEMU_AARCH64"),
                std::env::var_os("HIRSEL_AARCH64_SYSROOT"),
            ) {
                (Some(qemu), Some(root)) => {
                    run(Command::new(qemu).arg("-L").arg(root).arg(path), expected);
                    eprintln!("QEMU Linux AArch64 control exit={expected}");
                }
                (None, None) => (),
                _ => panic!("QEMU control needs both the emulator and the sysroot"),
            }
        }
        Target::Aarch64Darwin => (),
        Target::Aarch64Ios | Target::Aarch64IosSim => unreachable!(),
    }
}

#[test]
fn direct() {
    host_page();
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let host = shell(dir);
    let descriptor = read_shell_image(ARM, &host).unwrap();
    assert_eq!(descriptor.geometry.page_align, ALIGN);
    let end = inspect(&host);
    execute(&dir.join("shell"), 103);
    objects(ARM, |backend, symbol, bytes| {
        let main = fs::read(main_object(dir, ARM, symbol)).unwrap();
        let members =
            module_link::LinkMember::read_all_shared(vec![main.into(), bytes.into()]).unwrap();
        let atoms = module_link::link_executable(ARM, &members).unwrap();
        let image = crate::executable::fill(&host, atoms, &members).unwrap();
        assert_eq!(inspect(&image), end + ALIGN);
        let path = dir.join(format!("direct-{backend:?}"));
        fs::write(&path, image).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        execute(&path, 42);
        eprintln!("{backend:?} Direct AArch64 ELF checked");
    });
    if TARGET == ARM {
        executed();
    }
}
