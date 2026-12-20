//! Laws of dev driver release admission: the `lanterns` client of the host
//! laws is stored as a driver release recipe in a real code store, its module
//! is linked to a real file, and the release is admitted through
//! [`DevDriverAdmission::check`] and [`DevModule::bind_driver`] under an
//! [`Installation`] and an [`Approval`] that each come from their own source.

use super::boundary::*;
use super::boundary_laws::delivered;
use super::host_laws::{CLOCK, PROVIDER_ROOT, host, image, inventory, provider, ty};
use super::installed_laws::{approve, authority, from_release, installed};
use super::linked_laws::link_with;
use super::pooled::PoolError;
use super::pooled_laws::{Case, Reply, in_child};
use super::{
    AdmittedDriver, DriverAuthority, DriverRefusal, Installation, ReleaseRefusal, admit_release,
    release_of,
};
use crate::launcher::pack_host::{DevAdmission, DevDriverAdmission, DevDriverRefusal, DevModule};
use hirsel_code_admission::ObjectKind;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::host_op::DIR_READ_ONLY;
use hirsel_core_layout::driver_abi::inventory::{ClosedType, DriverInventory};
use hirsel_core_layout::driver_abi::release::DriverReleaseRecipe;
use hirsel_rt_host::driver_host::{AdmitError, HostTypes, LaunchOutcome};
use hirsel_rt_kernel::units::HostPool;
use std::path::{Path, PathBuf};

const PACKED: u64 = 1;

/// The client `producer` stored as a recipe in `code`, and its module, whose
/// header names `names` (the recipe's root when `None`), written beside it.
fn stored(code: &Path, producer: u8, names: Option<ContentHash>) -> (ContentHash, PathBuf) {
    stored_release(code, inventory(producer), names)
}

fn stored_release(
    code: &Path,
    inventory: DriverInventory,
    names: Option<ContentHash>,
) -> (ContentHash, PathBuf) {
    let bytes = DriverReleaseRecipe {
        inventory: inventory.clone(),
    }
    .encode()
    .unwrap();
    let root = CodeStore::new(code)
        .put(ObjectKind::Recipe, &bytes)
        .unwrap()
        .hash;
    let module = link_with(&image(&inventory, &["begin", "light"], 0, true), |m| {
        m.header.coreir = names.unwrap_or(root);
    });
    let path = code.join(format!("driver-{root}.mod"));
    std::fs::write(&path, module).unwrap();
    (root, path)
}

fn admit(
    code: &Path,
    (root, module): (ContentHash, PathBuf),
    authority: &DriverAuthority,
) -> Result<AdmittedDriver, DevDriverRefusal> {
    let admission = DevDriverAdmission::check(code, root, authority)?;
    let roots = ["begin".to_owned(), "light".to_owned()];
    DevModule::open(module)
        .unwrap()
        .bind_driver(admission, &roots, PACKED)
}

fn refused(error: AdmitError) -> DevDriverRefusal {
    DevDriverRefusal::Driver(DriverRefusal::Release(ReleaseRefusal::Admit(error)))
}

#[test]
fn a_dev_driver_release_is_refused_without_its_installed_provider_and_independent_approval() {
    let dir = tempfile::tempdir().unwrap();
    let code = dir.path();
    let client = stored(code, 21, None);
    let as_place = |hash| {
        DevAdmission::check(crate::fixtures::identity_for_test(), code.to_owned(), hash)
            .err()
            .unwrap()
    };
    assert!(as_place(client.0).contains("operator's approval"));
    let mut broken = DriverReleaseRecipe {
        inventory: inventory(21),
    }
    .encode()
    .unwrap();
    broken.pop();
    let bad = CodeStore::new(code)
        .put(ObjectKind::Recipe, &broken)
        .unwrap();
    assert_eq!(as_place(bad.hash), r#"Malformed("count past the end")"#);
    let release = inventory(21);
    let genuine = installed(provider());
    let approved = approve(&release, &genuine);
    let check = |authority: DriverAuthority| {
        DevDriverAdmission::check(code, client.0, &authority).map(|_| ())
    };

    // The valid control: the installed record and the operator's approval.
    assert_eq!(
        check(authority(Some(genuine.clone()), Some(approved))),
        Ok(())
    );
    assert_eq!(
        check(authority(None, Some(approved))),
        Err(DevDriverRefusal::Driver(DriverRefusal::NoInstallation))
    );
    assert_eq!(
        check(authority(Some(genuine.clone()), None)),
        Err(DevDriverRefusal::Driver(DriverRefusal::NoApproval))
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

    // A module that names another release is not bound to this admission.
    let foreign = stored(code, 21, Some(ContentHash([9; 32])));
    let foreign = (client.0, foreign.1);
    assert!(matches!(
        admit(code, foreign, &authority(Some(genuine), Some(approved))),
        Err(DevDriverRefusal::Module(_))
    ));
}

/// A driver names its provider by a dependency alias, which resolves to one
/// package content root. An installed provider under the same alias, version
/// and declarations but another content root is another provider: the
/// release is refused before any guest code runs, even under an approval the
/// operator issued for that installation, and the matching root admits.
#[test]
fn a_dev_driver_release_whose_provider_alias_names_another_content_root_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let code = dir.path();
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
            code,
            stored_release(code, release.clone(), None),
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
fn a_dev_driver_release_takes_its_core_grants_only_from_host_types_outside_its_approval() {
    let dir = tempfile::tempdir().unwrap();
    let code = dir.path();
    let genuine = installed(provider());
    let approved = approve(&inventory(21), &genuine);
    let under = |host: HostTypes| {
        let installation = Installation::new(provider(), host);
        assert_eq!(installation.evidence(), genuine.evidence());
        admit(
            code,
            stored(code, 21, None),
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

fn dev_launch(pool: &HostPool) {
    let dir = tempfile::tempdir().unwrap();
    let code = dir.path();
    let release = inventory(21);
    let installation = installed(provider());
    let approval = approve(&release, &installation);
    let admitted = admit(
        code,
        stored(code, 21, None),
        &authority(Some(installation), Some(approval)),
    )
    .unwrap();
    let boundary = DriverBoundary::default();
    let fixtures = delivered(21);

    let mut case = Case::new(pool, &boundary, &fixtures, 1, "light");
    case.admitted = Some(&admitted);
    let run = case.run(Box::new(|_| Reply::Ok)).unwrap();
    assert_eq!(run.outcome, LaunchOutcome::<PoolError>::Finished(Ok(())));
    let words = run.called.unwrap().words;
    assert_eq!(words, [1 | DIR_READ_ONLY, run.word.unwrap()]);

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

#[test]
fn a_dev_driver_release_admitted_under_its_installation_and_approval_runs_its_root_in_the_pool() {
    in_child(
        "driver_release::dev_module_laws::a_dev_driver_release_admitted_under_its_installation_and_approval_runs_its_root_in_the_pool",
        dev_launch,
    );
}
