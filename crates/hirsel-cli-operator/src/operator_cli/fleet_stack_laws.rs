use super::MockHost;

#[test]
fn fleet_preview_never_submits_and_changed_review_cannot_apply() {
    let host = MockHost::new();
    let mut app = host.stack(&[("seat".into(), host.recipe("seat", 0).to_string())]);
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
        let failure = client.join().unwrap().1.unwrap_err();
        assert!(failure.to_string().contains("StalePlan"), "{failure}");
    });
    app.bound[0].1 = original;
    std::thread::scope(|scope| {
        use crate::operator::{Answer, Ask, Class};
        let client = scope
            .spawn(|| host.deploy_and_wake(&app, &["--approve", &format!("@{}", path.display())]));
        host.existing("seat");
        let (mut socket, ask, _) = host.accept();
        assert!(matches!(ask, Ask::StackSave(_)));
        // A valid client-side review cannot turn a Catalog refusal into approval.
        MockHost::write_ans(
            &mut socket,
            Answer::Error(Class::Conflict, "independent refusal".into()),
        );
        let (env, result) = client.join().unwrap();
        assert!(host.try_accept().is_none());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("independent refusal")
        );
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
    let app =
        host.stack(&["alpha", "beta"].map(|name| (name.into(), host.recipe(name, 0).to_string())));
    let request = hex::encode(&crate::operator_cli::request_id(None).unwrap());
    let deploy = || host.deploy_and_wake(&app, &["--request-id", &request]);
    std::thread::scope(|scope| {
        let client = scope.spawn(deploy);
        host.existing("alpha");
        host.existing("beta");
        let (mut socket, ask, _) = host.accept();
        let Ask::StackSave(plan) = ask else {
            panic!("expected StackSave")
        };
        let path = hirsel_cli_launcher::operator_cli::receipt::operations_dir()
            .unwrap()
            .join(format!("stack-{request}.json"));
        let original = std::fs::read(&path).expect("durable map precedes first StackSave");
        assert!(path.with_extension("issued").is_file());
        let mut persisted: serde_json::Value = serde_json::from_slice(&original).unwrap();
        // A second independent Catalog can serve the same group names. Its
        // pin, predecessor, capabilities and role are still review inputs.
        let state = host.root.join("state");
        let (limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
        let bounds = crate::operator_cli::bounds::to_wire(&limits, policy, &state).unwrap();
        let mut a = plan.clone();
        let mut b = plan.clone();
        a.roots.truncate(1);
        b.roots.remove(0);
        let review = |catalog: u128, bounds_b: &Bounds, second: &StackPlan| {
            let mut review =
                crate::operator_cli::receipt::fleet::Review::new(&hex::decode(&request).unwrap());
            review.stack(41, &bounds, &a).unwrap();
            review.stack(catalog, bounds_b, second).unwrap();
            review.finish()
        };
        let approved = review(42, &bounds, &b);
        assert!(approved.child_id(41, 1, "beta").is_err());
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
        changed.roots[0] = crate::operator_cli::stack::stack_root(&begin, vec![], false);
        assert_ne!(
            approved.review_digest,
            review(42, &bounds, &changed).review_digest
        );
        let mut hash = Sha256::new();
        hash.update(25u32.to_le_bytes());
        hash.update(b"hirsel.host.stack.plan.v1");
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
                StackReceipt {
                    name: subject.name,
                    request: id,
                    intent_digest: root.intent_digest.clone(),
                    held_digest: None,
                    approved_digest: None,
                    phase: None,
                    predecessor: None,
                    candidate: None,
                    selected: None,
                    readiness: StackReadiness::StackCold,
                    blocked: vec![],
                    job: None,
                    dispatch_failure: None,
                }
            })
            .collect();
        assert_ne!(rows[0].request, rows[1].request);
        MockHost::write_ans(&mut socket, Answer::StackSaved(revision.clone()));
        let (mut socket, ask, _) = host.accept();
        assert_eq!(ask, Ask::StackStatus(revision.clone()));
        MockHost::write_ans(
            &mut socket,
            Answer::StackStatus(revision.clone(), true, rows.clone()),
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
        assert!(result.is_err());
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
        rows[1].blocked.push(StackDependency {
            group: "alpha".into(),
            condition: StackCondition::StackHealthy,
            optional: false,
        });
        let client = scope.spawn(deploy);
        let (mut socket, ask, _) = host.accept();
        assert_eq!(ask, Ask::StackStatus(revision.clone()));
        MockHost::write_ans(&mut socket, Answer::StackStatus(revision, true, rows));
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
        assert_eq!(
            env.outcome.effect,
            crate::operator_cli::finite::Effect::Partial
        );
    });
}

#[test]
fn recording_and_replay_refuse_before_stack_effects() {
    const CHILD: &str = "HIRSEL_TEST_STACK_RECORDING";
    if std::env::var_os(CHILD).is_some() {
        let host = MockHost::new();
        let app = host.stack(&[("seat".into(), host.recipe("seat", 0).to_string())]);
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
