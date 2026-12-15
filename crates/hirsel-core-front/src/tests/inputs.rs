use super::*;

pub(crate) fn inputs_for_package(
    source: &str,
    dir: &Path,
    module: &str,
    name: &str,
    toolchain: bool,
) -> (NameIndex, Vec<ModuleInput>) {
    let core = PackageManifest::directory(dir, package("core"), true).unwrap();
    inputs_with_libraries(source, module, name, toolchain, vec![core])
}

pub(crate) fn inputs_with_std(source: &str, module: &str) -> (NameIndex, Vec<ModuleInput>) {
    let dir = core_dir();
    let core = PackageManifest::directory(&dir, package("core"), true).unwrap();
    let std = standard_library(&dir.with_file_name("std"));
    inputs_with_libraries(source, module, "app", false, vec![core, std])
}

pub(super) fn standard_library(root: &Path) -> PackageManifest {
    PackageManifest::mapped(
        root,
        package("std"),
        hirsel_config_schema::std_sources(root).unwrap(),
        true,
        vec![package("core")],
    )
}

fn inputs_with_libraries(
    source: &str,
    module: &str,
    name: &str,
    toolchain: bool,
    mut libraries: Vec<PackageManifest>,
) -> (NameIndex, Vec<ModuleInput>) {
    let mut symbols = Symbols::default();
    let app = PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: package(name),
        sources: vec![ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file: PathBuf::from("input.hirsel"),
            modules: vec![module.into()],
            signatures: false,
        }],
        dependencies: libraries.iter().map(|p| p.package.clone()).collect(),
        toolchain,
    };
    let has_std = libraries
        .iter()
        .any(|lib| lib.package.package_is("std", "1"));
    for lib in &libraries {
        lib.intern(&mut symbols);
    }
    app.intern(&mut symbols);
    let mut syntax = libraries
        .iter()
        .flat_map(|lib| lib.read(&mut symbols, has_std).unwrap())
        .map(|m| {
            assert!(
                m.parsed.diagnostics.is_empty(),
                "{:?}",
                m.parsed.diagnostics
            );
            m.parsed.syntax
        })
        .collect::<Vec<_>>();
    let parsed = parse(source, ParseMode::Source, &mut symbols);
    let diagnostics = parsed.diagnostics;
    syntax.push(parsed.syntax);
    libraries.push(app);
    let mut index = NameIndex::new(std::sync::Arc::new(symbols));
    let ids = index.add_manifests(&libraries).unwrap();
    let modules = ids
        .into_iter()
        .zip(syntax)
        .map(|(id, syntax)| ModuleInput {
            id,
            source: index.add_source(),
            syntax: syntax.into(),
        })
        .collect::<Vec<_>>();
    for d in &diagnostics {
        index.diagnostics.push(Refusal::syntax(
            modules.last().unwrap().id,
            modules.last().unwrap().source,
            d,
        ));
    }
    for m in &modules {
        for (i, item) in m.syntax.items().enumerate() {
            index.index_item(m.id, m.source, i as u32, item);
        }
    }
    let core = index
        .package(
            index.symbols.find("core").unwrap(),
            index.symbols.find("1").unwrap(),
        )
        .unwrap();
    index.configure_core(core);
    (index, modules)
}

pub(super) fn m1_mechanical_acceptance(
    parsed: &hirsel_core_resolve::ParsedCorpus,
    report: &hirsel_core_resolve::CorpusReport,
) -> bool {
    assert!(
        parsed
            .files
            .iter()
            .any(|p| !p.syntax.generated_origins.is_empty()),
        "M1 must exercise codec expansion"
    );
    assert!(
        !report.files.is_empty(),
        "M1 manifest must contain source bodies"
    );
    let mechanical_ok = report
        .files
        .iter()
        .all(|f| f.parsed && f.resolved && f.roundtrip && !f.resource_refusal);
    for file in &report.files {
        if !file.roundtrip {
            println!("M1 mechanical round-trip mismatch {}", file.file.display());
        }
        for diagnostic in &file.diagnostics {
            println!(
                "M1 mechanical refusal {}:{}:{} {}: {}",
                file.file.display(),
                diagnostic.line,
                diagnostic.column,
                diagnostic.refusal.rule,
                diagnostic.refusal.message
            );
        }
    }
    mechanical_ok
}

#[test]
fn contained_export_requires_guest_stop_result() {
    use hirsel_core_resolve::Containment;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("api.hirsel"),
        "pub opaque type Counter {}\n",
    )
    .unwrap();
    for result in ["u64", "Result[u64, foreign.GuestStop]"] {
        std::fs::write(
            dir.path().join("guest.hirsel"),
            format!("pub fn read(f: Foreign[api.Counter]) -> {result}\n"),
        )
        .unwrap();
        let core = PackageManifest::directory(&core_dir(), package("core"), true).unwrap();
        let mut library =
            PackageManifest::directory(dir.path(), package("counter"), false).unwrap();
        library.dependencies.push(package("core"));
        let guest = library
            .sources
            .iter_mut()
            .find(|s| s.modules == ["guest"])
            .unwrap();
        guest.foreign = Some(Containment::Wasm(hirsel_core_ids::Instances::Task));
        let (index, modules) = inputs_with_libraries("", "main", "app", false, vec![core, library]);
        assert!(index.diagnostics.is_empty(), "{:?}", index.diagnostics);
        let id = modules
            .iter()
            .find(|m| index.module_is_foreign(m.id))
            .unwrap()
            .id;
        let program = Program::declare(&index, &modules);
        assert!(program.gaps.is_empty() && program.resource_refusals.is_empty());
        if result == "u64" {
            let [error] = program.refusals.as_slice() else {
                panic!(
                    "expected one contained result refusal, got {:?}",
                    program.refusals
                );
            };
            assert_eq!(error.primary.module, id);
            assert_eq!(error.rule, "FFI-12");
            assert_eq!(
                error.message,
                "a contained function returns Result[T, foreign.GuestStop]"
            );
        } else {
            assert!(program.refusals.is_empty(), "{:?}", program.refusals);
            let abi = program.foreign_abi(id).unwrap();
            assert!(
                matches!(abi.as_slice(), [entry] if entry.name == "read" && matches!(entry.result, AbiResult::Scalar(hirsel_core_layout::Scalar::U64)))
            );
        }
    }
}

#[test]
fn guest_memory_is_only_reborrowed_in_a_callback() {
    let source = r#"
fn probe(mut m: foreign.GuestMemory) -> u64 {
    let mut b = foreign.guest_read(m, 0, 4)
    foreign.guest_read_into(m, 3, mut b)
    foreign.guest_write(mut m, 9, b)
    let x = foreign.load_u32(m, 1)
    let y = foreign.load_u64(m, 5)
    foreign.store_u32(mut m, 1, x)
    foreign.store_u64(mut m, 5, y)
    foreign.guest_size(m)
}
fn copied(mut m: foreign.GuestMemory) { let other = m }
fn stored(mut m: foreign.GuestMemory) { let pair = (1u64, m) }
fn captured(mut m: foreign.GuestMemory) { let action = scoped fn() -> u64 { foreign.guest_size(m) } }
"#;
    let (index, modules) = program_inputs(source);
    assert!(index.diagnostics.is_empty(), "{:?}", index.diagnostics);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    for name in ["probe", "copied", "stored", "captured"] {
        let f = p
            .fns
            .iter()
            .position(|f| f.path.package_is("app", "1") && f.path.0.name == name)
            .unwrap();
        let mut e = Emitter::new();
        let check = p.check_lower(f, &mut e);
        assert!(check.gaps.is_empty(), "{name}: {check:?}");
        if name == "probe" {
            assert!(check.refusals.is_empty(), "{check:?}");
            let body = e.module.functions[check.function.unwrap().index()]
                .body
                .as_ref()
                .unwrap();
            let ops: Vec<_> = body
                .calls
                .iter()
                .filter_map(|call| match call.callee {
                    hirsel_core_ir::Callee::Runtime(hirsel_core_ir::RtOp::GuestMemory(op)) => {
                        Some(op)
                    }
                    _ => None,
                })
                .collect();
            for op in hirsel_core_ir::GuestOp::ALL {
                assert_eq!(ops.iter().filter(|&&seen| seen == op).count(), 1, "{op:?}");
            }
            wf::module(&e.module).unwrap();
        } else {
            assert!(
                check.refusals.iter().any(|r| r.rule == "FFI-12"),
                "{name}: {check:?}"
            );
            assert!(check.function.is_none());
        }
    }
}
