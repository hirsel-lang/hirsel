//! A driver on a different host: independent third-party ABI fixtures.
//!
//! Consumes only the `driver_abi` and `driver_abi::inventory` records, with no
//! Runner or Store dependency, no parallel schema and no mock launcher. Runtime
//! admission and launch refusals are not exercised here.

use crate::driver_abi::inventory::{
    Call, ClosedType, DriverInventory, Entry, ExportEntry, FunctionIdentity, GrantBindingPlan,
    GrantProjection, GrantSlot, HeaderParam, InternalReference, LaunchPlan, ProducePair,
    ProjectionDigest, Protocol, ProviderImport, ResultLayout, RootAbi, SlotAbi,
};
use crate::driver_abi::{
    BoundEndpoint, DriverAbiError, ExtendedDeclarations, FieldBoundDecl, HandleError, HandleTable,
    OperationParam, OperationSignature, PROVIDER_POLICY_MAX, PackageEncoding,
    PackageExtensionFacts, ParamMode, ProviderAbi, ProviderBinding, ProviderGrantRequest,
    ProviderInputDecl, ProviderOperationDecl, ProviderProtocolDecl,
};

const POOL_PACKED: u64 = 1 << 0;
const POOL_DEDICATED: u64 = 1 << 1;
const POOL_OFFLINE: u64 = 1 << 2;

fn fn_id(tag: &[u8], rev: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: tag.to_vec(),
        revision: [rev; 32],
    }
}

fn closed_ty(tag: &[u8]) -> ClosedType {
    ClosedType(tag.to_vec())
}

/// Independent third-party provider `acme.example/widget_provider@1` (`widget_provider`).
/// Declares a bounded record field, all three `ProviderBinding` modes over
/// `HandleV1`, and three private-origin operations.
fn widget_provider_declarations() -> ExtendedDeclarations {
    ExtendedDeclarations {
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
    .unwrap()
}

/// Build a canonical hosted `DriverInventory` for `acme.example/widget_driver@1` bound
/// to one independent client (`client_alpha` or `client_beta`).
fn hosted_client_inventory(
    client_tag: &[u8],
    client_rev: u8,
    payload_ty: &[u8],
) -> DriverInventory {
    let serve_batch = fn_id(b"acme.example/widget_driver@1/main/serve_batch", 1);
    let prepare_offline = fn_id(b"acme.example/widget_driver@1/main/prepare_offline", 1);
    let describe = fn_id(b"acme.example/widget_driver@1/main/describe", 1);
    let format_summary = fn_id(b"acme.example/widget_driver@1/main/format_summary", 1);

    let producer = fn_id(&[client_tag, b"/configure"].concat(), client_rev);
    let compute_ref = fn_id(&[client_tag, b"/compute"].concat(), client_rev);
    let tag_ref = fn_id(&[client_tag, b"/tag"].concat(), client_rev);

    let dir_ty = closed_ty(b"core/Dir");
    let host_token_ty = closed_ty(b"acme.example/widget_provider@1/widget_handles/HostToken");
    let quota_ty = closed_ty(b"acme.example/widget_provider@1/widget_handles/Quota");
    let clock_ty = closed_ty(b"core/Clock");
    let channel_ty = closed_ty(b"acme.example/widget_provider@1/widget_handles/Channel");
    let net_ty = closed_ty(b"core/Net");
    let moved_ty = closed_ty(payload_ty);
    let exit_ty = closed_ty(b"core/Exit");

    DriverInventory {
        entry: Entry::Hosted {
            key: "serve_batch".into(),
            produce: Some(producer.clone()),
        },
        protocol: Some(Protocol {
            provider: "widget_provider".into(),
            root: [0x70; 32],
            version: 1,
            references: vec![
                InternalReference {
                    key: "compute".into(),
                    selector: "client.compute".into(),
                    function: compute_ref,
                },
                InternalReference {
                    key: "tag".into(),
                    selector: "client.tag".into(),
                    function: tag_ref,
                },
            ],
        }),
        exports: vec![
            ExportEntry {
                key: "describe".into(),
                call: Call::Host,
                function: describe,
            },
            ExportEntry {
                key: "format_summary".into(),
                call: Call::Public,
                function: format_summary,
            },
            ExportEntry {
                key: "prepare_offline".into(),
                call: Call::Host,
                function: prepare_offline.clone(),
            },
            ExportEntry {
                key: "serve_batch".into(),
                call: Call::Host,
                function: serve_batch.clone(),
            },
        ],
        launch: Some(LaunchPlan {
            pair: Some(ProducePair {
                primary: serve_batch.clone(),
                producer: producer.clone(),
                launch: fn_id(
                    &[
                        b"acme.example/widget_driver@1/main/serve_batch$launch/".as_slice(),
                        client_tag,
                    ]
                    .concat(),
                    client_rev,
                ),
                moved: moved_ty,
                error: exit_ty,
                driver_inputs: 4,
                thunk: vec![
                    HeaderParam {
                        name: "work_dir".into(),
                        ty: dir_ty.clone(),
                        mode: ParamMode::Plain,
                    },
                    HeaderParam {
                        name: "host_token".into(),
                        ty: host_token_ty.clone(),
                        mode: ParamMode::Plain,
                    },
                    HeaderParam {
                        name: "quota".into(),
                        ty: quota_ty.clone(),
                        mode: ParamMode::Plain,
                    },
                    HeaderParam {
                        name: "clock".into(),
                        ty: clock_ty.clone(),
                        mode: ParamMode::Plain,
                    },
                    HeaderParam {
                        name: "channel".into(),
                        ty: channel_ty.clone(),
                        mode: ParamMode::Plain,
                    },
                    HeaderParam {
                        name: "client_net".into(),
                        ty: net_ty.clone(),
                        mode: ParamMode::Plain,
                    },
                ],
            }),
            grants: GrantBindingPlan {
                slots: vec![
                    GrantSlot {
                        function: serve_batch.clone(),
                        ordinal: 0,
                        name: "work_dir".into(),
                        ty: dir_ty,
                    },
                    GrantSlot {
                        function: serve_batch.clone(),
                        ordinal: 1,
                        name: "host_token".into(),
                        ty: host_token_ty,
                    },
                    GrantSlot {
                        function: serve_batch.clone(),
                        ordinal: 2,
                        name: "quota".into(),
                        ty: quota_ty,
                    },
                    GrantSlot {
                        function: serve_batch,
                        ordinal: 3,
                        name: "clock".into(),
                        ty: clock_ty,
                    },
                    GrantSlot {
                        function: producer.clone(),
                        ordinal: 0,
                        name: "channel".into(),
                        ty: channel_ty,
                    },
                    GrantSlot {
                        function: producer,
                        ordinal: 1,
                        name: "client_net".into(),
                        ty: net_ty,
                    },
                ],
                projections: vec![GrantProjection {
                    key: "prepare_offline".into(),
                    function: prepare_offline,
                    primary_ordinals: vec![0, 2],
                }],
            },
            roots: {
                let result = ResultLayout {
                    size: 16,
                    align: 8,
                    charge: 16,
                    tag: 0,
                };
                let dir = SlotAbi::Grant { kind: 0, index: 0 };
                let provider = SlotAbi::Provider;
                vec![
                    RootAbi {
                        key: "prepare_offline".into(),
                        result,
                        slots: vec![dir, provider],
                    },
                    RootAbi {
                        key: "serve_batch".into(),
                        result,
                        slots: vec![
                            dir,
                            provider,
                            provider,
                            SlotAbi::Grant { kind: 2, index: 0 },
                            provider,
                            SlotAbi::Grant { kind: 1, index: 0 },
                        ],
                    },
                ]
            },
        }),
        imports: vec![
            ProviderImport {
                provider: "widget_provider".into(),
                operation: "emit".into(),
                abi_revision: 1,
            },
            ProviderImport {
                provider: "widget_provider".into(),
                operation: "inspect_quota".into(),
                abi_revision: 1,
            },
            ProviderImport {
                provider: "widget_provider".into(),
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
    .unwrap()
}

#[test]
fn package_encodings_separate_provider_driver_clients_and_direct_cli() {
    let provider = PackageExtensionFacts {
        bounds: true,
        provider_inputs: true,
        provider_operations: true,
        provider_protocol: true,
        ..PackageExtensionFacts::default()
    };
    let driver = PackageExtensionFacts {
        open_edge: true,
        driver_program: true,
        ..PackageExtensionFacts::default()
    };
    // Both client_alpha/client_beta (selecting a driver outside canonical
    // library content) and the direct CLI control retain canonical v7.
    let client_or_direct = PackageExtensionFacts::default();

    assert_eq!(provider.admit(8), Ok(PackageEncoding::V8));
    assert!(matches!(
        provider.admit(7),
        Err(DriverAbiError::Encoding(_))
    ));
    assert_eq!(driver.admit(8), Ok(PackageEncoding::V8));
    assert!(matches!(driver.admit(7), Err(DriverAbiError::Encoding(_))));
    assert_eq!(client_or_direct.admit(7), Ok(PackageEncoding::V7));
    assert!(matches!(
        client_or_direct.admit(8),
        Err(DriverAbiError::Encoding(_))
    ));
}

#[test]
fn independent_provider_declarations_round_trip_canonically() {
    let decls = widget_provider_declarations();
    let bytes = decls.encode();
    assert_eq!(ExtendedDeclarations::decode(&bytes), Ok(decls.clone()));

    let mut reversed = decls;
    reversed.bounds.reverse();
    reversed.provider_inputs.reverse();
    reversed.provider_operations.reverse();
    assert_eq!(reversed.canonical().unwrap().encode(), bytes);

    // Valid bounded grant requests for Named and Singleton inputs pass ABI validation.
    let channel_req = ProviderGrantRequest {
        provider: "widget_provider".into(),
        input: "channel".into(),
        parameter: "channel".into(),
        policy: b"mode=append".to_vec(),
    };
    let quota_req = ProviderGrantRequest {
        provider: "widget_provider".into(),
        input: "quota".into(),
        parameter: "quota".into(),
        policy: b"limit=64".to_vec(),
    };
    assert_eq!(channel_req.validate(), Ok(()));
    assert_eq!(quota_req.validate(), Ok(()));

    // Oversized policy payload (> PROVIDER_POLICY_MAX) is refused by real ABI validation.
    let oversized = ProviderGrantRequest {
        policy: vec![0xaa; PROVIDER_POLICY_MAX + 1],
        ..channel_req
    };
    assert!(matches!(
        oversized.validate(),
        Err(DriverAbiError::Invalid(_))
    ));
}

#[test]
fn two_clients_and_direct_cli_inventories_round_trip_distinctly() {
    let alpha = hosted_client_inventory(
        b"acme.example/client_alpha@1",
        10,
        b"acme.example/widget_provider@1/WidgetConfig[acme.example/client_alpha@1/AlphaPayload]",
    );
    let beta = hosted_client_inventory(
        b"acme.example/client_beta@1",
        20,
        b"acme.example/widget_provider@1/WidgetConfig[acme.example/client_beta@1/BetaPayload]",
    );
    let direct_cli = DriverInventory {
        entry: Entry::Process,
        protocol: None,
        exports: Vec::new(),
        launch: None,
        imports: Vec::new(),
        projections: Vec::new(),
    };

    let alpha_bytes = alpha.encode().unwrap();
    let beta_bytes = beta.encode().unwrap();
    let direct_bytes = direct_cli.encode().unwrap();

    assert_eq!(DriverInventory::decode(&alpha_bytes), Ok(alpha.clone()));
    assert_eq!(DriverInventory::decode(&beta_bytes), Ok(beta.clone()));
    assert_eq!(DriverInventory::decode(&direct_bytes), Ok(direct_cli));
    assert_ne!(alpha_bytes, beta_bytes);

    // Same driver exports, distinct client producers & references.
    assert_eq!(alpha.export("serve_batch"), beta.export("serve_batch"));
    assert_eq!(
        alpha.export("format_summary"),
        beta.export("format_summary")
    );
    assert_ne!(alpha.entry, beta.entry);
    assert_ne!(
        alpha.protocol.as_ref().unwrap().references,
        beta.protocol.as_ref().unwrap().references
    );
}

#[test]
fn concurrent_two_client_handle_tables_and_stale_counterfeit_refusals() {
    #[derive(Debug, PartialEq, Eq)]
    struct OwnedHandle {
        client: &'static str,
        input_key: &'static str,
        payload_tag: u64,
    }

    // Two distinct client executions in one host keep separate HandleTables.
    let (alpha_word, beta_word) = std::thread::scope(|scope| {
        let alpha_task = scope.spawn(|| {
            let mut table = HandleTable::default();
            let ch = table
                .issue(OwnedHandle {
                    client: "client_alpha",
                    input_key: "channel",
                    payload_tag: 101,
                })
                .unwrap();
            let word = ch.abi_word();
            assert_eq!(table.get_word(word).unwrap().payload_tag, 101);
            // Retire and reissue: stale designation must never alias new slot.
            assert_eq!(table.retire(ch).unwrap().payload_tag, 101);
            let replacement = table
                .issue(OwnedHandle {
                    client: "client_alpha",
                    input_key: "channel",
                    payload_tag: 102,
                })
                .unwrap();
            assert_eq!(table.get(ch), Err(HandleError::Stale));
            assert_eq!(table.get_word(word), Err(HandleError::Stale));
            assert_eq!(table.retire(ch), Err(HandleError::Stale));
            assert_eq!(table.get(replacement).unwrap().payload_tag, 102);
            replacement.abi_word()
        });
        let beta_task = scope.spawn(|| {
            let mut table = HandleTable::default();
            let ch = table
                .issue(OwnedHandle {
                    client: "client_beta",
                    input_key: "channel",
                    payload_tag: 202,
                })
                .unwrap();
            assert_eq!(table.get_word(ch.abi_word()).unwrap().payload_tag, 202);
            ch.abi_word()
        });
        (alpha_task.join().unwrap(), beta_task.join().unwrap())
    });

    // Counterfeit handle words (0, generation 0, unissued index) are refused.
    let mut verifier_table = HandleTable::<OwnedHandle>::default();
    assert_eq!(verifier_table.get_word(0), Err(HandleError::Unknown));
    assert_eq!(verifier_table.get_word(1), Err(HandleError::Unknown));
    assert_eq!(
        verifier_table.get_word((1u64 << 32) | 99),
        Err(HandleError::Unknown)
    );
    // Issuing one slot in a fresh table does not accept alpha's gen-2 word.
    let fresh = verifier_table
        .issue(OwnedHandle {
            client: "client_beta",
            input_key: "channel",
            payload_tag: 303,
        })
        .unwrap();
    assert_eq!(fresh.abi_word(), beta_word);
    assert_eq!(verifier_table.get_word(alpha_word), Err(HandleError::Stale));
}

#[test]
fn frozen_abi_validation_refusals() {
    let alpha = hosted_client_inventory(
        b"acme.example/client_alpha@1",
        10,
        b"acme.example/widget_provider@1/WidgetConfig[acme.example/client_alpha@1/AlphaPayload]",
    );
    let beta = hosted_client_inventory(
        b"acme.example/client_beta@1",
        20,
        b"acme.example/widget_provider@1/WidgetConfig[acme.example/client_beta@1/BetaPayload]",
    );

    // Host-only target cannot be marked Entry::Process while retaining launch facts.
    assert_ne!(alpha.entry, Entry::Process);
    let mut forced_process = alpha.clone();
    forced_process.entry = Entry::Process;
    assert!(matches!(
        forced_process.validate(),
        Err(DriverAbiError::Invalid(_))
    ));

    // Hosted primary export cannot be reclassified as Call::Public.
    let mut public_primary = alpha.clone();
    public_primary
        .exports
        .iter_mut()
        .find(|e| e.key == "serve_batch")
        .unwrap()
        .call = Call::Public;
    assert!(matches!(
        public_primary.validate(),
        Err(DriverAbiError::Invalid(_))
    ));

    // Combining client_alpha and client_beta exports into one inventory is refused.
    let mut combined = alpha;
    combined.exports.extend(beta.exports);
    assert!(matches!(
        combined.validate(),
        Err(DriverAbiError::Duplicate(_) | DriverAbiError::Unsorted(_))
    ));

    // Empty provider origin is refused by ExtendedDeclarations::validate.
    let mut bad_origin = widget_provider_declarations();
    bad_origin.provider_operations[0].origin.clear();
    assert!(matches!(
        bad_origin.validate(),
        Err(DriverAbiError::Invalid(_))
    ));
}
