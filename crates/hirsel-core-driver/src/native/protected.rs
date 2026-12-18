use super::{Backend, NativeOptions, NativeStop};
use cranelift_object::object as emitted;
use hirsel_core_front::protected::{
    ENTRY_BYTES,
    qualification::{AUTHORITY, Evidence, RECEIPTS, Tuple, sha256},
};
use hirsel_core_ids::{CodegenProfile, ContentHash, hex};
use hirsel_core_ir::{FuncId, Identity, Module, wf::private_kernel};
use hirsel_core_layout::Target;
use hirsel_native_link::protected::{self, ALIGN};
use std::collections::{BTreeMap, BTreeSet};

const UNITS: &[u8] = include_bytes!("../../../../core/core/protected.components");

fn tuple(backend: Backend, target: Target, profile: CodegenProfile) -> Tuple<'static> {
    let engine = match backend {
        Backend::Cranelift => "cranelift",
        Backend::Llvm => "llvm",
    };
    let profile = match profile {
        CodegenProfile::Dev => "dev",
        CodegenProfile::Speed => "speed",
        CodegenProfile::Size => "size",
    };
    [engine, target.triple(), target.cpu(), profile]
}

/// Toolchain generation uses the actual calls in the checked Hirsel closure.
/// Receipts are candidates for independent review, never installed here.
pub fn generate(
    product: &crate::CheckProduct,
    caller: Identity,
    limit: crate::InstanceLimit,
    backend: Backend,
    target: Target,
    profile: CodegenProfile,
) -> Result<(Vec<u8>, String), String> {
    let checked = product
        .units_for([caller.clone()], limit, target)
        .map_err(|e| format!("{e:?}"))?;
    let (module, _) = checked.joined(&caller).map_err(|e| e.to_string())?;
    hirsel_core_ir::wf::module(&module).map_err(|e| e.to_string())?;
    let mut bundle = Vec::new();
    let mut receipts = String::new();
    let mut seen = BTreeMap::new();
    for (kernel, row) in private_kernel::bindings(&module)? {
        let eval = hirsel_core_eval::protected::coreir_digest(&module, kernel, row)?;
        if let Some(old) = seen.insert(private_kernel::symbol(row), eval) {
            if old != eval {
                return Err("ambiguous protected implementation".into());
            }
            continue;
        }
        let id = hex::encode(&row[96..128]);
        let contract = AUTHORITY
            .lines()
            .find(|line| line.starts_with(&id))
            .ok_or("missing reviewed protected contract")?;
        let bytes = emit(&module, kernel, row, contract, backend, target, profile)?;
        receipts.push_str(&receipt(
            row,
            tuple(backend, target, profile),
            sha256(&bytes),
        )?);
        receipts.push_str(&receipt(
            row,
            hirsel_core_front::protected::qualification::EVAL,
            eval,
        )?);
        bundle.extend(bytes);
    }
    if seen.is_empty() {
        return Err("no protected invoke in the checked closure".into());
    }
    Evidence::parse(AUTHORITY, &receipts)?;
    Ok((bundle, receipts))
}

fn emit(
    module: &Module,
    kernel: FuncId,
    row: &[u8; ENTRY_BYTES],
    contract: &str,
    backend: Backend,
    target: Target,
    profile: CodegenProfile,
) -> Result<Vec<u8>, String> {
    let count = u64::from_le_bytes(row[8..16].try_into().unwrap());
    let code = hirsel_core_ir::wf::private_kernel::implementation(module, kernel, count as usize)?;
    let module = hirsel_core_ir::normal::assembly_module(&code.bytes);
    let root = FuncId(0);
    let abi = hirsel_core_ir::normal::signature(&module, root);
    let entry = protected::ENTRY;
    let (object, backend) = match backend {
        Backend::Cranelift => {
            use hirsel_cranelift::core::{Component, Options, emit_component};
            let layouts =
                hirsel_core_layout::compute(&module.types).map_err(|e| format!("{e:?}"))?;
            let options = Options {
                target: target.triple(),
                codegen: profile,
                debug_lines: false,
            };
            (
                emit_component(
                    module,
                    &layouts,
                    &options,
                    Component {
                        protected: true,
                        root,
                        entry,
                    },
                )
                .map_err(|e| e.to_string())?,
                hirsel_mod::Backend::Cranelift,
            )
        }
        Backend::Llvm => {
            use hirsel_llvm_lazy::core::{Component, emit_component};
            (
                emit_component(
                    module,
                    target,
                    profile,
                    Component {
                        protected: true,
                        root,
                        entry,
                    },
                )
                .map_err(|e| e.to_string())?,
                hirsel_mod::Backend::Llvm,
            )
        }
    };
    let header = hirsel_mod::Header {
        target,
        backend,
        policy: 0,
        abi,
        compiler: ContentHash(row[128..].try_into().unwrap()),
        coreir: code.hash(),
        text_align: 0,
        data_align: 0,
        density: hirsel_mod::Density::Packed,
    };
    protected::build(header, &object, row, contract)
}

fn receipt(
    row: &[u8; ENTRY_BYTES],
    target: Tuple<'_>,
    digest: [u8; 32],
) -> Result<String, &'static str> {
    hirsel_core_front::protected::qualification::check_tuple(target)?;
    Ok(format!(
        "{} {} {} {} {}\n",
        hex::encode(&row[96..128]),
        hex::encode(&row[128..]),
        target.join(" "),
        hex::encode(&digest),
        hex::encode(&sha256(AUTHORITY.as_bytes()))
    ))
}

fn units<'a>(
    mut bytes: &'a [u8],
    evidence: &Evidence<'_>,
    tuple: Tuple<'_>,
) -> Result<BTreeMap<String, &'a [u8]>, String> {
    let mut selected = BTreeMap::new();
    let bad = "invalid protected component bundle";
    while !bytes.is_empty() {
        let row = bytes.get(..ENTRY_BYTES).ok_or(bad)?;
        let length = u64::from_le_bytes(row[72..80].try_into().unwrap()) as usize;
        let offset = u64::from_le_bytes(row[80..88].try_into().unwrap()) as usize;
        if !(ALIGN..length).contains(&offset) || row[88..96] != [0; 8] {
            return Err(bad.into());
        }
        let (unit, rest) = bytes.split_at_checked(length).ok_or(bad)?;
        if evidence.admits(row, tuple, sha256(unit)) {
            let name = hirsel_core_ir::wf::private_kernel::symbol(row);
            if selected.insert(name, unit).is_some() {
                return Err(bad.into());
            }
        }
        bytes = rest;
    }
    Ok(selected)
}

mod binding;
pub(crate) use binding::{Mapping, required};

pub(crate) fn embed(
    object: &mut emitted::write::Object<'_>,
    sites: &binding::Sites,
    backend: Backend,
    target: Target,
    profile: CodegenProfile,
) -> Result<(), String> {
    let evidence = Evidence::parse(AUTHORITY, RECEIPTS)?;
    let selected = units(UNITS, &evidence, tuple(backend, target, profile))?;
    binding::emit(object, sites, target, &selected)
}
fn embed_selected(
    object: &mut emitted::write::Object<'_>,
    names: &BTreeSet<String>,
    target: Target,
    selected: &BTreeMap<String, &[u8]>,
) -> Result<(), String> {
    if names.is_empty() {
        return Ok(());
    }
    let (segment, name) = match target.object_format() {
        hirsel_core_layout::ObjectFormat::Elf => (vec![], b".hirsel.protected".to_vec()),
        hirsel_core_layout::ObjectFormat::MachO => {
            (b"__TEXT".to_vec(), b"__hirsel_private".to_vec())
        }
    };
    let section = object.add_section(segment, name, emitted::SectionKind::Text);
    for name in names {
        let unit = selected
            .get(name)
            .ok_or("missing protected component for selected target")?;
        let value = object.append_section_data(section, unit, ALIGN as u64);
        object.add_symbol(emitted::write::Symbol {
            name: name.as_bytes().to_vec(),
            value,
            size: unit.len() as u64,
            kind: emitted::SymbolKind::Data,
            scope: emitted::SymbolScope::Linkage,
            weak: false,
            section: emitted::write::SymbolSection::Section(section),
            flags: emitted::SymbolFlags::None,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_barrier_preserves_opaque_words() {
        check_component(
            r#"sig g1 = (u64) -> (u64)
inst n0 = samples@0/ops/root [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref byte v6 : u8
  addr a1 = v0 field 0 deref byte v7 : u8
  addr a2 = v5 field 0 deref byte v6 : u8
b0(v0: ptr p0, v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0):
  v6: u64 = const 0
  v7: u64 = const 1
  address a0
  v8: u8 = read a0
  v9: u64 = widen v8
  v10: u64 = const 72623859790382857
  v11: u64 = wrapping_mul v9, v10
  v12: u64 = const 3623842945788247009
  v13: u64 = wrapping_add v11, v12
  v14: u64 = call rt.ct_barrier g1 (v13)
  v15: u64 = wrapping_sub v14, v12
  address a1
  v16: u8 = read a1
  v17: u64 = widen v16
  v18: u64 = shr v15, v17
  v19: u8 = truncate v18
  address a2
  store a2, v19
  return
}
"#,
            r#"
    unsigned char in[2];
    views[0] = (struct Buffer){in, 2, 2};
    for (unsigned x = 0; x < 256; ++x) {
        in[0] = x;
        for (unsigned shift = 0; shift < 64; shift += 8) {
            in[1] = shift;
            unsigned char expected = (x * 0x0102030405060709UL) >> shift;
            result = ~expected;
            if (kernel(views) || result != expected) return 1;
        }
    }
    return 0;
"#,
            |bytes| {
                // In x86-64 code the add/sub pair needs a full-width constant.
                // Looking through the barrier would cancel it completely.
                let bias = 0x324a79f591837be1u64;
                assert!(
                    bytes[ALIGN..].windows(8).any(|w| {
                        w == bias.to_le_bytes() || w == bias.wrapping_neg().to_le_bytes()
                    }),
                    "the optimizer lost the opaque dependency"
                );
            },
        );
    }

    #[test]
    fn protected_null_walk_stops_callers_before_the_output_store() {
        check_component(
            r#"sig g1 = (borrow view(place u8)) -> (u8)
inst n0 = samples@0/ops/root [] []
inst n1 = samples@0/ops/forward [] []
inst n2 = samples@0/ops/absolute [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref byte v6 : u8
  addr a1 = v5 field 0 deref byte v6 : u8
b0(v0: ptr p0, v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0):
  v6: u64 = const 0
  address a0
  v7: ptr(place u8) = pointer a0
  v8: u8 = call f1 g1 (v7)
  address a1
  store a1, v8
  return
}
fn f1 = n1 g1 {
b0(v0: ptr(place u8)):
  v1: u8 = call f2 g1 (v0)
  return v1
}
fn f2 = n2 g1 {
  addr a0 = v0 : u8
b0(v0: ptr(place u8)):
  address a0
  v1: u8 = read a0
  return v1
}
"#,
            r#"
    unsigned char input = 0x87;
    views[0] = (struct Buffer){&input, 1, 1};
    if (kernel(views) || result != input) return 1;
    views[0] = (struct Buffer){0, 0, 0};
    result = 0x55;
    if (kernel(views) != (4 | 1) || result != 0x55) return 2;
    input = 0x19;
    views[0] = (struct Buffer){&input, 1, 1};
    return kernel(views) || result != input;
"#,
            |_| {},
        );
    }

    #[test]
    fn protected_components_are_closed_on_every_native_tuple() {
        check_component(
            r#"inst n0 = samples@0/ops/root [] []
fn f0 = n0 g0 {
  addr a0 = v5 field 0 deref byte v6 : u8
b0(v0: ptr p0, v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0):
  v6: u64 = const 0
  v7: u8 = const 42
  address a0
  store a0, v7
  return
}
"#,
            "return kernel(views) || result != 42;",
            |_| {},
        );
    }

    fn check_component(body: &str, probe: &str, check_x86: impl Fn(&[u8])) {
        let header = r#"core v1
type t0 = own "core@1/core/List[u8]" { items: seq u8 }
sig g0 = (&view t0, &view t0, &view t0, &view t0, &mut t0, &mut t0) -> ()
pointee p0 = place t0
"#;
        let module = hirsel_core_ir::text::parse(&format!("{header}{body}")).unwrap();
        let mut row = [0; ENTRY_BYTES];
        let contract = AUTHORITY.lines().next().unwrap();
        row[8] = 1;
        row[40] = 1;
        row[64] = 1;
        row[96..128].copy_from_slice(&hex::decode_lower_32(&contract[..64]).unwrap());
        row[128..].fill(42);
        let mut failures = Vec::new();
        for target in Target::ALL {
            for backend in [Backend::Cranelift, Backend::Llvm] {
                for profile in [
                    CodegenProfile::Dev,
                    CodegenProfile::Speed,
                    CodegenProfile::Size,
                ] {
                    let key = tuple(backend, target, profile);
                    let bytes =
                        match emit(&module, FuncId(0), &row, contract, backend, target, profile) {
                            Ok(bytes) => bytes,
                            Err(err) => {
                                failures.push((key, err));
                                continue;
                            }
                        };
                    assert!(
                        bytes[ENTRY_BYTES..ALIGN]
                            .windows(contract.len())
                            .any(|w| w == contract.as_bytes())
                    );
                    let record = receipt(&row, key, sha256(&bytes)).unwrap();
                    let evidence = Evidence::parse(AUTHORITY, &record).unwrap();
                    let selected = units(&bytes, &evidence, key).unwrap();
                    assert_eq!(selected[&private_kernel::symbol(&row)], bytes);
                    if profile == CodegenProfile::Speed {
                        match target.arch() {
                            hirsel_core_layout::Arch::X86_64 => check_x86(&bytes),
                            hirsel_core_layout::Arch::Aarch64 => {}
                        }
                    }
                    if profile == CodegenProfile::Speed
                        && target
                            .admits(hirsel_core_layout::OutputKind::Executable)
                            .is_ok()
                    {
                        link_and_check(target, &bytes, &private_kernel::symbol(&row), probe);
                    }
                    let mut changed = bytes;
                    changed[ALIGN] ^= 1;
                    assert!(units(&changed, &evidence, key).unwrap().is_empty());
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    fn link_and_check(target: Target, unit: &[u8], name: &str, probe: &str) {
        use std::{fs, os::unix::process::CommandExt, path::PathBuf, process::Command};
        let bin = PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").unwrap()).join("bin");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let macho = target.apple().is_some();
        let format = if macho {
            emitted::BinaryFormat::MachO
        } else {
            emitted::BinaryFormat::Elf
        };
        let arch = match target.arch() {
            hirsel_core_layout::Arch::X86_64 => emitted::Architecture::X86_64,
            hirsel_core_layout::Arch::Aarch64 => emitted::Architecture::Aarch64,
        };
        let mut object = emitted::write::Object::new(format, arch, emitted::Endianness::Little);
        let names = BTreeSet::from([name.to_owned()]);
        embed_selected(
            &mut object,
            &names,
            target,
            &BTreeMap::from([(name.to_owned(), unit)]),
        )
        .unwrap();
        fs::write(root.join("unit.o"), object.write().unwrap()).unwrap();
        let mut positions = Vec::new();
        for padding in [0, 8192] {
            let code = format!(
                r#"extern const unsigned char {name}[];
typedef unsigned char (*Kernel)(const void *);
struct Buffer {{ unsigned char *data; unsigned long len, cap; }};
__asm__(".text\n.space {padding}\n");
int probe(void) {{
    unsigned char result = 0xff;
    static struct Buffer views[6];
    views[5].data = &result;
    views[5].len = views[5].cap = 1;
    unsigned long offset = ((const unsigned long *){name})[10];
    Kernel kernel = (Kernel)({name}+offset);
    {probe}
}}
#ifdef __x86_64__
__asm__(".text\n.global _start\n_start:\ncall probe\nmov %eax,%edi\nmov $60,%eax\nsyscall\n");
#elif defined(__linux__) && defined(__aarch64__)
__asm__(".text\n.global _start\n_start:\nbl probe\nmov x8,#93\nsvc #0\n");
#endif
"#
            );
            fs::write(root.join("app.c"), code).unwrap();
            let compile = Command::new(bin.join("clang"))
                .current_dir(root)
                .arg(format!("--target={}", target.llvm_triple()))
                .args([
                    "-Os",
                    "-ffreestanding",
                    "-fno-stack-protector",
                    "-c",
                    "app.c",
                    "-o",
                    "app.o",
                ])
                .output()
                .unwrap();
            assert!(
                compile.status.success(),
                "{}",
                String::from_utf8_lossy(&compile.stderr)
            );
            let mut ld = Command::new(bin.join("ld.lld"));
            if let Some(apple) = target.apple() {
                ld.arg0("ld64.lld")
                    .args(["-arch", "arm64"])
                    .args(apple.platform_version_args())
                    .args(["-adhoc_codesign", "-S", "-e", "_probe"]);
            } else {
                ld.args(["-s", "-static", "-e", "_start"]);
            }
            let linked = ld
                .current_dir(root)
                .args(["app.o", "unit.o", "-o", "program"])
                .output()
                .unwrap();
            assert!(
                linked.status.success(),
                "{}",
                String::from_utf8_lossy(&linked.stderr)
            );
            let path = root.join("program");
            let mut image = fs::read(&path).unwrap();
            protected::verify_set(target, &image, &[unit]).unwrap();
            let at = image
                .windows(ENTRY_BYTES)
                .position(|w| w == &unit[..ENTRY_BYTES])
                .unwrap();
            positions.push(at);
            if !macho && target == crate::host::HOST_TARGET {
                assert!(Command::new(path).status().unwrap().success());
            }
            image[at + 80] ^= 1;
            assert!(protected::verify_set(target, &image, &[unit]).is_err());
        }
        if !macho {
            assert_ne!(positions[0], positions[1]);
        }
    }
}
