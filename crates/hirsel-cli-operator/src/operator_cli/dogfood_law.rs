use crate::operator_cli::{
    finite::{Envelope, Failure},
    submit,
};
use hirsel_core_driver::prelude::*;

fn offline_fixture(
    root: &std::path::Path,
    store: &hirsel_code_admission::code_store::CodeStore,
) -> String {
    hirsel_core_eval::validate::install();
    use hirsel_code_admission::ObjectKind;
    use hirsel_core_ids::{ContentHash, DefPath};
    use hirsel_core_ir::{
        Identity,
        release_recipe::{Backend, Export, Launch, Recipe, Serve},
    };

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
            target: hirsel_code::TARGET.triple().into(),
            root_limit: 1,
            n_place: 1,
            unit: false,
            exit_status: false,
            accepts_place_links: false,
            sizing: None,
            grants: vec![],
        },
    };
    let recipe = store
        .put(ObjectKind::Recipe, &recipe.encode())
        .unwrap()
        .hash
        .to_string();
    write_offline_app(root);
    recipe
}

/// One hosted Place `app` behind a literal and a wildcard site.
fn write_offline_app(root: &std::path::Path) {
    use crate::operator_cli::app_fixture::{Member, workspace};
    workspace(
        root,
        &[Member::plain("app")],
        &[
            "app.host(app)".into(),
            r#"http.publish(http.site("*.example.test", app))"#.into(),
            r#"http.publish(http.site("app.example.test", app))"#.into(),
        ],
    );
}

/// A standalone package outside any release.
fn write_standalone(root: &std::path::Path) {
    std::fs::write(
        root.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [], dependencies: [], program: Some(Program(grants: Some([Clock]))))"#,
    )
    .unwrap();
}

fn offline_deploy(args: &[&str]) -> Result<Envelope, Failure> {
    hirsel_core_eval::validate::install();
    use hirsel_cli_args::{Action, Invocation, parse};
    let Action::Invoke(Invocation::Deploy(req)) = parse(
        ["deploy", "--plan", "--offline"]
            .into_iter()
            .chain(args.iter().copied())
            .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected deploy")
    };
    let mut env = Envelope::read("deploy");
    submit::submit_for_test(req, &mut env)?;
    Ok(env)
}

/// `deploy --plan --offline ARGS` with each `(key, hash)` recipe slot bound.
fn offline_release(args: &[&str], bound: &[(String, String)]) -> Result<Envelope, Failure> {
    let args = ["--plan", "--offline"]
        .iter()
        .chain(args)
        .copied()
        .collect::<Vec<_>>();
    let req = crate::operator_cli::app_fixture::deploy(&args, bound);
    let mut env = Envelope::read("deploy");
    submit::submit_for_test(req, &mut env)?;
    Ok(env)
}

/// A standalone `--source` deploy names its package, and a source build takes no code store.
#[test]
fn dogfood_standalone_source_names_its_package() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().to_str().unwrap();
    write_standalone(temp.path());
    let code = temp.path().join("code");
    let source = offline_deploy(&["--source", path]).unwrap();
    assert_eq!(source.result_ref()["create"]["name"], "app");
    let err = offline_deploy(&["--source", path, "--code-store", code.to_str().unwrap()]);
    assert_eq!(err.err().unwrap().field(), Some("code-store"));
    let err = offline_deploy(&["--source", path, "--package-store", path]);
    assert_eq!(err.err().unwrap().field(), Some("package-store"));
    let err = offline_deploy(&[path, "--package-store", path])
        .err()
        .unwrap();
    assert!(
        err.to_string()
            .contains("--package-store requires an app.hirsel composition")
    );
}

#[test]
fn dogfood_offline_resolves_default_store_and_names_missing_recipe() {
    use hirsel_code::TARGET as HOST_TARGET;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_core_driver::{
        Driver, Meter, native::Link, native::NativeOptions, test_fixtures::source_request,
    };
    const FIXTURE: &str = "HIRSEL_TEST_OFFLINE_COMPILER_STORE";
    let Some(path) = std::env::var_os(FIXTURE) else {
        let temp = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "operator_cli::deploy_ergonomics_law::dogfood::dogfood_offline_resolves_default_store_and_names_missing_recipe"])
            .env(FIXTURE, temp.path())
            .env("HIRSEL_CACHE_DIR", temp.path().join("compiler"))
            .env("XDG_CONFIG_HOME", temp.path().join("config"))
            .output().unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };
    let root = std::path::PathBuf::from(path);
    let compiler = hirsel_config_schema::user_config::compiler_store().unwrap();
    let release = root.join("release");
    std::fs::create_dir_all(&release).unwrap();
    let loose = offline_fixture(&release, &CodeStore::new(compiler.join("code-store")));
    let path = release.to_str().unwrap();
    let env = offline_deploy(&[path, "--recipe", &loose]).unwrap();
    assert_eq!(
        env.result_ref()["roots"][0]["recipe_resolved"],
        true,
        "{}",
        env.result_ref()
    );
    assert_eq!(env.result_ref()["roots"][0]["recipe"], loose);
    assert_eq!(env.result_ref()["unchecked"], serde_json::json!([]));
    assert_eq!(env.outcome.phase, None);

    let identity = crate::TEST_COMPILER;
    let options = NativeOptions::development(
        identity,
        HOST_TARGET.triple().into(),
        root.join("runtime.a"),
        Link::Driver(root.join("linker")),
        root.join("program"),
        compiler.clone(),
    );
    let inputs = hirsel_driver_fixtures::native_source_inputs(
        "pub fn main() -> Result[(), Exit] { Ok(()) }",
        &root,
    );
    let request = source_request(inputs, &root);
    let entry = request.entry.clone().unwrap();
    let mut driver = Driver::new(identity);
    let checked = driver.check(request, &mut Meter::new(false)).unwrap();
    assert!(checked.accepted(), "{:?}", checked.diagnostics);
    let reached = checked.reachable_recipe(&entry, &options).unwrap();
    let store = CodeStore::cache(&compiler).unwrap();
    let recipe = checked
        .publish_release(&entry, &reached, &options, &store, 0)
        .unwrap()
        .root()
        .to_string();
    let env = offline_deploy(&[path, "--recipe", &recipe]).unwrap();
    assert_eq!(
        env.result_ref()["roots"][0]["recipe_resolved"],
        true,
        "{}",
        env.result_ref()
    );
    assert_eq!(env.result_ref()["roots"][0]["recipe"], recipe);

    let absent = "f1".repeat(32);
    let env = offline_deploy(&[path, "--recipe", &absent]).unwrap();
    let app = &env.result_ref()["roots"][0];
    assert_eq!(app["recipe_resolved"], false);
    let detail = app["recipe_unresolved"].as_str().unwrap();
    assert!(
        detail.contains(&absent) && detail.contains("--code-store DIR"),
        "{detail}"
    );
    assert_eq!(env.outcome.kind, "Planned");
    assert_eq!(env.result_ref()["unchecked"], serde_json::json!(["app"]));
    let phase = env.outcome.phase.as_deref().unwrap_or_default();
    assert!(phase.contains("unchecked app"), "{phase}");
}

#[test]
fn dogfood_wildcard_fronts_keep_only_literal_origin_arguments() {
    let temp = tempfile::tempdir().unwrap();
    write_offline_app(temp.path());
    let recipe = "11".repeat(32);
    let env = offline_deploy(&[temp.path().to_str().unwrap(), "--recipe", &recipe]).unwrap();
    let create = &env.result_ref()["roots"][0]["create"];
    assert_eq!(
        create["args"],
        serde_json::json!([
            "--origin",
            "https://app.example.test",
            "--origin",
            "{origin}"
        ])
    );
    assert_eq!(
        create["fronts"][0]["names"][0],
        serde_json::json!({"name": "*.example.test", "wildcard": true, "challenge": "dns-01"})
    );
}

#[test]
fn deploy_already_at_single_and_mixed_members() {
    use crate::{
        launcher::session::{Attempt, Group, Wire},
        operator::*,
    };
    use hirsel_cli_args::{Action, Invocation, parse};
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_core_ids::{ContentHash, DefPath, hex};
    use hirsel_core_ir::{
        Identity,
        release_recipe::{Backend, Export, Launch, Recipe, Serve},
    };
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        thread,
        time::Duration,
    };

    let authority: u128 = 0x22223333444455556666777788889999;
    let hi = (authority >> 64) as u64;
    let lo = authority as u64;

    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().to_owned();

    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    crate::launcher::admit::write_envelope(
        &state,
        &hirsel_code_admission::limits::control_limits(),
        Default::default(),
    )
    .unwrap();
    let (limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
    let bounds = super::super::bounds::to_wire(&limits, policy, &state).unwrap();

    let code_dir = root.join("code-store");
    let store = CodeStore::new(&code_dir);
    let make_recipe = |name: &str| {
        let recipe = Recipe {
            exports: vec![Export::serve(
                Identity::plain(DefPath::from_full(name).unwrap()),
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
        store
            .put(ObjectKind::Recipe, &recipe.encode())
            .unwrap()
            .hash
    };
    let hub_hash = make_recipe("hub@1/main/main");
    let int_hash = make_recipe("integrations@1/main/main");
    let hub_hex = hub_hash.to_string();
    let int_hex = int_hash.to_string();

    let single_manifest = root.join("single");
    fs::create_dir_all(&single_manifest).unwrap();
    fs::write(
        single_manifest.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/front", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [], dependencies: [], program: Some(Program(grants: Some([Clock]))))"#,
    )
    .unwrap();
    let release = root.join("release");
    {
        use crate::operator_cli::app_fixture::{Member, workspace};
        workspace(
            &release,
            &[Member::plain("front"), Member::plain("worker")],
            &["app.host(front)".into(), "app.host(worker)".into()],
        );
    }
    let bound = [("front", &hub_hex), ("worker", &int_hex)].map(|(k, v)| (k.to_owned(), v.clone()));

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
    let existing_precondition = |name: &str, generation: u64| Precondition {
        name: name.into(),
        generation,
        predecessor: Some(1),
        assembly: vec![0x11; 32],
        store_id: None,
        policy_digest: vec![0x22; 32],
    };

    let hub_digest = vec![0xaa; 32];
    let revision_digest = vec![0xbb; 32];
    let hub_hash_bytes = hub_hash.0.to_vec();
    let int_hash_bytes = int_hash.0.to_vec();
    let hub_digest_server = hub_digest.clone();
    let revision_digest_server = revision_digest.clone();

    let server = thread::spawn(move || {
        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::ObserveGroup("front".into()));
        write_ans(
            &mut s,
            Answer::Precondition(existing_precondition("front", 4)),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert!(matches!(req, Ask::Begin(..)), "expected Begin, got {req:?}");
        write_ans(
            &mut s,
            Answer::AlreadyAt {
                recipe: hub_hash_bytes.clone(),
                desired_digest: hub_digest_server.clone(),
            },
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::ObserveGroup("front".into()));
        write_ans(
            &mut s,
            Answer::Precondition(existing_precondition("front", 4)),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::ObserveGroup("worker".into()));
        write_ans(
            &mut s,
            Answer::Precondition(existing_precondition("worker", 5)),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::DeploymentSave(plan) = req else {
            panic!("expected DeploymentSave, got {req:?}");
        };
        let rev_hash = crate::operator_cli::receipt::fleet::revision(authority, &plan);
        let receipts: Vec<DeploymentReceipt> = plan
            .roots
            .iter()
            .map(|r| {
                let Ask::Begin(id, subject, BeginInput::Attested(recipe), _, _, registration, _) =
                    Ask::decode(&r.begin).unwrap()
                else {
                    panic!("expected an attested root");
                };
                if subject.name == "front" {
                    assert_eq!(recipe, hub_hash_bytes);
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
        write_ans(&mut s, Answer::DeploymentSaved(rev_hash.clone()));
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::DeploymentStatus(rev_hash.clone()));
        write_ans(&mut s, Answer::DeploymentStatus(rev_hash, true, receipts));
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert!(matches!(req, Ask::Begin(..)));
        write_ans(
            &mut s,
            Answer::AlreadyAt {
                recipe: hub_hash_bytes.clone(),
                desired_digest: hub_digest_server.clone(),
            },
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::Begin(int_id, ..) = req else {
            panic!("expected Begin for worker");
        };
        for lo in 1..=4 {
            write_ans(
                &mut s,
                Answer::State(
                    int_id.clone(),
                    Principal::Uid(operator_uid()),
                    Group {
                        name: "worker".into(),
                        incarnation: 5,
                    },
                    Input::Attested(int_hash_bytes.clone()),
                    Phase::Assembling(Attempt { hi: 0, lo }),
                ),
            );
            thread::sleep(Duration::from_millis(200));
        }
        write_ans(
            &mut s,
            Answer::State(
                int_id,
                Principal::Uid(operator_uid()),
                Group {
                    name: "worker".into(),
                    incarnation: 5,
                },
                Input::Attested(int_hash_bytes.clone()),
                Phase::Installed(
                    2,
                    vec![0x99; 32],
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
        assert_eq!(req, Ask::ObserveGroup("front".into()));
        write_ans(
            &mut s,
            Answer::Precondition(existing_precondition("front", 4)),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::ObserveGroup("worker".into()));
        write_ans(
            &mut s,
            Answer::Precondition(existing_precondition("worker", 5)),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        let Ask::DeploymentSave(plan) = req else {
            panic!("expected DeploymentSave")
        };
        for (root, expected) in plan.roots.iter().zip([&hub_hash_bytes, &int_hash_bytes]) {
            let Ask::Begin(_, _, BeginInput::Attested(recipe), ..) =
                Ask::decode(&root.begin).unwrap()
            else {
                panic!("expected an attested member");
            };
            assert_eq!(&recipe, expected);
        }
        write_ans(
            &mut s,
            Answer::AlreadyAt {
                recipe: vec![],
                desired_digest: revision_digest_server,
            },
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::ObserveGroup("front".into()));
        write_ans(
            &mut s,
            Answer::Precondition(existing_precondition("front", 4)),
        );
        drop(s);
        let (mut s, req) = accept_pinned(&listener);
        let Ask::Begin(id, ..) = req else {
            panic!("expected Begin")
        };
        write_ans(
            &mut s,
            Answer::State(
                id,
                Principal::Uid(operator_uid()),
                Group {
                    name: "front".into(),
                    incarnation: 4,
                },
                Input::Attested(hub_hash_bytes),
                Phase::Assembling(Attempt { hi: 0, lo: 1 }),
            ),
        );
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        assert_eq!(
            s.read(&mut [0]).unwrap(),
            0,
            "observer should detach from silent host"
        );
        drop(s);
    });

    let Action::Invoke(Invocation::Deploy(req)) = parse(
        [
            "deploy",
            single_manifest.to_str().unwrap(),
            "--recipe",
            &hub_hex,
            "--code-store",
            code_dir.to_str().unwrap(),
            "--context",
            pin.to_str().unwrap(),
            "--wait",
            "--approve",
            "all",
            "--json",
        ]
        .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected deploy");
    };
    let mut env = Envelope::read("deploy");
    env.contract = crate::operator_cli::finite::ContractMode::Submit;
    submit::submit_for_test(req, &mut env).unwrap();
    assert_eq!(env.exit, 0);
    assert_eq!(env.outcome.kind, "AlreadyAt");
    assert_eq!(
        env.outcome.effect,
        crate::operator_cli::finite::Effect::None
    );
    assert_eq!(env.target.as_ref().unwrap()["group"], "front");
    assert_eq!(env.target.as_ref().unwrap()["incarnation"], "4");
    assert_eq!(env.result_ref()["already_at"], true);
    assert_eq!(env.result_ref()["recipe"], hub_hex);
    assert_eq!(env.result_ref()["desired_digest"], hex::encode(&hub_digest));
    assert!(
        env.text
            .iter()
            .any(|line| line.contains("already at") && line.contains(&hub_hex)),
        "missing human-readable already at line: {:?}",
        env.text
    );

    let req = crate::operator_cli::app_fixture::deploy(
        &[
            release.to_str().unwrap(),
            "--code-store",
            code_dir.to_str().unwrap(),
            "--context",
            pin.to_str().unwrap(),
            "--wait=500ms",
            "--json",
        ],
        &bound,
    );
    let mut env = Envelope::read("deploy");
    env.contract = crate::operator_cli::finite::ContractMode::Submit;
    submit::submit_for_test(req, &mut env).unwrap();
    assert_eq!(env.exit, 0);
    assert_eq!(env.outcome.kind, "DeploymentSaved");
    let roots = env.result_ref()["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0]["group"], "front");
    assert_eq!(roots[0]["outcome"]["kind"], "AlreadyAt");
    assert_eq!(roots[0]["result"]["recipe"], hub_hex);
    assert_eq!(roots[1]["group"], "worker");
    assert_eq!(roots[1]["outcome"]["kind"], "Completed");
    assert!(
        env.text
            .iter()
            .any(|line| line.contains("front") && line.contains("already at")),
        "missing member already at text: {:?}",
        env.text
    );

    let req = crate::operator_cli::app_fixture::deploy(
        &[
            release.to_str().unwrap(),
            "--code-store",
            code_dir.to_str().unwrap(),
            "--context",
            pin.to_str().unwrap(),
            "--wait",
            "--json",
        ],
        &bound,
    );
    let mut env = Envelope::read("deploy");
    env.contract = crate::operator_cli::finite::ContractMode::Submit;
    submit::submit_for_test(req, &mut env).unwrap();
    assert_eq!(env.exit, 0);
    assert_eq!(env.outcome.kind, "AlreadyAt");
    assert_eq!(
        env.outcome.effect,
        crate::operator_cli::finite::Effect::None
    );
    assert_eq!(env.result_ref()["already_at"], true);
    assert_eq!(
        env.result_ref()["desired_digest"],
        hex::encode(&revision_digest)
    );
    let roots = env.result_ref()["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0]["outcome"]["kind"], "AlreadyAt");
    assert_eq!(roots[1]["outcome"]["kind"], "AlreadyAt");

    let Action::Invoke(Invocation::Deploy(req)) = parse(
        [
            "deploy",
            single_manifest.to_str().unwrap(),
            "--recipe",
            &hub_hex,
            "--code-store",
            code_dir.to_str().unwrap(),
            "--context",
            pin.to_str().unwrap(),
            "--wait=500ms",
            "--json",
        ]
        .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected deploy")
    };
    let mut env = Envelope::read("deploy");
    let failure = submit::submit_for_test(req, &mut env).unwrap_err();
    assert_eq!(env.result_ref()["phase"], "assembling");
    env.fail(failure);
    assert_eq!(env.exit, 75);
    assert_eq!(
        env.outcome.effect,
        crate::operator_cli::finite::Effect::Possible
    );
    assert_eq!(
        serde_json::to_value(&env.error).unwrap()["code"],
        "deadline"
    );

    server.join().unwrap();
}

#[path = "revision_frame_law.rs"]
mod revision_frame;

/// A pinned and a published class of one template lower to the same ceiling, and only the
/// pinned one carries the template's recipe.
#[test]
fn pinned_and_published_classes_lower_the_same_valued_ceiling() {
    use crate::operator::Code;
    use crate::operator_cli::app_fixture::{Member, workspace};
    use crate::operator_cli::{config, plan_render};

    let temp = tempfile::tempdir().unwrap();
    let child = Member {
        key: "child",
        grants: r#"Clock, Random, Tasks, ReadOnlyDir("assets"), Dir("store"), Dir("extra")"#,
        params: "",
    };
    workspace(
        temp.path(),
        &[Member::plain("hub"), child],
        &[
            "app.host(hub)".into(),
            r#"app.class(hub, "fixed", app.pinned(app.template("worker", "child")), app.ClassPolicy(children: 1, memory: 1024, retire: app.Delete, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))"#.into(),
            r#"app.class(hub, "apps", app.published(app.template("worker", "child"), 2), app.ClassPolicy(children: 1, memory: 1024, retire: app.Delete, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))"#.into(),
        ],
    );
    let recipe = "a".repeat(64);
    let recipes = [("hub", &recipe), ("worker", &recipe)]
        .map(|(k, v)| (k.to_owned(), v.clone()))
        .into();
    let declaration =
        config::Declaration::open(crate::TEST_COMPILER, temp.path(), &[], &recipes, None).unwrap();
    let plan = declaration.group("hub").unwrap();
    let [published, pinned] = plan.registration.classes.as_slice() else {
        panic!("expected both classes");
    };
    assert_eq!(pinned.code, Code::Pinned([0xaa; 32]));
    assert_eq!(published.code, Code::Published(vec![], 2));
    assert_eq!(
        published.ceiling.lines().collect::<Vec<_>>(),
        [
            "Clock",
            "Random",
            "Tasks",
            "ReadOnlyDir=assets",
            "Dir=extra"
        ]
    );
    let shown = plan_render::classes_json(&plan.registration.classes, "t", "hub", false);
    let [published, pinned] = [&shown[0], &shown[1]];
    assert_eq!(pinned["ceiling"], published["ceiling"]);
    let bound = [
        ("hub".to_owned(), recipe.clone()),
        ("worker".to_owned(), recipe),
    ];
    let env = offline_release(&[temp.path().to_str().unwrap()], &bound).unwrap();
    let result = env.result_ref();
    assert_eq!(
        result["app"]["class_ceilings"]["worker"],
        serde_json::json!([
            "Clock",
            "Random",
            "Tasks",
            r#"ReadOnlyDir("assets")"#,
            r#"Dir("extra")"#
        ])
    );
    let places = result["roots"][0]["create"]["places"].as_array().unwrap();
    assert_eq!(places.len(), 2);
    for expected in [pinned, published] {
        let place = places
            .iter()
            .find(|p| p["param"] == expected["param"])
            .unwrap();
        assert_eq!(place["ceiling"], expected["ceiling"]);
    }
}

/// An unbound Pinned class template is an unresolved slot of the plan, not a refusal of it;
/// delivery still refuses the root until the template's recipe is bound.
#[test]
fn unbound_pinned_template_plans_unresolved_and_refuses_delivery() {
    use crate::operator_cli::app_fixture::{Member, workspace};
    use crate::operator_cli::config;

    let temp = tempfile::tempdir().unwrap();
    workspace(
        temp.path(),
        &[Member::plain("hub"), Member::plain("child")],
        &[
            "app.host(hub)".into(),
            r#"app.class(hub, "fixed", app.pinned(app.template("worker", "child")), app.ClassPolicy(children: 1, memory: 1024, retire: app.Delete, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))"#.into(),
        ],
    );
    let hub = [("hub".to_owned(), "a".repeat(64))];
    let env = offline_release(&[temp.path().to_str().unwrap()], &hub).unwrap();
    let result = env.result_ref();
    assert!(
        result["app"]["unresolved"]
            .as_array()
            .unwrap()
            .contains(&"missing required recipe worker".into()),
        "{result}"
    );
    assert_eq!(result["unresolved"], serde_json::json!(["hub"]));
    assert_eq!(
        result["roots"][0]["unbound_templates"],
        serde_json::json!(["worker"])
    );

    let recipes = hub.into();
    let declaration =
        config::Declaration::open(crate::TEST_COMPILER, temp.path(), &[], &recipes, None).unwrap();
    assert_eq!(
        declaration.group("hub").err().unwrap().to_string(),
        "Places `fixed`: missing required recipe worker"
    );
}
