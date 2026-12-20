//! FFI-11 admission of a pinned contained module against its foreign leaf.
use crate::{
    AdmissionError,
    foreign_header::{Abi, Argument, Return, contained_state_refusal},
};
use hirsel_core_contained::admission::{
    self, Allocator, Boundaries, Export, Names, PrivateMemory, Reached, ValType,
};
pub use hirsel_core_contained::admission::{Bindings, CheckedModule, Lanes};

fn boundaries(binding: &hirsel_core_ids::WasmBinding) -> Boundaries<'_> {
    Boundaries {
        imported: binding.imported_memory.as_ref().map(|m| PrivateMemory {
            namespace: &m.namespace,
            field: &m.field,
            initial: m.initial,
            maximum: m.maximum,
        }),
        allocator: binding.host_allocator.as_ref().map(|a| Allocator {
            heap_base: &a.heap_base,
            start: a.start,
            end: a.end,
            alignment: a.alignment,
            state_bytes: hirsel_core_ids::Allocator::STATE_BYTES,
            slot: a.slot,
            place_inputs: a.place_inputs,
            grow: a.grow,
        }),
    }
}
use hirsel_core_contained::{compile, wasmtime::Engine};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::release_recipe::{ContainedImports, ForeignLeaf, MemberBinding};
use hirsel_core_layout::{Arch, Scalar, Target, isa::X86_64_BASE};
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
};

pub fn supported_target(target: &str) -> Result<Target, AdmissionError> {
    let target = Target::from_triple(target)
        .ok_or_else(|| AdmissionError::Refused(format!("{target} is not a Hirsel target")))?;
    match target {
        Target::X86_64Linux | Target::Aarch64Linux | Target::Aarch64Darwin => {}
        Target::Aarch64Ios | Target::Aarch64IosSim => {
            return Err(AdmissionError::Refused(format!(
                "FFI-10: no contained foreign code for {}",
                target.triple()
            )));
        }
    }
    Ok(target)
}

/// FFI-11 against a recorded import table: the binary's imports must be the
/// table's rows, in order. The driver made the table from the checked program.
struct Recorded<'a> {
    table: &'a ContainedImports,
    next: usize,
}

impl<'a> Bindings for Recorded<'a> {
    type Target = &'a MemberBinding;

    fn bound(&self, namespace: &str) -> bool {
        self.table.rows.iter().any(|row| row.namespace == namespace)
    }

    fn resolve(&mut self, namespace: &str, field: &str) -> Result<(Lanes, Self::Target), String> {
        let row = self
            .table
            .rows
            .get(self.next)
            .filter(|row| row.namespace == namespace && row.field == field)
            .ok_or("the recorded import table has another row here")?;
        self.next += 1;
        Ok((
            Lanes {
                state: self.table.state.clone(),
                params: row.params.clone(),
                result: row.result,
                requesting: row.requesting,
            },
            &row.target,
        ))
    }

    fn check(&mut self, _: &Self::Target) -> Result<(), String> {
        Ok(())
    }

    fn namespaces(&self) -> Vec<String> {
        let names = self.table.rows.iter().map(|row| row.namespace.clone());
        names
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

pub fn admit_checked<'a, 'l>(
    leaf: &'l ForeignLeaf,
    pin: [u8; 32],
    path: &str,
    bytes: &'a [u8],
) -> Result<CheckedModule<'a, &'l MemberBinding>, AdmissionError> {
    let table = leaf.imports().ok_or(AdmissionError::Binding(
        "a native foreign leaf is not contained",
    ))?;
    let mut recorded = Recorded { table, next: 0 };
    let checked = admit_with(leaf, pin, path, bytes, &mut recorded)?;
    if recorded.next != table.rows.len() {
        return Err(AdmissionError::Refused(format!(
            "FFI-16: module {path} of {} has {} imports, but its recorded table has {} rows",
            leaf.module,
            recorded.next,
            table.rows.len()
        )));
    }
    Ok(checked)
}

/// FFI-11 admission of a contained leaf's module, its imports bound by
/// `bindings`: the recorded table on admission, the checked source when the
/// table is first made.
pub fn admit_with<'a, B: Bindings>(
    leaf: &ForeignLeaf,
    pin: [u8; 32],
    path: &str,
    bytes: &'a [u8],
    bindings: &mut B,
) -> Result<CheckedModule<'a, B::Target>, AdmissionError> {
    let binding = &leaf
        .imports()
        .ok_or(AdmissionError::Binding("missing contained declaration"))?
        .binding;
    let reached = |state: Option<&str>| {
        let mut exports = Vec::new();
        let mut loans = false;
        for function in &leaf.functions {
            let site = function.identity.definition.to_string();
            let abi = Abi::parse(&function.header, true, state).ok_or_else(|| {
                let why = contained_state_refusal(&function.header, state)
                    .unwrap_or_else(|| "is not a contained foreign header".into());
                format!("FFI-12: {site} {why}")
            })?;
            use hirsel_core_ids::Instances;
            let name = &function.identity.definition.0.name;
            if matches!(abi.result, Return::Bytes) != binding.byte_result(name).is_some() {
                return Err(format!(
                    "FFI-12: {site} requires matching Bytes header and byte_results declaration"
                ));
            }
            let owned = binding.instances == Instances::Owned;
            if matches!(abi.result, Return::Instance(_)) {
                if !owned || name != "instantiate" {
                    return Err(format!("FFI-13: {site} cannot instantiate this interface"));
                }
                continue;
            }
            if owned != abi.instance || (owned && name == "instantiate") {
                return Err(format!("FFI-13: {site} has the wrong instance operand"));
            }
            if binding.instances == Instances::PerCall && abi.handles() {
                return Err(format!(
                    "FFI-13: {site} takes or makes a handle in PerCall mode"
                ));
            }
            let symbol = binding.symbol(&leaf.symbols, name);
            let (params, results) = wasm_type(&abi);
            loans |= abi
                .arguments()
                .any(|argument| matches!(argument, Argument::List { .. }));
            exports.push(Export {
                symbol,
                params,
                results,
                site,
            });
        }
        Ok(Some(Reached { exports, loans }))
    };
    admission::admit_with(
        bytes,
        pin,
        path,
        &leaf.module.to_string(),
        Names {
            owned: binding.instances == hirsel_core_ids::Instances::Owned,
            memory: binding.memory_name(),
            initialize: &binding.initialize,
            loans: &binding.allocator(&leaf.symbols),
        },
        reached,
        bindings,
        boundaries(binding),
    )
    .map_err(AdmissionError::Refused)
}

/// FFI-11 admission of a contained module's pin, shape and import bindings,
/// which hold whatever reaches it. `module` names its foreign module.
pub fn admit_imports<'a, B: Bindings>(
    module: &str,
    binding: &hirsel_core_ids::WasmBinding,
    pin: [u8; 32],
    path: &str,
    bytes: &'a [u8],
    bindings: &mut B,
) -> Result<CheckedModule<'a, B::Target>, AdmissionError> {
    admission::admit_with(
        bytes,
        pin,
        path,
        module,
        Names {
            owned: binding.instances == hirsel_core_ids::Instances::Owned,
            memory: binding.memory_name(),
            initialize: &binding.initialize,
            loans: "",
        },
        |_| Ok(None),
        bindings,
        boundaries(binding),
    )
    .map_err(AdmissionError::Refused)
}

fn wasm_type(abi: &Abi<'_>) -> (Vec<ValType>, Vec<ValType>) {
    let scalar = |s: Scalar| match s {
        Scalar::U64 | Scalar::I64 => ValType::I64,
        Scalar::F32 => ValType::F32,
        Scalar::F64 => ValType::F64,
        _ => ValType::I32,
    };
    let mut params = Vec::new();
    for argument in abi.arguments() {
        match argument {
            Argument::Scalar(s) => params.push(scalar(s)),
            Argument::List { .. } | Argument::Dir => {
                params.extend([ValType::I32, ValType::I32]);
            }
            Argument::Handle { .. } => params.push(ValType::I32),
        }
    }
    let results = match abi.result {
        Return::Instance(_) => unreachable!("instantiate is a host operation"),
        Return::Bytes => vec![ValType::I64],
        Return::Unit => vec![],
        Return::Scalar(s) => vec![scalar(s)],
        Return::New(_) => vec![ValType::I32],
    };
    (params, results)
}

fn engine(target: Target) -> Result<&'static Engine, AdmissionError> {
    static ENGINES: OnceLock<Mutex<BTreeMap<&'static str, &'static Engine>>> = OnceLock::new();
    let mut engines = ENGINES.get_or_init(Default::default).lock().unwrap();
    if let Some(engine) = engines.get(target.triple()) {
        return Ok(engine);
    }
    // SAFETY: These flags select the native backend's baseline for each target.
    let engine = unsafe {
        match target.arch() {
            Arch::X86_64 => compile::engine(target.triple(), X86_64_BASE.cranelift_features()),
            Arch::Aarch64 => compile::engine(target.triple(), []),
        }
    }
    .map_err(|error| AdmissionError::Refused(format!("FFI-15: {error}")))?;
    let engine = &*Box::leak(Box::new(engine));
    engines.insert(target.triple(), engine);
    Ok(engine)
}

pub fn compile_recipe_module(
    leaf: &ForeignLeaf,
    pin: ContentHash,
    bytes: &[u8],
    target: &str,
) -> Result<Vec<u8>, AdmissionError> {
    let checked = admit_checked(leaf, pin.0, &pin.to_string(), bytes)?;
    compile::precompile(engine(supported_target(target)?)?, &checked)
        .map_err(|error| AdmissionError::Refused(format!("FFI-15: {error}")))
}
