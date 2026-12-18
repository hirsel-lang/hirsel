use crate::support::{native_options, source_request, workspace};
use hirsel_core_driver::{Driver, Meter, native::Backend, package, prelude::*};
use hirsel_core_front::protected::qualification::{AUTHORITY, RECEIPTS};
use hirsel_core_ids::{CodegenProfile, DefPath, hex, launch::GrantKind};
use hirsel_core_layout::Target;
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::run_clean;
use object::{Object, ObjectSegment, SegmentFlags};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, os::unix::fs::PermissionsExt};

const MAIN: &str = r#"
pub fn main(r: Random) -> Result[(), Exit] waits {
    let raw = b"0123456789abcdef"
    let parent = result.unwrap(secret.seal(take raw, "kdf"))
    match secret.derive_hkdf_sha256(parent, b"", b"", 32, "mac") {
        Error(Invalid) => { return Error(Exit(status: 11)) },
        Ok(_) => {},
        _ => { return Error(Exit(status: 1)) },
    }
    let mut public: Bytes = list.with_capacity(1184)
    let dk = match mlkem.generate(Kem768, r, mut public) {
        Ok(take key) => take key,
        Error(Denied) => {
            assert(list.len(public) == 0)
            return Error(Exit(status: 12))
        },
        _ => { return Error(Exit(status: 2)) },
    }
    let invalid: Bytes = [0; 1088]
    match mlkem.decapsulate(dk, invalid) {
        Error(Denied) => { return Error(Exit(status: 13)) },
        Ok(_) => {},
        _ => { return Error(Exit(status: 3)) },
    }
    let ek = result.unwrap(mlkem.public_from_bytes(Kem768, public))
    let mut wire: Bytes = list.with_capacity(1088)
    match mlkem.encapsulate(ek, r, mut wire) {
        Error(Denied) => {
            assert(list.len(wire) == 0)
            return Error(Exit(status: 14))
        },
        Ok(_) => {},
        _ => { return Error(Exit(status: 4)) },
    }
    assert(host_agreement(r))
    assert(virtual_entropy_refused_before_output())
    Ok(())
}
"#;

fn digest(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}

fn mappings(image: &[u8], engine: &str, profile: &str) -> BTreeMap<i32, usize> {
    let file = object::File::parse(image).unwrap();
    assert_eq!(file.format(), object::BinaryFormat::Elf);
    assert_eq!(file.architecture(), object::Architecture::X86_64);
    if profile == "speed" {
        assert!(file.symbols().next().is_none());
    }
    let mut rows = BTreeMap::new();
    for segment in file.segments() {
        let data = segment.data().unwrap();
        for at in (0..data.len().saturating_sub(175)).step_by(8) {
            if !data[at + 160..].starts_with(b"HIRSEL-PRIVATE\0\x01") {
                continue;
            }
            let SegmentFlags::Elf { p_flags, .. } = segment.flags() else {
                unreachable!()
            };
            assert_eq!(p_flags.0 & 7, 5);
            let row = segment.address() + at as u64;
            assert_eq!(row % 4096, 0);
            let word = |i: usize| u64::from_le_bytes(data[at + i..at + i + 8].try_into().unwrap());
            let (len, entry) = (word(72), word(80));
            assert!((4096..len).contains(&entry));
            assert!(at as u64 + len <= segment.size());
            let unit = &data[at..at + len as usize];
            let id = hex::encode(&unit[96..128]);
            let implementation = hex::encode(&unit[128..160]);
            let contract = AUTHORITY
                .lines()
                .find(|line| line.starts_with(&id))
                .unwrap();
            assert!(unit[176..].starts_with(format!("{contract}\n").as_bytes()));
            let hash = digest(unit);
            let expected = format!(
                "{id} {implementation} {engine} x86_64-unknown-linux-gnu x86-64 {profile} {hash} {}",
                digest(AUTHORITY.as_bytes())
            );
            assert_eq!(RECEIPTS.lines().filter(|line| *line == expected).count(), 1);
            let status = match (word(0), word(16), word(32)) {
                (0, 0, 0) => 11,
                (3, 64, 64) => 12,
                (4, 0, 32) => 13,
                (3, 32, 32) => 14,
                other => panic!("unexpected protected form {other:?}"),
            };
            eprintln!(
                "{engine} {profile} {id} RX {row:#x}..{:#x} entry {:#x} sha256 {hash}",
                row + len,
                row + entry
            );
            assert_eq!(unit[4095], 0);
            let padding = segment.file_range().0 as usize + at + 4095;
            assert!(rows.insert(status, padding).is_none());
        }
    }
    assert_eq!(rows.keys().copied().collect::<Vec<_>>(), [11, 12, 13, 14]);
    rows
}

fn check(backend: Backend, codegen: CodegenProfile) {
    let dir = tempfile::tempdir().unwrap();
    let core = workspace().join("core/core");
    let source = fs::read_to_string(core.join("tests/mlkem_host.hirsel")).unwrap() + MAIN;
    let mut request = source_request(&source, dir.path());
    request.inputs.packages[1] = PackageManifest::directory(&core, package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    for diagnostic in &product.diagnostics {
        eprintln!("{}", product.render_refusal(diagnostic).unwrap());
    }
    assert!(product.accepted(), "{:?}", product.incomplete);
    let mut options = native_options(backend, dir.path());
    options.codegen = codegen;
    options.standalone = codegen == CodegenProfile::Dev;
    options.instance_limit = 65536;
    options.root_limit = 16 << 20;
    options.grant_mask = GrantKind::Random.bit();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let program = product.build(&entry, &options).unwrap();
    run_clean(&program.executable, 0);
    match Target::from_triple(&options.target).unwrap() {
        Target::X86_64Linux => {}
        Target::Aarch64Linux
        | Target::Aarch64Darwin
        | Target::Aarch64Ios
        | Target::Aarch64IosSim => return,
    }
    let mut image = fs::read(&program.executable).unwrap();
    let engine = match backend {
        Backend::Cranelift => "cranelift",
        Backend::Llvm => "llvm",
    };
    let profile = match codegen {
        CodegenProfile::Dev => "dev",
        CodegenProfile::Speed => "speed",
        CodegenProfile::Size => "size",
    };
    eprintln!("{engine} {profile} final ELF sha256 {}", digest(&image));
    let rows = mappings(&image, engine, profile);
    for (status, at) in rows {
        // Only padding changes. No instruction, operand or entry address changes.
        image[at] ^= 1;
        let copy = dir.path().join(format!("changed-{status}"));
        fs::write(&copy, &image).unwrap();
        fs::set_permissions(&copy, fs::Permissions::from_mode(0o700)).unwrap();
        run_clean(&copy, status);
        image[at] ^= 1;
    }
}

#[test]
fn cranelift_dev_stock_callers_and_x86_linux_component_authentication() {
    check(Backend::Cranelift, CodegenProfile::Dev);
}

#[test]
fn llvm_dev_stock_callers_and_x86_linux_component_authentication() {
    check(Backend::Llvm, CodegenProfile::Dev);
}

#[test]
fn cranelift_speed_stock_callers_and_x86_linux_component_authentication() {
    check(Backend::Cranelift, CodegenProfile::Speed);
}

#[test]
fn llvm_speed_stock_callers_and_x86_linux_component_authentication() {
    check(Backend::Llvm, CodegenProfile::Speed);
}
