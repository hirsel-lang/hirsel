use super::*;
use std::{fs, os::unix::process::CommandExt, path::PathBuf, process::Command};

fn caller(module: &Module, backend: Backend, target: Target) -> Vec<u8> {
    match backend {
        Backend::Cranelift => {
            hirsel_cranelift::core::emit_object_with_layouts(
                module,
                &hirsel_core_layout::compute(&module.types).unwrap(),
                &hirsel_cranelift::core::Options {
                    target: target.triple(),
                    codegen: CodegenProfile::Speed,
                    debug_lines: false,
                },
                ContentHash([7; 32]),
            )
            .unwrap()
            .bytes
        }
        Backend::Llvm => hirsel_llvm_lazy::core::emit_object_for_target(
            module,
            target,
            hirsel_llvm_lazy::core::Optimization::Speed,
            false,
            &hirsel_core_ir::source::module_sites(module),
        )
        .unwrap(),
    }
}

#[test]
fn protected_calls_bind_the_compiled_row_after_stripping() {
    let contract = AUTHORITY.lines().next().unwrap();
    let mut row = [0; ENTRY_BYTES];
    row[8] = 1;
    row[40] = 1;
    row[64] = 1;
    row[96..128].copy_from_slice(&hex::decode_lower_32(&contract[..64]).unwrap());
    row[128..].fill(42);
    let module = hirsel_core_ir::text::parse(&format!(r#"core v1
type t0 = own "core@1/core/List[u8]" {{ items: seq u8 }}
static d0 = align 4096 hex {}
sig g0 = (&view t0, &view t0, &view t0, &view t0, &mut t0, &mut t0) -> ()
sig g1 = (borrow view p1, borrow view p2, u64, u64, u64, u64, u64, borrow view p0, borrow view p0, u64, borrow view p0, borrow view p0, borrow view p0) -> (u64, u8, u32, u64)
sig g2 = (borrow view p0, u64) -> (u64)
pointee p0 = place t0
pointee p1 = static d0
pointee p2 = fn g0
inst n0 = samples@0/ops/root [] []
inst n1 = samples@0/ops/caller [] []
fn f0 = n0 g0 {{
b0(v0: ptr p0, v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0):
  return
}}
fn f1 = n1 g2 {{
b0(v0: ptr p0, v1: u64):
  v2: ptr p1 = static d0
  v3: ptr p2 = fnref f0
  v4: u64 = const 0
  v5: u64, v6: u8, v7: u32, v8: u64 = call rt.protected_invoke_1 g1 (v2, v3, v1, v4, v4, v4, v4, v0, v0, v4, v0, v0, v0) fail b1
  return v5
b1:
  propagate
}}
"#, hex::encode(&row))).unwrap();
    hirsel_core_ir::wf::module(&module).unwrap();
    for target in [
        Target::Aarch64Linux,
        Target::Aarch64Darwin,
        Target::X86_64Linux,
    ] {
        for backend in [Backend::Cranelift, Backend::Llvm] {
            eprintln!("{backend:?} {target:?}");
            let bytes = caller(&module, backend, target);
            let unit = super::super::emit(
                &module,
                FuncId(0),
                &row,
                contract,
                backend,
                target,
                CodegenProfile::Speed,
            )
            .unwrap();
            check_link(target, backend, &bytes, &unit);
        }
    }
}

fn check_link(target: Target, backend: Backend, bytes: &[u8], unit: &[u8]) {
    let mut sites = Sites::new();
    scan(bytes, target, &mut sites).unwrap();
    let name = private_kernel::symbol(unit);
    let ((caller, offset), selected) = sites.first_key_value().unwrap();
    assert_eq!(sites.len(), 1);
    assert_eq!(selected, &name);
    let mut mapping = Mapping {
        target: tuple(backend, target, CodegenProfile::Speed).map(String::from),
        sites: sites.clone(),
        addresses: BTreeMap::new(),
    };
    let bin = PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").unwrap()).join("bin");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let format = if target.apple().is_some() {
        emitted::BinaryFormat::MachO
    } else {
        emitted::BinaryFormat::Elf
    };
    let (arch, ret): (_, &[u8]) = match target.arch() {
        hirsel_core_layout::Arch::Aarch64 => {
            (emitted::Architecture::Aarch64, &[0xc0, 0x03, 0x5f, 0xd6])
        }
        hirsel_core_layout::Arch::X86_64 => (emitted::Architecture::X86_64, &[0xc3]),
    };
    let mut object = emitted::write::Object::new(format, arch, emitted::Endianness::Little);
    let mut host = emitted::write::Object::new(format, arch, emitted::Endianness::Little);
    let text = host.section_id(emitted::write::StandardSection::Text);
    host.append_section_data(text, ret, 4);
    host.add_symbol(emitted::write::Symbol {
        name: HOST.as_bytes().into(),
        value: 0,
        size: ret.len() as u64,
        kind: emitted::SymbolKind::Text,
        scope: emitted::SymbolScope::Linkage,
        weak: false,
        section: emitted::write::SymbolSection::Section(text),
        flags: emitted::SymbolFlags::None,
    });
    fs::write(root.join("host.o"), host.write().unwrap()).unwrap();
    let units = BTreeMap::from([(name, unit)]);
    emit(&mut object, &sites, target, &units).unwrap();
    fs::write(root.join("entry.o"), object.write().unwrap()).unwrap();
    fs::write(root.join("caller.o"), bytes).unwrap();
    let mut ld = Command::new(bin.join("ld.lld"));
    if let Some(apple) = target.apple() {
        ld.arg0("ld64.lld")
            .args(["-arch", "arm64"])
            .args(apple.platform_version_args())
            .args([
                "-fixup_chains",
                "-no_exported_symbols",
                "-no_adhoc_codesign",
            ]);
    } else {
        ld.arg("-static");
    }
    let output = ld
        .current_dir(root)
        .arg("-e")
        .arg(format!("{}{caller}", target.symbol_prefix()))
        .args(["caller.o", "entry.o", "host.o", "-o", "program"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let image = fs::read(root.join("program")).unwrap();
    mapping.resolve(&image).unwrap();
    match target.arch() {
        hirsel_core_layout::Arch::Aarch64 => {
            check_invalid_calls(bytes, target, caller, *offset);
            assert_eq!(
                scan(bytes, target, &mut sites.clone()).unwrap_err(),
                "ambiguous protected caller"
            );
            assert_eq!(
                mapping.verify(&image).unwrap_err(),
                "unsupported protected executable"
            );
        }
        hirsel_core_layout::Arch::X86_64 => {}
    }
    mapping.verify_selected(target, &image, &units).unwrap();
    let output = Command::new(bin.join("llvm-objcopy"))
        .current_dir(root)
        .args(["--strip-all", "program", "stripped"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stripped = fs::read(root.join("stripped")).unwrap();
    let file = object::File::parse(&*stripped).unwrap();
    assert!(
        file.symbol_by_name(&format!("{}{caller}", target.symbol_prefix()))
            .is_none()
    );
    mapping.verify_selected(target, &stripped, &units).unwrap();
}

fn check_invalid_calls(bytes: &[u8], target: Target, caller: &str, offset: u64) {
    let mut invalid = bytes.to_vec();
    let id = invalid
        .windows(CALL_PREFIX.len())
        .position(|w| w == CALL_PREFIX.as_bytes())
        .unwrap()
        + CALL_PREFIX.len();
    invalid[id] = b'x';
    assert_eq!(
        scan(&invalid, target, &mut Sites::new()).unwrap_err(),
        "invalid protected call import"
    );
    let file = object::File::parse(bytes).unwrap();
    let symbol = file
        .symbol_by_name(&format!("{}{caller}", target.symbol_prefix()))
        .unwrap();
    let section = file
        .section_by_index(symbol.section_index().unwrap())
        .unwrap();
    let at = (section.file_range().unwrap().0 + (symbol.address() - section.address()) + offset)
        as usize;
    for instruction in [0x1400_0000u32, 0x9400_0001, 0xd63f_0020] {
        let mut changed = bytes.to_vec();
        changed[at..at + 4].copy_from_slice(&instruction.to_le_bytes());
        assert_eq!(
            scan(&changed, target, &mut Sites::new()).unwrap_err(),
            "invalid protected call relocation"
        );
    }
}
