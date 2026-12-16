use crate::*;
use hirsel_core_ids::PackageId;
use hirsel_core_resolve::{ModuleSource, PackageManifest, Refusal};
use hirsel_core_syntax::{ParseMode, Symbols, parse};
use std::path::{Path, PathBuf};

fn package(name: &str) -> PackageId {
    PackageId {
        name: name.into(),
        version: "1".into(),
    }
}

fn multi_package_inputs(
    dep_modules: &[(&[&str], &str)],
    app_modules: &[(&[&str], &str)],
) -> (NameIndex, Vec<ModuleInput>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/core");
    let core = PackageManifest::directory(&dir, package("core"), true).unwrap();
    let mut symbols = Symbols::default();
    let dep = PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: package("dep"),
        sources: dep_modules
            .iter()
            .enumerate()
            .map(|(i, (path, _))| ModuleSource {
                package_path: None,
                foreign: None,
                captured: None,
                file: PathBuf::from(format!("dep_{i}.hirsel")),
                modules: path.iter().map(|&s| s.to_owned()).collect(),
                signatures: false,
            })
            .collect(),
        dependencies: vec![package("core")],
        toolchain: false,
    };
    let app = PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: package("app"),
        sources: app_modules
            .iter()
            .enumerate()
            .map(|(i, (path, _))| ModuleSource {
                package_path: None,
                foreign: None,
                captured: None,
                file: PathBuf::from(format!("app_{i}.hirsel")),
                modules: path.iter().map(|&s| s.to_owned()).collect(),
                signatures: false,
            })
            .collect(),
        dependencies: vec![package("core"), package("dep")],
        toolchain: false,
    };
    core.intern(&mut symbols);
    dep.intern(&mut symbols);
    app.intern(&mut symbols);
    let mut syntax = core
        .read(&mut symbols, false)
        .unwrap()
        .into_iter()
        .map(|m| {
            assert!(
                m.parsed.diagnostics.is_empty(),
                "{:?}",
                m.parsed.diagnostics
            );
            m.parsed.syntax
        })
        .collect::<Vec<_>>();
    for &(_, src) in dep_modules.iter().chain(app_modules.iter()) {
        let parsed = parse(src, ParseMode::Source, &mut symbols);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        syntax.push(parsed.syntax);
    }
    let manifests = vec![core, dep, app];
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
    let core_pkg = index
        .package(
            index.symbols.find("core").unwrap(),
            index.symbols.find("1").unwrap(),
        )
        .unwrap();
    index.configure_core(core_pkg);
    (index, modules)
}

fn check_app_fns(
    dep_modules: &[(&[&str], &str)],
    app_modules: &[(&[&str], &str)],
) -> (Vec<Refusal>, Vec<Gap>) {
    let (index, modules) = multi_package_inputs(dep_modules, app_modules);
    let p = Program::declare(&index, &modules);
    let mut refusals = p.refusals.clone();
    let mut gaps = Vec::new();
    let mut emitter = Emitter::new();
    for (i, f) in p.fns.iter().enumerate() {
        if f.path.package_is("app", "1") {
            let checked = p.check_lower(i, &mut emitter);
            refusals.extend(checked.refusals);
            gaps.extend(checked.gaps);
        }
    }
    (refusals, gaps)
}

#[test]
fn qualified_same_name_single_variant_sum_constructs_directly_and_in_some() {
    let dep_root = "pub fn noop() {}";
    let dep_kinds = "pub type Tag: key + codec + send = Tag(Inline[u8, 32])";
    let local_mod = "pub type Solo = Solo(i64)";
    let app_main = r#"
fn direct_pkg(k: Inline[u8, 32]) -> dep.kinds.Tag {
    dep.kinds.Tag(k)
}
fn wrapped_pkg(k: Inline[u8, 32]) -> Option[dep.kinds.Tag] {
    Some(dep.kinds.Tag(k))
}
fn inferred_some(k: Inline[u8, 32]) -> bool {
    let maybe = Some(dep.kinds.Tag(k))
    match maybe {
        Some(dep.kinds.Tag(_)) => true
        None => false
    }
}
fn two_segment(x: i64) -> Option[local_mod.Solo] {
    let direct = local_mod.Solo(x)
    match direct {
        local_mod.Solo(v) => Some(local_mod.Solo(v))
    }
}
"#;
    let (refusals, gaps) = check_app_fns(
        &[(&["dep"], dep_root), (&["dep", "kinds"], dep_kinds)],
        &[(&["local_mod"], local_mod), (&["main"], app_main)],
    );
    assert!(refusals.is_empty(), "unexpected refusals: {refusals:?}");
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
}

#[test]
fn qualified_same_name_multi_variant_sum_constructs() {
    let dep_root = "pub fn noop() {}";
    let dep_kinds = "pub type Token = Token(i64) | Empty";
    let app_main = r#"
fn make_token(x: i64) -> dep.kinds.Token {
    dep.kinds.Token(x)
}
fn wrap_token(x: i64) -> Option[dep.kinds.Token] {
    Some(dep.kinds.Token(x))
}
fn wrap_empty() -> Option[dep.kinds.Token] {
    Some(dep.kinds.Empty)
}
"#;
    let (refusals, gaps) = check_app_fns(
        &[(&["dep"], dep_root), (&["dep", "kinds"], dep_kinds)],
        &[(&["main"], app_main)],
    );
    assert!(refusals.is_empty(), "unexpected refusals: {refusals:?}");
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
}

#[test]
fn qualified_same_name_variant_wrong_arity_is_refused_cleanly() {
    let dep_root = "pub fn noop() {}";
    let dep_kinds = "pub type Tag = Tag(i64)";
    let app_main = r#"
fn too_many() -> dep.kinds.Tag {
    dep.kinds.Tag(1, 2)
}
fn too_few() -> dep.kinds.Tag {
    dep.kinds.Tag()
}
"#;
    let (refusals, gaps) = check_app_fns(
        &[(&["dep"], dep_root), (&["dep", "kinds"], dep_kinds)],
        &[(&["main"], app_main)],
    );
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
    assert!(
        refusals.len() >= 2,
        "expected arity refusals, got: {refusals:?}"
    );
}

#[test]
fn qualified_private_and_opaque_same_name_sums_are_refused_cleanly() {
    let dep_root = "pub fn noop() {}";
    let dep_kinds = r#"
type Hidden = Hidden(i64)
pub opaque type Sealed = Sealed(i64)
"#;
    let app_main = r#"
fn make_hidden() {
    let _ = dep.kinds.Hidden(1)
}
fn make_sealed() -> dep.kinds.Sealed {
    dep.kinds.Sealed(1)
}
"#;
    let (refusals, gaps) = check_app_fns(
        &[(&["dep"], dep_root), (&["dep", "kinds"], dep_kinds)],
        &[(&["main"], app_main)],
    );
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
    assert!(
        refusals.iter().any(|r| r.rule == "PROG-2"),
        "expected PROG-2 refusal, got: {refusals:?}"
    );
}

#[test]
fn qualified_non_sum_and_non_matching_sum_types_are_refused_cleanly() {
    let dep_root = "pub fn noop() {}";
    let dep_kinds = r#"
pub type Alias = i64
pub type Choice = Left(i64) | Right(i64)
"#;
    let app_main = r#"
fn make_alias() {
    let _ = dep.kinds.Alias(1)
}
fn make_choice() {
    let _ = dep.kinds.Choice(1)
}
"#;
    let (refusals, gaps) = check_app_fns(
        &[(&["dep"], dep_root), (&["dep", "kinds"], dep_kinds)],
        &[(&["main"], app_main)],
    );
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
    assert!(
        refusals.iter().filter(|r| r.rule == "LANG-13").count() == 2,
        "expected two LANG-13 refusals, got: {refusals:?}"
    );
}

#[test]
fn qualified_ambiguous_variant_without_expected_type_is_refused_cleanly() {
    let dep_root = "pub fn noop() {}";
    let dep_kinds = r#"
pub type First = Shared(i64)
pub type Second = Shared(i64)
"#;
    let app_main = r#"
fn ambiguous() {
    let _ = dep.kinds.Shared(1)
}
"#;
    let (refusals, gaps) = check_app_fns(
        &[(&["dep"], dep_root), (&["dep", "kinds"], dep_kinds)],
        &[(&["main"], app_main)],
    );
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
    assert!(
        refusals.iter().any(|r| r.rule == "LANG-7"),
        "expected LANG-7 ambiguity refusal, got: {refusals:?}"
    );
}
