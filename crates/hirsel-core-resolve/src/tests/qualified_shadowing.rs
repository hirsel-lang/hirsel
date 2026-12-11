use super::*;

#[test]
fn repeated_qualified_reads_follow_the_live_binder_in_both_resolver_modes() {
    let (index, files) = fixture(&[(
        "m",
        "fn f(x: u64) { x.field; { let x = x.field; let x = x.field; x.field }; x.field }",
    )]);
    let (module, file, source) = &files[0];
    let mut scratch = ResolutionScratch::default();
    for external in [false, true, false, true] {
        let r = if external {
            scratch.resolve_external(&index, *module, *source, 0, file.item(0))
        } else {
            scratch.resolve(&index, *module, *source, 0, file.item(0))
        };
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let targets: Vec<_> = r
            .names
            .iter()
            .filter(|u| u.projections != Default::default())
            .map(|u| u.target)
            .collect();
        assert_eq!(targets, [0, 0, 1, 2, 0].map(Target::Binder));
    }
}

#[test]
fn an_invalid_pattern_hides_the_outer_binding_only_in_its_own_scope() {
    let (index, files) = fixture(&[(
        "m",
        "fn f(x: u64) { x; { let (x, x) = (1, 2); x; let x = 3; x }; x }",
    )]);
    let (module, file, source) = &files[0];
    let item = file.item(0);
    let mut scratch = ResolutionScratch::default();
    for r in [
        scratch.resolve(&index, *module, *source, 0, item),
        scratch.resolve_external(&index, *module, *source, 0, item),
    ] {
        assert_eq!(r.diagnostics.len(), 1);
        assert_eq!(r.diagnostics[0].rule, "LANG-7");
        let reads: Vec<_> = r
            .names
            .iter()
            .filter(|u| item.tree.node(u.node).kind == hirsel_core_syntax::NodeKind::Path)
            .map(|u| u.target)
            .collect();
        assert_eq!(
            reads,
            [
                Target::Binder(0),
                Target::Missing,
                Target::Binder(2),
                Target::Binder(0)
            ]
        );
    }
}

#[test]
fn failed_qualified_names_explain_shadowed_dependency_aliases() {
    for alias in ["scenes", "imported"] {
        for local in ["scenes", "imported"] {
            let source = format!(
                "fn imported_type(x: {alias}.Scene) {{}}\n\
                 fn imported_value() -> u64 {{ {alias}.nested.value() }}\n\
                 fn common(x: {alias}.Common) {{}}\n\
                 fn local_type(x: {local}.Common) {{}}\n\
                 fn missing_type(x: {local}.Missing) {{}}\n"
            );
            let mut symbols = Symbols::default();
            let alias_symbol = symbols.intern(alias);
            let (mut index, files) = packages(
                &[
                    (
                        "fixture.test/world",
                        "world",
                        "pub type Scene {}\npub type Common {}",
                    ),
                    (
                        "fixture.test/world",
                        "nested",
                        "pub fn value() -> u64 { 2u64 }",
                    ),
                    ("app", local, "pub type Common {}"),
                    ("app", "caller", &source),
                ],
                symbols,
            );
            index.set_dependencies(
                index.module_package(files[3].0),
                [(alias_symbol, index.module_package(files[0].0))],
            );

            let imported = [
                def(&index, files[0].0, "Scene"),
                def(&index, files[1].0, "value"),
            ];
            let expected = [
                (alias != local).then_some(imported[0]),
                (alias != local).then_some(imported[1]),
                Some(def(
                    &index,
                    files[if alias == local { 2 } else { 0 }].0,
                    "Common",
                )),
                Some(def(&index, files[2].0, "Common")),
                None,
            ];
            for (ordinal, target) in expected.into_iter().enumerate() {
                let result = run(&index, &files, 3, ordinal);
                if let Some(target) = target {
                    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
                    assert!(
                        result
                            .names
                            .iter()
                            .any(|name| name.target == Target::Definition(target))
                    );
                    continue;
                }
                let [diagnostic] = result.diagnostics.as_slice() else {
                    panic!("expected one refusal, got {:?}", result.diagnostics);
                };
                assert_eq!(diagnostic.rule, "LANG-7");
                assert_eq!(
                    diagnostic.message.contains("shadows the dependency alias"),
                    alias == local
                );
                if alias == local {
                    let item = files[3].1.item(ordinal);
                    let span = diagnostic.primary.span;
                    assert_eq!(
                        &item.text[(item.file_offset + span.start) as usize
                            ..(item.file_offset + span.end) as usize],
                        alias
                    );
                }
            }
        }
    }
}

#[test]
fn legacy_store_table_call_resolves_only_the_four_argument_store_function() {
    let (index, files) = packages(
        &[
            (
                "store",
                "store",
                "pub fn declare_table(d: u64, n: u64) {}\n\
                 pub fn declare_table_with(d: u64, n: u64, k: u64, v: u64) {}",
            ),
            (
                "app",
                "m",
                "fn declare_table(d: u64, n: u64, k: u64, v: u64) {}\n\
                 fn caller() { store.declare_table(1, 2, 3, 4); store.declare_table(1, 2); declare_table(1, 2, 3, 4) }",
            ),
        ],
        Symbols::default(),
    );
    let store = files[0].0;
    let explicit = Target::Definition(def(&index, store, "declare_table_with"));
    let resolution = run(&index, &files, 1, 1);
    assert!(resolution.diagnostics.is_empty());
    assert_eq!(
        resolution
            .names
            .iter()
            .map(|name| name.target)
            .collect::<Vec<_>>(),
        [
            explicit,
            Target::Definition(def(&index, store, "declare_table")),
            Target::Definition(def(&index, files[1].0, "declare_table")),
        ]
    );
    assert!(resolution.reads.iter().any(|read| {
        read.scope == LookupScope::Module(store) && read.result == LookupResult::Found(explicit)
    }));
}
