#[test]
fn submit_and_decide_commands() {
    let operation = format!("host/{:032x}/{:032x}", 1, 2);
    let recipe = "ab".repeat(32);
    let accepts =
        |args: &[&str]| hirsel_cli_args::parse(args.iter().map(|word| word.to_string())).is_ok();
    for args in [
        vec!["deploy", "--recipe", &recipe, "--plan"],
        vec!["deploy", "deploy/app.hirsel", "--plan", "--offline"],
        vec!["deploy", "member", "--source", "root", "--wait=5s"],
        vec!["op", "decide", &operation, "--decision", "-"],
        vec!["op", "get", &operation, "--wait"],
    ] {
        assert!(accepts(&args), "{args:?}");
    }
    for args in [
        vec!["register"],
        vec!["decide"],
        vec!["deploy", "--status", &operation],
        vec!["deploy", "--approve-grant", "+Clock"],
        vec!["deploy", "--held", "cancel"],
        vec!["deploy", "--held-entry", "entry=release"],
        vec!["deploy", "--approve-display", &recipe],
        vec!["deploy", "--approve-migration", &recipe],
    ] {
        assert!(!accepts(&args), "{args:?}");
    }
}

#[test]
fn terminal_and_document_choose_identical_wire_bytes() {
    use super::decision;
    use crate::{
        launcher::session::{Grants, Wire},
        operator::*,
    };
    use std::{
        fs::File,
        io::{self, Write},
        thread,
    };
    let operation = vec![0x42; 16];
    let plan = DeployPlan {
        recovery: None,
        domain: "hirsel.host.deploy.plan.v2".into(),
        authority: CatalogStore { hi: 1, lo: 2 },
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
            stage: DecisionStage::Prepared,
            grants: Grants::default(),
            approvals: None,
            migration: None,
            triggers: TriggerReport {
                unmatched: vec![],
                rows: vec![TriggerLine {
                    class: 1,
                    kind: 1,
                    path: b"orders/send".to_vec(),
                    schema: vec![5; 32],
                    hold: Some(HeldBy::Cut),
                    fate: None,
                    count: 1,
                    earliest_due: 1,
                }],
            },
            classes: vec![],
            sizing: None,
        },
    };
    let hash = [0x56; 32];
    let (master, slave) = hirsel_driver_fixtures::pty();
    let mut master = File::from(master);
    master.write_all(b"approve\neach\ncancel\n").unwrap();
    let entered = thread::scope(|scope| {
        let mut terminal = File::from(slave);
        let mut reader = io::BufReader::new(terminal.try_clone().unwrap());
        let drain = scope.spawn(move || {
            if let Err(error) = io::copy(&mut master, &mut io::sink()) {
                // Linux reports EIO when the last slave closes.
                assert_eq!(error.raw_os_error(), Some(libc::EIO), "{error}");
            }
        });
        let entered = decision::interactive(&plan, &hash, &mut reader, &mut terminal);
        drop(reader);
        drop(terminal);
        drain.join().unwrap();
        entered
    })
    .ok()
    .unwrap();
    let file = format!(
        "host_v1.Decision(plan_digest: \"{}\", verdict: Approve, entries: [(\"orders/send\", Cancel)])",
        "56".repeat(32)
    );
    let document = hirsel_cli_output::input::decode(file.as_bytes())
        .ok()
        .unwrap();
    let frame = |doc| {
        decision::frame(&operation, &plan, &hash, doc)
            .ok()
            .unwrap()
            .encode()
    };
    let expected = Ask::Decide(
        operation.clone(),
        hash.to_vec(),
        Verdict::Approve(Fates {
            all: None,
            entries: vec![(b"orders/send".to_vec(), HeldFate::Cancel)],
        }),
    )
    .encode();
    assert_eq!(frame(entered), expected);
    assert_eq!(frame(document), expected);
    for entries in [
        "[]",
        "[(\"other\", Cancel)]",
        "[(\"orders/send\", Cancel),(\"extra\", Release)]",
        "[(\"orders/send\", Cancel),(\"orders/send\", Release)]",
    ] {
        let data = file.replace("[(\"orders/send\", Cancel)]", entries);
        assert!(
            hirsel_cli_output::input::decode(data.as_bytes())
                .and_then(|d| decision::frame(&operation, &plan, &hash, d))
                .is_err(),
            "{entries}"
        );
    }
}

/// A Place's `app.placement` region lowers to its root's spread; a region outside the
/// accepted grammar and a second region for one Place are refused; and
/// `--plan --offline` needs no context and refuses flags that would reach a host.
#[test]
fn placement_regions_lower_and_offline_plan_needs_no_context() {
    use super::{
        app_fixture::{Member, workspace},
        config,
        finite::Envelope,
        submit,
    };
    use std::fs;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let recipe = "a".repeat(64);
    let bound = [("web".to_owned(), recipe.clone())];
    let release = |name: &str, regions: &[&str]| {
        let dir = root.join(name);
        let mut decls = vec![
            "app.host(web)".to_owned(),
            r#"http.publish(http.site("app.example.org", web))"#.to_owned(),
            "app.limits(web, 268435456u64)".to_owned(),
        ];
        decls.extend(regions.iter().map(|r| format!("app.placement(web, {r:?})")));
        workspace(&dir, &[Member::plain("web")], &decls);
        dir
    };
    let group = |dir: &std::path::Path| -> Result<config::GroupPlan, String> {
        let recipes = bound.iter().cloned().collect();
        config::Declaration::open(hirsel_compiler_id::IDENTITY, dir, &[], &recipes, None)
            .map_err(|f| f.to_string())?
            .group("web")
            .map_err(|e| e.to_string())
    };

    let single = release("single", &["fr-par"]);
    let plan = group(&single).unwrap();
    assert_eq!(plan.spread.as_deref(), Some(&["fr-par".to_owned()][..]));
    assert_eq!(plan.registration.pitr_days, None);
    let boundary = "é".repeat(64);
    group(&release("boundary", &[&boundary])).unwrap();
    for (i, invalid) in [
        boundary.clone() + "a",
        "eu\u{2028}west".into(),
        "eu\u{2029}west".into(),
    ]
    .iter()
    .enumerate()
    {
        let error = group(&release(&format!("invalid{i}"), &[invalid]))
            .err()
            .unwrap();
        assert!(error.contains("spread region"), "{invalid:?}: {error}");
    }
    let error = group(&release("multi", &["fr-par", "nl-ams"]))
        .err()
        .unwrap();
    assert!(error.contains("multi-region spread"), "{error}");
    let error = group(&release("twice", &["fr-par", "fr-par"]))
        .err()
        .unwrap();
    assert!(error.contains("conflicting destination web"), "{error}");

    let run_submit = |args: &[&str]| -> (Result<(), super::finite::Failure>, Envelope) {
        let req = super::app_fixture::deploy(args, &bound);
        let mut env = Envelope::read("deploy");
        env.contract = super::finite::ContractMode::Submit;
        let res = submit::submit_for_test(req, &mut env);
        (res, env)
    };
    let target = single.to_str().unwrap();
    let (res, env) = run_submit(&[target, "--plan", "--offline", "--json"]);
    assert!(res.is_ok(), "{res:?}");
    assert_eq!(env.contract, super::finite::ContractMode::Plan);
    assert_eq!(env.exit, 0);
    assert_eq!(env.outcome.kind, "Planned");
    assert_eq!(env.outcome.effect, super::finite::Effect::None);
    let result = env.result_ref();
    assert_eq!(result["mode"], "offline");
    let roots = result["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0]["group"], "web");
    assert_eq!(roots[0]["recipe"], recipe);
    assert_eq!(roots[0]["recipe_resolved"], false);
    assert_eq!(roots[0]["create"]["spread"], serde_json::json!(["fr-par"]));

    let (res, _) = run_submit(&[target, "--offline"]);
    assert_eq!(res.unwrap_err().field(), Some("offline"));
    let (res, _) = run_submit(&[target, "--plan", "--offline", "--wait=5s"]);
    assert_eq!(res.unwrap_err().field(), Some("wait"));
    let (res, _) = run_submit(&[target, "--plan", "--offline", "--context", "prod"]);
    assert_eq!(res.unwrap_err().field(), Some("context"));
    let empty_store = root.join("empty-code-store");
    fs::create_dir_all(&empty_store).unwrap();
    let (res, _) = run_submit(&[
        target,
        "--plan",
        "--offline",
        "--code-store",
        empty_store.to_str().unwrap(),
    ]);
    assert!(
        res.is_err(),
        "missing recipe in --code-store must fail offline plan"
    );
    let missing_file = root.join("missing.hcfg");
    let (res, _) = run_submit(&[missing_file.to_str().unwrap(), "--plan", "--offline"]);
    let err = res.unwrap_err();
    assert_eq!(err.field(), Some("manifest"));
    assert!(err.to_string().contains("missing.hcfg"), "{err}");
}

#[test]
fn op_get_await_decision_flattens_plan_drops_uncomputed_and_keeps_u32_numeric() {
    use super::{conversation, saved_plan};
    use crate::{
        launcher::session::{Grants, Group, Wire},
        operator::*,
    };
    use serde_json::Value;
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        path::Path,
        process::Command,
    };

    const AUTHORITY: u128 = 0x112233445566778899aabbccddeeff00;
    const REQ: [u8; 16] = [0x3c; 16];
    let (hi, lo) = ((AUTHORITY >> 64) as u64, AUTHORITY as u64);

    let uncomputed_plan = DeployPlan {
        recovery: None,
        domain: "hirsel.host.deploy.plan.v2".into(),
        authority: CatalogStore { hi, lo },
        request: REQ.to_vec(),
        intent_digest: vec![0x11; 32],
        desired_digest: Some(vec![0x22; 32]),
        input_digest: vec![0x33; 32],
        create: Some(Registration {
            name: "hub".into(),
            tenant: "t".into(),
            desired: b"row".to_vec(),
            trusted: true,
            listen: "127.0.0.1:8080".into(),
            stream_listen: String::new(),
            memory: Some(268_435_456),
            args: vec![],
            record: None,
            fronts: vec![],
            packages: vec![],
            classes: vec![ClassLine {
                delegation: None,
                param: "tenants".into(),
                code: crate::operator::Code::Pinned([0xab; 32]),
                ceiling: crate::operator::ClassCeiling {
                    front: None,
                    cores: None,
                    other: vec![crate::operator::CeilingBinding {
                        kind: hirsel_core_ids::launch::GrantKind::Clock,
                        parameter: None,
                        values: vec!["Clock".into()],
                    }],
                },
                room: None,
                fork: None,
                asset_bytes: 0,
                children: 16,
                memory: Some(67_108_864),
                retire: Disposal::Keep,
                origin: None,
                net_allowances: None,
            }],
            assets: None,
            pitr_days: None,
            affinity: None,
            net_allowances: None,
            core_allowances: None,
        }),
        entries: None,
        incarnation: Some(9),
        subject: Precondition {
            name: "hub".into(),
            generation: 9,
            predecessor: None,
            assembly: vec![],
            store_id: None,
            policy_digest: vec![],
        },
        facts: Decision {
            gate_toolchain: None,
            tree: None,
            root: Some(vec![0x44; 32]),
            stage: DecisionStage::Creation,
            grants: Grants::default(),
            approvals: None,
            migration: None,
            triggers: TriggerReport::default(),
            sizing: None,
            classes: vec![ClassCount {
                param: "tenants".into(),
                children: 16,
            }],
        },
    };
    let uncomputed_hash = Sha256::digest(uncomputed_plan.encode()).to_vec();

    let mut computed_plan = uncomputed_plan.clone();
    computed_plan.entries = Some(vec![]);
    computed_plan.facts.triggers.rows.push(TriggerLine {
        class: 1,
        kind: 1,
        path: b"orders/send".to_vec(),
        schema: vec![5; 32],
        hold: Some(HeldBy::Cut),
        fate: None,
        count: u64::MAX,
        earliest_due: 42,
    });
    let computed_hash = Sha256::digest(computed_plan.encode()).to_vec();
    let computed_json = conversation::plan_json(&computed_plan, &computed_hash);
    assert_eq!(
        computed_json["facts"]["triggers"]["rows"][0]["count"],
        u64::MAX.to_string()
    );
    assert_eq!(
        computed_json["facts"]["triggers"]["rows"][0]["earliest_due"],
        "42"
    );
    assert_eq!(computed_json["facts"]["classes"][0]["children"], 16);
    assert_eq!(computed_json["create"]["places"][0]["children"], 16);

    let exe = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").expect("bare driver"))
        .canonicalize()
        .unwrap();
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
    listener.set_nonblocking(true).unwrap();
    fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600)).unwrap();

    let read_ask = |socket: &mut UnixStream| -> Ask {
        let mut size = [0; 4];
        socket.read_exact(&mut size).unwrap();
        let mut body = vec![0; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).unwrap();
        Ask::decode(&body).unwrap()
    };
    let send_answer = |socket: &mut UnixStream, reply: Answer| {
        let bytes = reply.encode();
        socket
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(&bytes).unwrap();
    };

    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_host = done.clone();
    let plan_for_host = uncomputed_plan.clone();
    let hash_for_host = uncomputed_hash.clone();
    let host = std::thread::spawn(move || {
        let mut served = 0usize;
        while served < 2 {
            match listener.accept() {
                Ok((mut socket, _)) => {
                    socket.set_nonblocking(false).unwrap();
                    socket
                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    assert_eq!(read_ask(&mut socket), Ask::Identify);
                    send_answer(&mut socket, Answer::Catalog(hi, lo));
                    let Ask::Pinned(got_hi, got_lo, inner) = read_ask(&mut socket) else {
                        panic!("expected pinned request");
                    };
                    assert_eq!((got_hi, got_lo), (hi, lo));
                    match Ask::decode(&inner).unwrap() {
                        Ask::Status(d) => {
                            assert_eq!(d, REQ);
                            send_answer(
                                &mut socket,
                                Answer::State(
                                    REQ.to_vec(),
                                    Principal::Uid(1001),
                                    Group {
                                        name: "hub".into(),
                                        incarnation: 9,
                                    },
                                    Input::Publication(vec![0x44; 32]),
                                    Phase::AwaitDecision(Box::new(plan_for_host.facts.clone())),
                                ),
                            );
                        }
                        Ask::Plan(d) => {
                            assert_eq!(d, REQ);
                            send_answer(
                                &mut socket,
                                Answer::Plan(plan_for_host.clone(), hash_for_host.clone()),
                            );
                        }
                        other => panic!("unexpected ask: {other:?}"),
                    }
                    served += 1;
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    if done_host.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(err) => panic!("accept failed: {err}"),
            }
        }
        served
    });

    let config = root.join("config");
    fs::create_dir_all(config.join("hirsel")).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(config.join("hirsel"), fs::Permissions::from_mode(0o700)).unwrap();
    let pin = config.join("hirsel/contexts.json");
    fs::write(
        &pin,
        serde_json::json!({
            "active": "test",
            "entries": {
                "test": {
                    "kind": "local",
                    "state": state,
                    "authority": format!("{AUTHORITY:032x}")
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(&pin, fs::Permissions::from_mode(0o600)).unwrap();

    let op_id = format!(
        "host/{AUTHORITY:032x}/{}",
        hirsel_core_ids::hex::encode(&REQ)
    );
    let out = Command::new(&exe)
        .current_dir(&root)
        .env("XDG_CONFIG_HOME", &config)
        .args(["op", "get", &op_id, "--json"])
        .output()
        .unwrap();
    done.store(true, std::sync::atomic::Ordering::Release);
    let served = host.join().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(served, 2);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let result = &doc["result"];
    assert_eq!(doc["outcome"]["phase"], "awaiting a decision");
    assert!(
        result.get("plan").is_none(),
        "result.plan must be flattened: {result}"
    );
    assert!(
        result.get("decision").is_none(),
        "duplicate result.decision must be absent: {result}"
    );
    assert_eq!(
        result["plan_digest"],
        hirsel_core_ids::hex::encode(&uncomputed_hash)
    );
    assert_eq!(result["principal"], serde_json::json!({"uid": 1001}));
    assert_eq!(result["entries"], Value::Null);
    assert_eq!(result["facts"]["migration"], Value::Null);
    assert_eq!(result["facts"]["triggers"], Value::Null);
    assert_eq!(result["facts"]["classes"][0]["children"], 16);
    assert_eq!(result["create"]["places"][0]["children"], 16);
    assert!(!result.to_string().contains("\"uncomputed\""), "{result}");

    let mut saved_reply = serde_json::json!({
        "v": 2,
        "command": "deploy",
        "contract": "plan",
        "exit": 0,
        "operation": {"id": op_id, "authority": format!("{AUTHORITY:032x}")},
        "outcome": {"kind": "Planned", "effect": "none", "phase": "awaiting a decision"},
        "result": conversation::plan_json(&uncomputed_plan, &uncomputed_hash),
    });
    saved_reply["result"]["principal"] = super::principal_json(&Principal::Uid(1001));
    let saved = saved_plan::SavedPlan::parse(&saved_reply).unwrap();
    saved.check(result).unwrap();
}

#[test]
fn attested_submission_filters_grants_and_new_group_requires_trusted_flag() {
    use crate::{launcher::session::Wire, operator::*};
    use hirsel_core_driver::code_admission::ObjectKind;
    use hirsel_core_driver::code_store::CodeStore;
    use hirsel_core_ids::{ContentHash, DefPath};
    use hirsel_core_ir::Identity;
    use hirsel_core_ir::release_recipe::{Backend, Export, Launch, Recipe, Serve};
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        path::Path,
        process::Command,
    };

    const AUTHORITY: u128 = 0x0102030405060708090a0b0c0d0e0f10;
    let (hi, lo) = ((AUTHORITY >> 64) as u64, AUTHORITY as u64);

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
    let (limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
    let bounds = super::bounds::to_wire(&limits, policy, &state).unwrap();

    let code_dir = root.join("code-store");
    let store = CodeStore::new(&code_dir);
    let recipe = Recipe {
        exports: vec![Export::serve(
            Identity::plain(DefPath::from_full("app@1/main/main").unwrap()),
            ContentHash::default(),
            ContentHash::default(),
            Serve::Program,
        )],
        groups: vec![],
        inline_groups: vec![],
        packs: vec![],
        bodies: vec![],
        sources: Vec::new(),
        values: vec![],
        foreign_modules: vec![],
        foreign_archives: vec![],
        root_reaches_native: false,
        opaque_spawns: vec![],
        toolchain: vec![],
        prepared: vec![],
        launch: Launch {
            backend: Backend::Cranelift,
            target: bounds.target.clone(),
            root_limit: 1,
            n_place: 1,
            unit: false,
            exit_status: false,
            accepts_place_links: false,
            sizing: None,
            grants: vec![],
        },
    };
    let recipe_bytes = recipe.encode();
    let recipe_hash = store.put(ObjectKind::Recipe, &recipe_bytes).unwrap();
    let recipe_hex = recipe_hash.hash.to_string();

    let lines = [
        "Clock",
        "Tasks",
        "Dir=.",
        "Foreign=app@1/main/I",
        "Exec=tools.hcfg build",
    ]
    .map(str::to_owned)
    .to_vec();
    let (_input, upload, source, approvals) = super::submission(
        None,
        Some(&recipe_hex),
        Some(CodeStore::new(&code_dir)),
        &lines,
        &bounds,
        None,
    )
    .unwrap();
    assert!(upload.is_some());
    assert!(source.is_none());
    assert_eq!(approvals.foreign, ["app@1/main/I"]);
    assert_eq!(approvals.exec, ["tools.hcfg build"]);

    let pkg = root.join("pkg");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(
        pkg.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [], dependencies: [], program: Some(Program(grants: Some([Clock, Tasks]))))"#,
    )
    .unwrap();
    let sock_path = state.join("operator.sock");
    let listener = UnixListener::bind(&sock_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600)).unwrap();

    let read_ask = |socket: &mut UnixStream| -> Ask {
        let mut size = [0; 4];
        socket.read_exact(&mut size).unwrap();
        let mut body = vec![0; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).unwrap();
        Ask::decode(&body).unwrap()
    };
    let send_answer = |socket: &mut UnixStream, reply: Answer| {
        let bytes = reply.encode();
        socket
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(&bytes).unwrap();
    };

    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_host = done.clone();
    let bounds_for_host = bounds.clone();
    let host = std::thread::spawn(move || {
        let mut observed = false;
        loop {
            match listener.accept() {
                Ok((mut socket, _)) => {
                    socket.set_nonblocking(false).unwrap();
                    socket
                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    assert_eq!(read_ask(&mut socket), Ask::Identify);
                    send_answer(&mut socket, Answer::Catalog(hi, lo));
                    let Ask::Pinned(got_hi, got_lo, inner) = read_ask(&mut socket) else {
                        panic!("expected pinned request");
                    };
                    assert_eq!((got_hi, got_lo), (hi, lo));
                    match Ask::decode(&inner).unwrap() {
                        Ask::Bounds => {
                            send_answer(&mut socket, Answer::Bounds(bounds_for_host.clone()));
                        }
                        Ask::ObserveGroup(name) => {
                            assert_eq!(name, "app");
                            observed = true;
                            send_answer(
                                &mut socket,
                                Answer::Precondition(Precondition {
                                    name,
                                    generation: 1,
                                    predecessor: None,
                                    assembly: vec![],
                                    store_id: None,
                                    policy_digest: vec![],
                                }),
                            );
                        }
                        other => panic!("unexpected ask before trusted check: {other:?}"),
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    if done_host.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(err) => panic!("accept failed: {err}"),
            }
        }
        observed
    });

    let config = root.join("config");
    fs::create_dir_all(config.join("hirsel")).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(config.join("hirsel"), fs::Permissions::from_mode(0o700)).unwrap();
    let pin = config.join("hirsel/contexts.json");
    let entry = serde_json::json!({
        "kind": "local",
        "state": state,
        "authority": format!("{AUTHORITY:032x}")
    });
    let doc = serde_json::json!({"active": "test", "entries": {"test": entry}});
    fs::write(&pin, doc.to_string()).unwrap();
    fs::set_permissions(&pin, fs::Permissions::from_mode(0o600)).unwrap();

    let driver = std::env::var_os("HIRSEL_DEV_TEST_DRIVER").expect("bare driver");
    let exe = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(driver)
        .canonicalize()
        .unwrap();
    let out = Command::new(&exe)
        .current_dir(&root)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", root.join("op-state"))
        .args([
            "deploy",
            pkg.to_str().unwrap(),
            "--recipe",
            &recipe_hex,
            "--code-store",
            code_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    done.store(true, std::sync::atomic::Ordering::Release);
    assert!(
        host.join().unwrap(),
        "deploy should have observed group before refusing"
    );
    assert_eq!(
        out.status.code(),
        Some(4),
        "{}: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["outcome"]["kind"], "NeedsFlag");
    assert_eq!(doc["error"]["code"], "trusted_author_required");
    let msg = doc["error"]["message"].as_str().unwrap();
    assert!(msg.contains("--set deploy.trusted=true"), "{doc}");
}
