use super::*;
use crate::launcher::session::{Grants, Group, Wire};
use crate::operator::{
    CatalogStore, Decision, HeldBy, Migration, Precondition, TriggerLine, TriggerReport,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};

#[test]
fn approve_held_leaves_store_migration_awaiting_decision() {
    let root = crate::operator_cli::test_root::operator_test_root();
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    crate::launcher::admit::write_envelope(
        &state,
        &hirsel_code_admission::limits::control_limits(),
        Default::default(),
    )
    .unwrap();
    let socket = state.join(hirsel_bundled::OPERATOR_SOCKET);
    let pin = root.path().join("contexts.json");
    let authority = 1u128;
    fs::write(
        &pin,
        serde_json::json!({
            "active": "test",
            "entries": {"test": {
                "kind": "local", "state": state, "authority": format!("{authority:032x}")
            }}
        })
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(&pin, fs::Permissions::from_mode(0o600)).unwrap();
    let target = Target::resolve(pin.to_str()).unwrap();
    let request = vec![0x77; 16];

    for (case, digest, changes, held, unmatched, approve) in [
        (
            "migration only",
            Some(vec![1; 32]),
            vec!["orders"],
            false,
            false,
            false,
        ),
        (
            "migration with held triggers",
            Some(vec![1; 32]),
            vec!["orders"],
            true,
            false,
            false,
        ),
        (
            "migration digest only",
            Some(vec![1; 32]),
            vec![],
            true,
            false,
            false,
        ),
        ("missing migration report", None, vec![], true, false, false),
        (
            "unmatched trigger",
            Some(Sha256::digest([]).to_vec()),
            vec![],
            true,
            true,
            false,
        ),
        (
            "no held paths",
            Some(Sha256::digest([]).to_vec()),
            vec![],
            false,
            false,
            false,
        ),
        (
            "held triggers only",
            Some(Sha256::digest([]).to_vec()),
            vec![],
            true,
            false,
            true,
        ),
    ] {
        let plan = DeployPlan {
            recovery: None,
            domain: "hirsel.host.deploy.plan.v2".into(),
            authority: CatalogStore { hi: 0, lo: 1 },
            request: request.clone(),
            intent_digest: vec![3; 32],
            desired_digest: Some(vec![5; 32]),
            input_digest: vec![4; 32],
            create: None,
            entries: Some(vec![]),
            incarnation: Some(1),
            subject: Precondition {
                name: "orders".into(),
                generation: 1,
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
                migration: digest.map(|digest| Migration {
                    digest,
                    changes: changes.into_iter().map(str::to_owned).collect(),
                    plan_digest: vec![2; 32],
                }),
                triggers: TriggerReport {
                    rows: held
                        .then(|| TriggerLine {
                            class: 1,
                            kind: 1,
                            path: b"orders/send".to_vec(),
                            schema: vec![5; 32],
                            hold: Some(HeldBy::Cut),
                            fate: None,
                            count: 1,
                            earliest_due: 1,
                        })
                        .into_iter()
                        .collect(),
                    unmatched: unmatched
                        .then(|| b"orders/missing".to_vec())
                        .into_iter()
                        .collect(),
                },
                classes: vec![],
                sizing: None,
            },
        };
        let hash = Sha256::digest(plan.encode()).to_vec();
        let listener = UnixListener::bind(&socket).unwrap();
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
        let operation = request.clone();
        let server = std::thread::spawn(move || {
            let (mut client, ask) = accept_pinned(&listener);
            assert_eq!(ask, Ask::Plan(operation.clone()));
            if !approve {
                drop(listener);
                reply(&mut client, Answer::Plan(plan, hash));
                return;
            }
            reply(&mut client, Answer::Plan(plan, hash.clone()));
            let (mut client, ask) = accept_pinned(&listener);
            assert_eq!(
                ask,
                Ask::Decide(
                    operation.clone(),
                    hash,
                    Verdict::Approve(Fates {
                        all: None,
                        entries: vec![(b"orders/send".to_vec(), HeldFate::Release)],
                    })
                )
            );
            use crate::operator::{Pause, Phase, Preview, Principal, Report, operator_uid};
            reply(
                &mut client,
                Answer::State(
                    operation,
                    Principal::Uid(operator_uid()),
                    Group {
                        name: "orders".into(),
                        incarnation: 1,
                    },
                    Input::Publication(vec![4; 32]),
                    Phase::Installed(
                        2,
                        vec![5; 32],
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
        let loc = Location {
            id: format!("host/{authority:032x}/{}", hex::encode(&request)),
            path: root.path().join("operation.json"),
        };
        let mut env = Envelope::read("deploy");
        env.exit = 75;
        env.set_outcome("AwaitDecision", crate::operator_cli::finite::Effect::None);
        auto_approve(
            &target,
            authority,
            &request,
            &loc,
            None,
            None,
            None,
            None,
            &DeployApprove::Held,
            &mut env,
        )
        .unwrap_or_else(|error| panic!("{case}: {error}"));
        if approve {
            assert_eq!(env.exit, 0, "{case}");
            assert_eq!(env.outcome.kind, "Completed", "{case}");
        } else {
            assert_eq!(env.exit, 75, "{case}");
            assert_eq!(env.outcome.kind, "AwaitDecision", "{case}");
            assert_eq!(
                env.outcome.effect,
                crate::operator_cli::finite::Effect::None,
                "{case}"
            );
        }
        server.join().unwrap();
        fs::remove_file(&socket).unwrap();
    }
}

fn accept_pinned(listener: &UnixListener) -> (UnixStream, Ask) {
    let (mut client, _) = listener.accept().unwrap();
    assert_eq!(read_ask(&mut client), Ask::Identify);
    reply(&mut client, Answer::Catalog(0, 1));
    let Ask::Pinned(0, 1, bytes) = read_ask(&mut client) else {
        panic!("expected pinned operator request");
    };
    (client, Ask::decode(&bytes).unwrap())
}

fn read_ask(client: &mut UnixStream) -> Ask {
    let mut size = [0; 4];
    client.read_exact(&mut size).unwrap();
    let mut bytes = vec![0; u32::from_le_bytes(size) as usize];
    client.read_exact(&mut bytes).unwrap();
    Ask::decode(&bytes).unwrap()
}

fn reply(client: &mut UnixStream, answer: Answer) {
    let bytes = answer.encode();
    client
        .write_all(&(bytes.len() as u32).to_le_bytes())
        .unwrap();
    client.write_all(&bytes).unwrap();
}

#[test]
fn update_decision_reopens_native_plan_and_refuses_changed_lock() {
    use hirsel_cli_args::{Action, Invocation, parse};
    const CHILD: &str = "HIRSEL_TEST_UPDATE_RESUME";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let native = crate::operator_cli::config::native_cli().unwrap();
        let output = hirsel_test_platform::process::command()
            .current_dir(dir.path())
            .env(CHILD, "1")
            .env("HIRSEL_NATIVE_CLI", native.path)
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success()
                && stdout.contains("1 passed")
                && stdout.contains("plan_digest_mismatch"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    crate::operator_cli::app_fixture::workspace(
        Path::new("."),
        &[crate::operator_cli::app_fixture::Member::plain("api")],
        &["app.host(api)".into()],
    );
    let native = crate::operator_cli::config::native_cli().unwrap();
    let plan = native
        .command()
        .args(["update", "--plan", "--json"])
        .output()
        .unwrap();
    assert!(
        plan.status.success(),
        "{}",
        String::from_utf8_lossy(&plan.stdout)
    );
    let saved: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    let digest = saved["result"]["plan_digest"].as_str().unwrap();
    std::fs::write("review.json", plan.stdout).unwrap();
    let resume = |verdict: &str| {
        std::fs::write(
            "decision.hcfg",
            format!(
                r#"host_v1.Decision(plan_digest: "{digest}", verdict: {verdict}, entries: [])"#
            ),
        )
        .unwrap();
        let Action::Invoke(Invocation::Decide(req)) = parse(
            [
                "op",
                "decide",
                "@review.json",
                "--decision",
                "decision.hcfg",
                "--json",
            ]
            .map(str::to_owned),
        )
        .unwrap() else {
            panic!()
        };
        decide(crate::TEST_COMPILER, req)
    };
    let mut altered = saved.clone();
    altered["result"]["plan"]["lock"]["changed"] = false.into();
    std::fs::write("review.json", altered.to_string()).unwrap();
    assert_ne!(resume("Approve"), 0);
    assert!(!Path::new("hirsel.lock").exists());
    std::fs::write("review.json", saved.to_string()).unwrap();
    assert_eq!(resume("Refuse"), 0);
    assert!(!Path::new("hirsel.lock").exists());
    assert_eq!(resume("Approve"), 0);
    let lock = std::fs::read("hirsel.lock").unwrap();
    assert_eq!(resume("Approve"), 2);
    assert_eq!(std::fs::read("hirsel.lock").unwrap(), lock);
}
