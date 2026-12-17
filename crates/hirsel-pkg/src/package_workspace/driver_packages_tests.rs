//! A driver on a different host, as real packages: tests against the `pkg_v1` /
//! `hirsel-pkg` manifest and Open-target resolver APIs.
//!
//! Strictly zero Runner or Store dependencies, zero parallel schema, and zero
//! mock launch. Scoped package names use dotted DNS scope + underscore final
//! identifiers (`acme.example/widget_provider@1`, etc.) per `package_manifest::name`.

use super::{OpenInput, OpenTarget, Workspace, resolve_open_targets};
use crate::package_content::Id;
use crate::package_dir::MANIFEST;
use crate::package_manifest::{DriverSelection, DriverTarget, Manifest, capability_mask};
use hirsel_core_ids::field_bounds::{BoundEndpoint, FieldBoundDecl};
use hirsel_core_layout::driver_abi::{
    OperationParam, OperationSignature, PackageEncoding, PackageExtensionFacts, ParamMode,
    ProviderAbi, ProviderBinding, ProviderInputDecl, ProviderOperationDecl, ProviderProtocolDecl,
};
use std::collections::BTreeMap;
use std::path::Path;
use tempfile::TempDir;

const FIXTURE_FILES: &[(&str, &str)] = &[
    (
        "hirsel.hcfg",
        include_str!("../../testdata/driver_packages/hirsel.hcfg"),
    ),
    (
        "widget_provider/hirsel.hcfg",
        include_str!("../../testdata/driver_packages/widget_provider/hirsel.hcfg"),
    ),
    (
        "widget_provider/widget_limits.hirsel",
        include_str!("../../testdata/driver_packages/widget_provider/widget_limits.hirsel"),
    ),
    (
        "widget_provider/widget_handles.hirsel",
        include_str!("../../testdata/driver_packages/widget_provider/widget_handles.hirsel"),
    ),
    (
        "widget_provider/widget_ops.hirsel",
        include_str!("../../testdata/driver_packages/widget_provider/widget_ops.hirsel"),
    ),
    (
        "widget_provider/widget_ops/private.hirsel",
        include_str!("../../testdata/driver_packages/widget_provider/widget_ops/private.hirsel"),
    ),
    (
        "widget_driver/hirsel.hcfg",
        include_str!("../../testdata/driver_packages/widget_driver/hirsel.hcfg"),
    ),
    (
        "widget_driver/main.hirsel",
        include_str!("../../testdata/driver_packages/widget_driver/main.hirsel"),
    ),
    (
        "client_alpha/hirsel.hcfg",
        include_str!("../../testdata/driver_packages/client_alpha/hirsel.hcfg"),
    ),
    (
        "client_alpha/main.hirsel",
        include_str!("../../testdata/driver_packages/client_alpha/main.hirsel"),
    ),
    (
        "client_beta/hirsel.hcfg",
        include_str!("../../testdata/driver_packages/client_beta/hirsel.hcfg"),
    ),
    (
        "client_beta/main.hirsel",
        include_str!("../../testdata/driver_packages/client_beta/main.hirsel"),
    ),
    (
        "direct_cli/hirsel.hcfg",
        include_str!("../../testdata/driver_packages/direct_cli/hirsel.hcfg"),
    ),
    (
        "direct_cli/main.hirsel",
        include_str!("../../testdata/driver_packages/direct_cli/main.hirsel"),
    ),
];

fn id(name: &str) -> Id {
    Id {
        name: name.into(),
        major: 1,
    }
}

fn materialize_driver_workspace() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for &(rel, contents) in FIXTURE_FILES {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    dir
}

#[test]
fn packaged_provider_driver_two_clients_and_direct_cli_resolve() {
    let dir = materialize_driver_workspace();
    let workspace = Workspace::discover(&dir.path().join("client_alpha"))
        .unwrap()
        .unwrap();

    let provider_id = id("acme.example/widget_provider");
    let driver_id = id("acme.example/widget_driver");
    let alpha_id = id("acme.example/client_alpha");
    let beta_id = id("acme.example/client_beta");
    let direct_id = id("acme.example/direct_cli");

    assert_eq!(workspace.members.len(), 5);

    // Zero Runner or Store dependencies anywhere in this workspace.
    for member in workspace.members.values() {
        for (alias, dep_id) in &member.aliases {
            assert!(
                !alias.contains("runner") && !alias.contains("store"),
                "unexpected alias {alias} in {}",
                member.package.id
            );
            assert!(
                !dep_id.name.contains("runner") && !dep_id.name.contains("store"),
                "unexpected dep {} in {}",
                dep_id,
                member.package.id
            );
        }
    }

    // 1. Independent provider (`acme.example/widget_provider@1`): V8 header tables.
    let provider = &workspace.members[&provider_id].package;
    assert_eq!(provider.open_alias, None);
    assert_eq!(provider.driver, None);
    assert_eq!(
        provider.extension_facts,
        PackageExtensionFacts {
            open_edge: false,
            driver_program: false,
            bounds: true,
            provider_inputs: true,
            provider_operations: true,
            provider_protocol: true,
            provider_authority_edge: false,
        }
    );
    assert_eq!(provider.encoding, PackageEncoding::V8);
    assert_eq!(provider.admit_encoding(8), Ok(PackageEncoding::V8));
    assert!(provider.admit_encoding(7).is_err());

    assert_eq!(
        provider.declarations.bounds,
        vec![FieldBoundDecl::Unsigned {
            module: "widget_limits".into(),
            record: "BatchBudget".into(),
            field: "max_items".into(),
            min: BoundEndpoint::Literal(1),
            max: BoundEndpoint::Constant {
                module: "widget_limits".into(),
                name: "BATCH_ITEMS_MAX".into(),
            },
        }]
    );
    assert_eq!(
        provider.declarations.provider_inputs,
        vec![
            ProviderInputDecl {
                key: "channel".into(),
                module: "widget_handles".into(),
                name: "Channel".into(),
                binding: ProviderBinding::Named,
                abi: ProviderAbi::HandleV1,
            },
            ProviderInputDecl {
                key: "host_token".into(),
                module: "widget_handles".into(),
                name: "HostToken".into(),
                binding: ProviderBinding::HostOnly,
                abi: ProviderAbi::HandleV1,
            },
            ProviderInputDecl {
                key: "quota".into(),
                module: "widget_handles".into(),
                name: "Quota".into(),
                binding: ProviderBinding::Singleton,
                abi: ProviderAbi::HandleV1,
            },
        ]
    );
    assert_eq!(
        provider.declarations.provider,
        Some(ProviderProtocolDecl {
            version: 1,
            phases: vec!["live".into(), "offline".into()],
            resources: vec!["channel_write".into(), "ready_signal".into()],
        })
    );
    assert_eq!(
        provider.declarations.provider_operations,
        vec![
            ProviderOperationDecl {
                key: "emit".into(),
                module: "widget_ops".into(),
                function: "emit_value".into(),
                signature: OperationSignature {
                    generics: vec!["T".into()],
                    params: vec![
                        OperationParam {
                            name: "channel".into(),
                            ty: "Channel".into(),
                            mode: ParamMode::Plain,
                        },
                        OperationParam {
                            name: "value".into(),
                            ty: "T".into(),
                            mode: ParamMode::Take,
                        },
                    ],
                    result: "Result[(), WidgetFault]".into(),
                },
                authority: vec![0],
                origin: "widget_ops.private".into(),
                resources: vec!["channel_write".into()],
                phases: vec!["live".into()],
                pools: 0x03,
                effects: 0x01,
                abi_revision: 1,
            },
            ProviderOperationDecl {
                key: "inspect_quota".into(),
                module: "widget_ops".into(),
                function: "read_quota".into(),
                signature: OperationSignature {
                    generics: Vec::new(),
                    params: vec![OperationParam {
                        name: "quota".into(),
                        ty: "Quota".into(),
                        mode: ParamMode::Plain,
                    }],
                    result: "u64".into(),
                },
                authority: vec![0],
                origin: "widget_ops.private".into(),
                resources: vec![],
                phases: vec!["live".into(), "offline".into()],
                pools: 0x07,
                effects: 0x00,
                abi_revision: 1,
            },
            ProviderOperationDecl {
                key: "signal_ready".into(),
                module: "widget_ops".into(),
                function: "signal_ready".into(),
                signature: OperationSignature {
                    generics: Vec::new(),
                    params: vec![OperationParam {
                        name: "token".into(),
                        ty: "HostToken".into(),
                        mode: ParamMode::Plain,
                    }],
                    result: "Result[(), WidgetFault]".into(),
                },
                authority: vec![0],
                origin: "widget_ops.private".into(),
                resources: vec!["ready_signal".into()],
                phases: vec!["live".into()],
                pools: 0x03,
                effects: 0x02,
                abi_revision: 1,
            },
        ]
    );

    // 2. Member driver (`acme.example/widget_driver@1`): Open client + closed provider edge, V8.
    let driver_member = &workspace.members[&driver_id];
    let driver = &driver_member.package;
    assert_eq!(driver.open_alias.as_deref(), Some("client"));
    assert_eq!(driver.driver, None);
    assert!(!driver.dependencies.contains_key("client"));
    assert_eq!(
        driver_member.aliases.get("widget_provider"),
        Some(&provider_id)
    );
    assert_eq!(
        driver.extension_facts,
        PackageExtensionFacts {
            open_edge: true,
            driver_program: true,
            bounds: false,
            provider_inputs: false,
            provider_operations: false,
            provider_protocol: false,
            provider_authority_edge: false,
        }
    );
    assert_eq!(driver.encoding, PackageEncoding::V8);
    assert_eq!(driver.admit_encoding(8), Ok(PackageEncoding::V8));
    assert!(driver.admit_encoding(7).is_err());

    // 3. Two distinct hosted clients (`client_alpha`, `client_beta`): V7, distinct ceilings.
    let alpha_ceiling = capability_mask("Clock,Dir").unwrap();
    let beta_ceiling = capability_mask("Clock,Dir,Net,Secret").unwrap();
    assert_ne!(alpha_ceiling, beta_ceiling);

    for (client_id, expected_ceiling) in [(&alpha_id, alpha_ceiling), (&beta_id, beta_ceiling)] {
        let client = &workspace.members[client_id].package;
        assert_eq!(client.open_alias, None);
        assert_eq!(
            client.driver,
            Some(DriverSelection {
                target: DriverTarget::Member(driver_id.clone(), "../widget_driver".into()),
                ceiling: expected_ceiling,
            })
        );
        assert_eq!(client.extension_facts, PackageExtensionFacts::default());
        assert_eq!(client.encoding, PackageEncoding::V7);
        assert_eq!(client.admit_encoding(7), Ok(PackageEncoding::V7));
        assert!(client.admit_encoding(8).is_err());
    }

    // 4. Ordinary direct CLI control (`acme.example/direct_cli@1`): V7, no driver.
    let direct = &workspace.members[&direct_id].package;
    assert_eq!(direct.open_alias, None);
    assert_eq!(direct.driver, None);
    assert_eq!(direct.extension_facts, PackageExtensionFacts::default());
    assert_eq!(direct.encoding, PackageEncoding::V7);
    assert_eq!(direct.admit_encoding(7), Ok(PackageEncoding::V7));
    assert!(direct.admit_encoding(8).is_err());

    // 5. Open target resolution binds alpha and beta independently and omits direct_cli.
    let expected_targets = BTreeMap::from([
        (
            alpha_id.clone(),
            OpenTarget {
                client: alpha_id.clone(),
                driver: driver_id.clone(),
                alias: "client".into(),
                ceiling: alpha_ceiling,
            },
        ),
        (
            beta_id.clone(),
            OpenTarget {
                client: beta_id.clone(),
                driver: driver_id.clone(),
                alias: "client".into(),
                ceiling: beta_ceiling,
            },
        ),
    ]);
    assert_eq!(workspace.open_targets([]).unwrap(), expected_targets);

    // Opening each client brings the driver into its closure with the driver's
    // `client` alias bound to that client, and to no other.
    let libraries = Default::default();
    let none = Default::default();
    let directory = crate::package_dir::ResolvedDirectory {
        workspace: &workspace,
        libraries: &libraries,
        toolchain: &none,
        published: &BTreeMap::new(),
    };
    for client in [&alpha_id, &beta_id] {
        let opened = directory.package_dir(client, false, || Ok(None)).unwrap();
        let driver = opened
            .dependencies
            .iter()
            .find(|dependency| dependency.package == driver_id.compiler_id())
            .expect("the selected driver joins its client's closure");
        let namespace = driver.namespace.as_ref().unwrap();
        assert_eq!(namespace.aliases["client"], client.compiler_id());
    }
    let direct = directory
        .package_dir(&direct_id, false, || Ok(None))
        .unwrap();
    assert!(
        direct
            .dependencies
            .iter()
            .all(|dependency| dependency.package != driver_id.compiler_id())
    );

    // 6. Reversed discovery order (both member iterator reversal and discovering from
    //    every member directory) yields the exact same canonical bindings.
    let reversed_inputs: Vec<_> = workspace
        .members
        .values()
        .rev()
        .map(|member| OpenInput::manifest(&member.package, &member.aliases))
        .collect();
    assert_eq!(
        resolve_open_targets(reversed_inputs, []).unwrap(),
        expected_targets
    );
    for member_dir in [
        "widget_provider",
        "widget_driver",
        "client_alpha",
        "client_beta",
        "direct_cli",
    ] {
        let discovered = Workspace::discover_pack(&dir.path().join(member_dir))
            .unwrap()
            .unwrap();
        assert_eq!(discovered.open_targets([]).unwrap(), expected_targets);
    }

    // 7. Selecting a driver stays outside the client's canonical library content.
    let alpha_root_with_driver = workspace.members[&alpha_id]
        .content
        .inventory()
        .unwrap()
        .encode()
        .unwrap()
        .0;
    let alpha_without_driver = r#"pkg_v1.Package(
    name: "acme.example/client_alpha",
    version: "1.0.0",
    min_hirsel: "0.5.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [
        (
            "widget_provider",
            Path(
                package: "acme.example/widget_provider",
                major: 1,
                path: "../widget_provider",
                authority: [],
            ),
        ),
    ],
    program: Some(Program(grants: Some([Clock, Dir("work"), Dir("cache")]))),
)"#;
    std::fs::write(
        dir.path().join("client_alpha").join(MANIFEST),
        alpha_without_driver,
    )
    .unwrap();
    let plain_ws = Workspace::discover(&dir.path().join("client_alpha"))
        .unwrap()
        .unwrap();
    assert_eq!(plain_ws.members[&alpha_id].package.driver, None);
    let alpha_root_plain = plain_ws.members[&alpha_id]
        .content
        .inventory()
        .unwrap()
        .encode()
        .unwrap()
        .0;
    assert_eq!(alpha_root_plain, alpha_root_with_driver);
}

#[test]
fn negative_packaging_and_resolution_refusals() {
    // 1. Inherit and Open are refused as program.driver selections.
    for (selection, expected) in [
        ("Inherit", "Inherit has no alias to expand"),
        ("Open", "Open designates a driver's client"),
    ] {
        let manifest = format!(
            r#"pkg_v1.Package(
                name: "acme.example/client_alpha",
                version: "1.0.0",
                min_hirsel: "0.5.0",
                charge: ChargeV1,
                sources: [("main.hirsel", "main")],
                dependencies: [],
                program: Some(Program(grants: Some([]), driver: Some({selection}))),
            )"#
        );
        let error = Manifest::parse(manifest.as_bytes(), Path::new(MANIFEST))
            .err()
            .unwrap();
        assert!(error.contains(expected), "{selection}: {error}");
    }

    // 2. Duplicate Open aliases and Open without a driver program are refused.
    for (manifest, expected) in [
        (
            r#"pkg_v1.Package(
                name: "acme.example/widget_driver",
                version: "1.0.0",
                min_hirsel: "0.5.0",
                charge: ChargeV1,
                sources: [("main.hirsel", "main")],
                dependencies: [("client", Open), ("extra_client", Open)],
                program: Some(Program(exports: Some([("describe", Export(role: Publish, function: "describe"))]))),
            )"#,
            "exactly one Open dependency",
        ),
        (
            r#"pkg_v1.Package(
                name: "acme.example/widget_driver",
                version: "1.0.0",
                min_hirsel: "0.5.0",
                charge: ChargeV1,
                sources: [("main.hirsel", "main")],
                dependencies: [("client", Open)],
            )"#,
            "dependencies.client: an Open dependency requires a driver program",
        ),
    ] {
        let error = Manifest::parse(manifest.as_bytes(), Path::new(MANIFEST))
            .err()
            .unwrap();
        assert!(error.contains(expected), "{error}");
    }

    // 3. Duplicate package identity in resolve_open_targets is refused.
    let dir = materialize_driver_workspace();
    let workspace = Workspace::discover(&dir.path().join("client_alpha"))
        .unwrap()
        .unwrap();
    let alpha = &workspace.members[&id("acme.example/client_alpha")];
    let dup_error = resolve_open_targets(
        [
            OpenInput::manifest(&alpha.package, &alpha.aliases),
            OpenInput::manifest(&alpha.package, &alpha.aliases),
        ],
        [],
    )
    .err()
    .unwrap();
    assert!(
        dup_error.contains("two packages of this identity are resolved"),
        "{dup_error}"
    );

    // 4. Ordinary dependency on the driver from direct_cli is refused.
    let dir = materialize_driver_workspace();
    std::fs::write(
        dir.path().join("direct_cli").join(MANIFEST),
        r#"pkg_v1.Package(
            name: "acme.example/direct_cli",
            version: "1.0.0",
            min_hirsel: "0.5.0",
            charge: ChargeV1,
            sources: [("main.hirsel", "main")],
            dependencies: [
                ("driver_lib", Path(package: "acme.example/widget_driver", major: 1, path: "../widget_driver", authority: [])),
            ],
            program: Some(Program(grants: Some([]))),
        )"#,
    )
    .unwrap();
    let ws = Workspace::discover(&dir.path().join("direct_cli"))
        .unwrap()
        .unwrap();
    let error = ws.open_targets([]).err().unwrap();
    assert!(
        error.contains("acme.example/widget_driver@1 is a driver (its client is client); select it with program.driver"),
        "{error}"
    );

    // 5. Driver whose closed edges already bind client_alpha is refused (double binding).
    let dir = materialize_driver_workspace();
    std::fs::write(
        dir.path().join("widget_driver").join(MANIFEST),
        r#"pkg_v1.Package(
            name: "acme.example/widget_driver",
            version: "1.0.0",
            min_hirsel: "0.5.0",
            charge: ChargeV1,
            sources: [("main.hirsel", "main")],
            dependencies: [
                ("widget_provider", Path(package: "acme.example/widget_provider", major: 1, path: "../widget_provider", authority: [])),
                ("alpha_closed", Path(package: "acme.example/client_alpha", major: 1, path: "../client_alpha", authority: [])),
                ("client", Open),
            ],
            program: Some(Program(exports: Some([("describe", Export(role: Publish, function: "describe"))]))),
        )"#,
    )
    .unwrap();
    let ws = Workspace::discover(&dir.path().join("client_alpha"))
        .unwrap()
        .unwrap();
    let error = ws.open_targets([]).err().unwrap();
    assert!(
        error.contains("already binds acme.example/client_alpha@1 as alpha_closed"),
        "{error}"
    );

    // 6. Closed dependency cycle between provider and client is refused by workspace discovery.
    let dir = materialize_driver_workspace();
    std::fs::write(
        dir.path().join("widget_provider").join(MANIFEST),
        r#"pkg_v1.Package(
            name: "acme.example/widget_provider",
            version: "1.0.0",
            min_hirsel: "0.5.0",
            charge: ChargeV1,
            sources: [
                ("widget_limits.hirsel", "widget_limits"),
                ("widget_handles.hirsel", "widget_handles"),
                ("widget_ops.hirsel", "widget_ops"),
                ("widget_ops/private.hirsel", "widget_ops.private"),
            ],
            dependencies: [
                ("alpha_back", Path(package: "acme.example/client_alpha", major: 1, path: "../client_alpha", authority: [])),
            ],
        )"#,
    )
    .unwrap();
    let cycle_error = Workspace::discover(&dir.path().join("client_alpha"))
        .err()
        .unwrap()
        .to_string();
    assert!(cycle_error.contains("cycle"), "{cycle_error}");
}
