use crate::{Emitter, ModuleInput, NameIndex, Program};
use hirsel_core_ids::PackageId;
use hirsel_core_resolve::{ModuleSource, PackageManifest, PackageNamespace, Site};
use hirsel_core_syntax::{ParseMode, Symbols, parse};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn line_col(modules: &[ModuleInput], site: &Site) -> String {
    let m = modules
        .iter()
        .find(|m| m.id == site.module)
        .expect("site module");
    let start = match m.syntax.items.get(site.item as usize) {
        Some(item) => item.file_offset + site.span.start,
        None => site.span.start,
    };
    let text = m.syntax.text();
    let before = &text[..start as usize];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap().chars().count() + 1;
    format!("{line}:{col}")
}

fn package(name: &str) -> PackageId {
    PackageId {
        name: name.into(),
        version: "1".into(),
    }
}

fn core_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/core")
}

#[test]
fn noalloc_growing_call_hints_require_resolved_core_and_proven_plain() {
    let source = r#"
type Point { x: u64, y: u64 }
type Named { label: String }

fn plain_u64(mut xs: List[u64]) noalloc {
    list.push(mut xs, 1)
}
fn plain_record(mut xs: List[Point], p: Point) noalloc {
    list.push(mut xs, p)
}
fn plain_generic[T: plain](mut xs: List[T], x: T) noalloc {
    list.push(mut xs, x)
}
fn string_push(mut s: String) noalloc {
    string.push(mut s, "tail")
}
fn nonplain_string(mut xs: List[String], take s: String) noalloc {
    list.push(mut xs, take s)
}
fn nonplain_record(mut xs: List[Named], take v: Named) noalloc {
    list.push(mut xs, take v)
}
fn nonplain_generic[T: noalloc_drop](mut xs: List[T], take x: T) noalloc {
    list.push(mut xs, take x)
}
fn other_growth(mut xs: List[u64]) noalloc {
    list.reserve(mut xs, 8)
}
"#;
    let (index, modules) = crate::tests::program_inputs(source);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);

    let check_fn = |p: &Program<'_>, modules: &[ModuleInput], name: &str| {
        let f = p
            .fns
            .iter()
            .position(|fd| {
                fd.path.package_is("app", "1")
                    && fd.path.0.modules == ["main"]
                    && fd.path.0.name == name
            })
            .unwrap_or_else(|| panic!("missing function {name}"));
        let mut e = Emitter::new();
        let c = p.check_lower(f, &mut e);
        assert!(c.gaps.is_empty(), "{name}: {:?}", c.gaps);
        assert_eq!(c.refusals.len(), 1, "{name}: {:?}", c.refusals);
        let r = &c.refusals[0];
        assert_eq!(r.rule, "LANG-8", "{name}: {r:?}");
        (line_col(modules, &r.primary), r.message.clone())
    };

    for (name, at, replacement) in [
        ("plain_u64", "6:5", "list.push_within"),
        ("plain_record", "9:5", "list.push_within"),
        ("plain_generic", "12:5", "list.push_within"),
        ("string_push", "15:5", "string.push_within"),
    ] {
        let (site, msg) = check_fn(&p, &modules, name);
        assert_eq!(site, at, "{name}: {msg}");
        assert!(msg.contains(replacement), "{name}: {msg}");
        assert!(
            msg.contains("`false` means insufficient capacity, destination unchanged")
                && msg.contains("handle the returned `bool`"),
            "{name}: {msg}"
        );
    }

    for (name, at, expected) in [
        (
            "nonplain_string",
            "18:5",
            "noalloc function calls 'list.push', which may allocate",
        ),
        (
            "nonplain_record",
            "21:5",
            "noalloc function calls 'list.push', which may allocate",
        ),
        (
            "nonplain_generic",
            "24:5",
            "noalloc function calls 'list.push', which may allocate",
        ),
        (
            "other_growth",
            "27:5",
            "noalloc function calls 'list.reserve', which may allocate",
        ),
    ] {
        let (site, msg) = check_fn(&p, &modules, name);
        assert_eq!(site, at, "{name}: {msg}");
        assert_eq!(msg, expected, "{name}: {msg}");
        assert!(!msg.contains("push_within"), "{name}: {msg}");
    }

    let core = PackageManifest::directory(&core_dir(), package("core"), true).unwrap();
    let custom_list_pkg = package("local/custom_list");
    let custom_string_pkg = package("local/custom_string");
    let custom_list = PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: custom_list_pkg.clone(),
        sources: vec![ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file: PathBuf::from("custom_list.hirsel"),
            modules: vec!["custom_list".into()],
            signatures: false,
        }],
        dependencies: vec![package("core")],
        toolchain: false,
    };
    let custom_string = PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: custom_string_pkg.clone(),
        sources: vec![ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file: PathBuf::from("custom_string.hirsel"),
            modules: vec!["custom_string".into()],
            signatures: false,
        }],
        dependencies: vec![package("core")],
        toolchain: false,
    };
    let mut aliases = BTreeMap::new();
    aliases.insert("list".into(), custom_list_pkg.clone());
    aliases.insert("string".into(), custom_string_pkg.clone());
    let shadowed_app = PackageManifest {
        comptime: Default::default(),
        namespace: Some(PackageNamespace {
            aliases,
            ..Default::default()
        }),
        package: package("app"),
        sources: vec![ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file: PathBuf::from("main.hirsel"),
            modules: vec!["main".into()],
            signatures: false,
        }],
        dependencies: vec![package("core"), custom_list_pkg, custom_string_pkg],
        toolchain: false,
    };
    let mut symbols = Symbols::default();
    core.intern(&mut symbols);
    custom_list.intern(&mut symbols);
    custom_string.intern(&mut symbols);
    shadowed_app.intern(&mut symbols);
    let mut syntax = core
        .read(&mut symbols, false)
        .unwrap()
        .into_iter()
        .map(|m| m.parsed.syntax)
        .collect::<Vec<_>>();
    let shadowed_sources = [
        "pub fn push(mut xs: List[u64], x: u64) {}\n",
        "pub fn push(mut s: String, t: String) {}\n",
        concat!(
            "fn shadowed_list(mut xs: List[u64]) noalloc {\n",
            "    list.push(mut xs, 1)\n",
            "}\n",
            "fn shadowed_string(mut s: String) noalloc {\n",
            "    string.push(mut s, \"tail\")\n",
            "}\n",
        ),
    ];
    for text in shadowed_sources {
        let parsed = parse(text, ParseMode::Source, &mut symbols);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        syntax.push(parsed.syntax);
    }
    let manifests = vec![core, custom_list, custom_string, shadowed_app];
    let mut index = NameIndex::new(std::sync::Arc::new(symbols));
    let ids = index.add_manifests(&manifests).unwrap();
    let modules = ids
        .into_iter()
        .zip(syntax)
        .map(|(id, syntax)| ModuleInput {
            id,
            source: index.add_source(),
            syntax: syntax.into(),
        })
        .collect::<Vec<_>>();
    for m in &modules {
        for (i, item) in m.syntax.items().enumerate() {
            index.index_item(m.id, m.source, i as u32, item);
        }
    }
    let core_id = index
        .package(
            index.symbols.find("core").unwrap(),
            index.symbols.find("1").unwrap(),
        )
        .unwrap();
    index.configure_core(core_id);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);

    for (name, at, expected) in [
        (
            "shadowed_list",
            "2:5",
            "noalloc function calls 'custom_list.push', which may allocate",
        ),
        (
            "shadowed_string",
            "5:5",
            "noalloc function calls 'custom_string.push', which may allocate",
        ),
    ] {
        let (site, msg) = check_fn(&p, &modules, name);
        assert_eq!(site, at, "{name}: {msg}");
        assert_eq!(msg, expected, "{name}: {msg}");
        assert!(!msg.contains("push_within"), "{name}: {msg}");
    }
}
