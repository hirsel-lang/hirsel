use super::*;
use hirsel_core_ids::PackageId;
use hirsel_core_syntax::{ParseMode, Symbol, Symbols, parse};
use std::path::Path;
use std::sync::Arc;

fn innermost(r: &Resolution, name: Symbol, namespace: Namespace, at: u32) -> Option<Option<u32>> {
    r.visible
        .iter()
        .filter(|v| v.name == name && v.namespace == namespace)
        .filter(|v| v.span.start <= at && at < v.span.end)
        .last()
        .map(|v| v.binder)
}

// Every local lookup the resolver performs is an oracle for the exported scopes at that
// position: the innermost visible entry must be the binding the slot held.
#[test]
fn exported_scopes_agree_with_every_local_lookup_in_core_and_std() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let mut paths = vec![];
    let mut pending = vec![root.join("core"), root.join("std")];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "hirsel") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let mut symbols = Symbols::default();
    let texts: Vec<String> = paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    let parsed: Vec<_> = texts
        .iter()
        .map(|text| parse(text, ParseMode::Source, &mut symbols).syntax)
        .collect();
    let package = PackageId {
        name: "app".into(),
        version: "1".into(),
    };
    let mut manifest = PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: package.clone(),
        sources: vec![],
        dependencies: vec![],
        toolchain: false,
    };
    for i in 0..parsed.len() {
        let name = format!("m{i}");
        manifest
            .sources
            .push(ModuleSource::disk(name.clone().into(), vec![name], false));
    }
    manifest.intern(&mut symbols);
    let mut index = NameIndex::new(Arc::new(symbols));
    index.add_manifests(&[manifest]).unwrap();
    let mut files = vec![];
    for (i, syntax) in parsed.iter().enumerate() {
        let module = index
            .module(&ModulePath {
                package: package.clone(),
                modules: vec![format!("m{i}")],
            })
            .unwrap();
        let source = index.add_source();
        for (ordinal, item) in syntax.items().enumerate() {
            index.index_item(module, source, ordinal as u32, item);
        }
        files.push((module, source));
    }
    let mut scratch = ResolutionScratch::default();
    let mut checked = 0usize;
    for (syntax, &(module, source)) in parsed.iter().zip(&files) {
        for (ordinal, item) in syntax.items().enumerate() {
            let r = scratch.resolve(&index, module, source, ordinal as u32, item);
            for read in &r.reads {
                if !matches!(read.scope, LookupScope::Local(_)) {
                    continue;
                }
                let expected = match read.result {
                    LookupResult::Found(Target::Binder(id)) => Some(Some(id)),
                    LookupResult::Found(Target::Missing) => Some(None),
                    LookupResult::Missing => None,
                    other => panic!("local lookup result {other:?}"),
                };
                let at = item.tree.node(read.node).origin.span.start;
                assert_eq!(
                    innermost(&r, read.symbol, read.namespace, at),
                    expected,
                    "{} at {}",
                    index.symbols.text(read.symbol),
                    item.file_offset + at,
                );
                checked += 1;
            }
        }
    }
    assert_ne!(checked, 0);
}
