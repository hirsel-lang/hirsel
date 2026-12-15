use super::{Archive, Code, Foreign};
use crate::package_content::{symbol_prefix, target_name};
use crate::package_dir::{module_path, path_rule};
use hirsel_config_schema::pkg_v1 as cfg;
use hirsel_core_ids::Sha256Digest;
use hirsel_core_ids::hirsel_version::Core;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn modules<'a>(
    modules: &'a BTreeMap<String, cfg::ForeignModule>,
    sources: &BTreeMap<String, Vec<String>>,
    test_sources: &BTreeMap<String, Vec<String>>,
    min_hirsel: Option<Core>,
    listed: &mut Vec<(&'a str, String)>,
) -> Result<BTreeMap<Vec<String>, Foreign>, String> {
    let mut prefixes = BTreeSet::new();
    let mut archive_paths = BTreeSet::new();
    let mut foreign = BTreeMap::new();
    for (name, module) in modules {
        let field = format!("foreign.{name}");
        let symbols = match module {
            cfg::ForeignModule::Native { symbols, .. }
            | cfg::ForeignModule::Contained { symbols, .. } => symbols,
        };
        let components =
            module_path(name).ok_or_else(|| format!("{field}: {name:?} is not a module path"))?;
        let count = sources.values().filter(|path| **path == components).count();
        if count != 1 {
            return Err(format!("{field}: module {name} is formed by {count} files"));
        }
        if test_sources.values().any(|path| *path == components) {
            return Err(format!("{field}: a test-only file joins module {name}"));
        }
        if !(symbols.is_empty() && matches!(module, cfg::ForeignModule::Contained { .. }))
            && (!symbol_prefix(symbols) || !prefixes.insert(symbols))
        {
            return Err(format!("{field}.symbols: bad symbol prefix {:?}", symbols));
        }
        let code = match module {
            cfg::ForeignModule::Contained {
                file,
                sha256,
                imports,
                export,
                byte_results,
                imported_memory,
                allocator,
                loans,
                memory,
                initialize,
                instances,
                ..
            } => {
                path_rule(file, ".wasm")
                    .map_err(|rule| format!("{field}: {:?} breaks the path rules: {rule}", file))?;
                if !archive_paths.insert(file) {
                    return Err(format!("{field}: {:?} is named by two rows", file));
                }
                listed.push((file, field.clone()));
                let pin = Sha256Digest::parse(sha256).ok_or_else(|| {
                    format!("{field}.module: sha256 must be 64 lower-case hex digits")
                })?;
                let mut bound = BTreeMap::new();
                for (namespace, target) in imports.iter().flatten() {
                    let path = module_path(target)
                        .filter(|path| {
                            sources.values().any(|source| source == path)
                                && !test_sources.values().any(|source| source == path)
                                && !modules
                                    .keys()
                                    .any(|name| module_path(name).as_ref() == Some(path))
                        })
                        .ok_or_else(|| {
                            format!(
                                "{field}.imports: {namespace:?} must name an ordinary source module of this package, found {target:?}"
                            )
                        })?;
                    bound.insert(namespace.clone(), path);
                }
                use hirsel_core_ids::{Instances, WasmBinding};
                if [memory, loans, initialize]
                    .iter()
                    .any(|name| name.as_ref().is_some_and(String::is_empty))
                    || export
                        .iter()
                        .flatten()
                        .any(|(key, value)| key.is_empty() || value.is_empty())
                {
                    return Err(format!("{field}: empty Wasm binding name"));
                }
                let mut exports = export.clone().unwrap_or_default();
                exports.sort_unstable_by(|a, b| a.0.cmp(&b.0));
                if exports.windows(2).any(|pair| pair[0].0 == pair[1].0) {
                    return Err(format!("{field}: duplicate Wasm export binding"));
                }
                use hirsel_core_ids::{ByteResult, PackedLayout};
                let mut results = Vec::new();
                for (key, result) in byte_results.iter().flatten() {
                    if key.is_empty() {
                        return Err(format!("{field}: empty Wasm byte result name"));
                    }
                    let layout = match result.layout {
                        cfg::PackedLayout::OffsetLow => PackedLayout::OffsetLow,
                        cfg::PackedLayout::LengthLow => PackedLayout::LengthLow,
                    };
                    results.push((
                        key.clone(),
                        ByteResult {
                            layout,
                            max_bytes: result.max_bytes,
                        },
                    ));
                }
                results.sort_unstable_by(|a, b| a.0.cmp(&b.0));
                if results.windows(2).any(|p| p[0].0 == p[1].0) {
                    return Err(format!("{field}: duplicate Wasm byte result"));
                }
                use hirsel_core_ids::{Allocator, PrivateMemory};
                if allocator.as_ref().is_some_and(|a| {
                    a.heap_base.as_ref().is_some_and(String::is_empty)
                        || (a.place_inputs && loans.is_some())
                }) {
                    return Err(format!(
                        "{field}: empty heap base or conflicting loan allocators"
                    ));
                }
                Code::Wasm {
                    binding: WasmBinding {
                        instances: match instances {
                            None | Some(cfg::Instances::Task) => Instances::Task,
                            Some(cfg::Instances::PerCall) => Instances::PerCall,
                            Some(cfg::Instances::Owned) => Instances::Owned,
                        },
                        memory: memory.clone().unwrap_or_default(),
                        initialize: initialize.clone().unwrap_or_default(),
                        loans: loans.clone().unwrap_or_default(),
                        exports,
                        byte_results: results,
                        imported_memory: imported_memory.as_ref().map(|m| PrivateMemory {
                            namespace: m.namespace.clone(),
                            field: m.field.clone(),
                            initial: m.initial,
                            maximum: m.maximum,
                        }),
                        host_allocator: allocator.as_ref().map(|a| Allocator {
                            slot: a.slot,
                            heap_base: a.heap_base.clone().unwrap_or_default(),
                            start: a.start,
                            end: a.end,
                            alignment: a.alignment,
                            place_inputs: a.place_inputs,
                            grow: a.grow,
                        }),
                    },
                    module: Archive {
                        file: file.clone(),
                        pin,
                        system: Vec::new(),
                    },
                    imports: bound,
                }
            }
            cfg::ForeignModule::Native {
                thread, archives, ..
            } => {
                let thread = match thread {
                    None | Some(cfg::Thread::Any) => hirsel_core_ids::ForeignThread::Any,
                    Some(cfg::Thread::Own) => hirsel_core_ids::ForeignThread::Own,
                    Some(cfg::Thread::Initial) => hirsel_core_ids::ForeignThread::Initial,
                };
                let mut rows = BTreeMap::new();
                for row in archives {
                    if !target_name(&row.target) {
                        return Err(format!("{field}.archives: bad target {:?}", row.target));
                    }
                    path_rule(&row.file, ".a").map_err(|rule| {
                        format!("{field}: {:?} breaks the path rules: {rule}", row.file)
                    })?;
                    if !archive_paths.insert(&row.file) {
                        return Err(format!(
                            "{field}: {:?} is named by two archive rows",
                            row.file
                        ));
                    }
                    listed.push((&row.file, field.clone()));
                    let pin = Sha256Digest::parse(&row.sha256).ok_or_else(|| {
                        format!("{field}.archives: sha256 must be 64 lower-case hex digits")
                    })?;
                    let mut system = BTreeSet::new();
                    for library in row.system.iter().flatten() {
                        crate::system_libraries::admit(&row.target, library, min_hirsel, &field)?;
                        if !system.insert(library.clone()) {
                            return Err(format!(
                                "{field}: system library {library:?} is declared twice for {}",
                                row.target
                            ));
                        }
                    }
                    let archive = Archive {
                        file: row.file.clone(),
                        pin,
                        system: system.into_iter().collect(),
                    };
                    if rows.insert(row.target.clone(), archive).is_some() {
                        return Err(format!("{field}.archives: two rows for {}", row.target));
                    }
                }
                Code::Native {
                    thread,
                    archives: rows,
                }
            }
        };
        foreign.insert(
            components,
            Foreign {
                symbols: symbols.clone(),
                code,
            },
        );
    }
    Ok(foreign)
}
