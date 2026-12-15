//! The private ClosedComponent product: a closed root compiled without the
//! guest runtime and linked into core-rt. Its object may define one global,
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

/// The closed component rows a build may emit.
pub const ROWS: [&Row; 1] = [&DATA_DECODE];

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
                Some(name) if row.providers.contains(&name) || INTRINSICS.contains(&name) => {
                    imported.insert(name);
                }
                _ => found.push(Violation::Import(name.unwrap_or(raw).into())),
            }
        } else if name == Some(row.entry) {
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
    for provider in row.providers {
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
                root: function,
                entry: row.entry,
            },
        )
        .map_err(|e| stop(e.to_string()))?,
    };
    check(row, target, &object).map_err(|found| stop(format!("{found:?}")))?;
    Ok(object)
}

#[cfg(test)]
mod tests {
    use super::{DATA_DECODE, Violation, check};
    use hirsel_core_layout::Target;
    use object::write::{Object, Symbol, SymbolSection};
    use object::{
        Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
    };

    enum Part {
        Entry,
        Import(&'static str),
        Global(&'static str, SymbolKind),
        Section(&'static [u8], &'static [u8], SectionKind),
    }

    fn image(format: BinaryFormat, arch: Architecture, parts: &[Part]) -> Vec<u8> {
        let mut object = Object::new(format, arch, Endianness::Little);
        let text = object.section_id(object::write::StandardSection::Text);
        object.append_section_data(text, &[0xc3; 16], 16);
        let define = |object: &mut Object, name: &str, kind, section, value| {
            object.add_symbol(Symbol {
                name: name.as_bytes().to_vec(),
                value,
                size: 0,
                kind,
                scope: SymbolScope::Dynamic,
                weak: false,
                section,
                flags: SymbolFlags::None,
            });
        };
        for part in parts {
            match part {
                Part::Entry => define(
                    &mut object,
                    DATA_DECODE.entry,
                    SymbolKind::Text,
                    SymbolSection::Section(text),
                    0,
                ),
                Part::Import(name) => define(
                    &mut object,
                    name,
                    SymbolKind::Text,
                    SymbolSection::Undefined,
                    0,
                ),
                Part::Global(name, kind) => {
                    define(&mut object, name, *kind, SymbolSection::Section(text), 8)
                }
                Part::Section(segment, name, kind) => {
                    let id = object.add_section(segment.to_vec(), name.to_vec(), *kind);
                    object.append_section_data(id, &[0; 8], 8);
                }
            }
        }
        object.write().unwrap()
    }

    fn whole(extra: impl IntoIterator<Item = Part>) -> Vec<Part> {
        let mut parts = vec![
            Part::Entry,
            Part::Import("hirsel_data_decode_admit"),
            Part::Import("hirsel_data_decode_alloc"),
            Part::Import("hirsel_data_decode_free"),
            Part::Import("hirsel_data_decode_block"),
            Part::Import("memcpy"),
        ];
        parts.extend(extra);
        parts
    }

    #[test]
    fn only_the_entry_and_the_providers_cross_the_boundary() {
        let elf = (BinaryFormat::Elf, Architecture::X86_64, Target::X86_64Linux);
        let macho = (
            BinaryFormat::MachO,
            Architecture::Aarch64,
            Target::Aarch64Darwin,
        );
        let cases: Vec<(_, Vec<Part>, Result<(), Vec<Violation>>)> = vec![
            (elf, whole([]), Ok(())),
            (macho, whole([]), Ok(())),
            (
                (
                    BinaryFormat::Elf,
                    Architecture::Aarch64,
                    Target::X86_64Linux,
                ),
                whole([]),
                Err(vec![Violation::Target]),
            ),
            (
                (
                    BinaryFormat::Elf,
                    Architecture::X86_64,
                    Target::Aarch64Darwin,
                ),
                whole([]),
                Err(vec![Violation::Target]),
            ),
            (
                elf,
                whole([Part::Import("hirsel_core_alloc")]),
                Err(vec![Violation::Import("hirsel_core_alloc".into())]),
            ),
            (
                macho,
                whole([Part::Import("hirsel_core_step_out")]),
                Err(vec![Violation::Import("hirsel_core_step_out".into())]),
            ),
            (
                elf,
                whole([Part::Global(
                    "hirsel_data_decode_component_2",
                    SymbolKind::Text,
                )]),
                Err(vec![Violation::Export(
                    "hirsel_data_decode_component_2".into(),
                )]),
            ),
            (
                elf,
                whole([])
                    .into_iter()
                    .filter(|p| !matches!(p, Part::Import("hirsel_data_decode_free")))
                    .collect(),
                Err(vec![Violation::MissingProvider("hirsel_data_decode_free")]),
            ),
            (
                elf,
                whole([])
                    .into_iter()
                    .filter(|p| !matches!(p, Part::Entry))
                    .collect(),
                Err(vec![Violation::NoEntry]),
            ),
            (
                elf,
                whole([Part::Section(b"", b".init_array", SectionKind::Data)]),
                Err(vec![Violation::Initializer(".init_array".into())]),
            ),
            (
                macho,
                whole([Part::Section(
                    b"__DATA",
                    b"__mod_init_func",
                    SectionKind::Data,
                )]),
                Err(vec![Violation::Initializer("__mod_init_func".into())]),
            ),
            (
                elf,
                whole([Part::Section(b"", b".tdata", SectionKind::Tls)]),
                Err(vec![Violation::ThreadLocal(".tdata".into())]),
            ),
        ];
        for (index, ((format, arch, target), parts, verdict)) in cases.into_iter().enumerate() {
            let bytes = image(format, arch, &parts);
            assert_eq!(check(&DATA_DECODE, target, &bytes), verdict, "case {index}");
        }
    }
}
