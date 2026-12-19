//! Single-group `hirsel rollback ACTIVATION --group G` against a scripted operator socket.

/// Bug: the historical answer carried no `deploy.assets` manifest and the rollback Begin
/// registered none, so a rolled-back release with assets started without its asset directory.
/// Law: the Begin registers exactly the manifest the host's historical answer names, uploads
/// no workspace file (a host asset need fails closed), and a retry of the same request resends
/// the same Begin without asking for the historical release again.
#[test]
fn single_group_rollback_registers_the_historical_release_assets() {
    use crate::operator::{Answer, Ask, AssetFile, AssetManifest, BeginInput, Precondition};
    use crate::{
        launcher::{
            objects::{AssembledArtifact, Records},
            session::{Attempt, Wire},
        },
        operator::Needed,
    };
    use hirsel_cli_args::{Action, Invocation, parse};
    use hirsel_code_admission::AssemblyRecord;
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_core_ids::{ContentHash, DefPath};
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
    };

    const CHILD: &str = "HIRSEL_TEST_HISTORICAL_ROLLBACK";
    if std::env::var_os(CHILD).is_none() {
        let temp = crate::operator_cli::test_root::operator_test_root();
        let package = temp.path().join("package");
        fs::create_dir_all(&package).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .current_dir(&package)
            .env(CHILD, "1")
            .env("XDG_STATE_HOME", temp.path().join("state-home"))
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let authority: u128 = 0x3333444455556666777788889999aaaa;
    let (hi, lo) = ((authority >> 64) as u64, authority as u64);
    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().to_owned();
    fs::write(
        "hirsel.hcfg",
        r#"pkg_v1.Package(name: "local/api", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [], dependencies: [], program: Some(Program(grants: Some([Clock]))))"#,
    )
    .unwrap();
    fs::create_dir_all("site").unwrap();
    fs::write("site/index.txt", b"workspace bytes").unwrap();

    let state = root.join("state");
    fs::create_dir_all(state.join("objects")).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let limits = hirsel_code_admission::limits::control_limits();
    crate::launcher::admit::write_envelope(&state, &limits, Default::default()).unwrap();
    let (read_limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
    let bounds = crate::operator_cli::bounds::to_wire(&read_limits, policy, &state).unwrap();
    let recipe = Recipe {
        exports: vec![Export::serve(
            Identity::plain(DefPath::from_full("api@1/main/main").unwrap()),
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
            unit: false,
            backend: Backend::Cranelift,
            target: bounds.target.clone(),
            root_limit: 1,
            n_place: 1,
            exit_status: false,
            accepts_place_links: false,
            sizing: None,
            grants: vec![hirsel_core_ir::release_recipe::GrantBinding {
                ordinal: 0,
                kind: hirsel_core_ids::launch::GrantKind::Dir,
                values: vec![hirsel_core_ids::launch::read_only_dir_slot("site").unwrap()],
                archive: None,
                policy: None,
            }],
        },
    };
    let stored = CodeStore::new(&state.join("code"))
        .put(ObjectKind::Recipe, &recipe.encode())
        .unwrap();
    let recipe_hash = stored.hash;
    let module = b"module";
    let record = AssemblyRecord::new_packed(stored, ContentHash([0x62; 32]), 1, module);
    let assembly = record.identity;
    Records::open(&state.join("objects"))
        .unwrap()
        .put_assembly(&record, AssembledArtifact::Packed(module))
        .unwrap();

    let sock = state.join("operator.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    fs::set_permissions(&sock, fs::Permissions::from_mode(0o600)).unwrap();
    let pin = root.join("contexts.json");
    fs::write(
        &pin,
        serde_json::json!({
            "active": "test",
            "entries": {"test": {
                "kind": "local",
                "state": state,
                "authority": format!("{authority:032x}"),
            }},
        })
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(&pin, fs::Permissions::from_mode(0o600)).unwrap();

    fn read_ask(socket: &mut UnixStream) -> Option<Ask> {
        let mut size = [0u8; 4];
        socket.read_exact(&mut size).ok()?;
        let mut body = vec![0u8; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).ok()?;
        Some(Ask::decode(&body).unwrap())
    }
    fn write_ans(socket: &mut UnixStream, ans: Answer) {
        let bytes = ans.encode();
        socket
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(&bytes).unwrap();
    }
    let accept = move |listener: &UnixListener| -> (UnixStream, Ask) {
        let (mut socket, _) = listener.accept().unwrap();
        assert_eq!(read_ask(&mut socket), Some(Ask::Identify));
        write_ans(&mut socket, Answer::Catalog(hi, lo));
        let Some(Ask::Pinned(got_hi, got_lo, inner)) = read_ask(&mut socket) else {
            panic!("expected Pinned");
        };
        assert_eq!((got_hi, got_lo), (hi, lo));
        (socket, Ask::decode(&inner).unwrap())
    };

    let saved = AssetManifest {
        roots: vec!["site".into()],
        files: vec![AssetFile {
            path: "site/index.txt".into(),
            digest: vec![0x5a; 32],
            len: 13,
        }],
    };
    let subject = Precondition {
        name: "api".into(),
        generation: 7,
        predecessor: Some(3),
        assembly: vec![0x22; 32],
        store_id: None,
        policy_digest: vec![0x33; 32],
    };
    let request = "0123456789abcdef0123456789abcdef";
    let server = {
        let (saved, subject) = (saved.clone(), subject.clone());
        thread::spawn(move || {
            let (mut s, ask) = accept(&listener);
            assert_eq!(ask, Ask::Historical("api".into(), Some(7), 1));
            write_ans(
                &mut s,
                Answer::Historical(subject, assembly.0.to_vec(), Some(saved.clone())),
            );
            drop(s);
            let mut begins = Vec::new();
            let (mut s, ask) = accept(&listener);
            let Ask::Begin(ref d, _, BeginInput::Attested(ref r), _, _, ref registration, _) = ask
            else {
                panic!("expected an attested Begin, got {ask:?}");
            };
            assert_eq!(*r, recipe_hash.0.to_vec());
            assert_eq!(registration.assets.as_ref(), Some(&saved));
            begins.push(ask.encode());
            write_ans(
                &mut s,
                Answer::Need(
                    d.clone(),
                    Attempt { hi: 1, lo: 2 },
                    vec![Needed::AssetBlob([0x5a; 32])],
                    true,
                ),
            );
            let mut after = Vec::new();
            while let Some(ask) = read_ask(&mut s) {
                after.push(ask);
            }
            assert!(
                !after
                    .iter()
                    .any(|a| matches!(a, Ask::Data(..) | Ask::End(..))),
                "a rollback uploaded workspace bytes: {after:?}"
            );
            let (mut s, ask) = accept(&listener);
            begins.push(ask.encode());
            assert_eq!(begins[0], begins[1], "the retry sent another Begin");
            write_ans(
                &mut s,
                Answer::AlreadyAt {
                    recipe: recipe_hash.0.to_vec(),
                    desired_digest: vec![0x44; 32],
                },
            );
            drop(s);
        })
    };

    let rollback = || {
        let args = [
            "rollback",
            "1",
            "--group",
            "api@7",
            "--request-id",
            request,
            "--context",
            pin.to_str().unwrap(),
            "--json",
        ];
        let Action::Invoke(Invocation::Deploy(req)) = parse(args.map(str::to_owned)).unwrap()
        else {
            panic!("expected Deploy invocation");
        };
        let mut env = super::finite::Envelope::read("rollback");
        let result = super::submit::submit_for_test(req, &mut env);
        (env, result)
    };
    let (_, refused) = rollback();
    let refused = refused.expect_err("a missing saved asset blob must fail the rollback");
    let refusal = serde_json::to_value(&refused.refusal).unwrap();
    assert_eq!(refusal["code"], "input_required", "{refusal}");
    let (env, retried) = rollback();
    retried.unwrap();
    assert_eq!(env.outcome.kind, "AlreadyAt");
    server.join().unwrap();
}
