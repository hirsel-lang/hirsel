use super::*;

#[test]
fn identity_follows_moved_items_and_tracks_their_own_bytes() {
    let parse = |source: &str| {
        hirsel_core_syntax::parse_bytes(
            source.as_bytes(),
            hirsel_core_syntax::ParseMode::Source,
            &mut hirsel_core_syntax::Symbols::default(),
        )
        .syntax
    };
    let original = parse("fn a() -> u64 { 1 }\nfn main() -> u64 {\n    7u64\n}\n");
    let moved = parse("fn a() -> u64 {\n    1\n}\nfn main() -> u64 {\n    7u64\n}\n");
    let commented = parse("fn a() -> u64 { 1 }\n// above main\nfn main() -> u64 {\n    7u64\n}\n");
    let changed = parse("fn a() -> u64 { 1 }\nfn main() -> u64 {\n    8u64\n}\n");
    let (o, m, c, x) = (
        original.item(1),
        moved.item(1),
        commented.item(1),
        changed.item(1),
    );
    let mut framed = shape::HeaderTokens::default();
    let mut header = |item| framed.encode(item, header_tokens(item, header_end(item)));
    assert_eq!(header(o), header(m));
    assert_eq!(body_identity(o), body_identity(m));
    assert_eq!(header(o), header(c));
    assert_eq!(body_identity(o), body_identity(c));
    assert_eq!(header(o), header(x));
    assert_ne!(body_identity(o), body_identity(x));
}

fn member(dir: &Path, name: &str, source: &str, bindings: &[(&str, &str)]) -> PackageManifest {
    use hirsel_core_resolve::{ModuleSource, PackageNamespace};
    let file = dir.join(format!("{name}.hirsel"));
    std::fs::write(&file, source).unwrap();
    PackageManifest {
        package: package(name),
        sources: vec![ModuleSource::disk(file, vec![name.into()], false)],
        dependencies: bindings.iter().map(|&(_, name)| package(name)).collect(),
        namespace: Some(PackageNamespace {
            aliases: bindings
                .iter()
                .map(|&(alias, name)| (alias.into(), package(name)))
                .collect(),
            ..Default::default()
        }),
        comptime: Default::default(),
        toolchain: false,
    }
}

fn pair(dir: &Path, name: &str, source: &str, outer: &str) -> CheckRequest {
    CheckRequest {
        manifest: None,
        inputs: CorpusManifest {
            core: package("core"),
            packages: vec![
                member(dir, name, source, &[]),
                member(dir, "outer", outer, &[("client", name)]),
            ],
        },
        store: dir.join("store"),
        library: LibraryInput::Sources,
        entry: None,
    }
}

fn check(driver: &mut Driver, request: CheckRequest) -> Arc<CheckProduct> {
    driver.check(request, &mut Meter::new(false)).unwrap()
}

fn checked(product: &CheckProduct) -> Vec<&str> {
    assert!(product.resources.is_empty());
    let mut names: Vec<_> = product
        .rechecked
        .iter()
        .map(|path| path.0.name.as_str())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn reverse_edits_keep_client_bodies_when_local_indices_move() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let source = "fn inner() -> u64 { 6u64 }\npub fn value() -> u64 { inner() }\n";
    let outer = "fn private() -> u64 { 7u64 }\npub fn call() -> u64 { client.value() }\n";
    let request = |outer: &str| pair(dir, "sample", source, outer);
    let first = check(&mut driver, request(outer));
    assert!(first.accepted(), "{:?}", first.diagnostics);
    assert_eq!(checked(&first), ["call", "inner", "private", "value"]);
    let edited = outer.replace("private() -> u64 { 7u64 }", "private() -> bool { false }");
    let edit = check(&mut driver, request(&edited));
    assert!(edit.accepted(), "{:?}", edit.diagnostics);
    assert_eq!(checked(&edit), ["private"]);

    let mut changed = request(&edited);
    changed.inputs.packages[1]
        .dependencies
        .push(package("extra"));
    changed
        .inputs
        .packages
        .push(member(dir, "extra", "pub fn pad() -> u64 { 1u64 }\n", &[]));
    let imported = check(&mut driver, changed);
    assert!(imported.accepted(), "{:?}", imported.diagnostics);
    assert_eq!(checked(&imported), ["call", "pad", "private"]);
    assert_eq!(run(&imported, 6), run(&first, 6));
    let value = DefPath::from_full("sample@1/sample/value").unwrap();
    let inner = DefPath::from_full("sample@1/sample/inner").unwrap();
    assert_ne!(first.headers.id(&value), imported.headers.id(&value));
    assert_eq!(
        first.definitions[&value].record,
        imported.definitions[&value].record
    );
    assert!(
        imported
            .definition_reads(imported.headers.id(&value).unwrap())
            .any(|id| imported.index.definition_path(id) == inner)
    );
}

fn run(product: &CheckProduct, expected: u64) -> ContentHash {
    use hirsel_core_eval as eval;
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let call = DefPath::from_full("outer@1/outer/call").unwrap();
    let identity = hirsel_core_ir::Identity::plain(call.clone());
    let units = product
        .units([identity.clone()], InstanceLimit::fixed(64))
        .unwrap();
    let (module, entry) =
        hirsel_core_materialize::join(&units.modules().unwrap(), &identity).unwrap();
    assert_eq!(
        eval::run(&module, entry, &[], 10000).outcome,
        eval::Outcome::Returned(vec![expected])
    );
    product
        .reachable(&call, InstanceLimit::fixed(64))
        .unwrap()
        .address(&call)
        .unwrap()
}

#[test]
fn same_alias_alternates_bindings_cold_and_resident() {
    // Serve mode is process-wide. The cold controls each use a fresh store.
    if hirsel_test_platform::process::run_isolated(std::thread::current().name().unwrap()) {
        return;
    }
    let cases = [
        ("alpha", "pub fn value() -> u64 { 7u64 }\n", 7),
        ("beta", "pub fn value() -> u64 noalloc { 9u64 }\n", 9),
    ];
    let outer = "pub fn call() -> u64 { client.value() }\n";
    let cold = [0, 1, 0].map(|i| {
        let dir = tempfile::tempdir().unwrap();
        let (name, source, expected) = cases[i];
        let product = check(
            &mut Driver::new(hirsel_compiler_id::IDENTITY),
            pair(dir.path(), name, source, outer),
        );
        assert_eq!(checked(&product), ["call", "value"]);
        run(&product, expected)
    });
    assert_ne!(cold[0], cold[1]);
    assert_eq!(cold[0], cold[2]);
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    working_sets::serve(|| {
        for (step, i) in [0, 1, 0].into_iter().enumerate() {
            let (name, source, expected) = cases[i];
            working_sets::sets().begin(working_sets::Input::Package(dir.path().into(), None));
            let product = check(&mut driver, pair(dir.path(), name, source, outer));
            let checks = checked(&product);
            if step == 2 {
                assert!(checks.is_empty(), "{checks:?}");
            } else {
                assert_eq!(checks, ["call", "value"]);
            }
            assert_eq!(run(&product, expected), cold[step]);
            working_sets::sets().settle();
        }
    });
}

#[test]
fn client_lookups_and_signatures_recheck_both_readers() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let outer = "pub fn call() -> u64 { client.value() }\nfn other() -> u64 { client.value() }\nfn independent() -> u64 { 42u64 }\n";
    let mut edit = |source: &str| check(&mut driver, pair(dir.path(), "sample", source, outer));
    let missing = edit("fn unrelated() -> u64 { 1u64 }\n");
    assert!(!missing.accepted());
    let private = edit("fn value() -> u64 { 2u64 }\n");
    assert!(!private.accepted());
    assert_eq!(checked(&private), ["call", "other", "value"]);
    let reader = DefPath::from_full("outer@1/outer/call").unwrap();
    assert_ne!(
        missing.definitions[&reader].key.lookups,
        private.definitions[&reader].key.lookups
    );
    let public = edit("pub fn value() -> u64 { 3u64 }\n");
    assert_eq!(checked(&public), ["call", "other", "value"]);
    assert_ne!(
        private.definitions[&reader].key.lookups,
        public.definitions[&reader].key.lookups
    );
    let address = run(&public, 3);
    let body = edit("pub fn value() -> u64 { 4u64 }\n");
    assert_eq!(checked(&body), ["value"]);
    assert_ne!(run(&body, 4), address);
    let incompatible = edit("pub fn value() -> bool { true }\n");
    assert_eq!(checked(&incompatible), ["call", "other", "value"]);
    assert!(!incompatible.accepted());
    assert!(
        !incompatible
            .reachable(&reader, InstanceLimit::fixed(64))
            .unwrap()
            .accepted()
    );
}

#[test]
fn client_layout_and_generic_bound_changes_recheck_calls() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let outer = "pub fn call(take x: client.Row) -> client.Row { client.keep(take x) }\nfn plain() -> u64 { 1u64 }\n";
    let source = "pub type Row { first: u64 }\npub fn keep[T](take x: T) -> T { x }\n";
    let mut edit = |source: &str| {
        let product = check(&mut driver, pair(dir.path(), "sample", source, outer));
        assert!(product.accepted(), "{:?}", product.diagnostics);
        product
    };
    let original = edit(source);
    let wider = source.replace("first: u64", "first: u64, second: u64");
    let layout = edit(&wider);
    assert_eq!(checked(&layout), ["call"]);
    let call = DefPath::from_full("outer@1/outer/call").unwrap();
    assert_ne!(
        original
            .reachable(&call, InstanceLimit::fixed(64))
            .unwrap()
            .address(&call)
            .unwrap(),
        layout
            .reachable(&call, InstanceLimit::fixed(64))
            .unwrap()
            .address(&call)
            .unwrap()
    );
    let bounded = edit(&wider.replace("keep[T]", "keep[T: send]"));
    assert_eq!(checked(&bounded), ["call", "keep"]);
}

#[test]
fn new_import_recomputes_call_authority_and_ceiling_on_hits() {
    use hirsel_core_resolve::ModuleSource;
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let request = |body: &str, mask| {
        let source = format!("pub fn value(c: Clock) -> u64 {{ {body} }}\n");
        let mut req = pair(
            dir,
            "sample",
            &source,
            "pub fn call(c: Clock) -> u64 { client.value(c) }\n",
        );
        let mut core = member(dir, "core", "pub opaque type Clock\n", &[]);
        core.sources[0].signatures = true;
        let host = dir.join("host.hirsel");
        std::fs::write(&host, "pub fn wall_ms(c: Clock) -> u64 noalloc\n").unwrap();
        core.sources
            .push(ModuleSource::disk(host, vec!["host".into()], true));
        req.inputs.packages[0]
            .namespace
            .as_mut()
            .unwrap()
            .authority
            .push((package("outer"), "client".into(), mask));
        req.inputs.packages.push(core);
        req
    };
    let first = check(&mut driver, request("1u64", 0));
    assert!(first.accepted(), "{:?}", first.diagnostics);
    let clock = "host.wall_ms(c)";
    let changed = driver.check_for_authority(request(clock, 0)).unwrap();
    assert_eq!(checked(&changed), ["value"]);
    assert!(changed.authority_refusal().unwrap().contains("Clock"));
    assert_ne!(
        first.authority_facts()[&package("outer")],
        changed.authority_facts()[&package("outer")]
    );
    let allowed = check(&mut driver, request(clock, u32::MAX));
    assert!(allowed.accepted(), "{:?}", allowed.diagnostics);
    assert!(checked(&allowed).is_empty());
    let denied = driver
        .check(request(clock, 0), &mut Meter::new(false))
        .err()
        .unwrap();
    assert!(denied.to_string().contains("Clock"), "{denied}");
}

#[test]
fn same_signature_alias_swap_rebinds_only_the_forward_closure() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let request = |left: &str, right: &str| {
        let mut req = pair(
            dir,
            "sample",
            "pub fn value() -> u64 { input.read() }\n",
            "pub fn call() -> u64 { client.value() }\n",
        );
        req.inputs.packages[0].dependencies = vec![package("alpha"), package("beta")];
        req.inputs.packages[0].namespace.as_mut().unwrap().aliases = BTreeMap::from([
            ("input".into(), package(left)),
            ("spare".into(), package(right)),
        ]);
        req.inputs.packages.extend([
            member(dir, "alpha", "pub fn read() -> u64 { 7u64 }\n", &[]),
            member(dir, "beta", "pub fn read() -> u64 { 9u64 }\n", &[]),
        ]);
        req
    };
    let first = check(&mut driver, request("alpha", "beta"));
    let mut swapped = request("beta", "alpha");
    swapped.inputs.packages.reverse();
    let second = check(&mut driver, swapped);
    assert_eq!(checked(&second), ["call", "value"]);
    assert_ne!(run(&first, 7), run(&second, 9));
}

#[test]
fn shared_namespace_and_policy_changes_reach_each_consumer() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let mut req = pair(
        dir,
        "sample",
        "pub fn value() -> u64 { shared.read() }\n",
        "pub fn call() -> u64 { client.value() + shared.read() }\n",
    );
    for p in &mut req.inputs.packages {
        p.dependencies.push(package("shared"));
    }
    req.inputs.packages.extend([
        member(dir, "shared", "pub fn read() -> u64 { 5u64 }\n", &[]),
        member(dir, "separate", "fn independent() -> u64 { 0u64 }\n", &[]),
    ]);
    let first = check(&mut driver, req.clone());
    let address = run(&first, 10);
    req.inputs.packages[2].toolchain = true;
    let supplied = check(&mut driver, req.clone());
    assert_eq!(checked(&supplied), ["call", "read", "value"]);
    assert_eq!(run(&supplied, 10), address);
    req.inputs.packages[2].comptime.steps -= 1;
    let policy = check(&mut driver, req.clone());
    assert_eq!(checked(&policy), ["call", "read", "value"]);
    assert_eq!(run(&policy, 10), address);
    driver.schema_limits = hirsel_data::SchemaLimits::new(32, 8).unwrap();
    let limits = check(&mut driver, req);
    assert_eq!(checked(&limits), ["call", "independent", "read", "value"]);
}

mod cycles;

#[test]
fn recorded_edits_preserve_unaffected_callers_and_reject_damage() {
    use crate::checked::Checked;
    use crate::request_record::{Answer, Request, Value, publish};
    let dir = tempfile::tempdir().unwrap();
    let mut record = Request::new("check", (false, false, false), None).unwrap();
    record.cas = dir.path().join("store");
    let source =
        "const STEP: u64 = 2\npub fn value() -> u64 { STEP + 1u64 }\nfn second() -> u64 { STEP }\n";
    let outer = "pub fn call() -> u64 { client.value() }\nfn unrelated() -> u64 { 5u64 }\n";
    let check = |text: &str| {
        Driver::new(hirsel_compiler_id::IDENTITY)
            .check_recorded(
                pair(dir.path(), "sample", text, outer),
                &mut Meter::new(false),
                Some(&record),
            )
            .unwrap()
    };
    let miss = |text: &str| {
        let Checked::Product(product, Some(key)) = check(text) else {
            panic!("a new or damaged input must miss")
        };
        assert!(product.accepted(), "{:?}", product.diagnostics);
        let value = Value::of(Answer {
            product: &product,
            diagnostics: &[],
            incomplete: &[],
            resources: &[],
            reach: None,
            native: None,
        })
        .unwrap();
        publish(record.cas(), record.remote(), key, value).unwrap();
        (product, key)
    };
    let (base, key) = miss(source);
    let initial = run(&base, 3);
    let (body, _) = miss(&source.replace("1u64", "3u64"));
    assert_eq!(checked(&body), ["value"]);
    assert_ne!(run(&body, 5), initial);
    let (constant, _) = miss(&source.replace("= 2", "= 6"));
    assert_eq!(checked(&constant), ["second", "value"]);
    assert_ne!(run(&constant, 7), initial);
    for name in ["call", "unrelated"] {
        let path = DefPath::from_full(&format!("outer@1/outer/{name}")).unwrap();
        let original = &base.definitions[&path];
        for edit in [&body, &constant] {
            assert_eq!(edit.definitions[&path].key, original.key);
            assert_eq!(edit.definitions[&path].record, original.record);
        }
    }
    store::WRITES.take();
    let Checked::Hit(hit) = check(source) else {
        panic!("an exact revert must hit")
    };
    assert!(store::WRITES.take().is_empty());
    assert_eq!(hit.render().root, base.root);
    let store = Store::cas(record.cas()).unwrap();
    assert!(store.damage(store::kind::RECORD, key, |bytes| bytes.clear()));
    let (repaired, _) = miss(source);
    assert_eq!(repaired.root, base.root);
    assert_eq!(run(&repaired, 3), initial);
}

#[test]
fn a_bound_constant_edit_rechecks_the_clients_that_construct_the_record() {
    use hirsel_core_layout::driver_abi::{BoundEndpoint, FieldBoundDecl};
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let outer = "pub fn call() -> u64 { client.Budget(n: 8u64).n }\n";
    let request = |max: u64| {
        let source = format!("pub type Budget {{ n: u64 }}\npub const MAX: u64 = {max}\n");
        let mut request = pair(dir, "sample", &source, outer);
        request.inputs.packages[0]
            .namespace
            .as_mut()
            .unwrap()
            .bounds = vec![FieldBoundDecl::Unsigned {
            module: "sample".into(),
            record: "Budget".into(),
            field: "n".into(),
            min: BoundEndpoint::Literal(1),
            max: BoundEndpoint::Constant {
                module: "sample".into(),
                name: "MAX".into(),
            },
        }];
        request
    };
    let wide = check(&mut driver, request(10));
    assert!(wide.accepted(), "{:?}", wide.diagnostics);
    // The client's body is unchanged and names only the record; the interval it
    // was checked against is not.
    let narrow = check(&mut driver, request(5));
    assert!(
        narrow.diagnostics.iter().any(|d| d.rule == "LANG-22"),
        "{:?}",
        narrow.diagnostics
    );
}

/// A bound declared in a package's `bounds:` header reaches the check of every
/// client that constructs the record, through the manifest, the workspace and
/// the assembled package dir. Bug: the header row is dropped on the way in, so
/// a client constructing `Budget(n: 1025)` against `1..=MAX` with `MAX = 1024`
/// is accepted.
#[test]
fn a_header_bound_refuses_a_client_construction_out_of_range() {
    use hirsel_pkg::package_workspace::Workspace;
    use hirsel_pkg_registry::{package_resolve::Resolution, package_sources::PackageSources};
    use std::fs;

    let tree = tempfile::tempdir().unwrap();
    let root = tree.path();
    fs::write(
        root.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["limits", "app"])"#,
    )
    .unwrap();
    for name in ["limits", "app"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    fs::write(
        root.join("limits/hirsel.hcfg"),
        r#"pkg_v1.Package(name: "fixture.test/limits", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("budget.hirsel", "budget")], dependencies: [], bounds: Some([Unsigned(module: "budget", record: "Budget", field: "n", min: Literal(1), max: Constant(module: "budget", name: "MAX"))]))"#,
    )
    .unwrap();
    fs::write(
        root.join("limits/budget.hirsel"),
        "pub const MAX: u64 = 1024\npub type Budget { n: u64 }\n",
    )
    .unwrap();
    fs::write(
        root.join("app/hirsel.hcfg"),
        r#"pkg_v1.Package(name: "fixture.test/app", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("limits", Path(package: "fixture.test/limits", major: 1, path: "../limits", authority: []))])"#,
    )
    .unwrap();

    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let mut refused = |n: u64| {
        fs::write(
            root.join("app/main.hirsel"),
            format!(
                "pub fn budget() -> limits.budget.Budget {{ limits.budget.Budget(n: {n}u64) }}\n"
            ),
        )
        .unwrap();
        let workspace = Workspace::discover(&root.join("app")).unwrap().unwrap();
        let member = workspace.selected().unwrap().clone();
        let resolved = Resolution::resolve(
            workspace,
            PackageSources::new(Some(root.join("packages"))).unwrap(),
            false,
        )
        .unwrap();
        let pkg = resolved.package_dir(&member, false, || Ok(None)).unwrap();
        let mut request = CheckRequest::from_app(pkg, None, &root.join("store")).unwrap();
        request.entry = None;
        let product = check(&mut driver, request);
        let refused = product.diagnostics.iter().any(|d| d.rule == "LANG-22");
        assert!(
            refused || product.accepted(),
            "{n}: {:?}",
            product.diagnostics
        );
        refused
    };
    assert!(refused(1025));
    assert!(refused(0));
    assert!(!refused(1024));
    assert!(!refused(1));
}
