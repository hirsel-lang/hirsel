use super::MockHost;
use crate::operator_cli::{
    finite::{Envelope, Failure},
    topology,
};

fn blocker(mut env: Envelope, failure: Failure, reason: &str, action: &str) {
    let message = failure.to_string();
    assert!(message.starts_with(&format!("{reason}: ")), "{message}");
    assert_eq!(failure.diagnostics[0].message, message);
    let exit = failure.exit_code();
    env.fail(failure);
    topology::children_text(&mut env);
    topology::explain(&mut env);
    assert_eq!(env.exit, exit);
    assert_eq!(
        serde_json::to_value(&env).unwrap()["error"]["message"],
        message
    );
    assert!(env.human().contains(&format!("blocker {reason}: {action}")));
}

#[test]
fn fleet_refusal_distinguishes_contact_and_operator_from_recovery() {
    use crate::operator::{Answer, Ask, Class};
    let host = MockHost::new();
    let app = host.app_release(&[("seat".into(), host.recipe("seat", 0).to_string())]);
    for (before_save, answer, reason, action) in [
        (
            false,
            None,
            "NoPermittedPath",
            "approve a network or transit profile",
        ),
        (
            true,
            None,
            "NoPermittedPath",
            "approve a network or transit profile",
        ),
        (
            false,
            Some(Answer::Catalog(host.hi, host.lo ^ 1)),
            "CatalogChanged",
            "plan again",
        ),
        (
            false,
            Some(Answer::Error(
                Class::Denied,
                "operator key is not enrolled".into(),
            )),
            "OperatorRequired",
            "authenticate as an enrolled operator",
        ),
    ] {
        std::thread::scope(|scope| {
            let client = scope.spawn(|| host.deploy_and_wake(&app, &[]));
            if before_save {
                host.existing("seat");
            }
            let (mut socket, _) = host.listener.accept().unwrap();
            assert_eq!(MockHost::read_ask(&mut socket).0, Ask::Identify);
            if let Some(reply) = answer {
                MockHost::write_ans(&mut socket, reply);
            }
            drop(socket);
            let (env, result) = client.join().unwrap();
            assert!(host.try_accept().is_none());
            assert_eq!(
                env.outcome.effect,
                crate::operator_cli::finite::Effect::None
            );
            blocker(env, result.unwrap_err(), reason, action);
        });
    }
}

#[test]
fn fleet_preview_never_submits_and_changed_review_cannot_apply() {
    let host = MockHost::new();
    let mut app = host.app_release(&[("seat".into(), host.recipe("seat", 0).to_string())]);
    let path = host.root.join("plan.json");
    let preview = || {
        std::thread::scope(|scope| {
            let client = scope.spawn(|| {
                host.deploy_and_wake(&app, &["--plan", "--plan-out", path.to_str().unwrap()])
            });
            host.existing("seat");
            let extra = host.try_accept().map(|(_, ask, _)| ask);
            let (env, result) = client.join().unwrap();
            assert!(extra.is_none(), "preview submitted {extra:?}");
            result.unwrap();
            assert_eq!(env.outcome.kind, "Planned");
            assert_eq!(
                env.outcome.effect,
                crate::operator_cli::finite::Effect::None
            );
            let digest = env.result_ref()["review_digest"].clone();
            assert_eq!(digest.as_str().unwrap().len(), 64);
            digest
        })
    };
    assert_eq!(preview(), preview());
    let original = app.bound[0].1.clone();
    app.bound[0].1 = host.recipe("seat", 1).to_string();
    std::thread::scope(|scope| {
        let client = scope
            .spawn(|| host.deploy_and_wake(&app, &["--approve", &format!("@{}", path.display())]));
        while let Some((mut socket, ask, _)) = host.try_accept() {
            use crate::operator::{Answer, Ask, Precondition};
            let Ask::ObserveGroup(name) = ask else {
                panic!("stale capture submitted {ask:?}")
            };
            MockHost::write_ans(
                &mut socket,
                Answer::Precondition(Precondition {
                    name,
                    generation: 5,
                    predecessor: Some(1),
                    assembly: vec![0x11; 32],
                    store_id: None,
                    policy_digest: vec![0x22; 32],
                }),
            );
        }
        let (env, result) = client.join().unwrap();
        blocker(env, result.unwrap_err(), "StalePlan", "plan again");
    });
    app.bound[0].1 = original;
    std::thread::scope(|scope| {
        use crate::operator::{Answer, Ask, Class};
        let client = scope
            .spawn(|| host.deploy_and_wake(&app, &["--approve", &format!("@{}", path.display())]));
        host.existing("seat");
        let (mut socket, ask, _) = host.accept();
        assert!(matches!(ask, Ask::DeploymentSave(_)));
        // A valid client-side review cannot turn a Catalog refusal into approval.
        MockHost::write_ans(
            &mut socket,
            Answer::Error(Class::Conflict, "independent refusal".into()),
        );
        let (env, result) = client.join().unwrap();
        assert!(host.try_accept().is_none());
        let failure = result.unwrap_err();
        assert_eq!(failure.to_string(), "StalePlan: independent refusal");
        blocker(env.clone(), failure, "StalePlan", "plan again");
        assert_eq!(
            env.outcome.effect,
            crate::operator_cli::finite::Effect::None
        );
    });
}

#[test]
fn fleet_lost_child_reconciles_before_another_submission() {
    use crate::{launcher::session::Wire, operator::*};
    use hirsel_core_ids::hex;
    use sha2::{Digest, Sha256};
    let host = MockHost::new();
    let app = host.app_release(
        &["alpha", "beta"].map(|name| (name.into(), host.recipe(name, 0).to_string())),
    );
    let request = hex::encode(&crate::operator_cli::request_id(None).unwrap());
    let (published, publications) = std::sync::mpsc::channel();
    let deploy = || {
        crate::operator_cli::receipt::fleet::PERSISTED
            .with(|observer| observer.set(published.clone()).unwrap());
        host.deploy_and_wake(&app, &["--request-id", &request])
    };
    std::thread::scope(|scope| {
        let client = scope.spawn(deploy);
        host.existing("alpha");
        host.existing("beta");
        let (mut socket, ask, _) = host.accept();
        let Ask::DeploymentSave(plan) = ask else {
            panic!("expected DeploymentSave")
        };
        let path = hirsel_cli_launcher::operator_cli::receipt::operations_dir()
            .unwrap()
            .join(format!("deployment-{request}.json"));
        let original = std::fs::read(&path).expect("durable map precedes first DeploymentSave");
        let issued = std::fs::read(path.with_extension("issued")).expect("missing issued marker");
        assert_eq!(
            serde_json::from_slice::<String>(&issued).unwrap(),
            hex::encode(&Sha256::digest(original.strip_suffix(b"\n").unwrap()))
        );
        let mut persisted: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let publication = publications
            .try_recv()
            .expect("DeploymentSave before publication");
        assert_eq!(publication, persisted);
        // A second independent Catalog can serve the same group names. Its
        // pin, predecessor, capabilities and role are still review inputs.
        let state = host.root.join("state");
        let (limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
        let bounds = crate::operator_cli::bounds::to_wire(&limits, policy, &state).unwrap();
        let mut reviewed =
            crate::operator_cli::receipt::fleet::Review::new(&hex::decode(&request).unwrap());
        let issuer = (u128::from(host.hi) << 64) | u128::from(host.lo);
        reviewed.revision(issuer, &bounds, &plan).unwrap();
        assert_eq!(
            publication,
            serde_json::to_value(reviewed.finish()).unwrap()
        );
        let mut a = plan.clone();
        let mut b = plan.clone();
        a.roots.truncate(1);
        b.roots.remove(0);
        let review = |catalog: u128, bounds_b: &Bounds, second: &DeploymentPlan| {
            let mut review =
                crate::operator_cli::receipt::fleet::Review::new(&hex::decode(&request).unwrap());
            review.revision(41, &bounds, &a).unwrap();
            review.revision(catalog, bounds_b, second).unwrap();
            review.finish()
        };
        let approved = review(42, &bounds, &b);
        let wrong_catalog = approved.child_id(41, 1, "beta").unwrap_err();
        assert!(wrong_catalog.to_string().starts_with("CatalogChanged: "));
        assert_eq!(approved.child_id(42, 1, "beta").unwrap().len(), 16);
        assert_ne!(
            approved.review_digest,
            review(43, &bounds, &b).review_digest
        );
        let mut other = bounds.clone();
        other.state.push_str("/another-path");
        assert_eq!(approved.review_digest, review(42, &other, &b).review_digest);
        other.recipe_bytes -= 1;
        assert_ne!(approved.review_digest, review(42, &other, &b).review_digest);
        let mut changed = b.clone();
        changed.roots[0].job = true;
        assert_ne!(
            approved.review_digest,
            review(42, &bounds, &changed).review_digest
        );
        let mut begin = Ask::decode(&b.roots[0].begin).unwrap();
        let Ask::Begin(_, subject, ..) = &mut begin else {
            panic!()
        };
        subject.predecessor = Some(2);
        changed.roots[0] = crate::operator_cli::revision::member(&begin, vec![], false);
        assert_ne!(
            approved.review_digest,
            review(42, &bounds, &changed).review_digest
        );
        let mut hash = Sha256::new();
        let domain = b"hirsel.host.deployment.plan.v1";
        hash.update((domain.len() as u32).to_le_bytes());
        hash.update(domain);
        hash.update(host.hi.to_le_bytes());
        hash.update(host.lo.to_le_bytes());
        hash.update(plan.encode());
        let revision = hash.finalize().to_vec();
        let mut rows: Vec<_> = plan
            .roots
            .iter()
            .map(|root| {
                let Ask::Begin(id, subject, ..) = Ask::decode(&root.begin).unwrap() else {
                    panic!()
                };
                DeploymentReceipt {
                    name: subject.name,
                    request: id,
                    intent_digest: root.intent_digest.clone(),
                    held_digest: None,
                    approved_digest: None,
                    phase: None,
                    predecessor: None,
                    candidate: None,
                    selected: None,
                    readiness: DeploymentReadiness::MemberCold,
                    blocked: vec![],
                    job: None,
                    dispatch_failure: None,
                }
            })
            .collect();
        assert_ne!(rows[0].request, rows[1].request);
        MockHost::write_ans(&mut socket, Answer::DeploymentSaved(revision.clone()));
        let (mut socket, ask, _) = host.accept();
        assert_eq!(ask, Ask::DeploymentStatus(revision.clone()));
        MockHost::write_ans(
            &mut socket,
            Answer::DeploymentStatus(revision.clone(), true, rows.clone()),
        );
        let (socket, ask, _) = host.accept();
        assert_eq!(ask.encode(), plan.roots[0].begin);
        rows[0].phase = Some(Phase::Installed(
            2,
            vec![0x99; 32],
            Report {
                pause: Pause::NotStarted,
                fetch_ns: None,
                assemble_ns: None,
                work: None,
                preview: Preview::default(),
            },
        ));
        drop(socket); // The commit survived, the reply did not.
        let (env, result) = client.join().unwrap();
        blocker(
            env.clone(),
            result.unwrap_err(),
            "OutcomeUnknown",
            "resume with the original --request-id",
        );
        assert!(host.try_accept().is_none());
        let children = &env.operation.as_ref().unwrap()["children"];
        assert_eq!(children[0]["request"], hex::encode(&rows[0].request));
        assert_eq!(children[1]["request"], hex::encode(&rows[1].request));
        assert_eq!(&persisted["children"], children);
        // Fault: substitute a fresh child on restart. No host call is permitted.
        persisted["children"][0]["request"] =
            hex::encode(&crate::operator_cli::request_id(None).unwrap()).into();
        std::fs::write(&path, serde_json::to_vec(&persisted).unwrap()).unwrap();
        let client = scope.spawn(deploy);
        assert!(host.try_accept().is_none());
        assert!(
            client
                .join()
                .unwrap()
                .1
                .unwrap_err()
                .to_string()
                .contains("OutcomeUnknown")
        );
        std::fs::remove_file(&path).unwrap();
        let client = scope.spawn(deploy);
        assert!(host.try_accept().is_none());
        assert!(
            client
                .join()
                .unwrap()
                .1
                .unwrap_err()
                .to_string()
                .contains("OutcomeUnknown")
        );
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .unwrap()
            .write_all(&original)
            .unwrap();
        rows[1].blocked.push(DeploymentDependency {
            group: "alpha".into(),
            condition: DeploymentCondition::DependencyHealthy,
            optional: false,
        });
        let client = scope.spawn(deploy);
        let (mut socket, ask, _) = host.accept();
        assert_eq!(ask, Ask::DeploymentStatus(revision.clone()));
        MockHost::write_ans(&mut socket, Answer::DeploymentStatus(revision, true, rows));
        let extra = host.try_accept().map(|(_, ask, _)| ask);
        assert!(
            extra.is_none(),
            "replayed a committed or held child: {extra:?}"
        );
        let (env, result) = client.join().unwrap();
        result.unwrap();
        assert_eq!(env.exit, 75);
        assert_eq!(env.result_ref()["roots"][0]["outcome"]["kind"], "Installed");
        assert_eq!(env.result_ref()["roots"][1]["blocked"][0], "alpha");
        assert!(
            publications.try_recv().is_err(),
            "resume republished the map"
        );
        assert_eq!(
            std::fs::read(path.with_extension("issued")).unwrap(),
            issued
        );
        assert_eq!(
            &publication["children"],
            &env.operation.as_ref().unwrap()["children"]
        );
        assert_eq!(
            env.outcome.effect,
            crate::operator_cli::finite::Effect::Partial
        );
    });
}

#[test]
fn recording_and_replay_refuse_before_revision_effects() {
    const CHILD: &str = "HIRSEL_TEST_REVISION_RECORDING";
    if std::env::var_os(CHILD).is_some() {
        let host = MockHost::new();
        let app = host.app_release(&[("seat".into(), host.recipe("seat", 0).to_string())]);
        let path = host.root.join("plan.json");
        std::thread::scope(|scope| {
            let client = scope.spawn(|| {
                host.deploy_and_wake(&app, &["--plan", "--plan-out", path.to_str().unwrap()])
            });
            assert!(host.try_accept().is_none(), "unexpected Catalog request");
            let (env, result) = client.join().unwrap();
            assert_eq!(result.unwrap_err().field(), Some("recording"));
            assert_eq!(
                env.outcome.effect,
                crate::operator_cli::finite::Effect::None
            );
            assert!(!path.exists());
            assert!(
                !hirsel_cli_launcher::operator_cli::receipt::operations_dir()
                    .unwrap()
                    .exists()
            );
        });
        return;
    }
    for flag in ["HIRSEL_RECORD", "HIRSEL_RECORD_ID", "HIRSEL_REPLAY"] {
        let root = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(CHILD, "1")
            .env(flag, "1")
            .env("XDG_STATE_HOME", root.path())
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{flag}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn host_deploy_refuses_multi_region_intent_before_contact() {
    use crate::operator_cli::app_fixture::{Member, workspace};
    let host = MockHost::new();
    let dir = host.root.join("spread");
    workspace(
        &dir,
        &[Member::plain("seat")],
        &[
            "app.host(seat)".into(),
            r#"app.placement(seat, "fr-par")"#.into(),
            r#"app.placement(seat, "nl-ams")"#.into(),
        ],
    );
    let release = super::Release {
        dir,
        bound: vec![("seat".into(), host.recipe("seat", 0).to_string())],
    };
    let (env, result) = std::thread::scope(|scope| {
        let client = scope.spawn(|| host.deploy_and_wake(&release, &[]));
        let (mut socket, _) = host.listener.accept().unwrap();
        assert_eq!(
            std::io::Read::read(&mut socket, &mut [0]).unwrap(),
            0,
            "the deploy contacted the host"
        );
        let outcome = client.join().unwrap();
        host.listener.set_nonblocking(true).unwrap();
        assert_eq!(
            host.listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        outcome
    });
    assert_eq!(
        env.outcome.effect,
        crate::operator_cli::finite::Effect::None
    );
    let message = result.unwrap_err().to_string();
    assert!(message.contains("multi-region spread"), "{message}");
}
