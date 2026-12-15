use super::*;

#[test]
fn comptime_policy_matches_workspace_and_packed_inputs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.hirsel"), "pub fn f() {}\n").unwrap();
    let capture = |field: &str| {
        let text = format!(
            r#"pkg_v1.Package(name: "fixture.test/demo", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("a.hirsel", "a")], dependencies: []{field})"#
        );
        std::fs::write(dir.path().join(MANIFEST), text).unwrap();
        let workspace = crate::package_workspace::Workspace::discover(dir.path())
            .unwrap()
            .unwrap();
        let member = workspace.members.values().next().unwrap();
        let (root, bytes) = member.content.inventory().unwrap().encode().unwrap();
        let packed = Content::decode_as(&bytes.into(), false).unwrap();
        let input = PackageDir::manifest_from_content(
            &packed,
            None,
            Some(root),
            content_bindings(&packed),
            None,
        );
        assert_eq!(input.comptime, member.package.comptime);
        (root, input.comptime)
    };
    let default = capture("");
    assert_eq!(
        default,
        capture(
            ", comptime: Some(Comptime(steps: 16777216, bytes: 67108864, activations: 4096, package_steps: 33554432))"
        )
    );
    let mut roots = std::collections::BTreeSet::from([default.0]);
    for field in [
        "steps: 0",
        "bytes: 18446744073709551615",
        "activations: 4294967295",
        "package_steps: 1",
    ] {
        let (root, policy) = capture(&format!(", comptime: Some(Comptime({field}))"));
        assert!(roots.insert(root));
        assert_ne!(policy, default.1);
    }
}

#[test]
fn test_runs_resolve_relative_secret_file_grants_against_manifest_dir() {
    let manifest = PathBuf::from("/tmp/certs-pkg/hirsel.hcfg");
    let secret = |parameter: &str, source: cfg::Binding| cfg::Grant::Secret {
        parameter: parameter.to_owned(),
        source,
        policy: "wrap".to_owned(),
    };
    let config = cfg::Tests {
        dependencies: None,
        sources: Vec::new(),
        root_limit: None,
        grants: vec![
            secret("rel_pkg", cfg::Binding::File("fixtures/pkg.key".to_owned())),
            secret(
                "abs_pkg",
                cfg::Binding::File("/etc/certs/abs.key".to_owned()),
            ),
        ],
        runs: vec![(
            "local/pkg@1/laws/override_secret".to_owned(),
            cfg::TestRun {
                root_limit: None,
                place_seed: None,
                open_places: None,
                sealed_creds: None,
                grant_change: Some(cfg::GrantChange::ReplaceAll(vec![
                    secret("rel_run", cfg::Binding::File("fixtures/run.key".to_owned())),
                    secret("env_run", cfg::Binding::Environment("RUN_KEY".to_owned())),
                ])),
            },
        )],
        refusals: None,
    };

    let parsed = TestRuns::from_config(&config, &manifest).expect("test runs decode");
    assert_eq!(
        parsed.package.grants.secrets[0].source().text(),
        "file:/tmp/certs-pkg/fixtures/pkg.key"
    );
    assert_eq!(
        parsed.package.grants.secrets[1].source().text(),
        "file:/etc/certs/abs.key"
    );
    let run = &parsed.named[&DefPath::from_full("local/pkg@1/laws/override_secret").unwrap()];
    assert_eq!(
        run.grants.secrets[0].source().text(),
        "file:/tmp/certs-pkg/fixtures/run.key"
    );
    assert_eq!(run.grants.secrets[1].source().text(), "env:RUN_KEY");
}

#[test]
fn test_runs_open_places_parses_and_refuses_bad_entries() {
    let manifest = PathBuf::from("/tmp/open-places-pkg/hirsel.hcfg");
    let make = |open_places: Option<Vec<String>>| cfg::Tests {
        dependencies: None,
        sources: Vec::new(),
        root_limit: None,
        grants: Vec::new(),
        runs: vec![(
            "local/pkg@1/laws/open_class".to_owned(),
            cfg::TestRun {
                root_limit: None,
                place_seed: None,
                open_places,
                sealed_creds: None,
                grant_change: None,
            },
        )],
        refusals: None,
    };
    let test = DefPath::from_full("local/pkg@1/laws/open_class").unwrap();
    let parsed = TestRuns::from_config(
        &make(Some(vec!["apps".to_owned(), "workers".to_owned()])),
        &manifest,
    )
    .expect("valid open_places");
    assert_eq!(parsed.open_places(&test), &["apps", "workers"]);
    assert!(
        TestRuns::from_config(&make(Some(vec!["".to_owned()])), &manifest).is_err(),
        "empty parameter name must be refused"
    );
    assert!(
        TestRuns::from_config(
            &make(Some(vec!["apps".to_owned(), "apps".to_owned()])),
            &manifest,
        )
        .is_err(),
        "duplicate parameter name must be refused"
    );
}

#[test]
fn test_runs_sealed_creds_parses_and_refuses_bad_entries() {
    let manifest = PathBuf::from("/tmp/sealed-creds-pkg/hirsel.hcfg");
    let make = |grants: Vec<cfg::Grant>, sealed_creds: Option<Vec<(String, String)>>| cfg::Tests {
        dependencies: None,
        sources: Vec::new(),
        root_limit: None,
        grants,
        runs: vec![(
            "local/pkg@1/laws/with_cred".to_owned(),
            cfg::TestRun {
                root_limit: None,
                place_seed: None,
                open_places: None,
                sealed_creds,
                grant_change: None,
            },
        )],
        refusals: None,
    };
    let sealed_grant = cfg::Grant::Cred {
        parameter: "credential".to_owned(),
        source: "sealed:law".to_owned(),
        policy: "kdf".to_owned(),
    };
    let imds_grant = cfg::Grant::Cred {
        parameter: "credential".to_owned(),
        source: "imds:127.0.0.1:8123".to_owned(),
        policy: "kdf".to_owned(),
    };
    let test = DefPath::from_full("local/pkg@1/laws/with_cred").unwrap();
    let parsed = TestRuns::from_config(
        &make(
            vec![sealed_grant.clone()],
            Some(vec![(
                "credential".to_owned(),
                "fixtures/cred.json".to_owned(),
            )]),
        ),
        &manifest,
    )
    .expect("valid sealed_creds");
    assert_eq!(
        parsed
            .sealed_creds(&test)
            .and_then(|m| m.get("credential"))
            .map(PathBuf::as_path),
        Some(Path::new("/tmp/sealed-creds-pkg/fixtures/cred.json"))
    );
    assert!(
        TestRuns::from_config(
            &make(
                vec![imds_grant],
                Some(vec![(
                    "credential".to_owned(),
                    "fixtures/cred.json".to_owned(),
                )]),
            ),
            &manifest,
        )
        .is_err(),
        "non-sealed Cred grant must be refused"
    );
    assert!(
        TestRuns::from_config(
            &make(
                Vec::new(),
                Some(vec![(
                    "credential".to_owned(),
                    "fixtures/cred.json".to_owned(),
                )]),
            ),
            &manifest,
        )
        .is_err(),
        "missing Cred grant must be refused"
    );
    assert!(
        TestRuns::from_config(
            &make(
                vec![sealed_grant],
                Some(vec![("credential".to_owned(), String::new())]),
            ),
            &manifest,
        )
        .is_err(),
        "empty fixture path must be refused"
    );
}

#[test]
fn suite_grant_deltas_expand_loopback_after_applying_typed_changes() {
    let loopback = cfg::Grant::Net(cfg::NetRule::Loopback);
    let suite = cfg::Grant::Dir("fixtures".into());
    let run = |change| cfg::TestRun {
        root_limit: None,
        place_seed: None,
        open_places: None,
        sealed_creds: None,
        grant_change: Some(change),
    };
    let add = "local/pkg@1/laws/add";
    let remove = "local/pkg@1/laws/remove";
    let config = cfg::Tests {
        dependencies: None,
        sources: vec![],
        root_limit: None,
        grants: vec![suite.clone(), loopback.clone()],
        runs: vec![
            (
                add.into(),
                run(cfg::GrantChange::Add(vec![
                    suite,
                    loopback.clone(),
                    cfg::Grant::Dir("extra".into()),
                ])),
            ),
            (remove.into(), run(cfg::GrantChange::Remove(vec![loopback]))),
        ],
        refusals: None,
    };
    let runs = TestRuns::from_config(&config, Path::new("/tmp/pkg/hirsel.hcfg")).unwrap();
    let added = &runs.named[&DefPath::from_full(add).unwrap()].grants;
    let removed = &runs.named[&DefPath::from_full(remove).unwrap()].grants;
    let expected = hirsel_core_net::NetGrant::parse([
        "Listen 127.0.0.0/8 0-65535",
        "Connect 127.0.0.0/8 0-65535",
    ])
    .unwrap();
    assert_eq!(added.net_rules, expected.rules);
    assert_eq!(added.directories, ["fixtures", "extra"]);
    assert!(removed.net_rules.is_empty());
    assert_eq!(removed.directories, ["fixtures"]);
    assert_eq!(runs.package.grants.net_rules, expected.rules);
}

#[test]
fn run_reads_manifest_exec_policy_from_the_package_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("profiles.hcfg"),
        format!(
            r#"exec_v1.Policy(install: None, profiles: [("index", Profile(image: "/usr/bin/indexer", sha256: "{}", argv0: "indexer", args: [[]], env: [], dirs: [("work", "/tmp")]))])"#,
            "0".repeat(64)
        ),
    )
    .unwrap();
    // The invocation's working directory is elsewhere; only the package holds the policy.
    assert!(!Path::new("profiles.hcfg").exists());
    let bound = |command: &str, invocation: &[&str]| {
        let mut app = PackageDir::convention(dir.path()).unwrap();
        app.manifest = Some(dir.path().to_owned());
        app.program = Some(
            ProgramGrants::new(vec![cfg::Grant::Exec {
                policy: "profiles.hcfg".into(),
                profiles: vec!["index".into()],
            }])
            .unwrap(),
        );
        let mut grants = Grants::default();
        for grant in invocation {
            grants.grant(grant).unwrap();
        }
        app.program_grants(command, &mut grants).unwrap();
        grants.exec
    };
    let run = bound("run", &[]);
    assert_eq!(
        run[0].base,
        crate::exec_binding::PolicyBase::Workdir(dir.path().to_owned())
    );
    assert!(run[0].digest().is_ok(), "{:?}", run[0].digest());
    // A built image keeps the launch-relative base, and an invocation binding stays the
    // invoker's own.
    assert_eq!(
        bound("build", &[])[0].base,
        crate::exec_binding::PolicyBase::Cwd
    );
    let replaced = bound("run", &["Exec=other.hcfg index"]);
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0].base, crate::exec_binding::PolicyBase::Cwd);
    assert_eq!(replaced[0].request.file, "other.hcfg");
}

fn library_content(name: &str, source: &str) -> Content {
    Content {
        assets: Default::default(),
        comptime: Default::default(),
        id: Id {
            name: name.to_owned(),
            major: 1,
        },
        version: crate::package_manifest::name::Version {
            major: 1,
            minor: 0,
            patch: 0,
            pre: String::new(),
        },
        min_hirsel: hirsel_core_ids::hirsel_version::Core::minimum_base(),
        bindings: BTreeMap::new(),
        files: BTreeMap::from([(
            "lib.hirsel".to_owned(),
            Source {
                module: vec!["lib".to_owned()],
                bytes: source.as_bytes().to_vec().into(),
            },
        )]),
        foreign: BTreeMap::new(),
        extension: Default::default(),
    }
}

fn written_archive(dir: &Path, file: &str, content: Content) -> PackageArchive {
    use crate::package_content::Library;
    let (root, encoded) = content.inventory().unwrap().encode().unwrap();
    let entries = BTreeMap::from([(
        root,
        Library {
            content,
            encoded: encoded.into(),
        },
    )]);
    let path = dir.join(file);
    std::fs::write(&path, PackageArchive::encode(root, &entries, None).unwrap()).unwrap();
    PackageArchive::open(&path, false).unwrap()
}

#[test]
fn local_library_archives_register_as_ordinary_inputs_and_refuse_conflicting_supply() {
    let dir = tempfile::tempdir().unwrap();
    let source = "pub fn answer() -> u64 { 42 }\n";
    let archive = written_archive(
        dir.path(),
        "lib.hpkg",
        library_content("fixture.test/lib", source),
    );
    let inputs = PackageDir::library_archive(&archive, || Ok(None)).unwrap();
    let [head] = inputs.as_slice() else {
        panic!("one library input")
    };
    assert_eq!(head.package, PackageId::v1("fixture.test/lib"));
    assert!(!head.toolchain);
    assert_eq!(
        head.namespace.as_ref().unwrap().root,
        Some(hirsel_core_ids::ContentHash(archive.head.0))
    );
    let file = &head.sources[0];
    assert_eq!(file.file, Path::new("fixture.test/lib@1/lib.hirsel"));
    assert_eq!(file.package_path.as_deref(), Some("lib.hirsel"));
    assert_eq!(
        &file.captured.as_ref().unwrap().bytes[..],
        source.as_bytes()
    );

    let mut packages = Vec::new();
    PackageDir::merge_library_inputs(&mut packages, inputs.clone()).unwrap();
    PackageDir::merge_library_inputs(&mut packages, inputs.clone()).unwrap();
    assert_eq!(packages.len(), 1);

    let edited = written_archive(
        dir.path(),
        "edited.hpkg",
        library_content("fixture.test/lib", "pub fn answer() -> u64 { 43 }\n"),
    );
    let edited = PackageDir::library_archive(&edited, || Ok(None)).unwrap();
    let error = PackageDir::merge_library_inputs(&mut packages.clone(), edited).unwrap_err();
    assert!(error.to_string().contains("is bound to both"), "{error}");

    let mut altered = inputs.clone();
    let captured = altered[0].sources[0].captured.as_mut().unwrap();
    captured.bytes = "pub fn answer() -> u64 { 44 }\n".as_bytes().to_vec().into();
    let error = PackageDir::merge_library_inputs(&mut packages.clone(), altered).unwrap_err();
    assert!(
        error.to_string().contains("two different contents"),
        "{error}"
    );

    let mut supplied = inputs[0].clone();
    supplied.toolchain = true;
    supplied.namespace.as_mut().unwrap().root = None;
    let mut packages = vec![supplied];
    let error = PackageDir::merge_library_inputs(&mut packages, inputs).unwrap_err();
    assert!(
        error.to_string().contains("supplied both by the toolchain"),
        "{error}"
    );
    assert!(packages[0].toolchain && packages.len() == 1);

    for name in ["runner", "telemetry"] {
        let content = library_content(name, "pub fn ready() -> bool { true }\n");
        let (root, encoded) = content.inventory().unwrap().encode().unwrap();
        let library = crate::package_content::Library {
            content,
            encoded: encoded.into(),
        };
        let path = dir.path().join(format!("{name}.hpkg"));
        let bytes = PackageArchive::encode(root, &BTreeMap::from([(root, library)]), None);
        std::fs::write(&path, bytes.unwrap()).unwrap();
        let error = PackageArchive::open(&path, false).err().unwrap();
        assert!(
            error
                .to_string()
                .contains(&format!("bad package name \"{name}\"")),
            "{error}"
        );
    }
}

/// A driver selection is a dependency authority row on the selected driver
/// in the selecting application's own check, so the reach check holds the
/// driver's code to the selection's ceiling exactly as it holds a bound
/// package to its row. Bug: the row is missing or wrong, or it leaks into a
/// check that does not bind this client (the driver's own, or a sibling
/// client's), where the driver's reach is another client's.
#[test]
fn a_driver_selection_is_an_authority_row_on_the_driver() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(MANIFEST, r#"pkg_v1.Workspace(members: ["app", "proc"])"#);
    write("app/main.hirsel", "pub fn configure() {}\n");
    write("proc/main.hirsel", "pub fn serve() {}\n");
    write(
        &format!("proc/{MANIFEST}"),
        r#"pkg_v1.Package(name: "local/proc", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1,
            sources: [("main.hirsel", "main")], dependencies: [("client", Open)],
            program: Some(Program(entry: Some(Hosted(key: "serve", produce: Some("client.configure"))),
                exports: Some([("serve", Export(role: Host, function: "serve"))]))))"#,
    );
    let proc = Id {
        name: "local/proc".into(),
        major: 1,
    };
    let app = Id {
        name: "local/app".into(),
        major: 1,
    };
    for (authority, mask) in [
        ("", 0),
        (
            "Net, Clock",
            crate::package_manifest::capability_mask("Clock,Net").unwrap(),
        ),
    ] {
        write(
            &format!("app/{MANIFEST}"),
            &format!(
                r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1,
                    sources: [("main.hirsel", "main")], dependencies: [],
                    program: Some(Program(grants: Some([]), driver: Some(Path(package: "local/proc",
                        major: 1, path: "../proc", authority: [{authority}])))))"#
            ),
        );
        let workspace = crate::package_workspace::Workspace::discover(&dir.path().join("app"))
            .unwrap()
            .unwrap();
        let resolved = ResolvedDirectory {
            workspace: &workspace,
            libraries: &BTreeMap::new(),
            toolchain: &std::collections::BTreeSet::new(),
            published: &BTreeMap::new(),
        };
        let client = resolved.package_dir(&app, false, || Ok(None)).unwrap();
        let driver = (client.dependencies.iter())
            .find(|package| package.package == proc.compiler_id())
            .expect("the selected driver joins its client's closure");
        let rows = &driver.namespace.as_ref().unwrap().authority;
        assert_eq!(rows.len(), 1, "{authority}");
        let (consumer, row, ceiling) = &rows[0];
        assert_eq!(*consumer, app.compiler_id(), "{authority}");
        assert!(row.ends_with(": program.driver"), "{row}");
        assert_eq!(*ceiling, mask, "{authority}");
        // The application itself, and the driver opened without a client,
        // carry no row for the selection.
        let own = |dir: &PackageDir| dir.package.namespace.as_ref().unwrap().authority.is_empty();
        assert!(own(&client), "{authority}");
        let alone = resolved.package_dir(&proc, false, || Ok(None)).unwrap();
        assert!(own(&alone), "{authority}");
    }
}

/// Encoding 8 carries a driver's Open alias, entry and exports and a
/// provider's header declarations through packing, and a package with neither,
/// including the application that selects a driver and names its own Public
/// export, stays on encoding 7. Bug: packing drops the alias, the entry, the
/// exports or the bounds (an installed driver binds no client, its producer and
/// Host exports go unchecked, a published provider's bounds go unchecked),
/// writes the Open alias as a closed binding, moves a plain client onto
/// encoding 8 (its root changes and older toolchains refuse it), or reads a
/// driver whose entry names no Host export.
#[test]
fn packed_content_keeps_the_open_alias_and_header_declarations() {
    use crate::package_content::{CONTENT_VERSION, EXTENDED_CONTENT_VERSION};
    use crate::package_manifest::{DriverEntry, DriverProtocol};
    use hirsel_core_layout::driver_abi::inventory::Call;
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join(MANIFEST),
        r#"pkg_v1.Workspace(members: ["limits", "drv", "app"])"#,
    )
    .unwrap();
    let package = |name: &str, source: &str, fields: &str| {
        let dir = root.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join(MANIFEST),
            format!(
                r#"pkg_v1.Package(name: "fixture.test/{name}", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], {fields})"#
            ),
        )
        .unwrap();
        fs::write(dir.join("main.hirsel"), source).unwrap();
    };
    package(
        "limits",
        "pub const MAX: u64 = 1024\npub type Budget { n: u64 }\n",
        r#"dependencies: [], bounds: Some([Unsigned(module: "main", record: "Budget", field: "n", min: Literal(1), max: Constant(module: "main", name: "MAX"))])"#,
    );
    package(
        "drv",
        "pub fn main() {}\n",
        r#"dependencies: [("limits", Path(package: "fixture.test/limits", major: 1, path: "../limits", authority: [])), ("client", Open)], program: Some(Program(entry: Some(Hosted(key: "serve", produce: Some("client.setup.configure"))), protocol: Some(Protocol(provider: "limits", version: 2, references: [("registration", "client.setup.register"), ("schema", "client.schema")])), exports: Some([("serve", Export(role: Host, function: "serve")), ("process", Export(role: Public, function: "process"))])))"#,
    );
    package(
        "app",
        "pub fn main() {}\n",
        r#"dependencies: [], program: Some(Program(grants: Some([]), exports: Some([("process", Export(role: Public, function: "process"))]), driver: Some(Path(package: "fixture.test/drv", major: 1, path: "../drv", authority: []))))"#,
    );
    let workspace = crate::package_workspace::Workspace::discover(&root.join("app"))
        .unwrap()
        .unwrap();
    let packed = |name: &str| {
        let id = Id {
            name: format!("fixture.test/{name}"),
            major: 1,
        };
        let content = &workspace.members[&id].content;
        let (root, bytes) = content.inventory().unwrap().encode().unwrap();
        let encoding = bytes[0];
        let decoded = Content::decode_as(&bytes.into(), false).unwrap();
        // The decoded content is the canonical content it was packed from.
        assert_eq!(decoded.inventory().unwrap().encode().unwrap().0, root);
        (content.clone(), decoded, encoding)
    };

    let (drv_source, drv, encoding) = packed("drv");
    assert_eq!(u64::from(encoding), EXTENDED_CONTENT_VERSION);
    assert_eq!(drv.extension.open_alias(), Some("client"));
    assert!(!drv.bindings.contains_key("client"));
    assert!(drv.bindings.keys().eq(drv_source.bindings.keys()));
    let driver = drv.extension.driver.as_ref().unwrap();
    assert_eq!(
        driver.entry,
        DriverEntry::Hosted {
            key: "serve".into(),
            produce: Some(vec!["setup".into(), "configure".into()]),
        }
    );
    let calls: Vec<_> = (driver.callables.iter())
        .map(|(key, c)| (key.as_str(), c.call, c.path.to_string()))
        .collect();
    assert_eq!(
        calls,
        [
            (
                "process",
                Call::Public,
                "fixture.test/drv@1/main/process".into()
            ),
            ("serve", Call::Host, "fixture.test/drv@1/main/serve".into()),
        ]
    );
    assert_eq!(
        driver.protocol,
        Some(DriverProtocol {
            provider: "limits".into(),
            version: 2,
            references: [
                (
                    "registration".into(),
                    vec!["setup".into(), "register".into()]
                ),
                ("schema".into(), vec!["schema".into()]),
            ]
            .into(),
        })
    );
    // Every protocol field is in the verified root.
    let root_of = |content: &Content| content.inventory().unwrap().encode().unwrap().0;
    let base = root_of(&drv_source);
    let edits: [fn(&mut DriverProtocol); 3] = [
        |p| p.version = 3,
        |p| p.provider = "other".into(),
        |p| *p.references.get_mut("schema").unwrap() = vec!["describe".into()],
    ];
    for edit in edits {
        let mut edited = drv_source.clone();
        edit((edited.extension.driver.as_mut().unwrap().protocol.as_mut()).unwrap());
        assert_ne!(root_of(&edited), base);
    }
    // Content whose protocol has version 0 or names the client as its provider
    // is refused when read.
    for (edit, expected) in [
        (
            (|p| p.version = 0) as fn(&mut DriverProtocol),
            "a protocol version is at least 1",
        ),
        (
            |p| p.provider = "client".into(),
            "is not a closed dependency alias",
        ),
    ] {
        let mut forged = drv_source.clone();
        edit((forged.extension.driver.as_mut().unwrap().protocol.as_mut()).unwrap());
        let (_, bytes) = forged.inventory().unwrap().encode().unwrap();
        let refused = Content::decode_as(&bytes.into(), false).err().unwrap();
        assert!(refused.contains(expected), "{refused}");
    }
    // Content whose entry names a Public export is refused when read.
    let mut forged = drv_source.clone();
    let entry = &mut forged.extension.driver.as_mut().unwrap().entry;
    *entry = DriverEntry::Hosted {
        key: "process".into(),
        produce: None,
    };
    let (_, bytes) = forged.inventory().unwrap().encode().unwrap();
    let refused = Content::decode_as(&bytes.into(), false).err().unwrap();
    assert!(
        refused.contains(r#"Hosted("process") does not name a Host export"#),
        "{refused}"
    );

    let (limits_source, limits, encoding) = packed("limits");
    assert_eq!(u64::from(encoding), EXTENDED_CONTENT_VERSION);
    assert!(!limits.extension.declarations.is_empty());
    assert_eq!(limits.extension, limits_source.extension);

    let (_, app, encoding) = packed("app");
    assert_eq!(u64::from(encoding), CONTENT_VERSION);
    assert!(app.extension.is_empty());
}
