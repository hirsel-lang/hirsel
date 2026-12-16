#[test]
fn deploy_ergonomics_cli_grammar() {
    let accepts =
        |args: &[&str]| hirsel_cli_args::parse(args.iter().map(|word| word.to_string())).is_ok();
    for args in [
        vec![
            "deploy",
            "deploy/release",
            "--plan",
            "--offline",
            "--plan-out",
            "plan.json",
        ],
        vec!["deploy", "deploy/release", "--approve", "held"],
        vec!["deploy", "deploy/release", "--approve", "all"],
        vec!["deploy", "deploy/release", "--approve", "@plan.json"],
    ] {
        assert!(accepts(&args), "{args:?}");
    }
}

#[path = "dogfood_law.rs"]
mod dogfood;

#[test]
fn release_places_take_member_tenant_trusted_and_scoped_settings() {
    use super::{
        app_fixture::{Member, workspace},
        config,
        finite::Envelope,
        submit,
    };
    use std::fs;

    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().join("release");
    workspace(
        &root,
        &[Member::plain("front"), Member::plain("worker")],
        &[
            "app.host(front)".into(),
            "app.host(worker)".into(),
            r#"http.publish(http.site("front.example.test", front))"#.into(),
            r#"http.publish(http.site("worker.example.test", worker))"#.into(),
            "app.limits(front, 268435456u64)".into(),
            "app.retention(front, 604800u64)".into(),
        ],
    );
    let bound = [("front", "1"), ("worker", "2")].map(|(k, d)| (k.to_owned(), d.repeat(64)));
    let recipes = bound.iter().cloned().collect();
    let read = |settings: &[&str]| {
        let settings = settings.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        config::Declaration::open(
            hirsel_compiler_id::IDENTITY,
            &root,
            &settings,
            &recipes,
            None,
        )
    };

    let decl = read(&[
        "deploy.listen.front=127.0.0.1:8400",
        "deploy.listen.worker=127.0.0.1:8401",
        r#"deploy.arguments.front=["--auth-listen","0.0.0.0:3044"]"#,
        r#"deploy.arguments.worker=["--worker"]"#,
        "deploy.tenant.front=example",
        "deploy.tenant.worker=example",
        "deploy.trusted=true",
        "deploy.trusted.worker=false",
    ])
    .unwrap();
    let front = decl.group("front").unwrap();
    assert_eq!(front.registration.name, "front");
    assert_eq!(front.registration.tenant, "example");
    assert!(front.registration.trusted);
    assert_eq!(front.registration.listen, "127.0.0.1:8400");
    assert_eq!(front.registration.memory, Some(268435456));
    assert_eq!(
        front.registration.record.as_ref().map(|r| r.retention_s),
        Some(7 * 86400)
    );
    assert!(
        front
            .registration
            .args
            .ends_with(&["--auth-listen".into(), "0.0.0.0:3044".into()])
    );
    let worker = decl.group("worker").unwrap();
    assert_eq!(worker.registration.tenant, "example");
    assert!(!worker.registration.trusted);
    assert_eq!(worker.registration.listen, "127.0.0.1:8401");
    assert!(worker.registration.args.ends_with(&["--worker".into()]));

    assert!(read(&["deploy.listen.ghost=127.0.0.1:9999"]).is_err());
    assert!(read(&["deploy.bogus=1"]).unwrap().group("front").is_err());
    for moved in [
        "deploy.store=/srv/example/store",
        "deploy.store.front=/srv/example/hub-store",
    ] {
        let refused = read(&[moved])
            .unwrap()
            .group("front")
            .err()
            .map(|e| e.to_string());
        let key = moved.split_once('=').unwrap().0;
        assert_eq!(
            refused.as_deref(),
            Some(format!("unknown setting for this command: {key}").as_str()),
            "{moved}"
        );
    }

    let plan_out = temp.path().join("out/plan.json");
    let req = super::app_fixture::deploy(
        &[
            root.to_str().unwrap(),
            "--plan",
            "--offline",
            "--plan-out",
            plan_out.to_str().unwrap(),
            "--set",
            "deploy.listen.front=127.0.0.1:8400",
            "--set",
            "deploy.tenant.front=example",
            "--json",
        ],
        &bound,
    );
    let mut env = Envelope::read("deploy");
    env.contract = super::finite::ContractMode::Submit;
    submit::submit_for_test(req, &mut env).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&fs::read(&plan_out).unwrap()).unwrap();
    assert_eq!(written["exit"], 0);
    assert_eq!(written["result"]["mode"], "offline");
    let roots = written["result"]["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0]["create"]["tenant"], "example");
    assert_eq!(roots[0]["create"]["listen"], "127.0.0.1:8400");
}

#[test]
fn saved_plan_approve_and_auto_approve_populate_held_paths() {
    use super::{
        context::Target,
        conversation::plan_json,
        decision::{self, DecisionSource, DeployApprove},
        finite::Envelope,
        receipt::Location,
        saved_plan::SavedPlan,
    };
    use crate::{
        launcher::session::{Grants, Group, Wire},
        operator::*,
    };
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        thread,
    };

    let authority: u128 = 0x11112222333344445555666677778888;
    let hi = (authority >> 64) as u64;
    let lo = authority as u64;
    let operation = vec![0x77; 16];
    let make_plan = |stage: DecisionStage, held_paths: &[&[u8]]| -> (DeployPlan, Vec<u8>) {
        let plan = DeployPlan {
            recovery: None,
            domain: "hirsel.host.deploy.plan.v2".into(),
            authority: CatalogStore { hi, lo },
            request: operation.clone(),
            intent_digest: vec![3; 32],
            desired_digest: Some(vec![5; 32]),
            input_digest: vec![4; 32],
            create: None,
            entries: Some(vec![]),
            incarnation: Some(7),
            subject: Precondition {
                name: "orders".into(),
                generation: 7,
                predecessor: Some(1),
                assembly: vec![],
                store_id: None,
                policy_digest: vec![],
            },
            facts: Decision {
                gate_toolchain: None,
                tree: None,
                root: None,
                stage,
                grants: Grants::default(),
                approvals: None,
                migration: None,
                triggers: TriggerReport {
                    unmatched: vec![],
                    rows: held_paths
                        .iter()
                        .map(|path| TriggerLine {
                            class: 1,
                            kind: 1,
                            path: path.to_vec(),
                            schema: vec![5; 32],
                            hold: Some(HeldBy::Cut),
                            fate: None,
                            count: 1,
                            earliest_due: 1,
                        })
                        .collect(),
                },
                classes: vec![],
                sizing: None,
            },
        };
        let hash = Sha256::digest(plan.encode()).to_vec();
        (plan, hash)
    };

    let (prepared_plan, prepared_hash) =
        make_plan(DecisionStage::Prepared, &[b"orders/sync", b"orders/send"]);
    let op_id = format!(
        "host/{authority:032x}/{}",
        hirsel_core_ids::hex::encode(&operation)
    );
    let reply = serde_json::json!({
        "v": 2,
        "command": "deploy",
        "contract": "plan",
        "exit": 0,
        "target": {"kind": "local"},
        "operation": {"id": op_id, "authority": format!("{authority:032x}")},
        "outcome": {"kind": "Planned", "effect": "none"},
        "result": plan_json(&prepared_plan, &prepared_hash),
        "error": null,
        "next": [],
    });
    let saved = SavedPlan::parse(&reply).unwrap();
    assert_eq!(saved.held_paths(), vec!["orders/send", "orders/sync"]);

    let temp = crate::operator_cli::test_root::operator_test_root();
    let approval_file = temp.path().join("approval.hcfg");
    let (doc, approval) = DecisionSource::Approve {
        path: Some(approval_file.to_string_lossy().into_owned()),
        digest: saved.digest.to_owned(),
        held: saved.held_paths(),
    }
    .read(|_, _| unreachable!())
    .unwrap();
    let ask = decision::frame(&operation, &prepared_plan, &prepared_hash, doc).unwrap();
    assert_eq!(
        ask,
        Ask::Decide(
            operation.clone(),
            prepared_hash.clone(),
            Verdict::Approve(Fates {
                all: None,
                entries: vec![
                    (b"orders/send".to_vec(), HeldFate::Release),
                    (b"orders/sync".to_vec(), HeldFate::Release),
                ],
            }),
        )
    );
    approval.unwrap().write().unwrap();
    let written_hcfg = fs::read_to_string(&approval_file).unwrap();
    assert!(written_hcfg.contains(r#"("orders/send", Release)"#));
    assert!(written_hcfg.contains(r#"("orders/sync", Release)"#));

    let saved_plan_file = temp.path().join("plan.json");
    fs::write(&saved_plan_file, serde_json::to_vec_pretty(&reply).unwrap()).unwrap();
    for path in [&saved_plan_file, &approval_file] {
        let loaded = decision::load_approval_file(path, &prepared_plan, &prepared_hash).unwrap();
        let loaded_ask =
            decision::frame(&operation, &prepared_plan, &prepared_hash, loaded).unwrap();
        assert_eq!(loaded_ask, ask);
    }

    let root = temp.path().canonicalize().unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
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

    let (creation_plan, creation_hash) = make_plan(DecisionStage::Creation, &[]);
    let (class_plan, class_hash) = make_plan(DecisionStage::Class, &[]);
    let creation_plan_server = creation_plan.clone();
    let creation_hash_server = creation_hash.clone();
    let prepared_plan_server = prepared_plan.clone();
    let prepared_hash_server = prepared_hash.clone();
    let op_server = operation.clone();
    let server = thread::spawn(move || {
        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::Plan(op_server.clone()));
        write_ans(
            &mut s,
            Answer::Plan(creation_plan_server.clone(), creation_hash_server.clone()),
        );
        drop(s);

        let (mut client, ask) = accept_pinned(&listener);
        assert_eq!(ask, Ask::Plan(op_server.clone()));
        write_ans(&mut client, Answer::Plan(class_plan, class_hash));
        drop(client);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::Plan(op_server.clone()));
        write_ans(
            &mut s,
            Answer::Plan(creation_plan_server.clone(), creation_hash_server.clone()),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(
            req,
            Ask::Decide(
                op_server.clone(),
                creation_hash_server.clone(),
                Verdict::Approve(Fates::default()),
            )
        );
        let group = Group {
            name: "orders".into(),
            incarnation: 7,
        };
        write_ans(
            &mut s,
            Answer::State(
                op_server.clone(),
                Principal::Uid(operator_uid()),
                group.clone(),
                Input::Publication(vec![4; 32]),
                Phase::AwaitDecision(Box::new(prepared_plan_server.facts.clone())),
            ),
        );
        let (mut s2, req2) = accept_pinned(&listener);
        assert_eq!(req2, Ask::Plan(op_server.clone()));
        write_ans(
            &mut s2,
            Answer::Plan(prepared_plan_server.clone(), prepared_hash_server.clone()),
        );
        drop(s2);
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::Plan(op_server.clone()));
        write_ans(
            &mut s,
            Answer::Plan(prepared_plan_server.clone(), prepared_hash_server.clone()),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(
            req,
            Ask::Decide(
                op_server.clone(),
                prepared_hash_server.clone(),
                Verdict::Approve(Fates {
                    all: None,
                    entries: vec![
                        (b"orders/send".to_vec(), HeldFate::Release),
                        (b"orders/sync".to_vec(), HeldFate::Release),
                    ],
                }),
            )
        );
        write_ans(
            &mut s,
            Answer::State(
                op_server,
                Principal::Uid(operator_uid()),
                group,
                Input::Publication(vec![4; 32]),
                Phase::Installed(
                    2,
                    vec![9; 32],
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
    });

    let target = Target::resolve(pin.to_str()).unwrap();
    let ops_root = root.join("ops");
    fs::create_dir_all(&ops_root).unwrap();
    fs::set_permissions(&ops_root, fs::Permissions::from_mode(0o700)).unwrap();
    let loc = Location {
        id: op_id.clone(),
        path: ops_root.join("host-test.json"),
    };

    let mut env = Envelope::read("deploy");
    env.exit = 75;
    env.set_outcome("AwaitDecision", super::finite::Effect::None);
    decision::auto_approve(
        &target,
        authority,
        &operation,
        &loc,
        None,
        None,
        None,
        None,
        &DeployApprove::Held,
        &mut env,
    )
    .unwrap();
    assert_eq!(env.exit, 75);
    assert_eq!(env.outcome.kind, "AwaitDecision");

    decision::auto_approve(
        &target,
        authority,
        &operation,
        &loc,
        None,
        None,
        None,
        None,
        &DeployApprove::All,
        &mut env,
    )
    .unwrap();
    assert_eq!(env.exit, 75);
    assert_eq!(env.outcome.kind, "AwaitDecision");

    decision::auto_approve(
        &target,
        authority,
        &operation,
        &loc,
        None,
        None,
        None,
        None,
        &DeployApprove::All,
        &mut env,
    )
    .unwrap();
    assert_eq!(env.exit, 0);
    assert_eq!(env.outcome.kind, "Completed");
    server.join().unwrap();
}

#[test]
fn recovery_evidence_escapes_group_name_leaf() {
    use super::conversation::plan_json;
    use crate::{launcher::session::Grants, operator::*};

    let plan = DeployPlan {
        recovery: Some(Recovery {
            parent: CatalogStore { hi: 1, lo: 2 },
            child: CatalogStore { hi: 3, lo: 4 },
            boundary: "cut".into(),
            branch: 0,
            cut: 5,
            at_ms: 1000,
            main_version: 5,
            main_at_ms: 1000,
            activation: 1,
            release_binding: "00".repeat(32),
            generation: "00".repeat(32),
            attempt: "11".repeat(16),
            assembly: None,
            bucket: None,
            code: None,
        }),
        domain: "hirsel.host.deploy.plan.v2".into(),
        authority: CatalogStore { hi: 1, lo: 1 },
        request: vec![0x77; 16],
        intent_digest: vec![3; 32],
        desired_digest: None,
        input_digest: vec![4; 32],
        create: None,
        entries: None,
        incarnation: Some(1),
        subject: Precondition {
            name: "Acme/Orders.1".into(),
            generation: 1,
            predecessor: None,
            assembly: vec![],
            store_id: None,
            policy_digest: vec![],
        },
        facts: Decision {
            gate_toolchain: None,
            tree: None,
            root: None,
            stage: DecisionStage::Creation,
            grants: Grants::default(),
            approvals: None,
            migration: None,
            triggers: TriggerReport {
                unmatched: vec![],
                rows: vec![],
            },
            classes: vec![],
            sizing: None,
        },
    };
    let json = plan_json(&plan, &[0xaa; 32]);
    assert_eq!(
        json["recovery"]["destination"],
        "groups/=41cme=2f=4frders=2e1/"
    );
}

#[test]
fn separate_stream_listener_for_declared_fronts_only() {
    use super::{
        app_fixture::{Member, workspace},
        config::Declaration,
    };
    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().join("release");
    let keys = ["both", "plain", "tcp"];
    workspace(
        &root,
        &keys.map(Member::plain),
        &[
            "app.host(both)".into(),
            "app.host(plain)".into(),
            "app.host(tcp)".into(),
            r#"http.publish(http.site("site.test", both))"#.into(),
            r#"turn.publish(turn.site("relay.test", both, 60u64))"#.into(),
            r#"http.publish(http.site("web.test", plain))"#.into(),
            r#"stream.publish("tcp.test", tcp)"#.into(),
        ],
    );
    let recipes = keys
        .into_iter()
        .map(|key| (key.to_owned(), "a".repeat(64)))
        .collect();
    let read = |settings: &[String]| {
        Declaration::open(
            hirsel_compiler_id::IDENTITY,
            &root,
            settings,
            &recipes,
            None,
        )
    };
    let default = read(&[]).unwrap();
    assert_eq!(
        default.group("both").unwrap().registration.stream_listen,
        "127.0.0.1:0"
    );
    let settings = [
        "deploy.listen.both=192.0.2.1:8080".into(),
        "deploy.stream_listen=[::1]:0".into(),
        "deploy.stream_listen.both=127.0.0.1:9000".into(),
    ];
    let declaration = read(&settings).unwrap();
    let both = declaration.group("both").unwrap().registration;
    assert_eq!(both.listen, "192.0.2.1:8080");
    assert_eq!(both.stream_listen, "127.0.0.1:9000");
    assert_eq!(
        declaration.group("tcp").unwrap().registration.stream_listen,
        "[::1]:0"
    );
    assert!(
        declaration
            .group("plain")
            .unwrap()
            .registration
            .stream_listen
            .is_empty()
    );
    assert!(read(&["deploy.stream_listen.plain=127.0.0.1:0".into()]).is_err());
    for stream in [
        "0.0.0.0:0",
        "[::]:0",
        "localhost:0",
        "192.0.2.1:90",
        "127.0.0.1:8080",
    ] {
        let settings = [
            "deploy.listen=127.0.0.1:8080".into(),
            format!("deploy.stream_listen={stream}"),
        ];
        assert!(read(&settings).unwrap().group("both").is_err(), "{stream}");
    }
}
