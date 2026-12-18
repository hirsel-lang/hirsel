//! A driver on a different host: an independent third-party provider, a driver
//! and two clients, built against the `driver_abi` and `driver_inventory` APIs
//! with no Runner or Store dependency, no parallel schema and no mock launcher.
//! Runtime admission and launch refusals (missing provider evidence, wrong
//! provider origin, swapped clients, unauthorized imports, pool masks) are not
//! exercised here.

use super::tests::provider_roots;
use super::*;
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::field_bounds::{BoundEndpoint, FieldBoundDecl};
use hirsel_core_layout::driver_abi::{
    ExtendedDeclarations, HandleError, HandleTable, OperationParam, OperationSignature,
    ProviderAbi, ProviderBinding, ProviderInputDecl, ProviderOperationDecl, ProviderProtocolDecl,
};

const POOL_PACKED: u64 = 1 << 0;
const POOL_DEDICATED: u64 = 1 << 1;
const POOL_OFFLINE: u64 = 1 << 2;

fn id(tag: &[u8], rev: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: tag.to_vec(),
        revision: [rev; 32],
    }
}

/// The launch thunk the driver image compiles for client `name`.
fn launch_id(name: &str, rev: u8) -> FunctionIdentity {
    id(
        format!("acme.example/widget_driver@1/main/serve_batch$launch/{name}").as_bytes(),
        rev,
    )
}

fn ty(tag: &[u8]) -> ClosedType {
    ClosedType(tag.to_vec())
}

fn plain(name: &str, type_tag: &[u8]) -> HeaderParam {
    HeaderParam {
        name: name.into(),
        ty: ty(type_tag),
        mode: ParamMode::Plain,
    }
}

fn take(name: &str, type_tag: &[u8]) -> HeaderParam {
    HeaderParam {
        name: name.into(),
        ty: ty(type_tag),
        mode: ParamMode::Take,
    }
}

const UNIT: &[u8] = b"core/Unit";
const EXIT: &[u8] = b"core/Exit";
const DIR: &[u8] = b"core/Dir";
const CLOCK: &[u8] = b"core/Clock";
const NET: &[u8] = b"core/Net";
const SECRET: &[u8] = b"core/Secret[core@1/core/List[u8]]";
const CHANNEL: &[u8] = b"acme.example/widget_provider@1/widget_handles/Channel";
const QUOTA: &[u8] = b"acme.example/widget_provider@1/widget_handles/Quota";
const HOST_TOKEN: &[u8] = b"acme.example/widget_provider@1/widget_handles/HostToken";
const ALPHA_CONFIG: &[u8] =
    b"acme.example/widget_provider@1/WidgetConfig[acme.example/client_alpha@1/AlphaPayload]";
const BETA_CONFIG: &[u8] =
    b"acme.example/widget_provider@1/WidgetConfig[acme.example/client_beta@1/BetaPayload]";
const ALT_ERROR: &[u8] = b"acme.example/widget_provider@1/WidgetFault";

/// Independent third-party provider fixture (`acme.example/widget_provider@1`).
struct ProviderFixture {
    alias: &'static str,
    root: [u8; 32],
    protocol_version: u32,
    declarations: ExtendedDeclarations,
    evidence_digest: ContentHash,
}

fn widget_provider_fixture() -> ProviderFixture {
    let declarations = ExtendedDeclarations {
        bounds: vec![FieldBoundDecl::Unsigned {
            module: "widget_limits".into(),
            record: "BatchBudget".into(),
            field: "max_items".into(),
            min: BoundEndpoint::Literal(1),
            max: BoundEndpoint::Constant {
                module: "widget_limits".into(),
                name: "BATCH_ITEMS_MAX".into(),
            },
        }],
        provider_inputs: vec![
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
        ],
        provider_operations: vec![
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
                pools: POOL_PACKED | POOL_DEDICATED,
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
                pools: POOL_PACKED | POOL_DEDICATED | POOL_OFFLINE,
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
                pools: POOL_PACKED | POOL_DEDICATED,
                effects: 0x02,
                abi_revision: 1,
            },
        ],
        provider: Some(ProviderProtocolDecl {
            version: 1,
            phases: vec!["live".into(), "offline".into()],
            resources: vec!["channel_write".into(), "ready_signal".into()],
        }),
    }
    .canonical()
    .unwrap();
    let encoded = declarations.encode();
    let evidence_digest =
        ContentHash::of_parts("acme.example.widget_provider.evidence.v1", [&encoded[..]]);
    ProviderFixture {
        alias: "widget_provider",
        root: [0x70; 32],
        protocol_version: 1,
        declarations,
        evidence_digest,
    }
}

struct ClientFixture {
    name: &'static str,
    primary: FunctionHeader,
    producer: FunctionHeader,
    offline: FunctionHeader,
    describe: FunctionIdentity,
    public_fn: FunctionIdentity,
    compute_ref: FunctionIdentity,
    tag_ref: FunctionIdentity,
    inventory: DriverInventory,
    digest: InventoryDigest,
    release: DriverReleaseIdentity,
}

fn build_client_fixture(
    name: &'static str,
    client_rev: u8,
    config_ty: &'static [u8],
    extra_secret: bool,
    provider: &ProviderFixture,
) -> ClientFixture {
    let primary_id = id(b"acme.example/widget_driver@1/main/serve_batch", 1);
    let offline_id = id(b"acme.example/widget_driver@1/main/prepare_offline", 1);
    let describe_id = id(b"acme.example/widget_driver@1/main/describe", 1);
    let public_id = id(b"acme.example/widget_driver@1/main/format_summary", 1);

    let producer_id = id(
        format!("acme.example/{name}@1/main/configure").as_bytes(),
        client_rev,
    );
    let compute_ref = id(
        format!("acme.example/{name}@1/main/compute").as_bytes(),
        client_rev,
    );
    let tag_ref = id(
        format!("acme.example/{name}@1/main/tag").as_bytes(),
        client_rev,
    );

    let primary = FunctionHeader {
        function: primary_id.clone(),
        params: vec![
            plain("work_dir", DIR),
            plain("cache_dir", DIR),
            plain("host_token", HOST_TOKEN),
            plain("quota", QUOTA),
            plain("clock", CLOCK),
            take("config", config_ty),
        ],
        ok: ty(UNIT),
        error: ty(EXIT),
    };
    let mut producer_params = vec![plain("channel", CHANNEL), plain("client_net", NET)];
    if extra_secret {
        producer_params.push(plain("client_secret", SECRET));
    }
    let producer = FunctionHeader {
        function: producer_id.clone(),
        params: producer_params,
        ok: ty(config_ty),
        error: ty(EXIT),
    };
    // Smaller offline phase: projects onto a strict ordered subsequence of D
    // (work_dir, quota) and never sees producer inputs P.
    let offline = FunctionHeader {
        function: offline_id.clone(),
        params: vec![plain("work_dir", DIR), plain("quota", QUOTA)],
        ok: ty(UNIT),
        error: ty(EXIT),
    };

    let pair = produce_pair(&primary, &producer, launch_id(name, client_rev), &ty(UNIT)).unwrap();
    let grants =
        grant_binding_plan(&primary, Some(&producer), &[("prepare_offline", &offline)]).unwrap();

    // Reachability check: only `serve_batch` may reach the producer.
    let serve_reach = [primary_id.clone(), producer_id.clone(), compute_ref.clone()];
    let offline_reach = [offline_id.clone(), compute_ref.clone()];
    let describe_reach = [describe_id.clone(), tag_ref.clone()];
    let public_reach = [public_id.clone()];
    refuse_offline_producer(
        &pair,
        "serve_batch",
        [
            ("serve_batch", &serve_reach[..]),
            ("prepare_offline", &offline_reach[..]),
            ("describe", &describe_reach[..]),
            ("format_summary", &public_reach[..]),
        ],
    )
    .unwrap();

    let inventory = DriverInventory {
        entry: Entry::Hosted {
            key: "serve_batch".into(),
            produce: Some(producer_id),
        },
        protocol: Some(Protocol {
            provider: provider.alias.into(),
            root: provider.root,
            version: provider.protocol_version,
            references: vec![
                InternalReference {
                    key: "compute".into(),
                    selector: "client.compute".into(),
                    function: compute_ref.clone(),
                },
                InternalReference {
                    key: "tag".into(),
                    selector: "client.tag".into(),
                    function: tag_ref.clone(),
                },
            ],
        }),
        exports: vec![
            ExportEntry {
                key: "describe".into(),
                call: Call::Host,
                function: describe_id.clone(),
            },
            ExportEntry {
                key: "format_summary".into(),
                call: Call::Public,
                function: public_id.clone(),
            },
            ExportEntry {
                key: "prepare_offline".into(),
                call: Call::Host,
                function: offline_id,
            },
            ExportEntry {
                key: "serve_batch".into(),
                call: Call::Host,
                function: primary_id,
            },
        ],
        launch: Some(LaunchPlan {
            pair: Some(pair),
            roots: provider_roots("serve_batch", &grants),
            grants,
        }),
        imports: vec![
            ProviderImport {
                provider: provider.alias.into(),
                operation: "emit".into(),
                abi_revision: 1,
            },
            ProviderImport {
                provider: provider.alias.into(),
                operation: "inspect_quota".into(),
                abi_revision: 1,
            },
            ProviderImport {
                provider: provider.alias.into(),
                operation: "signal_ready".into(),
                abi_revision: 1,
            },
        ],
        projections: vec![
            ProjectionDigest {
                root: "describe".into(),
                digest: [client_rev.wrapping_add(1); 32],
            },
            ProjectionDigest {
                root: "format_summary".into(),
                digest: [client_rev.wrapping_add(2); 32],
            },
            ProjectionDigest {
                root: "prepare_offline".into(),
                digest: [client_rev.wrapping_add(3); 32],
            },
            ProjectionDigest {
                root: "serve_batch".into(),
                digest: [client_rev.wrapping_add(4); 32],
            },
        ],
    }
    .canonical()
    .unwrap();

    let digest = inventory_digest(&inventory).unwrap();
    let release = release_identity(digest, provider.evidence_digest);
    ClientFixture {
        name,
        primary,
        producer,
        offline,
        describe: describe_id,
        public_fn: public_id,
        compute_ref,
        tag_ref,
        inventory,
        digest,
        release,
    }
}

#[test]
fn two_clients_stage_distinct_images_and_isolated_handle_tables() {
    let provider = widget_provider_fixture();
    assert_eq!(provider.declarations.provider_inputs.len(), 3);
    assert_eq!(provider.declarations.provider_operations.len(), 3);

    let alpha = build_client_fixture("client_alpha", 11, ALPHA_CONFIG, false, &provider);
    let beta = build_client_fixture("client_beta", 22, BETA_CONFIG, true, &provider);

    // Distinct releases for two clients sharing the exact same driver.
    assert_ne!(alpha.digest, beta.digest);
    assert_ne!(alpha.release, beta.release);
    assert_eq!(alpha.primary.function, beta.primary.function);
    assert_eq!(alpha.offline.function, beta.offline.function);
    assert_eq!(alpha.describe, beta.describe);
    assert_eq!(alpha.public_fn, beta.public_fn);
    assert_ne!(alpha.producer.function, beta.producer.function);
    assert_ne!(alpha.compute_ref, beta.compute_ref);
    assert_ne!(alpha.tag_ref, beta.tag_ref);

    // Offline projection maps (work_dir, quota) -> primary ordinals [0, 3].
    let alpha_proj = &alpha.inventory.launch.as_ref().unwrap().grants.projections;
    assert_eq!(alpha_proj.len(), 1);
    assert_eq!(alpha_proj[0].key, "prepare_offline");
    assert_eq!(alpha_proj[0].primary_ordinals, [0, 3]);

    // Grant-free Host export (`describe`) and Public export (`format_summary`)
    // carry no grant projections.
    assert!(alpha_proj.iter().all(|p| p.key != "describe"));
    assert!(alpha_proj.iter().all(|p| p.key != "format_summary"));

    // Concurrent isolated HandleTable custody for the two client images in one host.
    let (res_alpha, res_beta) = std::thread::scope(|scope| {
        let h_alpha = scope.spawn(|| {
            let mut handles = HandleTable::default();
            let token = handles.issue((alpha.name, alpha.release)).unwrap();
            let &(client_name, release) = handles.get_word(token.abi_word()).unwrap();
            handles.retire(token).unwrap();
            assert_eq!(handles.get(token), Err(HandleError::Stale));
            (client_name, release)
        });
        let h_beta = scope.spawn(|| {
            let mut handles = HandleTable::default();
            let token = handles.issue((beta.name, beta.release)).unwrap();
            let &(client_name, release) = handles.get_word(token.abi_word()).unwrap();
            handles.retire(token).unwrap();
            assert_eq!(handles.get(token), Err(HandleError::Stale));
            (client_name, release)
        });
        (h_alpha.join().unwrap(), h_beta.join().unwrap())
    });

    assert_eq!(res_alpha, ("client_alpha", alpha.release));
    assert_eq!(res_beta, ("client_beta", beta.release));
    assert_ne!(res_alpha.1, res_beta.1);
}

#[test]
fn production_driver_inventory_launch_refusals() {
    let provider = widget_provider_fixture();
    let alpha = build_client_fixture("client_alpha", 11, ALPHA_CONFIG, false, &provider);
    let beta = build_client_fixture("client_beta", 22, BETA_CONFIG, true, &provider);
    let pair = alpha
        .inventory
        .launch
        .as_ref()
        .unwrap()
        .pair
        .as_ref()
        .unwrap();

    // Offline phase reaching producer is refused.
    let offline_leak = [
        alpha.offline.function.clone(),
        alpha.producer.function.clone(),
    ];
    assert_eq!(
        refuse_offline_producer(
            pair,
            "serve_batch",
            [("prepare_offline", &offline_leak[..])]
        ),
        Err(LaunchError::ProducerReachable {
            root: "prepare_offline".into()
        })
    );
    // Grant-free Host op reaching producer is refused.
    let describe_leak = [alpha.describe.clone(), alpha.producer.function.clone()];
    assert_eq!(
        refuse_offline_producer(pair, "serve_batch", [("describe", &describe_leak[..])]),
        Err(LaunchError::ProducerReachable {
            root: "describe".into()
        })
    );

    // Mismatched type arguments: beta's producer paired with alpha's primary.
    assert_eq!(
        produce_pair(
            &alpha.primary,
            &beta.producer,
            launch_id("client_beta", 22),
            &ty(UNIT)
        ),
        Err(LaunchError::SuccessMismatch)
    );
    // Mismatched error type.
    let mut bad_err = alpha.producer.clone();
    bad_err.error = ty(ALT_ERROR);
    assert_eq!(
        produce_pair(
            &alpha.primary,
            &bad_err,
            launch_id("client_alpha", 11),
            &ty(UNIT)
        ),
        Err(LaunchError::ErrorMismatch)
    );
    // Offline phase projecting into producer input `P` (`channel`) is refused.
    let mut leaked_p = alpha.offline.clone();
    leaked_p.params.push(plain("channel", CHANNEL));
    assert_eq!(
        grant_binding_plan(
            &alpha.primary,
            Some(&alpha.producer),
            &[("prepare_offline", &leaked_p)],
        ),
        Err(LaunchError::ProjectionUnknown {
            export: "prepare_offline".into(),
            name: "channel".into(),
        })
    );
    // Offline phase with mismatched parameter type is refused.
    let mut bad_type = alpha.offline.clone();
    bad_type.params[1].ty = ty(CLOCK);
    assert_eq!(
        grant_binding_plan(
            &alpha.primary,
            Some(&alpha.producer),
            &[("prepare_offline", &bad_type)],
        ),
        Err(LaunchError::ProjectionMismatch {
            export: "prepare_offline".into(),
            name: "quota".into(),
        })
    );
    // Offline phase with swapped directory/quota order is refused.
    let mut swapped_order = alpha.offline.clone();
    swapped_order.params.reverse();
    assert_eq!(
        grant_binding_plan(
            &alpha.primary,
            Some(&alpha.producer),
            &[("prepare_offline", &swapped_order)],
        ),
        Err(LaunchError::ProjectionOrder {
            export: "prepare_offline".into(),
            name: "work_dir".into(),
        })
    );
    // Producer reusing a driver parameter name (`clock`) is refused.
    let mut shadowing = alpha.producer.clone();
    shadowing.params.push(plain("clock", CLOCK));
    assert_eq!(
        grant_binding_plan(&alpha.primary, Some(&shadowing), &[]),
        Err(LaunchError::DuplicateParameter {
            name: "clock".into()
        })
    );
}

#[test]
fn direct_program_control_and_directory_swap_sensitivity() {
    let direct_cli = DriverInventory {
        entry: Entry::Process,
        protocol: None,
        exports: Vec::new(),
        launch: None,
        imports: Vec::new(),
        projections: Vec::new(),
    };
    let direct_digest = inventory_digest(&direct_cli).unwrap();
    let direct_bytes = direct_cli.encode().unwrap();
    assert_eq!(DriverInventory::decode(&direct_bytes), Ok(direct_cli));

    // Swapping two same-kind directories (`work_dir` <-> `cache_dir`) changes
    // the canonical inventory digest and durable release identity.
    let provider = widget_provider_fixture();
    let alpha = build_client_fixture("client_alpha", 11, ALPHA_CONFIG, false, &provider);
    let mut swapped_primary = alpha.primary.clone();
    swapped_primary.params.swap(0, 1);
    let swapped_pair = produce_pair(
        &swapped_primary,
        &alpha.producer,
        launch_id("client_alpha", 11),
        &ty(UNIT),
    )
    .unwrap();
    let swapped_grants = grant_binding_plan(
        &swapped_primary,
        Some(&alpha.producer),
        &[("prepare_offline", &alpha.offline)],
    )
    .unwrap();
    let mut swapped_inv = alpha.inventory;
    swapped_inv.launch = Some(LaunchPlan {
        pair: Some(swapped_pair),
        roots: provider_roots("serve_batch", &swapped_grants),
        grants: swapped_grants,
    });
    let swapped_digest = inventory_digest(&swapped_inv).unwrap();
    assert_ne!(swapped_digest, alpha.digest);
    assert_ne!(swapped_digest, direct_digest);
    assert_ne!(
        release_identity(swapped_digest, provider.evidence_digest),
        alpha.release
    );
    // Distinct provider evidence digest also changes durable release identity.
    assert_ne!(
        release_identity(alpha.digest, ContentHash([0xee; 32])),
        alpha.release
    );
}
