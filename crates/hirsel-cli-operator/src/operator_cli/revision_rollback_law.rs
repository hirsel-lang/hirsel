#[test]
fn revision_rollback_cli_grammar_and_validation() {
    use super::{finite::Envelope, submit};
    use hirsel_cli_args::{Action, Invocation, parse};

    let rev = "a".repeat(64);
    for args in [
        vec!["rollback", "--revision", &rev],
        vec!["rollback", "--revision", &rev, "--wait", "--json"],
        vec![
            "rollback",
            "--revision",
            &rev,
            "--plan",
            "--plan-out",
            "rb.json",
        ],
        vec!["rollback", "--revision", &rev, "--approve", "all"],
        vec!["rollback", "2", "--group", "api", "--wait", "--json"],
    ] {
        assert!(
            parse(args.iter().map(|s| (*s).to_owned())).is_ok(),
            "{args:?}"
        );
    }
    assert!(
        parse(["deploy", "--revision", &rev].map(str::to_owned)).is_err(),
        "deploy must reject --revision"
    );
    for approval in ["@plan.json", "held", "all"] {
        let req = super::app_fixture::deploy(
            &["app.hpkg", "--as", "personal", "--approve", approval],
            &[],
        );
        let mut env = Envelope::read("deploy");
        let error = submit::submit_for_test(req, &mut env).unwrap_err();
        assert_eq!(error.field(), Some("approve"));
        assert_eq!(env.outcome.effect.as_str(), "none");
    }

    for bad in [
        vec!["rollback", "2", "--revision", &rev],
        vec!["rollback", "--revision", &rev, "--group", "api"],
        vec![
            "rollback",
            "--revision",
            &rev,
            "--set",
            "deploy.trusted=true",
        ],
        vec!["rollback", "--revision", "not-hex"],
    ] {
        let Action::Invoke(Invocation::Deploy(req)) =
            parse(bad.iter().map(|s| (*s).to_owned())).unwrap()
        else {
            panic!("expected Deploy invocation for {bad:?}");
        };
        let mut env = Envelope::read("rollback");
        assert!(
            submit::submit_for_test(req, &mut env).is_err(),
            "expected error for {bad:?}"
        );
    }
}

#[test]
fn revision_rollback_end_to_end_without_manifest() {
    use super::{finite::Envelope, submit};
    use crate::{
        launcher::session::{Group, Wire},
        operator::*,
    };
    use hirsel_cli_args::{Action, Invocation, parse};
    use hirsel_core_ids::hex;
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        thread,
    };

    let authority: u128 = 0x3333444455556666777788889999aaaa;
    let hi = (authority >> 64) as u64;
    let lo = authority as u64;

    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().to_owned();

    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    crate::launcher::admit::write_envelope(
        &state,
        &hirsel_core_driver::code_admission::limits::control_limits(),
        Default::default(),
    )
    .unwrap();
    let sock_path = state.join("operator.sock");
    let listener = UnixListener::bind(&sock_path).unwrap();
    fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600)).unwrap();

    let pin = root.join("contexts.json");
    fs::write(
        &pin,
        serde_json::json!({
            "active": "test",
            "entries": {
                "test": {
                    "kind": "local",
                    "state": state,
                    "authority": format!("{authority:032x}"),
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(&pin, fs::Permissions::from_mode(0o600)).unwrap();

    fn read_ask(socket: &mut UnixStream) -> Ask {
        let mut size = [0u8; 4];
        socket.read_exact(&mut size).unwrap();
        let mut body = vec![0u8; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).unwrap();
        Ask::decode(&body).unwrap()
    }
    fn write_ans(socket: &mut UnixStream, ans: Answer) {
        let bytes = ans.encode();
        socket
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(&bytes).unwrap();
    }
    let accept_pinned = move |listener: &UnixListener| -> (UnixStream, Ask) {
        let (mut socket, _) = listener.accept().unwrap();
        assert_eq!(read_ask(&mut socket), Ask::Identify);
        write_ans(&mut socket, Answer::Catalog(hi, lo));
        let Ask::Pinned(got_hi, got_lo, inner) = read_ask(&mut socket) else {
            panic!("expected Pinned");
        };
        assert_eq!((got_hi, got_lo), (hi, lo));
        (socket, Ask::decode(&inner).unwrap())
    };

    let make_pre = |name: &str, generation: u64, pred: u64| Precondition {
        name: name.into(),
        generation,
        predecessor: Some(pred),
        assembly: vec![0x22; 32],
        store_id: None,
        policy_digest: vec![0x33; 32],
    };
    let make_reg = |name: &str, listen: &str| Registration {
        name: name.into(),
        tenant: "example".into(),
        listen: listen.into(),
        stream_listen: String::new(),
        trusted: true,
        memory: None,
        args: vec![],
        packages: vec![],
        record: None,
        fronts: vec![],
        classes: vec![],
        assets: None,
        pitr_days: None,
        affinity: None,
        net_allowances: None,
        core_allowances: None,
        desired: vec![],
    };

    const SAVED_DESIRED: &str = include_str!("saved_desired_v1.json");
    let saved_front_s = Registration {
        desired: SAVED_DESIRED.as_bytes().to_vec(),
        assets: Some(AssetManifest {
            roots: vec!["static".into()],
            files: vec![AssetFile {
                path: "static/web/loader.js".into(),
                digest: vec![0x5a; 32],
                len: 59,
            }],
        }),
        ..make_reg("front", "127.0.0.1:8400")
    };

    let target_rev = vec![0xab; 32];
    let current_head = vec![0xcd; 32];
    let new_rev = vec![0xef; 32];
    let api_recipe = vec![0x41; 32];
    let hub_recipe = vec![0x42; 32];

    let target_rev_s = target_rev.clone();
    let current_head_s = current_head.clone();
    let new_rev_s = new_rev.clone();
    let api_recipe_s = api_recipe.clone();
    let hub_recipe_s = hub_recipe.clone();

    let site_changes = [
        ("hub", "other"),
        ("param", "other"),
        ("suffix", "other.example"),
        ("environment", "dev"),
        ("issuer_spki_sha256", &"2b".repeat(32)),
        ("until_ms", "1"),
    ];
    let changed_reviews = site_changes.len() + 1;
    let server = thread::spawn(move || {
        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::DeploymentRollback(target_rev_s.clone()));
        write_ans(
            &mut s,
            Answer::DeploymentRollback(DeploymentRollbackPlan {
                installation: None,
                app_key: "example".into(),
                revision: target_rev_s.clone(),
                current_head: current_head_s.clone(),
                is_current: true,
                roots: vec![
                    DeploymentRollbackMember {
                        name: "extra".into(),
                        job: false,
                        action: DeploymentRollbackAction::RollbackRetire(make_pre("extra", 9, 1)),
                    },
                    DeploymentRollbackMember {
                        name: "worker".into(),
                        job: false,
                        action: DeploymentRollbackAction::RollbackRelease(
                            make_pre("worker", 5, 2),
                            Box::new(make_reg("worker", "127.0.0.1:8401")),
                            1,
                            vec![0x11; 32],
                            api_recipe_s.clone(),
                        ),
                    },
                    DeploymentRollbackMember {
                        name: "migrate-job".into(),
                        job: true,
                        action: DeploymentRollbackAction::RollbackUnchanged("release job".into()),
                    },
                    DeploymentRollbackMember {
                        name: "front".into(),
                        job: false,
                        action: DeploymentRollbackAction::RollbackRelease(
                            make_pre("front", 4, 2),
                            Box::new(saved_front_s.clone()),
                            1,
                            vec![0x12; 32],
                            hub_recipe_s.clone(),
                        ),
                    },
                ],
            }),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::DeploymentSave(plan) = req else {
            panic!("expected DeploymentSave, got {req:?}");
        };
        assert_eq!(plan.name, "example");
        assert_eq!(plan.previous.as_deref(), Some(current_head_s.as_slice()));
        assert_eq!(plan.roots.len(), 2);
        let receipts: Vec<DeploymentReceipt> = plan
            .roots
            .iter()
            .map(|r| {
                let Ask::Begin(id, subject, input, _, _, registration, _) =
                    Ask::decode(&r.begin).unwrap()
                else {
                    panic!("expected Begin root");
                };
                assert!(matches!(input, BeginInput::Publication(_)));
                if subject.name == "front" {
                    assert_eq!(*registration, saved_front_s);
                }
                DeploymentReceipt {
                    name: subject.name,
                    request: id,
                    intent_digest: r.intent_digest.clone(),
                    held_digest: None,
                    approved_digest: None,
                    phase: None,
                    predecessor: None,
                    candidate: None,
                    selected: None,
                    readiness: DeploymentReadiness::MemberReady,
                    blocked: vec![],
                    job: None,
                    dispatch_failure: None,
                }
            })
            .collect();
        write_ans(&mut s, Answer::DeploymentSaved(new_rev_s.clone()));
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::DeploymentStatus(new_rev_s.clone()));
        write_ans(&mut s, Answer::DeploymentStatus(new_rev_s, true, receipts));
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::Begin(id1, sub1, BeginInput::Publication(rec1), ..) = req else {
            panic!("expected Begin(Publication) for worker, got {req:?}");
        };
        assert_eq!(sub1.name, "worker");
        assert_eq!(rec1, api_recipe_s);
        write_ans(
            &mut s,
            Answer::State(
                id1,
                Principal::Uid(operator_uid()),
                Group {
                    name: "worker".into(),
                    incarnation: 5,
                },
                Input::Publication(api_recipe_s),
                Phase::Installed(
                    3,
                    vec![0x11; 32],
                    Report {
                        pause: Pause::NotStarted,
                        fetch_ns: None,
                        assemble_ns: None,
                        work: None,
                        preview: Preview::default(),
                    },
                ),
            ),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::Begin(id2, sub2, BeginInput::Publication(rec2), _, _, reg2, _) = req else {
            panic!("expected Begin(Publication) for front, got {req:?}");
        };
        assert_eq!(sub2.name, "front");
        assert_eq!(*reg2, saved_front_s);
        assert_eq!(rec2, hub_recipe_s);
        write_ans(
            &mut s,
            Answer::State(
                id2,
                Principal::Uid(operator_uid()),
                Group {
                    name: "front".into(),
                    incarnation: 4,
                },
                Input::Publication(hub_recipe_s),
                Phase::Installed(
                    3,
                    vec![0x12; 32],
                    Report {
                        pause: Pause::NotStarted,
                        fetch_ns: None,
                        assemble_ns: None,
                        work: None,
                        preview: Preview::default(),
                    },
                ),
            ),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::Retire(id3, sub3, Disposal::Keep) = req else {
            panic!("expected Retire(Keep) for extra, got {req:?}");
        };
        assert_eq!(sub3.name, "extra");
        write_ans(
            &mut s,
            Answer::State(
                id3,
                Principal::Uid(operator_uid()),
                Group {
                    name: "extra".into(),
                    incarnation: 9,
                },
                Input::Publication(vec![0x22; 32]),
                Phase::Retired,
            ),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::DeploymentRollback(target_rev_s.clone()));
        write_ans(
            &mut s,
            Answer::DeploymentRollback(DeploymentRollbackPlan {
                installation: None,
                app_key: "example".into(),
                revision: target_rev_s.clone(),
                current_head: current_head_s.clone(),
                is_current: false,
                roots: vec![DeploymentRollbackMember {
                    name: "front".into(),
                    job: false,
                    action: DeploymentRollbackAction::RollbackUnchanged(
                        "already at activation 1".into(),
                    ),
                }],
            }),
        );
        drop(s);

        let install = InstallPlan {
            tenant: "example".into(),
            alias: "personal".into(),
            install_id: vec![1; 16],
            operation: vec![],
            root: vec![2; 32],
            declarations: vec![3; 32],
            release: None,
            evidence: vec![4; 32],
            bindings: vec![],
            members: vec!["api".into()],
            permissions: vec![],
            transfer: None,
            rollback: Some(target_rev_s.clone()),
            publications: vec![],
            sites: vec![SiteReview {
                hub: "api".into(),
                param: "jobs".into(),
                suffix: "jobs.example".into(),
                environment: SiteEnvironment::Hosted,
                issuer: vec![0x2a; 32],
                until_ms: 1_950_000_000_000,
            }],
            attachment: None,
            decision: vec![],
        };
        let name = install.group_name("api").unwrap();
        let rollback = Answer::DeploymentRollback(DeploymentRollbackPlan {
            app_key: install.revision_name(),
            installation: Some(install),
            revision: target_rev_s.clone(),
            current_head: current_head_s,
            is_current: true,
            roots: vec![DeploymentRollbackMember {
                name: name.clone(),
                job: false,
                action: DeploymentRollbackAction::RollbackRelease(
                    make_pre(&name, 5, 2),
                    Box::new(make_reg(&name, "127.0.0.1:8401")),
                    1,
                    vec![0x11; 32],
                    vec![0x41; 32],
                ),
            }],
        });
        for _ in 0..6 + changed_reviews {
            let (mut socket, ask) = accept_pinned(&listener);
            assert_eq!(ask, Ask::DeploymentRollback(target_rev_s.clone()));
            write_ans(&mut socket, rollback.clone());
        }
        let (mut socket, ask) = accept_pinned(&listener);
        let Ask::DeploymentSave(plan) = ask else {
            panic!("expected exact installation rollback")
        };
        let install = plan.installation.as_ref().unwrap();
        assert_eq!(install.operation, [0x55; 16]);
        let host = plan.installation_decision(hi, lo).unwrap();
        assert_ne!(install.decision, host);
        assert_eq!(
            install.decision,
            hirsel_core_driver::app::distribution::review_digest(
                host.try_into().unwrap(),
                crate::TEST_COMPILER,
                hirsel_core_driver::host::HOST_TARGET.triple(),
            )
        );
        write_ans(
            &mut socket,
            Answer::AlreadyAt {
                recipe: vec![0x41; 32],
                desired_digest: vec![0x22; 32],
            },
        );
        hex::encode(&install.decision)
    });

    let rev_hex = hex::encode(&target_rev);
    let plan_out = root.join("rollback-out.json");
    let Action::Invoke(Invocation::Deploy(req)) = parse(
        [
            "rollback",
            "--revision",
            &rev_hex,
            "--context",
            pin.to_str().unwrap(),
            "--wait",
            "--plan-out",
            plan_out.to_str().unwrap(),
            "--json",
        ]
        .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected Deploy invocation");
    };
    let mut env = Envelope::read("rollback");
    submit::submit_for_test(req, &mut env).unwrap();
    assert_eq!(env.exit, 0);
    assert_eq!(env.outcome.kind, "DeploymentSaved");
    assert_eq!(env.result_ref()["app_key"], "example");
    assert_eq!(env.result_ref()["rolled_back_revision"], rev_hex);
    assert_eq!(env.result_ref()["revision"], hex::encode(&new_rev));
    let roots = env.result_ref()["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 4);
    assert_eq!(roots[0]["group"], "extra");
    assert_eq!(roots[0]["action"], "retire");
    assert_eq!(roots[1]["group"], "worker");
    assert_eq!(roots[1]["action"], "rollback");
    assert_eq!(roots[1]["target_activation"], 1);
    assert_eq!(roots[2]["group"], "migrate-job");
    assert_eq!(roots[2]["action"], "unchanged");
    assert_eq!(roots[3]["group"], "front");
    assert_eq!(roots[3]["action"], "rollback");
    assert!(plan_out.is_file(), "--plan-out file was not written");

    let Action::Invoke(Invocation::Deploy(req2)) = parse(
        [
            "rollback",
            "--revision",
            &rev_hex,
            "--context",
            pin.to_str().unwrap(),
            "--wait",
            "--json",
        ]
        .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected Deploy invocation");
    };
    let mut env2 = Envelope::read("rollback");
    submit::submit_for_test(req2, &mut env2).unwrap();
    assert_eq!(env2.exit, 0);
    assert_eq!(env2.outcome.kind, "AlreadyAt");
    assert_eq!(env2.result_ref()["already_at"], true);

    let path = root.join("installation.json");
    let saved = format!("@{}", path.display());
    let rollback = |extra: &[&str]| {
        let args = [
            "rollback",
            "--revision",
            &rev_hex,
            "--context",
            pin.to_str().unwrap(),
            "--request-id",
            "55555555555555555555555555555555",
        ];
        let Action::Invoke(Invocation::Deploy(req)) = parse(
            args.into_iter()
                .chain(extra.iter().copied())
                .map(str::to_owned),
        )
        .unwrap() else {
            panic!()
        };
        let mut env = Envelope::read("rollback");
        let result = submit::submit_for_test(req, &mut env);
        assert_eq!(env.outcome.effect.as_str(), "none");
        result
    };
    rollback(&["--plan", "--plan-out", path.to_str().unwrap()]).unwrap();
    let original = super::saved_plan::read(path.to_str().unwrap()).unwrap();
    assert_eq!(
        original["operation"]["id"],
        format!("app/{authority:032x}/{}", "55".repeat(16))
    );
    assert_eq!(
        rollback(&["--approve", &saved]).unwrap_err().field(),
        Some("approve")
    );
    let decide = |review: &serde_json::Value| {
        fs::write(&path, serde_json::to_vec(review).unwrap()).unwrap();
        let Action::Invoke(Invocation::Decide(req)) = parse(
            [
                "op",
                "decide",
                &saved,
                "--context",
                pin.to_str().unwrap(),
                "--json",
            ]
            .map(str::to_owned),
        )
        .unwrap() else {
            panic!()
        };
        super::decision::decide(crate::TEST_COMPILER, req)
    };
    let mut wrong_id = original.clone();
    wrong_id["operation"]["id"] = serde_json::json!("app/foreign");
    assert_eq!(decide(&wrong_id), 2);
    for digest in ["installation_decision", "stage_digest"] {
        let mut changed = original.clone();
        assert_eq!(changed["result"][digest].as_str().unwrap().len(), 64);
        changed["result"][digest] = serde_json::json!("00".repeat(32));
        assert_eq!(decide(&changed), 2);
    }
    assert_eq!(
        original["result"]["site_reviews"],
        serde_json::json!([{
            "hub": "api", "param": "jobs", "suffix": "jobs.example",
            "environment": "hosted", "issuer_spki_sha256": "2a".repeat(32),
            "until_ms": "1950000000000"
        }])
    );
    let mut missing = original.clone();
    missing["result"]["site_reviews"] = serde_json::json!([]);
    assert_eq!(decide(&missing), 2);
    for (field, value) in site_changes {
        let mut changed = original.clone();
        changed["result"]["site_reviews"][0][field] = value.into();
        assert_eq!(decide(&changed), 2, "{field}");
    }
    let mut narrowed = original.clone();
    narrowed["result"]["host_bounds"]["reply_bytes"] = serde_json::json!(1);
    assert_eq!(decide(&narrowed), 2);
    assert_eq!(decide(&original), 0);
    assert_eq!(server.join().unwrap(), original["result"]["stage_digest"]);
}
