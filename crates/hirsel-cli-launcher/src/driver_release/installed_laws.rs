use super::boundary::*;
use super::host_laws::{CLOCK, PROVIDER_ROOT, host, image, inventory, provider, ty};
use super::{
    AdmittedDriver, DriverAuthority, DriverRefusal, Installation, ReleaseRefusal, admit_release,
    release_of,
};
use hirsel_core_layout::driver_abi::ProviderProtocolDecl;
use hirsel_core_layout::driver_abi::inventory::{Call, ClosedType, DriverInventory};
use hirsel_rt_host::driver_host::{AdmitError, HostTypes, InstalledProvider, LaunchOutcome};

const PACKED: u64 = 1;

/// The operator's record for `inventory` under `installation`.
pub(super) fn approve(inventory: &DriverInventory, installation: &Installation) -> Approval {
    Approval(release_of(inventory, installation.evidence()).unwrap())
}

pub(super) fn installed(provider: InstalledProvider) -> Installation {
    Installation::new(provider, host())
}

pub(super) fn authority(
    installation: Option<Installation>,
    approval: Option<Approval>,
) -> DriverAuthority {
    DriverAuthority {
        installation,
        approval,
    }
}

fn admit(
    release: &DriverInventory,
    authority: &DriverAuthority,
) -> Result<AdmittedDriver, DriverRefusal> {
    let vouched = authority.vouch(release)?;
    let linked = super::boundary_laws::Delivered::linked(
        release,
        &image(release, &["begin", "light"], 0, true),
    );
    AdmittedDriver::admit(
        release,
        vouched,
        (linked.module, linked.digest),
        linked.served,
        PACKED,
    )
}

fn refused(error: AdmitError) -> DriverRefusal {
    DriverRefusal::Release(ReleaseRefusal::Admit(error))
}

/// A provider record rebuilt from what the release itself declares: its
/// protocol's provider, its imports as operations that run anywhere and every
/// Host export as a phase.
pub(super) fn from_release(inventory: &DriverInventory) -> InstalledProvider {
    let genuine = provider();
    let protocol = inventory.protocol.as_ref().unwrap();
    let template = &genuine.operations[0];
    let mut phases: Vec<String> = (inventory.exports.iter())
        .filter(|e| e.call == Call::Host)
        .map(|e| e.key.clone())
        .collect();
    phases.sort();
    let resources = genuine.protocol.resources.clone();
    InstalledProvider {
        provider: protocol.provider.clone(),
        root: protocol.root,
        protocol: ProviderProtocolDecl {
            version: protocol.version,
            phases: phases.clone(),
            resources: resources.clone(),
        },
        operations: (inventory.imports.iter())
            .map(|import| {
                let mut operation = template.clone();
                operation.key = import.operation.clone();
                operation.abi_revision = import.abi_revision;
                operation.phases = phases.clone();
                operation.pools = u64::MAX;
                operation.resources = resources.clone();
                operation
            })
            .collect(),
        inputs: genuine.inputs,
        phases,
        resources,
    }
}

#[test]
fn a_driver_release_is_refused_without_its_installed_provider_and_independent_approval() {
    let release = inventory(21);
    let genuine = installed(provider());
    assert_eq!(
        hirsel_core_ids::hex::encode(&genuine.evidence().0),
        "8a53564002ab37a7ac47e4b606baa5f9f3164fec529141935668a0865510c86e"
    );
    let approved = approve(&release, &genuine);
    let check = |authority: DriverAuthority| authority.vouch(&release).map(|_| ());

    // The valid control: the installed record and the operator's approval.
    assert_eq!(
        check(authority(Some(genuine.clone()), Some(approved))),
        Ok(())
    );
    assert_eq!(
        check(authority(None, Some(approved))),
        Err(DriverRefusal::NoInstallation)
    );
    assert_eq!(
        check(authority(Some(genuine.clone()), None)),
        Err(DriverRefusal::NoApproval)
    );
    // An approval of another client's release does not carry over.
    let other = approve(&inventory(22), &genuine);
    assert_eq!(
        check(authority(Some(genuine.clone()), Some(other))),
        Err(refused(AdmitError::Release))
    );
    // A provider record rebuilt from the release, or the installed record
    // widened after approval, is another installation.
    let forged = installed(from_release(&release));
    assert_eq!(
        check(authority(Some(forged), Some(approved))),
        Err(refused(AdmitError::Release))
    );
    let mut widened = provider();
    widened.operations[0].pools = u64::MAX;
    assert_eq!(
        check(authority(Some(installed(widened)), Some(approved))),
        Err(refused(AdmitError::Release))
    );
    // An approval issued under the record itself still refuses a release
    // whose declared import the record serves at another revision, or whose
    // protocol names another provider.
    let mut stale = provider();
    stale.operations[0].abi_revision = 2;
    let stale = installed(stale);
    assert_eq!(
        check(authority(
            Some(stale.clone()),
            Some(approve(&release, &stale))
        )),
        Err(refused(AdmitError::Import("lanterns.glow".into())))
    );
    let mut beacons = provider();
    beacons.provider = "beacons".into();
    let beacons = installed(beacons);
    assert_eq!(
        check(authority(
            Some(beacons.clone()),
            Some(approve(&release, &beacons))
        )),
        Err(refused(AdmitError::Protocol))
    );
}

/// A driver names its provider by a dependency alias, which resolves to one
/// package content root. An installed provider under the same alias, version
/// and declarations but another content root is another provider: the
/// release is refused before any guest code runs, even under an approval the
/// operator issued for that installation, and the matching root admits.
#[test]
fn a_driver_release_whose_provider_alias_names_another_content_root_is_refused() {
    let release = inventory(21);
    assert_eq!(release.protocol.as_ref().unwrap().root, PROVIDER_ROOT);
    let genuine = installed(provider());
    let mut substitute = provider();
    substitute.root = [0x71; 32];
    let substitute = installed(substitute);
    assert_ne!(substitute.evidence(), genuine.evidence());
    let bind = |release: &DriverInventory, installation: &Installation| {
        let approval = approve(release, installation);
        admit(
            release,
            &authority(Some(installation.clone()), Some(approval)),
        )
        .map(|_| ())
    };

    assert_eq!(bind(&release, &genuine), Ok(()));
    assert_eq!(
        bind(&release, &substitute),
        Err(refused(AdmitError::ProviderRoot))
    );
    // A release whose alias resolved to another root against the genuine
    // installation.
    let mut aliased = inventory(21);
    aliased.protocol.as_mut().unwrap().root = [0x71; 32];
    assert_eq!(
        bind(&aliased, &genuine),
        Err(refused(AdmitError::ProviderRoot))
    );
    assert_eq!(bind(&aliased, &substitute), Ok(()));

    // The runtime host's own admission refuses it too, past the launcher.
    let image = image(&release, &["begin", "light"], 0, true);
    let under = |installation: &Installation| {
        admit_release(
            &release.encode().unwrap(),
            installation.evidence(),
            approve(&release, installation).0,
            installation.provider().clone(),
            installation.host(),
            &image,
        )
        .map(|_| ())
    };
    assert_eq!(under(&genuine), Ok(()));
    assert_eq!(
        under(&substitute),
        Err(ReleaseRefusal::Admit(AdmitError::ProviderRoot))
    );
}

/// The host's closed grant types decide whether a slot is a core grant and
/// lie outside the approved evidence: one approval admits the release only
/// while every core slot's closed type is one the host supplies.
#[test]
fn a_driver_release_takes_its_core_grants_only_from_host_types_outside_its_approval() {
    let genuine = installed(provider());
    let approved = approve(&inventory(21), &genuine);
    let under = |host: HostTypes| {
        let installation = Installation::new(provider(), host);
        assert_eq!(installation.evidence(), genuine.evidence());
        admit(
            &inventory(21),
            &authority(Some(installation), Some(approved)),
        )
        .map(|_| ())
    };
    let origin = |slot: &str| Err(refused(AdmitError::InputOrigin(slot.into())));

    assert_eq!(under(host()), Ok(()));
    assert_eq!(under(HostTypes::default()), origin("dir"));
    let mut missing = host();
    missing.core.retain(|t| *t != ty(CLOCK));
    assert_eq!(under(missing), origin("ticks"));
    let mut respelled = host();
    respelled.core[0] = ClosedType(b"Dir".to_vec());
    assert_eq!(under(respelled), origin("dir"));
}

#[test]
fn an_installed_driver_runs_its_host_root_and_keeps_public_closed() {
    let release = inventory(21);
    let installation = installed(provider());
    let approval = approve(&release, &installation);
    let admitted = admit(&release, &authority(Some(installation), Some(approval))).unwrap();
    let boundary = DriverBoundary::default();
    let mut guest = super::boundary_laws::Guest::default();
    let run = boundary
        .launch(
            admitted.start(1, Invocation::Host("light")),
            &Default::default(),
            hirsel_rt_host::driver_host::Pins::new(|| {}),
            &mut guest,
        )
        .unwrap();
    assert_eq!(run.outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(guest.calls, ["input dir", "input lamp", "run"]);
    assert_eq!(guest.target, Some(("light".into(), 2)));

    // A public caller of the admitted release stays at the closed gate.
    let mut guest = super::boundary_laws::Guest::default();
    assert_eq!(
        boundary
            .launch(
                admitted.start(2, Invocation::Public("sum")),
                &Default::default(),
                hirsel_rt_host::driver_host::Pins::new(|| {}),
                &mut guest,
            )
            .err(),
        Some(LaunchRefusal::PublicClosed)
    );
    assert!(guest.calls.is_empty());
}
