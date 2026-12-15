use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use wasmparser::{ExternalKind, FuncType, Parser, Payload, TypeRef, ValType, Validator};

use crate::imports::{Bindings, ImportRow, walk};

/// A module admitted against its content pin, shape, import bindings and
/// reached headers, with its import table in binary order and the host state
/// its bound targets agree on (FFI-12), `None` for unit state.
pub struct CheckedModule<'a, T> {
    bytes: &'a [u8],
    lowered: Option<Vec<u8>>,
    private: Option<(String, String, u32, u32)>,
    pub imports: Vec<ImportRow<T>>,
    pub state: Option<String>,
}

impl<'a, T> CheckedModule<'a, T> {
    pub fn private_memory(&self) -> Option<crate::PrivateMemory<'_>> {
        self.private.as_ref().map(
            |(namespace, field, initial, maximum)| crate::PrivateMemory {
                namespace,
                field,
                initial: *initial,
                maximum: *maximum,
            },
        )
    }

    pub fn engine_bytes(&self) -> &[u8] {
        self.lowered.as_deref().unwrap_or(self.bytes)
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

pub struct Export {
    pub symbol: String,
    pub params: Vec<ValType>,
    pub results: Vec<ValType>,
    pub site: String,
}

/// The reached headers' exports and whether any takes a loan, derived once the
/// walk has fixed the module's host state.
pub struct Reached {
    pub exports: Vec<Export>,
    pub loans: bool,
}

pub struct Names<'a> {
    pub memory: &'a str,
    pub initialize: &'a str,
    pub loans: &'a str,
    pub owned: bool,
}

/// FFI-11 admission in diagnostic order. The caller supplies the sealed bytes
/// and their package identity for the refusal messages, and reads its headers
/// against the host state the bound targets agree on. With no reached headers
/// (`None`), it admits the module's pin, shape and import bindings, and leaves
/// the exports to whatever reaches it.
pub fn admit<'a, B: Bindings>(
    bytes: &'a [u8],
    pin: [u8; 32],
    file: &str,
    package: &str,
    names: Names<'_>,
    reached: impl FnOnce(Option<&str>) -> Result<Option<Reached>, String>,
    bindings: &mut B,
) -> Result<CheckedModule<'a, B::Target>, String> {
    admit_with(
        bytes,
        pin,
        file,
        package,
        names,
        reached,
        bindings,
        crate::Boundaries::default(),
    )
}

pub fn admit_with<'a, B: Bindings>(
    bytes: &'a [u8],
    pin: [u8; 32],
    file: &str,
    package: &str,
    names: Names<'_>,
    reached: impl FnOnce(Option<&str>) -> Result<Option<Reached>, String>,
    bindings: &mut B,
    boundaries: crate::Boundaries<'_>,
) -> Result<CheckedModule<'a, B::Target>, String> {
    let module = format!("FFI-11: module {file} of {package}");
    let observed = content_pin(bytes);
    if observed != pin {
        return Err(format!(
            "{module} does not match its pin: expected sha256 {}, found sha256 {}",
            hex(pin),
            hex(observed),
        ));
    }
    if !bytes.starts_with(b"\0asm\x01\0\0\0") {
        return Err(format!("{module} is not a core WebAssembly module"));
    }
    let invalid = |error: wasmparser::BinaryReaderError| {
        format!("{module} is not valid with the admitted features: {error}")
    };
    let types = Validator::new_with_features(crate::ADMITTED_FEATURES)
        .validate_all(bytes)
        .map_err(&invalid)?;
    let types = types.as_ref();
    if types.memory_count() == 0 {
        return Err(format!("{module}: no memory"));
    }

    let mut imports = Vec::new();
    let mut exports = BTreeMap::new();
    let mut start = false;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(&invalid)? {
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    imports.push(import.map_err(&invalid)?);
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    let export = export.map_err(&invalid)?;
                    exports.insert(export.name, export);
                }
            }
            Payload::StartSection { .. } => start = true,
            _ => {}
        }
    }

    if types.memory_count() != 1 {
        return Err(format!("{module}: multiple memories"));
    }
    let exported = exports.get(names.memory);
    if let Some(private) = boundaries.imported {
        private
            .check(&mut imports)
            .map_err(|e| format!("{module}: {e}"))?;
        if exported.is_some_and(|e| e.kind != ExternalKind::Memory) {
            return Err(format!("{module}: memory export name collision"));
        }
    } else {
        if imports
            .iter()
            .any(|entry| matches!(entry.ty, TypeRef::Memory(_)))
        {
            return Err(format!("{module}: an imported memory"));
        }
        if !exports
            .get(names.memory)
            .is_some_and(|export| export.kind == ExternalKind::Memory)
        {
            return Err(format!(
                "{module}: a memory not exported as {}",
                names.memory
            ));
        }
    }
    let imports = walk(
        &module,
        &hex(pin),
        &imports,
        |index| {
            types[types.core_type_at_in_module(index)]
                .unwrap_func()
                .clone()
        },
        bindings,
    )?;
    if start {
        return Err(format!("{module} has a start function"));
    }
    if exports.contains_key("_start") {
        return Err(format!("{module} exports _start"));
    }
    let function = |name: &str| {
        exports
            .get(name)
            .filter(|export| export.kind == ExternalKind::Func)
            .map(|export| types[types.core_function_at(export.index)].unwrap_func())
    };
    let initialize = if names.initialize.is_empty() {
        "_initialize"
    } else {
        names.initialize
    };
    if !names.initialize.is_empty() && !exports.contains_key(initialize) {
        return Err(format!(
            "{module} does not export {initialize}, declared at FFI-10"
        ));
    }
    if exports.contains_key(initialize)
        && !function(initialize).is_some_and(|ty| type_matches(ty, &[], &[]))
    {
        return Err(format!(
            "{module} exports {initialize} with a type other than [] -> []"
        ));
    }
    let check_type = |symbol: &str, params: &[ValType], results: &[ValType], site: &str| {
        let ty = function(symbol)
            .ok_or_else(|| format!("{module} does not export {symbol}, declared at {site}"))?;
        if !type_matches(ty, params, results) {
            return Err(format!(
                "{module} exports {symbol} as {}, but its header gives {}",
                signature(ty.params(), ty.results()),
                signature(params, results),
            ));
        }
        Ok(())
    };
    let state = imports.first().and_then(|row| row.lanes.state.clone());
    if names.owned && state.is_some() && exports.contains_key(initialize) {
        return Err(format!(
            "{module} cannot initialize an owned instance with borrowed host state"
        ));
    }
    if let Some(a) = boundaries.allocator {
        if !a.heap_base.is_empty()
            && !exports.get(a.heap_base).is_some_and(|e| {
                if e.kind != ExternalKind::Global {
                    return false;
                }
                let ty = types.global_at(e.index);
                !ty.mutable && ty.content_type == ValType::I32
            })
        {
            return Err(format!("{module}: expected immutable i32 heap base"));
        }
        a.check(
            &imports,
            types.memory_at(0),
            boundaries.imported,
            bytes,
            names.loans,
        )
        .map_err(|e| format!("{module}: {e}"))?;
    }
    let private = boundaries.imported.map(|m| {
        (
            m.namespace.to_owned(),
            m.field.to_owned(),
            m.initial,
            m.maximum,
        )
    });
    let lowered = boundaries
        .imported
        .map(|private| {
            crate::boundaries::lower(bytes, private, exported.is_none().then_some(names.memory))
        })
        .transpose()?;
    let Some(Reached {
        exports: reached,
        loans,
    }) = reached(state.as_deref())?
    else {
        return Ok(CheckedModule {
            private,
            lowered,
            bytes,
            imports,
            state,
        });
    };
    for entry in &reached {
        check_type(&entry.symbol, &entry.params, &entry.results, &entry.site)?;
    }
    if loans && !boundaries.allocator.is_some_and(|a| a.place_inputs) {
        if names.loans.is_empty() {
            return Err(format!(
                "{module} has loan parameters but no declared allocator"
            ));
        }
        check_type(names.loans, &[ValType::I32], &[ValType::I32], "FFI-12")?;
    }
    Ok(CheckedModule {
        private,
        lowered,
        bytes,
        imports,
        state,
    })
}

fn type_matches(ty: &FuncType, params: &[ValType], results: &[ValType]) -> bool {
    ty.params() == params && ty.results() == results
}

pub(crate) fn signature(params: &[ValType], results: &[ValType]) -> String {
    let types = |values: &[ValType]| {
        values
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!("[{}] -> [{}]", types(params), types(results))
}

fn hex(bytes: [u8; 32]) -> String {
    use std::fmt::Write;

    let mut hex = String::with_capacity(64);
    for byte in bytes {
        write!(&mut hex, "{byte:02x}").unwrap();
    }
    hex
}

pub fn content_pin(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
