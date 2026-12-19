//! The private ClosedComponent product: a closed root compiled without the
//! guest runtime and linked into its host. Its object may define one global,
//! the entry, and may import only the row's providers and the C memory
//! intrinsics. Anything else is refused before the object reaches a link.
use crate::native::{Backend, NativeOptions};
use crate::{CheckProduct, NativeStop};
use hirsel_core_ids::DefPath;
use hirsel_core_ir::Identity;
use hirsel_core_layout::{Arch, ObjectFormat, Target};
use object::{Object as _, ObjectSection as _, ObjectSymbol as _, SectionKind, SymbolKind};
use std::collections::BTreeSet;

pub(crate) mod binding;
mod close;
mod executable;

pub struct Row {
    pub abi: &'static str,
    pub root: &'static str,
    pub entry: &'static str,
    pub providers: &'static [&'static str],
}

pub const DATA_DECODE: Row = Row {
    abi: "data_decode/1",
    root: "hirsel.ai/guest_eval@1/component/component",
    entry: "hirsel_data_decode_component",
    providers: &[
        "hirsel_data_decode_admit",
        "hirsel_data_decode_alloc",
        "hirsel_data_decode_free",
        "hirsel_data_decode_block",
    ],
};

pub const RELEASE_ZSTD: Row = Row {
    abi: "release_zstd/1",
    root: "hirsel.ai/release_zstd@1/component/component",
    entry: "hirsel_release_zstd_v1",
    providers: &["hirsel_release_zstd_alloc", "hirsel_release_zstd_free"],
};

impl Row {
    fn admits(&self, backend: Backend, target: Target) -> bool {
        self.abi != RELEASE_ZSTD.abi
            || (backend == Backend::Cranelift
                && target
                    .admits(hirsel_core_layout::OutputKind::Executable)
                    .is_ok())
    }
}

/// The closed component rows a build may emit.
pub const ROWS: [&Row; 2] = [&DATA_DECODE, &RELEASE_ZSTD];

pub(crate) fn row(root: &DefPath) -> Option<&'static Row> {
    ROWS.into_iter()
        .find(|row| DefPath::from_full(row.root).as_ref() == Some(root))
}

const INTRINSICS: [&str; 3] = ["memcpy", "memmove", "memset"];

const INITIALIZERS: [&str; 7] = [
    ".init_array",
    ".preinit_array",
    ".fini_array",
    ".ctors",
    ".dtors",
    "__mod_init_func",
    "__mod_term_func",
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Violation {
    Unreadable(String),
    Target,
    NoEntry,
    EntryNotCode,
    Export(String),
    Import(String),
    MissingProvider(&'static str),
    ThreadLocal(String),
    Initializer(String),
}

pub(crate) fn check(row: &Row, target: Target, bytes: &[u8]) -> Result<(), Vec<Violation>> {
    check_object(row.entry, row.providers, &[], target, bytes)
}

/// Common closed-object policy. Required providers must actually be linked,
/// while optional intrinsics depend on instruction selection for this target.
pub(crate) fn check_object(
    entry_name: &str,
    required: &[&'static str],
    optional: &[&str],
    target: Target,
    bytes: &[u8],
) -> Result<(), Vec<Violation>> {
    let file =
        object::File::parse(bytes).map_err(|e| vec![Violation::Unreadable(e.to_string())])?;
    let arch = match target.arch() {
        Arch::X86_64 => object::Architecture::X86_64,
        Arch::Aarch64 => object::Architecture::Aarch64,
    };
    let format = match target.object_format() {
        ObjectFormat::Elf => object::BinaryFormat::Elf,
        ObjectFormat::MachO => object::BinaryFormat::MachO,
    };
    if file.architecture() != arch || file.format() != format || !file.is_64() {
        return Err(vec![Violation::Target]);
    }
    let mut found = Vec::new();
    let prefix = target.symbol_prefix();
    let mut entry = false;
    let mut imported = BTreeSet::new();
    for symbol in file.symbols() {
        let Ok(raw) = symbol.name() else {
            found.push(Violation::Unreadable("a symbol name".into()));
            continue;
        };
        if symbol.kind() == SymbolKind::Tls {
            found.push(Violation::ThreadLocal(raw.into()));
        }
        if raw.is_empty() || symbol.is_local() {
            continue;
        }
        let name = raw.strip_prefix(prefix);
        if symbol.is_undefined() {
            match name {
                Some(name)
                    if required.contains(&name)
                        || optional.contains(&name)
                        || INTRINSICS.contains(&name) =>
                {
                    imported.insert(name);
                }
                _ => found.push(Violation::Import(name.unwrap_or(raw).into())),
            }
        } else if name == Some(entry_name) {
            entry = true;
            if symbol.kind() != SymbolKind::Text {
                found.push(Violation::EntryNotCode);
            }
        } else {
            found.push(Violation::Export(name.unwrap_or(raw).into()));
        }
    }
    if !entry {
        found.push(Violation::NoEntry);
    }
    for provider in required {
        if !imported.contains(*provider) {
            found.push(Violation::MissingProvider(provider));
        }
    }
    for section in file.sections() {
        let name = section.name().unwrap_or_default();
        if matches!(
            section.kind(),
            SectionKind::Tls | SectionKind::UninitializedTls
        ) {
            found.push(Violation::ThreadLocal(name.into()));
        }
        if INITIALIZERS.iter().any(|init| name.starts_with(init)) && section.size() != 0 {
            found.push(Violation::Initializer(name.into()));
        }
    }
    if found.is_empty() { Ok(()) } else { Err(found) }
}

/// Join the row's root with everything it reaches and emit it as one closed
/// object, refused unless [`check`] admits it.
pub(crate) fn emit(
    product: &CheckProduct,
    row: &Row,
    options: &NativeOptions,
) -> Result<Vec<u8>, NativeStop> {
    let definition = DefPath::from_full(row.root).expect("a component root is a definition");
    let stop = |message: String| NativeStop::Emit {
        definition: definition.clone(),
        message,
    };
    let target = Target::from_triple(&options.target)
        .ok_or_else(|| stop(format!("{} is not a native target", options.target)))?;
    if !row.admits(options.backend, target) {
        return Err(stop(format!(
            "{} does not support {:?} on {}",
            row.abi, options.backend, options.target
        )));
    }
    let root = Identity::plain(definition.clone());
    let units = product
        .units_for([root.clone()], options.instances(), target)
        .map_err(NativeStop::Instances)?;
    let (module, function) = units.joined(&root).map_err(|e| stop(e.to_string()))?;
    drop(units);
    hirsel_core_ir::wf::module(&module).map_err(|e| stop(format!("not well formed: {e}")))?;
    let (mut module, function) = executable::project(module, function).map_err(&stop)?;
    close::close(&mut module);
    let object = match options.backend {
        Backend::Cranelift => {
            let layouts =
                hirsel_core_layout::compute(&module.types).map_err(|e| stop(format!("{e:?}")))?;
            hirsel_cranelift::core::emit_component(
                module,
                &layouts,
                &hirsel_cranelift::core::Options {
                    target: &options.target,
                    codegen: options.codegen,
                    debug_lines: false,
                },
                hirsel_cranelift::core::Component {
                    protected: false,
                    root: function,
                    entry: row.entry,
                },
            )
            .map_err(|e| stop(e.to_string()))?
        }
        Backend::Llvm => hirsel_llvm_lazy::core::emit_component(
            module,
            target,
            options.codegen,
            hirsel_llvm_lazy::core::Component {
                protected: false,
                root: function,
                entry: row.entry,
            },
        )
        .map_err(|e| stop(e.to_string()))?,
    };
    check(row, target, &object).map_err(|found| stop(format!("{found:?}")))?;
    Ok(object)
}

impl super::Plan<'_> {
    pub(super) fn embed_protected(
        &self,
        object: &mut cranelift_object::object::write::Object<'_>,
        members: &[crate::native::link_input::Member],
        target: Target,
    ) -> super::Result<()> {
        let protected = crate::native::protected::required(members, target)?;
        crate::native::protected::embed(
            object,
            &protected,
            self.backend,
            target,
            self.protected_profile,
        )
    }
}
