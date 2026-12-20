use hirsel_core_ids::CompilerIdentity;
use hirsel_core_ids::ContentHash;
use std::path::Path;

pub fn identity_for_test() -> CompilerIdentity {
    static ID: std::sync::OnceLock<CompilerIdentity> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let Some(dir) = std::env::var_os("HIRSEL_PLACE_TEST_INSTALL") else {
            return CompilerIdentity::new(ContentHash::of_bytes(b"launcher fixture"));
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(dir);
        let kit = hirsel_code_admission::installation::Installed::at(&root)
            .unwrap()
            .unwrap();
        let selection = kit
            .registration()
            .prepared
            .values()
            .flatten()
            .next()
            .unwrap();
        let record = std::fs::read(hirsel_code_admission::prepared::path(
            &root,
            selection.record,
        ))
        .unwrap();
        CompilerIdentity::new(
            hirsel_core_ids::prepared::header(&record)
                .ok()
                .expect("prepared identity")
                .compiler,
        )
    })
}

#[cfg(hirsel_fault_laws)]
pub fn check_static_pie(path: &Path, machine: object::elf::Machine, stripped: bool) {
    use object::read::elf::{Dyn, ElfFile64, FileHeader, ProgramHeader};
    use object::{Object, ObjectSymbol, RelocationFlags, SymbolKind, elf};

    let bytes = std::fs::read(path).unwrap();
    let image = ElfFile64::<object::LittleEndian>::parse(&*bytes).unwrap();
    let endian = image.endian();
    let header = image.elf_header();
    assert_eq!(header.e_type(endian), elf::ET_DYN);
    assert_eq!(header.e_machine(endian), machine);
    let segments = image.elf_program_headers();
    assert!(
        !segments
            .iter()
            .any(|ph| ph.p_type(endian) == elf::PT_INTERP),
        "Place requires an interpreter"
    );
    let exec: Vec<_> = segments
        .iter()
        .filter(|ph| {
            ph.p_type(endian) == elf::PT_LOAD && ph.p_flags(endian) & elf::PF_X == elf::PF_X
        })
        .collect();
    assert_eq!(exec.len(), 1);
    assert_eq!(exec[0].p_flags(endian), elf::PF_R | elf::PF_X);
    let tls = segments
        .iter()
        .find(|ph| ph.p_type(endian) == elf::PT_TLS)
        .unwrap();
    assert!(tls.p_filesz(endian) > 0 && tls.p_memsz(endian) > tls.p_filesz(endian));
    for ph in segments {
        if let Some(entries) = ph.dynamic(endian, &*bytes).unwrap() {
            for entry in entries {
                assert_ne!(entry.tag(endian), elf::DT_NEEDED);
                assert_ne!(entry.tag(endian), elf::DT_TEXTREL);
            }
        }
    }
    if stripped {
        assert!(image.section_by_name(".symtab").is_none());
        assert!(image.section_by_name(".strtab").is_none());
    } else {
        let mut tls_symbols = 0;
        for symbol in image
            .symbols()
            .filter(|s| s.kind() == SymbolKind::Tls && !s.is_undefined())
        {
            assert!(
                symbol.address().checked_add(symbol.size()).unwrap() <= tls.p_memsz(endian),
                "{:?}",
                symbol.name()
            );
            tls_symbols += 1;
        }
        assert!(tls_symbols > 0);
    }
    let allowed = match machine {
        elf::EM_X86_64 => [elf::R_X86_64_RELATIVE, elf::R_X86_64_IRELATIVE],
        elf::EM_AARCH64 => [elf::R_AARCH64_RELATIVE, elf::R_AARCH64_IRELATIVE],
        _ => unreachable!(),
    };
    for (_, relocation) in image.dynamic_relocations().into_iter().flatten() {
        assert!(
            matches!(relocation.flags(), RelocationFlags::Elf { r_type } if allowed.contains(&r_type)),
            "{relocation:?}"
        );
    }
}
pub fn pin_library(workspace: &Path, member: &str, store: &Path) {
    use hirsel_pkg::package_content::{Content, Id, Source};
    use hirsel_pkg::package_store::PackageStore;

    let content = Content {
        id: Id {
            name: "fixture.test/colors".into(),
            major: 1,
        },
        version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 4, 4),
        files: [(
            "colors.hirsel".into(),
            Source {
                module: vec!["colors".into()],
                bytes: "pub fn red() -> u64 { 1u64 }\n".into(),
            },
        )]
        .into(),
        bindings: Default::default(),
        comptime: Default::default(),
        foreign: Default::default(),
        assets: Default::default(),
        extension: Default::default(),
    };
    let (root, bytes) = content.inventory().unwrap().encode().unwrap();
    PackageStore::new(Some(store.to_owned()))
        .unwrap()
        .install_entry(root, &bytes)
        .unwrap();
    let path = workspace.join(member).join("hirsel.hcfg");
    let text = std::fs::read_to_string(&path).unwrap();
    let pin = format!(
        r#"dependencies: [("colors", Published(package: "fixture.test/colors", major: 1, root: "{root}", locator: Store, authority: []))]"#
    );
    assert!(text.contains("dependencies: []"));
    std::fs::write(path, text.replace("dependencies: []", &pin)).unwrap();
}

pub fn lock_workspace(compiler: &Path, workspace: &Path, store: &Path) {
    let output = std::process::Command::new(compiler)
        .current_dir(workspace)
        .args(["lock", ".", "--offline", "--package-store"])
        .arg(store)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
