use super::driver::{DriverInputs, ProviderRecord};
use super::driver_tests::record;
use super::packed::{Admission, Serving, Stageable};
use crate::launcher::pack_host::DevAdmission;
use hirsel_cli_launcher::driver_release::{Approval, Installation};
use hirsel_code_admission::code_store::{CodeStore, ObjectKind};
use hirsel_core_driver::driver_inventory::*;
use hirsel_core_ids::{CompilerIdentity, ContentHash};

fn id(tag: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: vec![tag; 4],
        revision: [tag; 32],
    }
}

fn ty(tag: u8) -> ClosedType {
    ClosedType(vec![tag])
}

fn host(key: &str, function: u8) -> ExportEntry {
    ExportEntry {
        key: key.into(),
        call: Call::Host,
        function: id(function),
    }
}

fn protocol(references: &[(&str, u8)]) -> Protocol {
    Protocol {
        provider: "host_api".into(),
        root: super::driver_tests::PROVIDER_ROOT,
        version: 1,
        references: (references.iter())
            .map(|(key, function)| InternalReference {
                key: (*key).into(),
                selector: format!("client.{key}"),
                function: id(*function),
            })
            .collect(),
    }
}

/// Primary `run` (1) paired with producer 9 through the launch thunk 20; the
/// client's `schema` reference is function 7.
fn hosted() -> DriverInventory {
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
        protocol: Some(protocol(&[("schema", 7)])),
        exports: vec![host("run", 1)],
        launch: Some(LaunchPlan {
            pair: Some(ProducePair {
                primary: id(1),
                producer: id(9),
                launch: id(20),
                moved: ty(50),
                error: ty(51),
                driver_inputs: 1,
                thunk: vec![param("clock", 11), param("net", 12)],
            }),
            grants: GrantBindingPlan {
                slots: vec![
                    GrantSlot {
                        function: id(1),
                        ordinal: 0,
                        name: "clock".into(),
                        ty: ty(11),
                    },
                    GrantSlot {
                        function: id(9),
                        ordinal: 0,
                        name: "net".into(),
                        ty: ty(12),
                    },
                ],
                projections: Vec::new(),
            },
            roots: vec![RootAbi {
                key: "run".into(),
                result: ResultLayout {
                    size: 2,
                    align: 1,
                    charge: 8,
                    tag: 0,
                },
                slots: vec![SlotAbi::Provider; 2],
            }],
        }),
        imports: Vec::new(),
        projections: Vec::new(),
    }
    .canonical()
    .unwrap()
}

fn exports_only() -> DriverInventory {
    DriverInventory {
        entry: Entry::ExportsOnly,
        protocol: Some(protocol(&[])),
        exports: vec![host("describe", 3)],
        launch: None,
        imports: Vec::new(),
        projections: Vec::new(),
    }
}

fn stage(inventory: DriverInventory) -> Stageable {
    let recipe = DriverReleaseRecipe { inventory };
    Stageable::driver([5; 32], &recipe, "x86_64-unknown-linux-gnu".into(), None).unwrap()
}

fn pair(inventory: &mut DriverInventory) -> &mut ProducePair {
    inventory.launch.as_mut().unwrap().pair.as_mut().unwrap()
}

/// A Stage names the launch thunk's revision, and its schema moves on an edit
/// to the client's schema body but not on a producer or primary body edit.
#[test]
fn driver_stage_names_the_thunk_revision_and_migrates_only_on_a_schema_edit() {
    let base = stage(hosted());
    assert_eq!(base.digest, [5; 32]);
    assert_eq!(base.revision, [20; 32]);

    let mut body = hosted();
    pair(&mut body).launch.revision = [21; 32];
    pair(&mut body).producer.revision = [22; 32];
    body.exports[0].function.revision = [23; 32];
    pair(&mut body).primary.revision = [23; 32];
    let body = stage(body);
    assert_eq!(body.revision, [21; 32]);
    assert_eq!(body.schema, base.schema);

    let mut schema = hosted();
    schema.protocol.as_mut().unwrap().references[0]
        .function
        .revision = [24; 32];
    let schema = stage(schema);
    assert_eq!(schema.revision, base.revision);
    assert_ne!(schema.schema, base.schema);

    let mut renamed = hosted();
    pair(&mut renamed).launch.identity = vec![30; 4];
    assert_ne!(stage(renamed).schema, base.schema);

    let mut edited = exports_only();
    edited.exports[0].function.revision = [31; 32];
    assert_ne!(stage(edited).revision, stage(exports_only()).revision);
}

fn admit(code: &std::path::Path, bytes: &[u8]) -> Serving {
    admit_under(code, bytes, &DriverInputs::default())
}

fn admit_under(code: &std::path::Path, bytes: &[u8], inputs: &DriverInputs) -> Serving {
    let root = CodeStore::new(code).put(ObjectKind::Recipe, bytes).unwrap();
    Admission::check(
        CompilerIdentity::new(ContentHash::default()),
        code.to_owned(),
        root.hash,
        None,
        inputs,
    )
    .serving()
}

/// A host-only driver has no process entry: a driver release the pack host
/// does not admit is refused, never rebuilt as an executable. A root that is
/// not a driver release keeps the Place's own-process fallback.
#[test]
fn a_driver_release_never_falls_back_to_an_executable() {
    let dir = tempfile::tempdir().unwrap();
    let recipe = DriverReleaseRecipe {
        inventory: exports_only(),
    }
    .encode()
    .unwrap();
    assert!(!matches!(
        admit(dir.path(), &recipe),
        Serving::OwnProcess(_)
    ));
    let mut damaged = recipe.clone();
    damaged.truncate(recipe.len() - 1);
    assert!(matches!(admit(dir.path(), &damaged), Serving::Refused(_)));
    assert!(matches!(
        admit(dir.path(), b"no release recipe"),
        Serving::OwnProcess(_)
    ));
}

/// A driver release is admitted only under the installed provider record
/// and an approval of its release under that record, each from its own flag;
/// the release's own recipe never stands in for either, and the Place path
/// stays closed to it.
#[test]
fn a_driver_release_is_admitted_only_under_its_provider_record_and_approval() {
    let dir = tempfile::tempdir().unwrap();
    let code = dir.path();
    let recipe = DriverReleaseRecipe {
        inventory: exports_only(),
    }
    .encode()
    .unwrap();
    let genuine = record();
    let approved = approve(&exports_only(), &genuine);
    let serving = |provider: Option<ProviderRecord>, approval| {
        admit_under(code, &recipe, &DriverInputs { provider, approval })
    };
    let refusal = |provider, approval| match serving(provider, approval) {
        Serving::Refused(why) => why,
        _ => panic!("a driver release was admitted"),
    };

    assert!(matches!(
        serving(Some(genuine.clone()), Some(approved)),
        Serving::Driver(_)
    ));
    assert!(refusal(None, None).contains("--driver-provider"));
    assert!(refusal(None, Some(approved)).contains("--driver-provider"));
    assert!(refusal(Some(genuine.clone()), None).contains("--driver-approval"));

    let another = Approval([7; 32]);
    let unbound = Approval(release_of(&exports_only(), ContentHash::default()));
    let mut edited = exports_only();
    edited.exports[0].function.revision = [31; 32];
    let of_another_release = approve(&edited, &genuine);
    for approval in [another, unbound, of_another_release] {
        assert!(
            refusal(Some(genuine.clone()), Some(approval)).contains("approves another release")
        );
    }

    let mut phase = genuine.clone();
    phase.provider.protocol.phases.insert(1, "replay".into());
    phase.provider.phases.insert(1, "replay".into());
    let mut mask = genuine.clone();
    mask.provider.operations[0].pools = u64::MAX;
    let mut resources = genuine.clone();
    resources.provider.protocol.resources.push("stream".into());
    resources.provider.resources.push("stream".into());
    for widened in [phase, mask, resources] {
        assert!(refusal(Some(widened), Some(approved)).contains("approves another release"));
    }

    let mut beacons = genuine.clone();
    beacons.provider.provider = "beacons".into();
    let beacons_approved = approve(&exports_only(), &beacons);
    assert!(refusal(Some(beacons), Some(beacons_approved)).contains("Protocol"));

    // The same alias, version and declarations installed from another
    // package content root is another provider, approval or not.
    let mut substitute = genuine.clone();
    substitute.provider.root = [0x71; 32];
    let substitute_approved = approve(&exports_only(), &substitute);
    assert!(
        refusal(Some(substitute), Some(substitute_approved))
            .contains("another package content root")
    );

    let root = CodeStore::new(code)
        .put(ObjectKind::Recipe, &recipe)
        .unwrap();
    let place = DevAdmission::check(
        CompilerIdentity::new(ContentHash::default()),
        code.to_owned(),
        root.hash,
        None,
    );
    assert!(place.is_err_and(|why| why.contains("operator's approval")));
}

/// A malformed approval or provider record is refused when it is read.
#[test]
fn a_malformed_driver_input_is_refused_on_reading() {
    let approval = hirsel_core_ids::hex::encode(&approve(&exports_only(), &record()).0);
    assert!(DriverInputs::read(None, Some(&approval)).is_ok());
    for bad in [&approval[1..], &approval.to_uppercase(), "zz", ""] {
        let refused = DriverInputs::read(None, Some(bad)).unwrap_err();
        assert!(refused.contains("--driver-approval"));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("provider");
    let mut bytes = record().encode();
    bytes.push(0);
    std::fs::write(&path, bytes).unwrap();
    assert!(
        DriverInputs::read(Some(&path), None)
            .unwrap_err()
            .contains("--driver-provider")
    );
}

fn approve(inventory: &DriverInventory, record: &ProviderRecord) -> Approval {
    let installation = Installation::new(record.provider.clone(), record.host.clone());
    Approval(release_of(inventory, installation.evidence()))
}

fn release_of(inventory: &DriverInventory, evidence: ContentHash) -> [u8; 32] {
    hirsel_cli_launcher::driver_release::release_of(inventory, evidence).unwrap()
}

/// Bug: a packed image carries no release identity until its Place reports
/// one, so dev took a Describe naming another module as the staged release.
/// Oracle: the staged module digest; the Describe must name it.
#[test]
fn packed_image_takes_only_a_describe_naming_its_staged_module() {
    fn describe(digest: [u8; 32]) -> Vec<u8> {
        let blob = |wire: &mut Vec<u8>, value: &[u8]| {
            wire.extend((value.len() as u32).to_le_bytes());
            wire.extend(value);
        };
        let mut wire = u32::MAX.to_le_bytes().to_vec();
        wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
        blob(&mut wire, &digest);
        blob(&mut wire, b"x86_64-unknown-linux-gnu");
        wire.extend(1u64.to_le_bytes());
        blob(&mut wire, &[7; 32]);
        // exports, tables, bindings, hooks, host entries, sizing
        wire.extend([0u8; 24]);
        wire
    }
    let image = || super::Image {
        reference: super::ImageRef {
            root_limit: 0,
            number: 2,
            identity: super::packed::UNREPORTED,
            build: None,
        },
        describe: None,
        packed: Some(stage(exports_only())),
        exec: Vec::new(),
    };

    let mut staged = image();
    staged.reported(&describe([5; 32])).unwrap();
    assert_ne!(staged.reference.identity, super::packed::UNREPORTED);
    assert_eq!(staged.describe.unwrap().digest, [5; 32]);

    let mut foreign = image();
    assert!(foreign.reported(&describe([6; 32])).is_err());
    assert_eq!(foreign.reference.identity, super::packed::UNREPORTED);
    assert!(foreign.describe.is_none());
}
