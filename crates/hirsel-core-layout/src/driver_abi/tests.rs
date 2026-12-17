use super::inventory::*;
use super::*;

fn id(tag: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: vec![tag; 4],
        revision: [tag; 32],
    }
}

fn ty(tag: u8) -> ClosedType {
    ClosedType(vec![tag])
}

#[test]
fn handle_word_carries_generation_high_and_index_low() {
    let mut table = HandleTable::default();
    table.issue("first").unwrap();
    let second = table.issue("second").unwrap();
    // Index 1, generation 1: hand-derived from the documented split.
    assert_eq!(second.abi_word(), (1u64 << 32) | 1);
    assert_eq!(table.get_word(second.abi_word()), Ok(&"second"));
    // A zeroed or generation-0 word never designates a live slot.
    assert_eq!(table.get_word(0), Err(HandleError::Unknown));
    assert_eq!(table.get_word(1), Err(HandleError::Unknown));
}

#[test]
fn retired_designation_never_aliases_the_reissued_slot() {
    let mut table = HandleTable::default();
    let old = table.issue(10).unwrap();
    assert_eq!(table.retire(old), Ok(10));
    let new = table.issue(20).unwrap();
    assert_eq!(new.abi_word() as u32, old.abi_word() as u32, "slot reused");
    assert_eq!(table.get(old), Err(HandleError::Stale));
    assert_eq!(table.retire(old), Err(HandleError::Stale));
    assert_eq!(table.get(new), Ok(&20));
}

#[test]
fn spent_generation_retires_the_slot_for_good() {
    let mut table = HandleTable::default();
    let first = table.issue(1).unwrap();
    table.retire(first).unwrap();
    table.set_generation(0, NonZeroU32::MAX);
    let last = table.issue(2).unwrap();
    table.retire(last).unwrap();
    let next = table.issue(3).unwrap();
    assert_eq!(next.abi_word() as u32, 1, "index 0 is never reissued");
    assert_eq!(table.get(last), Err(HandleError::Stale));
}

#[test]
fn package_encoding_is_v8_exactly_for_extended_declarations() {
    let closed = PackageExtensionFacts::default();
    // A closed library, and an application that only selects a driver (from any
    // selector kind), keep v7: the selection is not library content.
    assert_eq!(closed.admit(7), Ok(PackageEncoding::V7));
    assert!(matches!(closed.admit(8), Err(DriverAbiError::Encoding(_))));
    let driver = PackageExtensionFacts {
        open_edge: true,
        driver_program: true,
        ..closed
    };
    let each: [fn(&mut PackageExtensionFacts); 6] = [
        |f| {
            *f = PackageExtensionFacts {
                open_edge: true,
                driver_program: true,
                ..*f
            }
        },
        |f| f.bounds = true,
        |f| f.provider_inputs = true,
        |f| f.provider_operations = true,
        |f| f.provider_protocol = true,
        |f| f.provider_authority_edge = true,
    ];
    for set in each {
        let mut facts = closed;
        set(&mut facts);
        assert_eq!(facts.admit(8), Ok(PackageEncoding::V8), "{facts:?}");
        assert!(
            matches!(facts.admit(7), Err(DriverAbiError::Encoding(_))),
            "{facts:?}"
        );
    }
    assert_eq!(driver.required_encoding(), Ok(PackageEncoding::V8));
    for half in [
        PackageExtensionFacts {
            open_edge: true,
            ..closed
        },
        PackageExtensionFacts {
            driver_program: true,
            ..closed
        },
    ] {
        assert!(half.required_encoding().is_err(), "{half:?}");
    }
    assert!(closed.admit(9).is_err());
}

fn bound(record: &str, min: u64, max: BoundEndpoint) -> FieldBoundDecl {
    FieldBoundDecl::Unsigned {
        module: "limits".into(),
        record: record.into(),
        field: "count".into(),
        min: BoundEndpoint::Literal(min),
        max,
    }
}

fn input(key: &str, name: &str) -> ProviderInputDecl {
    ProviderInputDecl {
        key: key.into(),
        module: "slots".into(),
        name: name.into(),
        binding: ProviderBinding::Named,
        abi: ProviderAbi::HandleV1,
    }
}

fn operation(key: &str) -> ProviderOperationDecl {
    ProviderOperationDecl {
        key: key.into(),
        module: "slots".into(),
        function: format!("{key}_op"),
        signature: OperationSignature {
            generics: vec!["T".into()],
            params: vec![
                OperationParam {
                    name: "slot".into(),
                    ty: "Slot".into(),
                    mode: ParamMode::Plain,
                },
                OperationParam {
                    name: "value".into(),
                    ty: "T".into(),
                    mode: ParamMode::Take,
                },
            ],
            result: "Result[(), Fault]".into(),
        },
        authority: vec![0],
        origin: "slots.private".into(),
        resources: vec!["slot_write".into()],
        phases: vec!["serve".into(), "store".into()],
        pools: 3,
        effects: 4,
        abi_revision: 1,
    }
}

fn declarations() -> ExtendedDeclarations {
    ExtendedDeclarations {
        bounds: vec![
            bound(
                "Window",
                1,
                BoundEndpoint::Constant {
                    module: "limits".into(),
                    name: "WINDOW_MAX".into(),
                },
            ),
            bound("Batch", 1, BoundEndpoint::Literal(64)),
        ],
        provider_inputs: vec![input("seed", "Seed"), input("slot", "Slot")],
        provider_operations: vec![operation("store"), operation("load")],
        provider: Some(ProviderProtocolDecl {
            version: 1,
            phases: vec!["store".into(), "replay".into(), "serve".into()],
            resources: vec!["slot_write".into(), "seed_read".into()],
        }),
    }
}

#[test]
fn field_bound_wire_tags_and_endpoint_order() {
    let header = ExtendedDeclarations {
        bounds: vec![bound(
            "Batch",
            128,
            BoundEndpoint::Constant {
                module: "limits".into(),
                name: "MAX".into(),
            },
        )],
        ..Default::default()
    };
    let bytes =
        b"\x01\x00\x06limits\x05Batch\x05count\x00\x80\x01\x01\x06limits\x03MAX\x00\x00\x00";
    assert_eq!(header.encode(), bytes);
    assert_eq!(ExtendedDeclarations::decode(bytes), Ok(header));
    for (offset, reason) in [
        (1, "field bound tag"),
        (21, "bound endpoint tag"),
        (24, "bound endpoint tag"),
    ] {
        let mut malformed = *bytes;
        malformed[offset] = 2;
        assert_eq!(
            ExtendedDeclarations::decode(&malformed),
            Err(DriverAbiError::Malformed(reason.into()))
        );
    }
}

#[test]
fn extended_declarations_have_one_encoding_and_refuse_others() {
    let canonical = declarations().canonical().unwrap();
    let bytes = canonical.encode();
    assert_eq!(ExtendedDeclarations::decode(&bytes), Ok(canonical.clone()));

    // Declaration order does not change the canonical bytes.
    let mut reversed = declarations();
    reversed.bounds.reverse();
    reversed.provider_inputs.reverse();
    reversed.provider_operations.reverse();
    reversed.provider_operations[0].phases.reverse();
    let provider = reversed.provider.as_mut().unwrap();
    provider.phases.reverse();
    provider.resources.reverse();
    assert_eq!(reversed.canonical().unwrap().encode(), bytes);

    // Unsorted rows written directly are refused on read.
    let mut unsorted = canonical.clone();
    unsorted.provider_operations.reverse();
    assert!(matches!(
        ExtendedDeclarations::decode(&unsorted.encode()),
        Err(DriverAbiError::Unsorted(_))
    ));
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(matches!(
        ExtendedDeclarations::decode(&trailing),
        Err(DriverAbiError::Malformed(_))
    ));
}

#[test]
fn extended_declarations_refuse_declaration_errors() {
    let refused = |change: fn(&mut ExtendedDeclarations)| {
        let mut declarations = declarations();
        change(&mut declarations);
        declarations.canonical().unwrap_err()
    };
    // Two bounds on one field.
    assert!(matches!(
        refused(|d| d.bounds.push(bound("Batch", 2, BoundEndpoint::Literal(3)))),
        DriverAbiError::Duplicate(_)
    ));
    // A reversed literal interval.
    assert!(matches!(
        refused(|d| d.bounds[1] = bound("Batch", 65, BoundEndpoint::Literal(64))),
        DriverAbiError::Invalid(_)
    ));
    // Two inputs declaring one type.
    assert!(matches!(
        refused(|d| d.provider_inputs.push(input("other", "Slot"))),
        DriverAbiError::Duplicate(_)
    ));
    // Authority on an operand the signature lacks.
    assert!(matches!(
        refused(|d| d.provider_operations[0].authority = vec![2]),
        DriverAbiError::Invalid(_)
    ));
    assert!(matches!(
        refused(|d| d.provider_operations[0].abi_revision = 0),
        DriverAbiError::Invalid(_)
    ));
    // An operation citing a phase or resource class its provider does not declare.
    assert!(matches!(
        refused(|d| d.provider_operations[0].phases.push("serv".into())),
        DriverAbiError::Invalid(_)
    ));
    assert!(matches!(
        refused(|d| d.provider_operations[0].resources.push("seed_write".into())),
        DriverAbiError::Invalid(_)
    ));
    // A name declared twice.
    assert!(matches!(
        refused(|d| d.provider.as_mut().unwrap().phases.push("serve".into())),
        DriverAbiError::Duplicate(_)
    ));
    assert!(matches!(
        refused(|d| d.provider_operations[0].resources.push("slot_write".into())),
        DriverAbiError::Duplicate(_)
    ));
    // Operations with no protocol, and a protocol at version 0.
    assert!(matches!(
        refused(|d| d.provider = None),
        DriverAbiError::Invalid(_)
    ));
    assert!(matches!(
        refused(|d| d.provider.as_mut().unwrap().version = 0),
        DriverAbiError::Invalid(_)
    ));
}

#[test]
fn provider_grant_policy_is_bounded() {
    let mut request = ProviderGrantRequest {
        provider: "slots".into(),
        input: "slot".into(),
        parameter: "slot".into(),
        policy: vec![0; PROVIDER_POLICY_MAX],
    };
    assert_eq!(request.validate(), Ok(()));
    request.policy.push(0);
    assert!(request.validate().is_err());
}

#[test]
fn minimal_process_inventory_has_the_hand_derived_encoding() {
    let inventory = DriverInventory {
        entry: Entry::Process,
        protocol: None,
        exports: Vec::new(),
        launch: None,
        imports: Vec::new(),
        projections: Vec::new(),
    };
    let mut expected = vec![23];
    expected.extend_from_slice(b"hirsel.driver-inventory");
    // version 5, entry Process, no protocol, exports, launch, imports or projections
    expected.extend_from_slice(&[5, 0, 0, 0, 0, 0, 0]);
    let bytes = inventory.encode().unwrap();
    assert_eq!(bytes, expected);
    assert_eq!(DriverInventory::decode(&bytes), Ok(inventory));

    // A non-minimal version number and trailing bytes are refused.
    let mut padded = expected.clone();
    padded.splice(24..25, [0x85, 0x00]);
    assert!(DriverInventory::decode(&padded).is_err());
    let mut trailing = expected;
    trailing.push(0);
    assert!(DriverInventory::decode(&trailing).is_err());
}

fn host(key: &str, function: u8) -> ExportEntry {
    ExportEntry {
        key: key.into(),
        call: Call::Host,
        function: id(function),
    }
}

/// A hosted driver: primary `run` (function 1) paired with producer 9, a
/// grant-bearing offline export `setup` and a grant-free Host operation `describe`.
fn hosted() -> DriverInventory {
    let slot = |function: u8, ordinal: u32, name: &str, t: u8| GrantSlot {
        function: id(function),
        ordinal,
        name: name.into(),
        ty: ty(t),
    };
    use SlotAbi::Grant;
    let dir = Grant { kind: 0, index: 0 };
    let root = |key: &str, slots| RootAbi {
        key: key.into(),
        result: ResultLayout {
            size: 2,
            align: 1,
            charge: 8,
            tag: 0,
        },
        slots,
    };
    let param = |name: &str, t: u8| HeaderParam {
        name: name.into(),
        ty: ty(t),
        mode: ParamMode::Plain,
    };
    DriverInventory {
        entry: Entry::Hosted {
            key: "run".into(),
            produce: Some(id(9)),
        },
        protocol: Some(Protocol {
            provider: "host_api".into(),
            root: [0x70; 32],
            version: 1,
            references: vec![InternalReference {
                key: "table".into(),
                selector: "client.table".into(),
                function: id(7),
            }],
        }),
        exports: vec![host("run", 1), host("setup", 2), host("describe", 3)],
        launch: Some(LaunchPlan {
            pair: Some(ProducePair {
                primary: id(1),
                producer: id(9),
                launch: id(20),
                moved: ty(50),
                error: ty(51),
                driver_inputs: 2,
                thunk: vec![param("data", 10), param("clock", 11), param("net", 12)],
            }),
            grants: GrantBindingPlan {
                slots: vec![
                    slot(1, 0, "data", 10),
                    slot(1, 1, "clock", 11),
                    slot(9, 0, "net", 12),
                ],
                projections: vec![GrantProjection {
                    key: "setup".into(),
                    function: id(2),
                    primary_ordinals: vec![0],
                }],
            },
            roots: vec![
                root(
                    "run",
                    vec![dir, Grant { kind: 2, index: 0 }, SlotAbi::Provider],
                ),
                root("setup", vec![dir]),
            ],
        }),
        imports: vec![ProviderImport {
            provider: "host_api".into(),
            operation: "ready".into(),
            abi_revision: 1,
        }],
        projections: vec![ProjectionDigest {
            root: "run".into(),
            digest: [3; 32],
        }],
    }
    .canonical()
    .unwrap()
}

#[test]
fn hosted_inventory_round_trips_every_field() {
    let inventory = hosted();
    let bytes = inventory.encode().unwrap();
    assert_eq!(DriverInventory::decode(&bytes), Ok(inventory));
}

#[test]
fn inventory_of_another_version_is_refused() {
    let mut bytes = hosted().encode().unwrap();
    // The version follows the 24-byte framed magic.
    assert_eq!(bytes[24], 5);
    bytes[24] = 4;
    assert!(matches!(
        DriverInventory::decode(&bytes),
        Err(DriverAbiError::Malformed(_))
    ));
}

#[test]
fn launch_thunk_identity_is_part_of_the_canonical_inventory() {
    let inventory = hosted();
    let mut other = hosted();
    other
        .launch
        .as_mut()
        .unwrap()
        .pair
        .as_mut()
        .unwrap()
        .launch
        .revision = [21; 32];
    assert_ne!(inventory.encode().unwrap(), other.encode().unwrap());
    let decoded = DriverInventory::decode(&other.encode().unwrap()).unwrap();
    assert_eq!(
        decoded.launch.unwrap().pair.unwrap().launch.revision,
        [21; 32]
    );
}

#[test]
fn driver_release_recipe_round_trips_and_refuses_other_records() {
    use super::release::*;
    let recipe = DriverReleaseRecipe {
        inventory: hosted(),
    };
    let bytes = recipe.encode().unwrap();
    let mut expected = vec![28];
    expected.extend_from_slice(b"hirsel.driver-release-recipe");
    expected.push(1);
    let inventory = hosted().encode().unwrap();
    // The frame length as an unsigned LEB128 number.
    let mut length = inventory.len();
    while length >= 0x80 {
        expected.push((length as u8 & 0x7f) | 0x80);
        length >>= 7;
    }
    expected.push(length as u8);
    expected.extend_from_slice(&inventory);
    assert_eq!(bytes, expected);
    assert_eq!(DriverReleaseRecipe::decode(&bytes), Ok(recipe));
    // A bare inventory, a trailing byte and a process driver are refused.
    assert!(DriverReleaseRecipe::decode(&inventory).is_err());
    let mut trailing = bytes;
    trailing.push(0);
    assert!(DriverReleaseRecipe::decode(&trailing).is_err());
    let process = DriverReleaseRecipe {
        inventory: DriverInventory {
            entry: Entry::Process,
            protocol: None,
            exports: Vec::new(),
            launch: None,
            imports: Vec::new(),
            projections: Vec::new(),
        },
    };
    assert!(process.encode().is_err());
}

#[test]
fn inventory_refuses_declaration_rule_violations() {
    // Exports in canonical order: describe, run, setup.
    let cases: [(&str, fn(&mut DriverInventory)); 20] = [
        ("Host export without protocol", |i| {
            i.protocol = None;
            i.launch = None;
            i.entry = Entry::Process;
        }),
        ("exports-only without a Host export", |i| {
            i.exports.iter_mut().for_each(|e| e.call = Call::Public);
            i.launch = None;
            i.entry = Entry::ExportsOnly;
        }),
        ("launch facts beside a process entry", |i| {
            i.entry = Entry::Process
        }),
        ("hosted entry naming a Public export", |i| {
            i.exports[1].call = Call::Public
        }),
        ("hosted entry naming no export", |i| {
            i.entry = Entry::Hosted {
                key: "absent".into(),
                produce: Some(id(9)),
            };
        }),
        ("pair names another producer", |i| {
            i.entry = Entry::Hosted {
                key: "run".into(),
                produce: Some(id(8)),
            };
        }),
        ("producer is also an export", |i| {
            i.exports[0].function = id(9)
        }),
        ("launch thunk is the primary", |i| {
            i.launch.as_mut().unwrap().pair.as_mut().unwrap().launch = id(1);
        }),
        ("launch thunk is the producer", |i| {
            i.launch.as_mut().unwrap().pair.as_mut().unwrap().launch = id(9);
        }),
        // Function 3 is the grant-free Host export `describe`.
        ("launch thunk is another export", |i| {
            i.launch.as_mut().unwrap().pair.as_mut().unwrap().launch = id(3);
        }),
        ("producer masquerades as an execution input", |i| {
            i.launch.as_mut().unwrap().roots[0].slots[2] = SlotAbi::Execution(ExecutionInput::Stop);
        }),
        ("shifted producer boundary", |i| {
            i.launch
                .as_mut()
                .unwrap()
                .pair
                .as_mut()
                .unwrap()
                .driver_inputs = 3;
        }),
        ("reused primary ordinal", |i| {
            i.launch.as_mut().unwrap().grants.slots[1].ordinal = 0;
        }),
        ("duplicate grant names across D and P", |i| {
            i.launch.as_mut().unwrap().grants.slots[2].name = "clock".into();
        }),
        // A projection onto a producer input (index 2) instead of D.
        ("projection reaches into P", |i| {
            i.launch.as_mut().unwrap().grants.projections[0].primary_ordinals = vec![2];
        }),
        ("projection on the primary itself", |i| {
            let projection = &mut i.launch.as_mut().unwrap().grants.projections[0];
            projection.key = "run".into();
            projection.function = id(1);
        }),
        // Roots in canonical order: run, setup.
        ("hosted root without one word per slot", |i| {
            i.launch.as_mut().unwrap().roots[0].slots.pop();
        }),
        ("core grant index skips its kind", |i| {
            i.launch.as_mut().unwrap().roots[0].slots[1] = SlotAbi::Grant { kind: 2, index: 1 };
        }),
        (
            "projected root takes another word than the primary's",
            |i| {
                i.launch.as_mut().unwrap().roots[1].slots[0] = SlotAbi::Provider;
            },
        ),
        ("result tag outside its place", |i| {
            i.launch.as_mut().unwrap().roots[0].result.tag = 2;
        }),
    ];
    for (case, change) in cases {
        let mut inventory = hosted();
        change(&mut inventory);
        assert!(inventory.validate().is_err(), "{case} was admitted");
    }
}
