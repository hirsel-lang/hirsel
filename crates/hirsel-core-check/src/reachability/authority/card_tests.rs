use super::*;

#[test]
fn grant_ordinals_name_the_same_authority_in_carried_and_reached() {
    for (ordinal, name) in GRANT_NAMES.iter().enumerate() {
        assert_eq!(carried_names(1 << ordinal), [*name]);
        assert_eq!(names(1 << ordinal), [*name]);
    }
    assert_eq!(carried_names(1 << 31), ["function"]);
    let entry = DefPath::core("places.ServingEntry");
    assert_eq!(carried_names(core_kind(&entry)), ["ServingEntry"]);
    assert_eq!(core_kind(&DefPath::core("core.ServingEntry")), 0);
    assert_eq!(hirsel_pkg::grant::kind_of_type(&entry.to_string()), None);
    assert!(
        hirsel_core_ir::HostOp::PlaceLinkAccept
            .authority()
            .is_empty()
    );
}

#[test]
fn persisted_declarations_solve_as_a_fresh_walk() {
    use crate::reachability::authority::{collect_with, persisted};
    use crate::{CheckRequest, DefinitionProduct, Driver, Meter};
    use hirsel_core_front::authority_dependencies::{Dependencies, dependencies};
    use std::{io, path::Path, sync::Arc};

    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }
    let fresh = |_: &DefPath, body: &DefinitionProduct| -> io::Result<Arc<Dependencies>> {
        let root = body
            .check
            .function
            .ok_or_else(|| io::Error::other("no function"))?;
        let ir = body.transient_ir()?;
        Ok(Arc::new(dependencies(
            &ir,
            root,
            body.check.template.as_ref(),
        )))
    };
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let directory = tempfile::tempdir().unwrap();
    let staged = directory.path().join("programs");
    let members = [
        "claim_rule",
        "store",
        "runner",
        "runner/fixtures",
        "jwtbind",
        "platform",
        "store-crash",
        "checkbox_rules",
        "wasm_numbers",
        "wasm_laws",
    ];
    for member in members.into_iter().filter(|member| !member.contains('/')) {
        copy(&core.join("programs").join(member), &staged.join(member));
    }
    std::fs::write(
        staged.join("hirsel.hcfg"),
        format!("pkg_v1.Workspace(members: {members:?})"),
    )
    .unwrap();
    let mut controlled = false;
    for app in ["store-crash", "wasm_laws"] {
        let opened = hirsel_pkg_registry::package_resolve::open_directory(
            &staged.join(app),
            Some(directory.path()),
            crate::install_info::installed_packages,
        )
        .unwrap();
        let mut request =
            CheckRequest::from_app(opened, Some(&core), &directory.path().join("store")).unwrap();
        request.entry = None;
        let check = |request: CheckRequest| {
            Driver::new(hirsel_compiler_id::IDENTITY)
                .check(request, &mut Meter::new(false))
                .unwrap()
        };
        check(request.clone());
        let product = check(request.clone());
        let inputs = &request.inputs;
        let kept = collect_with(&product, inputs, &persisted).unwrap();
        let walked = collect_with(&product, inputs, &fresh).unwrap();
        assert_eq!(kept, walked, "{app}: kept links solve as a fresh walk");
        let Some(leaf) = walked
            .values()
            .filter_map(|facts| facts.as_ref().ok()?.values().next())
            .find_map(|witness| witness.rsplit(" -> ").nth(1).map(str::to_owned))
        else {
            continue;
        };
        let corrupt = |path: &DefPath, body: &DefinitionProduct| {
            let mut links = (*body.authority).clone();
            if path.to_string() == leaf {
                links.runtime.clear();
            }
            Ok(Arc::new(links))
        };
        assert_ne!(
            collect_with(&product, inputs, &corrupt).unwrap(),
            walked,
            "{app}: {leaf}'s record without its operations is a difference"
        );
        controlled = true;
    }
    assert!(controlled, "the corpus reaches an authority");
}

#[test]
fn persisted_authority_summary_reuses_across_drivers_and_invalidates_soundly() {
    use crate::reachability::authority::SUMMARY_HITS;
    use crate::{CheckRequest, Driver, Meter, Store};
    use hirsel_pkg::package_workspace::Workspace;
    use hirsel_pkg_registry::{package_resolve::Resolution, package_sources::PackageSources};
    use std::fs;
    use std::sync::atomic::Ordering;

    let tree = tempfile::tempdir().unwrap();
    let root = tree.path();
    let app = root.join("app");
    let dep = root.join("dep");
    let store_path = root.join("store");
    fs::create_dir(&app).unwrap();
    fs::create_dir(&dep).unwrap();
    fs::write(
        root.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["app", "dep"])"#,
    )
    .unwrap();
    fs::write(
        dep.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/lib", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("lib.hirsel", "lib")], dependencies: [])"#,
    )
    .unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("lib", Path(package: "local/lib", major: 1, path: "../dep", authority: []))])"#,
    )
    .unwrap();
    fs::write(
        app.join("main.hirsel"),
        "pub fn read(c: Clock) -> u64 { lib.value(c) }\n",
    )
    .unwrap();

    let run = |lib_source: &str| {
        fs::write(dep.join("lib.hirsel"), lib_source).unwrap();
        let workspace = Workspace::discover(&app).unwrap().unwrap();
        let member = workspace.selected().unwrap().clone();
        let resolved = Resolution::resolve(
            workspace,
            PackageSources::new(Some(root.join("packages"))).unwrap(),
            false,
        )
        .unwrap();
        let pkg = resolved.package_dir(&member, false, || Ok(None)).unwrap();
        let mut request = CheckRequest::from_app(pkg, None, &store_path).unwrap();
        request.entry = None;
        let result =
            Driver::new(hirsel_compiler_id::IDENTITY).check(request, &mut Meter::new(false));
        let _ = crate::store::commit_all();
        result
    };

    let first = run("pub fn value(c: Clock) -> u64 { 1u64 }\n").unwrap();
    assert!(first.accepted());

    let hits_before = SUMMARY_HITS.load(Ordering::Relaxed);
    let second = run("pub fn value(c: Clock) -> u64 { let x = 2u64; x }\n").unwrap();
    assert!(second.accepted());
    assert_eq!(second.authority_facts(), first.authority_facts());
    assert!(
        SUMMARY_HITS.load(Ordering::Relaxed) > hits_before,
        "fresh Driver must reuse the persisted authority summary when declarations are unchanged"
    );

    let refused = run("pub fn value(c: Clock) -> u64 { host.wall_ms(c) }\n")
        .err()
        .expect("body gaining ungranted Clock must be refused");
    assert!(
        refused.to_string().contains("Clock"),
        "expected Clock refusal, got: {refused}"
    );

    let third = run("pub fn value(c: Clock) -> u64 { 3u64 }\n").unwrap();
    assert!(third.accepted());
    let store = Store::cas(&store_path).unwrap();
    for key in store.record_keys().unwrap() {
        let _ = store.damage(crate::store::kind::RECORD, key, |bytes| {
            if let Some(last) = bytes.last_mut() {
                *last ^= 0xff;
            }
        });
    }
    let refused_after_damage = run("pub fn value(c: Clock) -> u64 { host.mono_ns(c) }\n")
        .err()
        .expect("damaged summary must never suppress Clock refusal");
    assert!(
        refused_after_damage.to_string().contains("Clock"),
        "expected Clock refusal after damage, got: {refused_after_damage}"
    );
}

/// A driver selection is a dependency authority row on the selected driver
/// (DRV-2): the driver's code reaches only the kinds the selecting
/// application's `authority` list grants. Bug: the row is not assembled when
/// the application is opened, so driver code reaching Clock is accepted under
/// `authority: []`, or a list that grants Clock is refused; or a sibling
/// client's selection of the same driver joins the check, so its empty list
/// refuses (and is blamed for) an application that grants Clock.
#[test]
fn a_driver_selection_holds_the_driver_to_its_authority_ceiling() {
    use crate::{CheckRequest, Driver, Meter};
    use hirsel_pkg::package_workspace::Workspace;
    use hirsel_pkg_registry::{package_resolve::Resolution, package_sources::PackageSources};
    use std::fs;

    let tree = tempfile::tempdir().unwrap();
    let root = tree.path();
    let app = root.join("app");
    let drv = root.join("drv");
    let sibling = root.join("sibling");
    for dir in [&app, &drv, &sibling] {
        fs::create_dir(dir).unwrap();
    }
    fs::write(
        root.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["app", "drv", "sibling"])"#,
    )
    .unwrap();
    fs::write(
        sibling.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/sibling", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]), driver: Some(Path(package: "local/drv", major: 1, path: "../drv", authority: [])))))"#,
    )
    .unwrap();
    fs::write(
        sibling.join("main.hirsel"),
        "pub fn value() -> u64 { 2u64 }\n",
    )
    .unwrap();
    fs::write(
        drv.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/drv", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("client", Open)], program: Some(Program()))"#,
    )
    .unwrap();
    fs::write(
        drv.join("main.hirsel"),
        "pub fn main() {}\npub fn tick(c: Clock) -> u64 { host.wall_ms(c) }\n",
    )
    .unwrap();
    fs::write(app.join("main.hirsel"), "pub fn value() -> u64 { 1u64 }\n").unwrap();

    let run = |authority: &str| {
        fs::write(
            app.join("hirsel.hcfg"),
            format!(
                r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]), driver: Some(Path(package: "local/drv", major: 1, path: "../drv", authority: [{authority}])))))"#
            ),
        )
        .unwrap();
        let workspace = Workspace::discover(&app).unwrap().unwrap();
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
        Driver::new(hirsel_compiler_id::IDENTITY).check(request, &mut Meter::new(false))
    };

    let refused = run("")
        .err()
        .expect("driver code reaching Clock under `authority: []` is refused");
    let refused = refused.to_string();
    assert!(
        refused.contains("Clock")
            && refused.contains("program.driver")
            && refused.contains(&format!("app{}hirsel.hcfg", std::path::MAIN_SEPARATOR))
            && !refused.contains("sibling"),
        "{refused}"
    );
    for granted in ["Clock", "Clock, Net"] {
        let product = run(granted).unwrap();
        assert!(product.accepted(), "{granted}: {:?}", product.diagnostics);
    }
}

/// Each function a driver's host calls resolves in the checked program
/// (DRV-2): the driver's Host exports, and the producer `client.configure`
/// and the protocol reference `client.schema` bound to the selecting application's root module, whether the driver is a
/// workspace member or a published archive whose content carries its entry and
/// exports. Bug: the manifest names are never resolved, so an application
/// without the producer, or a driver whose export names no function, is
/// accepted and fails only at launch; or an installed driver's content drops
/// its entry, protocol and exports, so the same pair is accepted only when published.
#[test]
fn a_driver_selection_resolves_the_host_exports_and_the_bound_producer() {
    use crate::{CheckRequest, Driver, Meter};
    use hirsel_pkg::package_content::{Id, Library, PackageArchive};
    use hirsel_pkg::package_workspace::Workspace;
    use hirsel_pkg_registry::{package_resolve::Resolution, package_sources::PackageSources};
    use std::fs;

    const DRIVER: &str = r#"pkg_v1.Package(name: "fixture.test/drv", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("client", Open), ("std", Toolchain(package: "std", major: 1, authority: []))], program: Some(Program(entry: Some(Hosted(key: "serve", produce: Some("client.configure"))), protocol: Some(Protocol(provider: "std", version: 1, references: [("schema", "client.schema")])), exports: Some([("serve", Export(role: Host, function: "serve"))]))))"#;
    let app_manifest = |driver: &str| {
        format!(
            r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "app")], dependencies: [], program: Some(Program(grants: Some([]), driver: Some({driver}))))"#
        )
    };
    // Whether the check accepts the program, and whether its request record
    // answered it. A checked answer is recorded as the CLI records it.
    let check = |root: &std::path::Path, app: &std::path::Path| {
        use crate::request_record::{Answer, Request, Value, publish};
        let record = Request::check_in(root.join("store"));
        let workspace = Workspace::discover(app).unwrap().unwrap();
        let member = workspace.selected().unwrap().clone();
        let resolved = Resolution::resolve(
            workspace,
            PackageSources::new(Some(root.join("packages"))).unwrap(),
            false,
        )
        .map_err(|error| error.to_string())?;
        let pkg = (resolved.package_dir(&member, false, || Ok(None)))
            .map_err(|error| error.to_string())?;
        let mut request = CheckRequest::from_app(pkg, None, &root.join("store")).unwrap();
        request.entry = None;
        let checked = Driver::new(hirsel_compiler_id::IDENTITY)
            .check_recorded(request, &mut Meter::new(false), Some(&record))
            .map_err(|error| error.to_string())?;
        let answer = match checked {
            crate::Checked::Product(product, _) => {
                let rows = product.machine_diagnostics().unwrap();
                let answer = Answer {
                    product: &product,
                    diagnostics: &rows,
                    incomplete: &[],
                    resources: &[],
                    reach: None,
                    native: None,
                };
                if let Some(value) = Value::of(answer) {
                    publish(
                        record.cas(),
                        record.remote(),
                        record.key(product.snapshot),
                        value,
                    )
                    .unwrap();
                }
                (product.accepted(), false)
            }
            crate::Checked::Hit(hit) => (hit.render().accepted, true),
            crate::Checked::DevInputMatch(_) => unreachable!("an ordinary check"),
        };
        let _ = crate::store::commit_all();
        Ok(answer)
    };

    // The driver as a workspace member, selected by path.
    let member_tree = tempfile::tempdir().unwrap();
    let member_root = member_tree.path().to_owned();
    let (app, drv) = (member_root.join("app"), member_root.join("drv"));
    fs::create_dir(&app).unwrap();
    fs::create_dir(&drv).unwrap();
    fs::write(
        member_root.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["app", "drv"])"#,
    )
    .unwrap();
    fs::write(drv.join("hirsel.hcfg"), DRIVER).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        app_manifest(
            r#"Path(package: "fixture.test/drv", major: 1, path: "../drv", authority: [])"#,
        ),
    )
    .unwrap();
    let member = |driver: &str, client: &str| {
        fs::write(drv.join("main.hirsel"), driver).unwrap();
        fs::write(app.join("main.hirsel"), client).unwrap();
        check(&member_root, &app)
    };

    // The same driver packed into an archive the application selects by root.
    let published_tree = tempfile::tempdir().unwrap();
    let published_root = published_tree.path().to_owned();
    let (client_dir, source) = (published_root.join("app"), published_root.join("drv"));
    fs::create_dir(&client_dir).unwrap();
    fs::create_dir(&source).unwrap();
    fs::write(source.join("hirsel.hcfg"), DRIVER).unwrap();
    let published = |driver: &str, client: &str| {
        fs::write(source.join("main.hirsel"), driver).unwrap();
        let id = Id {
            name: "fixture.test/drv".into(),
            major: 1,
        };
        let content = Workspace::discover(&source).unwrap().unwrap().members[&id]
            .content
            .clone();
        let (root, encoded) = content.inventory().unwrap().encode().unwrap();
        let library = Library {
            content,
            encoded: encoded.into(),
        };
        let archive = PackageArchive::encode(root, &[(root, library)].into(), None).unwrap();
        fs::write(client_dir.join("drv.hpkg"), archive).unwrap();
        fs::write(
            client_dir.join("hirsel.hcfg"),
            app_manifest(&format!(
                r#"Published(package: "fixture.test/drv", major: 1, root: "{root}", locator: Archive("drv.hpkg"), authority: [])"#
            )),
        )
        .unwrap();
        fs::write(client_dir.join("main.hirsel"), client).unwrap();
        check(&published_root, &client_dir)
    };

    // A valid pair: the producer's success type is the primary export's
    // final input, under one error type.
    let serve = "pub fn serve(config: u64) -> Result[(), u8] { Ok(()) }\n";
    let configure =
        "pub fn configure() -> Result[u64, u8] { Ok(1u64) }\npub fn schema() -> u64 { 1u64 }\n";
    let unresolved = format!("{serve}pub fn value() -> u64 {{ client.missing() }}\n");
    for (placement, run) in [
        (
            "member",
            &member as &dyn Fn(&str, &str) -> Result<(bool, bool), String>,
        ),
        ("published", &published),
    ] {
        let run = |driver: &str, client: &str| run(driver, client).map(|(accepted, _)| accepted);
        assert_eq!(run(serve, configure), Ok(true), "{placement}");
        // A name the driver's own body cannot resolve refuses the program by
        // its diagnostic, as the same error in the client's body does, not as
        // a failed check.
        assert_eq!(run(&unresolved, configure), Ok(false), "{placement}");
        for (driver, client, refusal) in [
            (
                serve,
                "pub fn other() -> u64 { 1u64 }\n",
                "produce client.configure",
            ),
            (
                serve,
                "fn configure() -> Result[u64, u8] { Ok(1u64) }\n",
                "produce client.configure",
            ),
            (
                serve,
                "pub fn configure() -> Result[u64, u8] { Ok(1u64) }\n",
                "program.protocol.references.schema client.schema",
            ),
            ("pub fn other() {}\n", configure, "program.exports.serve"),
        ] {
            let refused = run(driver, client).expect_err(refusal);
            assert!(
                refused.contains(refusal),
                "{placement}: {refusal}: {refused}"
            );
        }
    }
    // A driver body refused by a recordable diagnostic is refused the same way
    // when its request record answers the repeat: the rows its diagnostic
    // leaves unresolved are no authority refusal of the recorded answer.
    let mistyped = format!("{serve}pub fn value() -> u64 {{ true }}\n");
    assert_eq!(member(&mistyped, configure), Ok((false, false)));
    assert_eq!(member(&mistyped, configure), Ok((false, true)));
}

#[test]
fn card_verdict_prioritizes_unresolved_then_reached_then_carried() {
    use hirsel_core_ids::launch::GrantKind;
    use serde_json::json;

    let mut card = Card::default();
    let check = |card: &Card, expected, label: &str| {
        let projection = project_card(card);
        assert_eq!(
            serde_json::to_value(&projection).unwrap()["verdict"],
            expected
        );
        assert_eq!(projection.verdict.label(), label);
    };
    card.exports.insert("api/f".into(), Export::default());
    check(&card, json!("pure"), "pure");
    card.exports.get_mut("api/f").unwrap().carried.returns = FUNCTION;
    check(&card, json!("conditional"), "conditional");
    card.reached.kinds = (GrantKind::Net.bit() | GrantKind::Clock.bit()) as u32;
    check(&card, json!(["Net", "Clock"]), "Net, Clock");
    card.reached.unresolved = Some("missing declaration".into());
    check(&card, json!("unknown"), "unknown");
}
