use super::*;
use object::macho::*;
use object::read::macho::{LoadCommandVariant, MachHeader, Segment};

const ARM: Target = Target::Aarch64Darwin;
const PAGE: u64 = 16384;

fn inspect(bytes: &[u8]) {
    // Includes the macOS platform and minimum version, UUID, code signature
    // and maximum protections, checked by the production image reader.
    crate::native_debug::executable_uuid(bytes).unwrap();
    let header = MachHeader64::<Le>::parse(bytes, 0).unwrap();
    let mut commands = header.load_commands(Le, bytes, 0).unwrap();
    let mut entry = None;
    let mut text = None;
    let mut writable = false;
    let mut constant = false;
    let mut end = 0;
    while let Some(command) = commands.next().unwrap() {
        match command.variant().unwrap() {
            LoadCommandVariant::EntryPoint(main) => {
                assert!(entry.replace(main.entryoff.get(Le)).is_none());
            }
            LoadCommandVariant::Segment64(segment, _) => {
                let address = segment.vmaddr(Le);
                let offset = segment.fileoff(Le);
                let size = segment.filesize(Le);
                assert_eq!(address % PAGE, 0);
                assert_eq!(offset % PAGE, 0);
                assert!(address >= end && size <= segment.vmsize(Le));
                assert!(offset + size <= bytes.len() as u64);
                end = (address + segment.vmsize(Le)).next_multiple_of(PAGE);
                let prot = segment.initprot(Le);
                assert!(!(prot.contains(VM_PROT_WRITE) && prot.contains(VM_PROT_EXECUTE)));
                match segment.name() {
                    b"__TEXT" => {
                        assert_eq!(offset, 0);
                        assert_eq!(prot, VM_PROT_READ | VM_PROT_EXECUTE);
                        assert!(text.replace(size).is_none());
                    }
                    b"__DATA_CONST" => {
                        assert!(segment.flags(Le).contains(SG_READ_ONLY));
                        assert_eq!(prot, VM_PROT_READ | VM_PROT_WRITE);
                        constant = size > 0;
                    }
                    b"__DATA" => {
                        assert_eq!(prot, VM_PROT_READ | VM_PROT_WRITE);
                        writable = size > 0;
                    }
                    _ => (),
                }
            }
            _ => (),
        }
    }
    assert!(constant && writable);
    assert!((1..text.unwrap()).contains(&entry.unwrap()));
}

#[test]
fn executable() {
    host_page();
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    objects(ARM, |backend, symbol, bytes| {
        let object = dir.join("increment.o");
        fs::write(&object, bytes).unwrap();
        let executable = dir.join(format!("program-{backend:?}"));
        let mut link = tool("ld.lld");
        link.args(["-flavor", "darwin", "-arch", "arm64", "-adhoc_codesign"])
            .args(ARM.apple().unwrap().platform_version_args())
            .arg(main_object(dir, ARM, symbol))
            .arg(object);
        if TARGET == ARM {
            let sdk = Command::new("xcrun")
                .args(["--sdk", "macosx", "--show-sdk-path"])
                .output()
                .unwrap();
            assert!(sdk.status.success(), "{sdk:?}");
            link.arg("-syslibroot")
                .arg(std::str::from_utf8(&sdk.stdout).unwrap().trim())
                .arg("-lSystem");
        }
        let result = link.arg("-o").arg(&executable).output().unwrap();
        assert!(result.status.success(), "{result:?}");
        inspect(&fs::read(&executable).unwrap());
        eprintln!("{backend:?} AArch64 Mach-O checked");
        if TARGET == ARM {
            run(&mut Command::new(executable), 42);
        }
    });
    if TARGET == ARM {
        executed();
    }
}
