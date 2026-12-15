//! DRV-2 manifest laws: where `Open` may appear, what `program.driver` may
//! name, and which declarations decide the package encoding.
use super::{
    DriverEntry, DriverProtocol, DriverTarget, Manifest, Package, capability_mask,
    check_driver_served,
};
use hirsel_core_layout::driver_abi::PackageEncoding;
use hirsel_core_layout::driver_abi::ProviderProtocolDecl;
use hirsel_core_layout::driver_abi::inventory::Call;
use std::path::Path;

const SOURCES: &str = r#"[("main.hirsel", "main"), ("places.hirsel", "places")]"#;

fn manifest(dependencies: &str, extra: &str) -> String {
    format!(
        r#"pkg_v1.Package(name: "local/demo", version: "1.0.0", min_hirsel: "0.5.0",
            charge: ChargeV1, sources: {SOURCES}, dependencies: [{dependencies}]{extra})"#
    )
}

fn parse(text: &str) -> Result<Package, String> {
    Manifest::parse(text.as_bytes(), Path::new("hirsel.hcfg")).map(|m| m.package.unwrap())
}

fn refusal(text: &str) -> String {
    match parse(text) {
        Ok(_) => panic!("admitted: {text}"),
        Err(error) => error,
    }
}

/// A package the running toolchain supplies, other than the two it binds everywhere.
fn toolchain_package() -> (&'static str, u32) {
    hirsel_bundled::TOOLCHAIN
        .iter()
        .map(|&((name, major), _)| (name, major))
        .find(|(name, _)| !matches!(*name, "core" | "std"))
        .expect("the toolchain supplies a package")
}

const DRIVER: &str = r#"("client", Open)"#;
const DRIVER_PROGRAM: &str = r#", program: Some(Program(exports: Some([
    ("process", Export(role: Publish, function: "process"))])))"#;

#[test]
fn an_application_that_only_selects_a_driver_stays_v7() {
    let (toolchain, major) = toolchain_package();
    for driver in [
        r#"Path(package: "local/proc", major: 1, path: "../proc", authority: [])"#.to_owned(),
        format!(r#"Toolchain(package: "{toolchain}", major: {major}, authority: [Clock])"#),
        format!(
            r#"Published(package: "example.test/team/proc", major: 2, root: "sha256:{}", locator: Store, authority: [Net])"#,
            "ab".repeat(32)
        ),
    ] {
        let text = manifest(
            "",
            &format!(", program: Some(Program(grants: Some([]), driver: Some({driver})))"),
        );
        let package = parse(&text).unwrap();
        assert!(package.driver.is_some(), "{driver}");
        assert_eq!(package.encoding, PackageEncoding::V7, "{driver}");
        assert_eq!(package.admit_encoding(7), Ok(PackageEncoding::V7));
        assert!(package.admit_encoding(8).is_err(), "{driver}");
        // The selection is program settings: the grants survive beside it.
        assert!(package.program.is_some_and(|p| p.grants.is_some()));
    }
}

#[test]
fn a_driver_and_each_header_table_require_v8() {
    let module_row = |table: &str| match table {
        "bounds" => {
            r#", bounds: Some([Unsigned(module: "main", record: "Config", field: "port",
            min: Literal(1), max: Constant(module: "places", name: "TOP"))])"#
        }
        "inputs" => {
            r#", provider_inputs: Some([
            ("seed", Input(module: "places", name: "Seed", binding: HostOnly)),
            ("places", Input(module: "places", name: "Places", binding: Named))])"#
        }
        "provider" => r#", provider: Some(Provider(version: 1, phases: ["serve"], resources: []))"#,
        _ => {
            r#", provider: Some(Provider(version: 1, phases: ["serve"], resources: []))
            , provider_operations: Some([("open", Operation(module: "places", function: "open",
            params: [OperationParam(name: "p", ty: "Places", mode: Some(Mut))], result: "()",
            authority: Some([0]), origin: "places", resources: [], phases: ["serve"],
            abi_revision: 1))])"#
        }
    };
    let driver = parse(&manifest(DRIVER, DRIVER_PROGRAM)).unwrap();
    assert_eq!(driver.open_alias.as_deref(), Some("client"));
    assert!(!driver.dependencies.contains_key("client"));
    let mut cases = vec![("driver", driver)];
    for table in ["bounds", "inputs", "provider", "operations"] {
        cases.push((table, parse(&manifest("", module_row(table))).unwrap()));
    }
    for (case, package) in cases {
        assert_eq!(package.encoding, PackageEncoding::V8, "{case}");
        assert_eq!(package.admit_encoding(8), Ok(PackageEncoding::V8), "{case}");
        assert!(package.admit_encoding(7).is_err(), "{case}");
    }
    // Rows reach the record in canonical key order whatever the manifest order.
    let inputs = parse(&manifest("", module_row("inputs"))).unwrap();
    let keys: Vec<_> = inputs
        .declarations
        .provider_inputs
        .iter()
        .map(|i| i.key.as_str())
        .collect();
    assert_eq!(keys, ["places", "seed"]);
}

#[test]
fn header_rows_name_only_this_packages_modules() {
    for (extra, field) in [
        (
            r#", provider_inputs: Some([("seed", Input(module: "elsewhere", name: "Seed", binding: Named))])"#,
            "provider_inputs.seed.module",
        ),
        (
            r#", bounds: Some([Unsigned(module: "main", record: "R", field: "f", min: Literal(0),
                max: Constant(module: "other", name: "TOP"))])"#,
            "bounds.main.R.f.max",
        ),
        (
            r#", provider: Some(Provider(version: 1, phases: ["serve"], resources: []))
                , provider_operations: Some([("open", Operation(module: "places", function: "open",
                params: [], result: "()", origin: "outside", resources: [], phases: ["serve"],
                abi_revision: 1))])"#,
            "provider_operations.open.origin",
        ),
    ] {
        let error = refusal(&manifest("", extra));
        assert!(error.contains(&format!("{field}:")), "{error}");
    }
    // One nominal type is one provider input.
    let error = refusal(&manifest(
        "",
        r#", provider_inputs: Some([
            ("a", Input(module: "places", name: "Seed", binding: Named)),
            ("b", Input(module: "places", name: "Seed", binding: Singleton))])"#,
    ));
    assert!(error.contains("provider input type"), "{error}");
    // An operation cites only names its provider declares.
    let error = refusal(&manifest(
        "",
        r#", provider: Some(Provider(version: 1, phases: ["serve", "replay"], resources: ["reply"]))
            , provider_operations: Some([("open", Operation(module: "places", function: "open",
            params: [], result: "()", origin: "places", resources: ["reply"], phases: ["serv"],
            abi_revision: 1))])"#,
    ));
    assert!(error.contains(r#"names phase "serv""#), "{error}");
}

#[test]
fn a_driver_serves_its_providers_protocol_version_and_phases() {
    let protocol = DriverProtocol {
        provider: "runner".into(),
        version: 1,
        references: Default::default(),
    };
    let provider = ProviderProtocolDecl {
        version: 1,
        phases: vec!["install".into(), "replay".into(), "serve".into()],
        resources: vec![],
    };
    let served = |host: &[&str], provider: Option<&ProviderProtocolDecl>| {
        check_driver_served(&protocol, host.iter().copied(), provider)
    };
    assert_eq!(
        served(&["serve", "install", "replay"], Some(&provider)),
        Ok(())
    );
    let error = served(&["serve", "preview"], Some(&provider)).unwrap_err();
    assert!(error.starts_with("program.exports.preview:"), "{error}");
    let newer = ProviderProtocolDecl {
        version: 2,
        ..provider.clone()
    };
    let error = served(&["serve"], Some(&newer)).unwrap_err();
    assert!(error.starts_with("program.protocol.version:"), "{error}");
    let error = served(&["serve"], None).unwrap_err();
    assert!(error.contains("declares no provider protocol"), "{error}");
}

#[test]
fn open_is_one_client_of_a_driver_program_and_nothing_else() {
    for (text, expected) in [
        (
            manifest(r#"("client", Open), ("other", Open)"#, DRIVER_PROGRAM),
            "exactly one Open dependency",
        ),
        (
            manifest(DRIVER, ""),
            "dependencies.client: an Open dependency requires a driver program",
        ),
        (
            manifest(
                DRIVER,
                r#", program: Some(Program(grants: Some([]), exports: Some([
                    ("process", Export(role: Publish, function: "process"))])))"#,
            ),
            "program.grants: a driver declares no grants",
        ),
        (
            manifest(
                DRIVER,
                r#", program: Some(Program(driver: Some(Path(package: "local/other", major: 1,
                    path: "../other", authority: []))))"#,
            ),
            "an open package cannot select a driver",
        ),
        (
            manifest(
                "",
                r#", tests: Some(Tests(sources: [], grants: [], runs: [],
                dependencies: Some([("client", Open)])))"#,
            ),
            "tests.dependencies.client: Open is a driver's client",
        ),
    ] {
        let error = refusal(&text);
        assert!(error.contains(expected), "{error}");
    }
    let workspace = r#"pkg_v1.Workspace(members: [], dependencies: Some([("client", Open)]))"#;
    let error = Manifest::parse(workspace.as_bytes(), Path::new("hirsel.hcfg"))
        .err()
        .unwrap();
    assert!(
        error.contains("workspace.dependencies.client: Open is a driver's client"),
        "{error}"
    );
}

#[test]
fn a_toolchain_driver_selection_carries_a_published_ceiling() {
    let (toolchain, major) = toolchain_package();
    let select = |binding: &str| {
        manifest(
            "",
            &format!(", program: Some(Program(grants: Some([]), driver: Some({binding})))"),
        )
    };
    let package = parse(&select(&format!(
        r#"Toolchain(package: "{toolchain}", major: {major}, authority: [Net, Clock])"#
    )))
    .unwrap();
    let selection = package.driver.unwrap();
    assert!(
        matches!(&selection.target, DriverTarget::Toolchain(id) if id.name == toolchain && id.major == major)
    );
    assert_eq!(selection.ceiling, capability_mask("Clock,Net").unwrap());
    // The published rule reads the same ceiling.
    let published = parse(&select(&format!(
        r#"Published(package: "example.test/team/proc", major: 1, root: "sha256:{}", locator: Store, authority: [Clock, Net])"#,
        "cd".repeat(32)
    )))
    .unwrap();
    assert_eq!(published.driver.unwrap().ceiling, selection.ceiling);
    // An ordinary toolchain dependency still takes no authority.
    let error = refusal(&manifest(
        &format!(
            r#"("{toolchain}", Toolchain(package: "{toolchain}", major: {major}, authority: [Net]))"#
        ),
        "",
    ));
    assert!(
        error.contains("a toolchain binding takes no authority"),
        "{error}"
    );
    for (binding, expected) in [
        (
            format!(
                r#"Toolchain(package: "{toolchain}", major: {}, authority: [])"#,
                major + 1
            ),
            format!(
                "the toolchain has {toolchain}@{major}, not {toolchain}@{}",
                major + 1
            ),
        ),
        (
            r#"Toolchain(package: "nosuchpkg", major: 1, authority: [])"#.into(),
            r#""nosuchpkg" is not a toolchain package"#.into(),
        ),
        (
            format!(r#"Toolchain(package: "{toolchain}", major: {major}, authority: [Net, Net])"#),
            "program.driver.authority: names Net twice".into(),
        ),
        ("Inherit".into(), "Inherit has no alias to expand".into()),
        ("Open".into(), "Open designates a driver's client".into()),
    ] {
        let error = refusal(&select(&binding));
        assert!(error.contains(&expected), "{binding}: {error}");
    }
}

/// A driver program with a Host export `serve`, a Public export `process` and
/// the given `entry`.
fn driver_entry(entry: &str) -> String {
    format!(
        r#", program: Some(Program({entry}exports: Some([
            ("serve", Export(role: Host, function: "serve")),
            ("process", Export(role: Public, function: "process"))])))"#
    )
}

#[test]
fn a_driver_reads_one_entry_choice_against_its_exports() {
    for (entry, expected) in [
        ("", DriverEntry::Process),
        ("entry: Some(Process), ", DriverEntry::Process),
        (
            r#"entry: Some(Hosted(key: "serve", produce: Some("client.setup.configure"))), "#,
            DriverEntry::Hosted {
                key: "serve".into(),
                produce: Some(vec!["setup".into(), "configure".into()]),
            },
        ),
        (
            r#"entry: Some(Hosted(key: "serve", produce: None)), "#,
            DriverEntry::Hosted {
                key: "serve".into(),
                produce: None,
            },
        ),
        ("entry: Some(ExportsOnly), ", DriverEntry::ExportsOnly),
    ] {
        let package = parse(&manifest(DRIVER, &driver_entry(entry))).unwrap();
        assert_eq!(package.driver_entry, Some(expected), "{entry}");
        assert_eq!(package.encoding, PackageEncoding::V8, "{entry}");
        assert!(package.admit_encoding(7).is_err(), "{entry}");
        let calls: Vec<_> = package
            .callables
            .iter()
            .map(|(key, c)| (key.as_str(), c.call, c.path.to_string()))
            .collect();
        assert_eq!(
            calls,
            [
                ("process", Call::Public, "local/demo@1/main/process".into()),
                ("serve", Call::Host, "local/demo@1/main/serve".into()),
            ],
            "{entry}"
        );
        // Public and Host exports are not Place exports.
        assert!(package.exports.is_empty(), "{entry}");
    }
    // An application names its own Public callables and stays v7.
    let app = parse(&manifest(
        "",
        r#", program: Some(Program(grants: Some([]), exports: Some([
            ("process", Export(role: Public, function: "process"))])))"#,
    ))
    .unwrap();
    assert_eq!(app.driver_entry, None);
    assert_eq!(app.callables["process"].call, Call::Public);
    assert_eq!(app.encoding, PackageEncoding::V7);
}

#[test]
fn an_entry_or_export_the_driver_inventory_would_refuse_is_refused_in_the_manifest() {
    let only_public = r#", program: Some(Program(entry: Some(ExportsOnly), exports: Some([
        ("process", Export(role: Public, function: "process"))])))"#;
    for (dependencies, extra, expected) in [
        (
            "",
            r#", program: Some(Program(grants: Some([]), entry: Some(Process)))"#.to_owned(),
            "program.entry: only a driver",
        ),
        (
            "",
            r#", program: Some(Program(grants: Some([]), exports: Some([
                ("serve", Export(role: Host, function: "serve"))])))"#
                .to_owned(),
            "program.exports.serve.role: a Host export belongs to a driver",
        ),
        (
            DRIVER,
            driver_entry(r#"entry: Some(Hosted(key: "process", produce: None)), "#),
            r#"Hosted("process") does not name a Host export"#,
        ),
        (
            DRIVER,
            driver_entry(r#"entry: Some(Hosted(key: "missing", produce: None)), "#),
            r#"Hosted("missing") does not name a Host export"#,
        ),
        (
            DRIVER,
            driver_entry(
                r#"entry: Some(Hosted(key: "serve", produce: Some("other.configure"))), "#,
            ),
            "produce \"other.configure\" is not a function of the client",
        ),
        (
            DRIVER,
            driver_entry(r#"entry: Some(Hosted(key: "serve", produce: Some("client"))), "#),
            "produce \"client\" is not a function of the client",
        ),
        (
            DRIVER,
            only_public.to_owned(),
            "an ExportsOnly driver declares at least one Host export",
        ),
        (
            DRIVER,
            driver_entry(r#"module: Some("main"), entry: Some(ExportsOnly), "#),
            "program.module: a driver without a process entry",
        ),
        (
            DRIVER,
            driver_entry(
                r#"function: Some("run"), entry: Some(Hosted(key: "serve", produce: None)), "#,
            ),
            "program.function: a driver without a process entry",
        ),
    ] {
        let error = refusal(&manifest(dependencies, &extra));
        assert!(error.contains(expected), "{extra}: {error}");
    }
}

/// A driver whose closed `std` dependency is the provider of the protocol `protocol`.
fn driver_protocol(protocol: &str) -> (String, String) {
    (
        format!(r#"{DRIVER}, ("std", Toolchain(package: "std", major: 1, authority: []))"#),
        format!(
            r#", program: Some(Program(entry: Some(Hosted(key: "serve", produce: None)),
                protocol: Some({protocol}),
                exports: Some([("serve", Export(role: Host, function: "serve"))])))"#
        ),
    )
}

#[test]
fn a_driver_reads_its_protocol_provider_version_and_references() {
    let (dependencies, extra) = driver_protocol(
        r#"Protocol(provider: "std", version: 2, references: [
            ("registration", "client.register"), ("schema", "client.setup.schema")])"#,
    );
    let package = parse(&manifest(&dependencies, &extra)).unwrap();
    assert_eq!(
        package.driver_protocol,
        Some(DriverProtocol {
            provider: "std".into(),
            version: 2,
            references: [
                ("registration".into(), vec!["register".into()]),
                ("schema".into(), vec!["setup".into(), "schema".into()]),
            ]
            .into(),
        })
    );
    assert_eq!(
        package.content_extension().driver.unwrap().protocol,
        package.driver_protocol
    );
    // A driver without a protocol serves none.
    let package = parse(&manifest(DRIVER, &driver_entry(""))).unwrap();
    assert_eq!(package.driver_protocol, None);
}

#[test]
fn a_protocol_the_driver_inventory_would_refuse_is_refused_in_the_manifest() {
    for (protocol, expected) in [
        (
            r#"Protocol(provider: "client", version: 1, references: [])"#,
            r#"program.protocol.provider: "client" is not a closed dependency alias"#,
        ),
        (
            r#"Protocol(provider: "runner", version: 1, references: [])"#,
            r#"program.protocol.provider: "runner" is not a closed dependency alias"#,
        ),
        (
            r#"Protocol(provider: "std", version: 0, references: [])"#,
            "program.protocol.version: a protocol version is at least 1",
        ),
        (
            r#"Protocol(provider: "std", version: 1, references: [("schema", "other.schema")])"#,
            r#"program.protocol.references.schema: "other.schema" is not a function of the client"#,
        ),
        (
            r#"Protocol(provider: "std", version: 1, references: [("schema", "client")])"#,
            r#"program.protocol.references.schema: "client" is not a function of the client"#,
        ),
    ] {
        let (dependencies, extra) = driver_protocol(protocol);
        let error = refusal(&manifest(&dependencies, &extra));
        assert!(error.contains(expected), "{protocol}: {error}");
    }
    // Only a driver serves a host protocol.
    let error = refusal(&manifest(
        r#"("std", Toolchain(package: "std", major: 1, authority: []))"#,
        r#", program: Some(Program(grants: Some([]),
            protocol: Some(Protocol(provider: "std", version: 1, references: []))))"#,
    ));
    assert!(error.contains("program.protocol: only a driver"), "{error}");
}
