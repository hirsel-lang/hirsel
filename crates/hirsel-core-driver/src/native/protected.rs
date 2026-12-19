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
