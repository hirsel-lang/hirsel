use super::*;
use crate::operator::{
    AppScope, CatalogStore, ClassCeiling, Disposal, InstallPublication, InstallRelease,
    InstallationReceipt, PermissionMember, PermissionProjection, StackChild, StackSelection,
};
use std::cell::Cell;

fn fixture() -> (HubTarget, AppPermissions, InstallPlan) {
    let line = ClassLine {
        param: "items".into(),
        code: Code::Published(vec![], 3),
        ceiling: ClassCeiling {
            other: vec![],
            cores: None,
            front: None,
        },
        children: 2,
        memory: None,
        retire: Disposal::Keep,
        room: None,
        fork: None,
        origin: None,
        asset_bytes: 0,
        net_allowances: None,
        delegation: None,
    };
    let target = HubTarget {
        manager_alias: "site".into(),
        revision: vec![2; 32],
        group: format!("app-{}-hub", "01".repeat(16)),
        birth: 4,
        activation: 5,
        store_id: CatalogStore { hi: 1, lo: 2 },
        class_birth: 3,
        retirement_revision: 1,
        ceiling: vec![6; 32],
        line,
    };
    let offer = PermissionOffer {
        key: "accept".into(),
        member: "hub".into(),
        interface: "inbox".into(),
        identity: b"main/accept".to_vec(),
        kind: PermissionKind::Transact,
        recovery: Some(PermissionRecovery::Recovered),
        args_fp: 123,
        result_fp: 456,
        args_max: 65536,
        reply_max: 8192,
        review: "Queue one publication".into(),
    };
    let scope = AppScope {
        tenant: "test".into(),
        alias: "site".into(),
        install_id: vec![1; 16],
        revision: target.revision.clone(),
        root: vec![3; 32],
        release: None,
        member: "hub".into(),
        birth: 4,
        activation: 5,
        generation: 6,
        digest: vec![7; 32],
    };
    let page = AppPermissions {
        version: 1,
        scope,
        projection: PermissionProjection {
            version: 1,
            member: PermissionMember {
                member: "hub".into(),
                n_place: 1048576,
                executable: vec![8; 32],
                revision: vec![9; 32],
                release: vec![],
            },
            offers: vec![offer.clone()],
            digest: vec![7; 32],
        },
    };
    let install = InstallPlan {
        tenant: "test".into(),
        alias: "notes".into(),
        install_id: vec![10; 16],
        operation: vec![11; 16],
        root: vec![12; 32],
        declarations: vec![13; 32],
        release: Some(InstallRelease {
            lineage: vec![14; 32],
            scoped_name: "pkg.example/team/notes".into(),
            version: "1.0.0".into(),
            mapping: vec![15; 32],
        }),
        evidence: vec![16; 32],
        bindings: vec![],
        members: vec![],
        permissions: vec![offer],
        transfer: None,
        rollback: None,
        publications: vec![InstallPublication {
            hub: "hub".into(),
            param: "items".into(),
            tree: vec![17; 32],
            assets: Some(vec![18; 32]),
            member_key: "notes".into(),
            permissions: vec![],
        }],
        sites: vec![],
        attachment: None,
        decision: vec![],
    };
    (target, page, install)
}

fn settings(action: &str) -> Vec<String> {
    let (_, page, _) = fixture();
    let o = &page.projection.offers[0];
    let select = AppSelection {
        scope: page.scope,
        key: o.key.clone(),
        interface: o.interface.clone(),
        identity: o.identity.clone(),
    };
    vec![
        format!("deploy.attach.hub.items=site,01,{action}"),
        format!(
            "deploy.manager={:032x}/{}",
            42,
            hex::encode(&select.encode())
        ),
    ]
}

#[test]
fn action_requires_an_interface_and_explicit_upgrade_disposition() {
    let mut args = settings("create");
    args.pop();
    assert!(Request::parse(&mut args, false).is_err());
    let mut args = settings("create");
    args.push(args[0].clone());
    assert!(Request::parse(&mut args, false).is_err());
    for invalid in [
        "create",
        "upgrade",
        "upgrade,",
        "retire,release",
        "upgrade,cancel,empty",
    ] {
        assert!(Request::parse(&mut settings(invalid), true).is_err());
    }
    let req = Request::parse(&mut settings("upgrade,empty"), true)
        .unwrap()
        .unwrap();
    assert_eq!(req.fates, Some(Fates::default()));
    let req = Request::parse(&mut settings("retire"), true)
        .unwrap()
        .unwrap();
    assert!(req.retire && req.fates.is_none());
}

fn prepare(
    target: &HubTarget,
    page: &AppPermissions,
    install: &InstallPlan,
) -> Result<Decision, Failure> {
    let mut report = json!({});
    let req = Request::parse(&mut settings("create"), false)?.unwrap();
    req.prepare(
        42,
        |ask| {
            Ok(match ask {
                Ask::HubTarget(..) => Answer::HubTarget(target.clone()),
                Ask::AppPermissions(..) => Answer::AppPermissions(Some(page.clone())),
                _ => panic!("only observation is allowed during review"),
            })
        },
        &[fixture().0.line],
        install.clone(),
        None,
        None,
        &mut report,
    )
}

#[test]
fn manager_must_match_owner_selection_class_and_signed_offer() {
    let (mut target, mut page, mut install) = fixture();
    let plan = prepare(&target, &page, &install).unwrap().plan;
    assert!(plan.roots.is_empty() && plan.parallel == 0);
    let intent = plan.installation.as_ref().unwrap();
    assert!(intent.members.is_empty() && intent.permissions.is_empty() && intent.sites.is_empty());
    assert_eq!(intent.publications, install.publications);
    assert_eq!(intent.attachment.as_ref().unwrap().target, target);
    let digest = plan.installation_decision(0, 42);
    assert_ne!(digest, plan.installation_decision(0, 43));
    let mut changed = plan.clone();
    changed.installation.as_mut().unwrap().publications[0].tree[0] ^= 1;
    assert_ne!(digest, changed.installation_decision(0, 42));
    target.line.children += 1;
    assert!(prepare(&target, &page, &install).is_err());
    target.line.children -= 1;
    page.scope.generation += 1;
    assert!(prepare(&target, &page, &install).is_err());
    page.scope.generation -= 1;
    install.permissions[0].review.push('!');
    assert!(prepare(&target, &page, &install).is_err());
    install.permissions[0].recovery = Some(PermissionRecovery::Unrecovered);
    page.projection.offers = install.permissions.clone();
    assert!(prepare(&target, &page, &install).is_err());
    page.projection.offers.clear();
    assert!(prepare(&target, &page, &install).is_err());
}

#[test]
fn lost_save_reply_reconciles_without_resubmitting_and_requires_a_live_child() {
    let (target, page, install) = fixture();
    let decision = prepare(&target, &page, &install).unwrap();
    let plan = decision.plan.installation.as_ref().unwrap();
    let revision = vec![22; 32];
    let saved = Cell::new(false);
    let settled = Cell::new(false);
    let available = Cell::new(false);
    let exchange = |ask| {
        Ok(match ask {
            Ask::Installation(..) => {
                Answer::Installation(saved.get().then(|| InstallationReceipt {
                    revision: revision.clone(),
                    plan: plan.clone(),
                    floor: plan.release.clone(),
                    settled: settled.get(),
                }))
            }
            Ask::HubInstall(submitted) => {
                assert_eq!(submitted, decision.plan);
                assert!(!saved.replace(true));
                return Err(Failure::damaged("lost reply"));
            }
            Ask::StackChild(head, None) => {
                assert_eq!(head, revision);
                if !available.get() {
                    return Ok(Answer::StackChild(None, None, None));
                }
                let child = StackChild {
                    revision: head,
                    hub: target.group.clone(),
                    hub_birth: target.birth,
                    hub_activation: target.activation,
                    dependency: vec![1; 32],
                    publication: Some(plan.operation.clone()),
                    member_key: "notes".into(),
                    offer_digest: vec![2; 32],
                    param: "items".into(),
                    class_birth: target.class_birth,
                    ceiling: target.ceiling.clone(),
                    child: crate::launcher::session::Group {
                        name: "child".into(),
                        incarnation: 25,
                    },
                    key: vec![1],
                    activation: 0,
                    request: vec![3; 32],
                    template: vec![4; 32],
                    assets: Some(vec![18; 32]),
                    fates: None,
                };
                Answer::StackChild(
                    Some(child),
                    None,
                    Some(StackSelection {
                        incarnation: 25,
                        activation: 26,
                        assembly: vec![5; 32],
                        generation: Some(1),
                    }),
                )
            }
            Ask::ObserveGroup(name) => Answer::Precondition(Precondition {
                name,
                generation: 25,
                predecessor: Some(26),
                assembly: vec![5; 32],
                store_id: Some(CatalogStore { hi: 27, lo: 28 }),
                policy_digest: vec![6; 32],
            }),
            _ => panic!("unexpected manager action"),
        })
    };
    let run = || {
        let mut env = Envelope::read("deploy");
        env.set_operation(json!({}));
        decision.reconcile(exchange, json!({}), &mut env)?;
        Ok::<_, Failure>(env)
    };
    assert!(run().is_err());
    let pending = run().unwrap();
    assert_eq!(pending.exit, 75);
    assert_eq!(pending.result_ref()["settled"], false);
    assert_eq!(pending.result_ref()["revision"], hex::encode(&revision));
    settled.set(true);
    assert!(run().is_err());
    available.set(true);
    let done = run().unwrap();
    assert_eq!(done.outcome.kind, "Installed");
    assert_eq!(done.result_ref()["child"]["birth"], 25);
}
