use super::driver::{DriverInputs, ProviderRecord};
use hirsel_cli_launcher::driver_release::Approval;
use hirsel_core_layout::driver_abi::inventory::ClosedType;
use hirsel_core_layout::driver_abi::{
    OperationSignature, ProviderAbi, ProviderBinding, ProviderInputDecl, ProviderOperationDecl,
    ProviderProtocolDecl,
};
use hirsel_rt_host::driver_host::{HostTypes, InstalledInput, InstalledProvider};

fn operation(key: &str) -> ProviderOperationDecl {
    ProviderOperationDecl {
        key: key.into(),
        module: "host_api".into(),
        function: key.into(),
        signature: OperationSignature {
            generics: vec![],
            params: vec![],
            result: "()".into(),
        },
        authority: vec![],
        origin: "host_api".into(),
        resources: vec!["request".into()],
        phases: vec!["serve".into()],
        pools: 1,
        effects: 0,
        abi_revision: 1,
    }
}

fn input(key: &str, name: &str, ty: u8) -> InstalledInput {
    InstalledInput {
        decl: ProviderInputDecl {
            key: key.into(),
            module: "host_api".into(),
            name: name.into(),
            binding: ProviderBinding::Named,
            abi: ProviderAbi::HandleV1,
        },
        ty: ClosedType(vec![ty]),
    }
}

pub(super) const PROVIDER_ROOT: [u8; 32] = [0x70; 32];

fn provider(keys: [&str; 2], inputs: [(&str, &str, u8); 2]) -> InstalledProvider {
    InstalledProvider {
        provider: "host_api".into(),
        root: PROVIDER_ROOT,
        protocol: ProviderProtocolDecl {
            version: 1,
            phases: vec!["install".into(), "serve".into()],
            resources: vec!["reply".into(), "request".into()],
        },
        operations: keys.map(operation).to_vec(),
        inputs: inputs.map(|(k, n, t)| input(k, n, t)).to_vec(),
        phases: vec!["serve".into(), "install".into()],
        resources: vec!["request".into(), "reply".into()],
    }
}

fn host() -> HostTypes {
    HostTypes {
        core: vec![ClosedType(vec![40]), ClosedType(vec![41])],
    }
}

pub(super) fn record() -> ProviderRecord {
    ProviderRecord::new(
        provider(
            ["write", "read"],
            [("seed", "Seed", 9), ("lamp", "Lamp", 8)],
        ),
        host(),
    )
    .unwrap()
}

/// The record is emitted in key order with each input beside its own type,
/// and only that one encoding reads back.
#[test]
fn a_provider_record_reads_back_only_in_its_one_canonical_encoding() {
    let record = record();
    let provider = &record.provider;
    let keys = |p: &InstalledProvider| -> Vec<String> {
        (p.operations.iter().map(|o| o.key.clone()))
            .chain(
                p.inputs
                    .iter()
                    .map(|i| format!("{}={:?}", i.decl.name, i.ty.0)),
            )
            .chain(p.phases.iter().cloned())
            .collect()
    };
    assert_eq!(
        keys(provider),
        ["read", "write", "Lamp=[8]", "Seed=[9]", "install", "serve"]
    );
    let bytes = record.encode();
    assert_eq!(ProviderRecord::decode(&bytes), Ok(record.clone()));

    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(ProviderRecord::decode(&trailing).is_err());
    assert!(ProviderRecord::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(ProviderRecord::decode(&bytes[1..]).is_err());

    let mut unsorted = record.clone();
    unsorted.provider.phases.reverse();
    assert!(ProviderRecord::decode(&unsorted.encode()).is_err());
    let mut unsorted = record.clone();
    unsorted.provider.operations.reverse();
    assert!(ProviderRecord::decode(&unsorted.encode()).is_err());

    let repeated = provider_with_repeated_operation();
    assert!(ProviderRecord::new(repeated, host()).is_err());

    // A host serves and permits only what the provider's protocol declares.
    let mut undeclared = record.provider.clone();
    undeclared.phases.push("preview".into());
    assert!(ProviderRecord::new(undeclared, host()).is_err());
    let mut undeclared = record.provider.clone();
    undeclared.resources.push("scratch".into());
    assert!(ProviderRecord::new(undeclared, host()).is_err());
}

fn provider_with_repeated_operation() -> InstalledProvider {
    provider(["read", "read"], [("seed", "Seed", 9), ("lamp", "Lamp", 8)])
}

/// Each input comes from its own flag: a missing one stays missing, and the
/// approval is the release identity's bytes in order.
#[test]
fn dev_reads_each_driver_input_from_its_own_flag_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("provider");
    std::fs::write(&path, record().encode()).unwrap();
    let release: [u8; 32] = std::array::from_fn(|i| i as u8);
    let hex = hirsel_core_ids::hex::encode(&release);

    let none = DriverInputs::read(None, None).unwrap();
    assert!(none.provider.is_none() && none.approval.is_none());
    let provider = DriverInputs::read(Some(&path), None).unwrap();
    assert_eq!(provider.provider, Some(record()));
    assert_eq!(provider.approval, None);
    let approval = DriverInputs::read(None, Some(&hex)).unwrap();
    assert_eq!(approval.provider, None);
    let both = DriverInputs::read(Some(&path), Some(&hex)).unwrap();
    assert_eq!(both.approval, Some(Approval(release)));

    assert!(DriverInputs::read(None, Some(&hex.to_uppercase())).is_err());
    assert!(DriverInputs::read(None, Some(&hex[2..])).is_err());
    std::fs::write(&path, b"not a record").unwrap();
    assert!(DriverInputs::read(Some(&path), None).is_err());
}
