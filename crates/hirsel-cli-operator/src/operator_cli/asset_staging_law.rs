use hirsel_pkg::package_content::{Binding, Content, Id, Root, Source};
use hirsel_pkg::package_store::PackageStore;
use sha2::{Digest, Sha256};

const JS: &[u8] = b"export const wasm = new URL('./cmd.wasm', import.meta.url);";
const WASM: &[u8] = b"\0asm\x01\0\0\0";
pub(super) fn isolated_store() -> bool {
    const CHILD: &str = "HIRSEL_TEST_ASSET_STORE";
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let temp = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .env(CHILD, "1")
        .env("HIRSEL_CACHE_DIR", temp.path().join("cache"))
        .env("XDG_CACHE_HOME", temp.path())
        .env("XDG_STATE_HOME", temp.path())
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn libraries(store: &PackageStore) -> (Root, Root) {
    let mut content = Content {
        id: Id {
            name: "fixture.test/leaf".into(),
            major: 1,
        },
        version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 6, 0),
        comptime: Default::default(),
        bindings: Default::default(),
        files: [(
            "main.hirsel".into(),
            Source {
                module: vec!["main".into()],
                bytes: Default::default(),
            },
        )]
        .into(),
        foreign: Default::default(),
        assets: [("web/transitive.js".into(), b"transitive".to_vec().into())].into(),
        extension: Default::default(),
    };
    let install = |c: &Content| {
        let (root, bytes) = c.inventory().unwrap().encode().unwrap();
        store.install_entry(root, &bytes).unwrap();
        root
    };
    let leaf = install(&content);
    content
        .bindings
        .insert("leaf".into(), (content.id.clone(), Binding::Exact(leaf)));
    content.id.name = "fixture.test/direct".into();
    content.assets = [
        ("web/loader.js".into(), JS.to_vec().into()),
        ("web/cmd.wasm".into(), WASM.to_vec().into()),
        ("unselected.js".into(), b"unselected".to_vec().into()),
    ]
    .into();
    (install(&content), leaf)
}

#[test]
fn deploy_assets_end_to_end_dotfiles_decoupled_from_source_bytes_and_symlink_refused() {
    use super::{finite::Envelope, submit};
    use crate::{
        launcher::{
            assets::AssetStager,
            session::{Attempt, Event, Group, ManifestFile, Wire},
        },
        operator::*,
    };
    use hirsel_cli_args::{Action, Invocation, parse};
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
        os::{
            fd::{AsFd, OwnedFd},
            unix::{
                fs::{PermissionsExt, symlink},
                net::{UnixListener, UnixStream},
            },
        },
        path::Path,
        thread,
    };

    fn make_writable(path: &Path) {
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return;
            }
            if meta.is_dir() {
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
                if let Ok(entries) = fs::read_dir(path) {
                    for entry in entries.flatten() {
                        make_writable(&entry.path());
                    }
                }
            } else {
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
            }
        }
    }

    if !isolated_store() {
        return;
    }
    let authority: u128 = 0x55556666777788889999aaaabbbbcccc;
    let hi = (authority >> 64) as u64;
    let lo = authority as u64;

    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().to_owned();

    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();

    let limits = hirsel_code_admission::limits::control_limits();
    let policy = crate::launch_settings::HostPolicy {
        source_bytes: 256,
        ..Default::default()
    };
    crate::launcher::admit::write_envelope(&state, &limits, policy).unwrap();
    let (read_limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
    let bounds = super::bounds::to_wire(&read_limits, policy, &state).unwrap();

    let code_dir = root.join("code-store");
    let store = CodeStore::new(&code_dir);
    let recipe = Recipe {
        exports: vec![Export::serve(
            Identity::plain(DefPath::from_full("front@1/main/main").unwrap()),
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
            grants: vec![hirsel_core_ir::release_recipe::GrantBinding {
                ordinal: 0,
                kind: hirsel_core_ids::launch::GrantKind::Dir,
                values: vec![hirsel_core_ids::launch::read_only_dir_slot("web").unwrap()],
                archive: None,
                policy: None,
            }],
        },
    };
    let recipe_hash = store
        .put(ObjectKind::Recipe, &recipe.encode())
        .unwrap()
        .hash;
    let recipe_hex = recipe_hash.to_string();

    let app_dir = root.join("app");
    let build_dir = app_dir.join("web/build");
    fs::create_dir_all(build_dir.join(".svelte-kit/immutable")).unwrap();
    fs::create_dir_all(build_dir.join(".well-known")).unwrap();

    let svelte_entry = b"export const entry = 'svelte-kit-dotdir';\n".to_vec();
    let security_txt = b"Contact: mailto:security@example.test\n".to_vec();
    const BUNDLE_LEN: usize = super::CHUNK + 1;
    let big_bundle = vec![0x42u8; BUNDLE_LEN];

    fs::write(
        build_dir.join(".svelte-kit/immutable/entry.js"),
        &svelte_entry,
    )
    .unwrap();
    fs::write(build_dir.join(".well-known/security.txt"), &security_txt).unwrap();
    fs::write(build_dir.join("app.bundle.js"), &big_bundle).unwrap();

    let members = [super::app_fixture::Member {
        key: "front",
        grants: r#"Clock, ReadOnlyDir("web")"#,
        params: "web: Dir",
    }];
    super::app_fixture::workspace(
        &app_dir,
        &members,
        &[
            "app.host(front)".into(),
            r#"app.place_assets(front, "web", "web/build")"#.into(),
        ],
    );
    let packages = root.join("operator-packages");
    let library = hirsel_core_driver::test_fixtures::pin_library(&app_dir, "front", &packages);
    let bound = [("front".to_owned(), recipe_hex.clone())];

    {
        let (evaluator, mut plan) = super::config::open_release(
            crate::TEST_COMPILER,
            &root.join("review-store"),
            &app_dir,
            false,
            Some(&packages),
        )
        .unwrap()
        .unwrap();
        plan.bind_recipes(&bound).unwrap();
        super::config::settle(&mut plan).unwrap();
        let lower = || {
            let capture = evaluator.revalidate(&plan).unwrap();
            super::config::Declaration::from_plan(&plan, &capture, &[]).unwrap()
        };
        let group = lower().group("front").unwrap();
        let capture = |recipe: &Recipe| {
            super::assets::AssetBundle::capture(
                &group.base,
                &group.assets,
                &group.registration,
                None,
                Some(recipe),
                None,
            )
        };
        let path = build_dir.join("app.bundle.js");
        let other = vec![0x43; big_bundle.len()];
        let reviewed = capture(&recipe).unwrap();
        let mut stager = AssetStager::new(&root.join("prior"));
        let stage = |stager: &mut AssetStager, bundle: &super::assets::AssetBundle| {
            let a = Attempt { hi: 1, lo: 1 };
            let files = bundle
                .manifest
                .files
                .iter()
                .map(|f| ManifestFile {
                    path: f.path.clone(),
                    digest: f.digest.clone(),
                    len: f.len,
                })
                .collect();
            let events = stager.start(a, bundle.manifest.roots.clone(), files, None);
            if let [Event::AssetsNeed(_, wanted, true)] = events.as_slice() {
                let wanted = wanted
                    .iter()
                    .map(|b| b.as_slice().try_into().unwrap())
                    .collect::<Vec<_>>();
                bundle
                    .stream_to(&wanted, |bytes| {
                        assert!(stager.data(a, &bytes).is_empty());
                        Ok(())
                    })
                    .unwrap();
                stager.end(a)
            } else {
                events
            }
        };
        let cached = Attempt { hi: 1, lo: 2 };
        let request = stager.start(
            cached,
            vec!["web".into()],
            vec![ManifestFile {
                path: "web/app.bundle.js".into(),
                digest: Sha256::digest(&other).to_vec(),
                len: other.len() as u64,
            }],
            None,
        );
        assert!(matches!(request.as_slice(), [Event::AssetsNeed(..)]));
        assert!(stager.data(cached, &other).is_empty());
        let stale = stager.end(cached);
        assert!(matches!(stale.as_slice(), [Event::AssetsStaged(..)]));
        let initial = stage(&mut stager, &reviewed);
        assert!(matches!(initial.as_slice(), [Event::AssetsStaged(..)]));
        assert_ne!(stale, initial);
        fs::write(&path, &other).unwrap();
        let substituted = capture(&recipe);
        fs::write(&path, &big_bundle).unwrap();
        evaluator.revalidate(&plan).unwrap();
        fs::write(&path, &other).unwrap();
        assert!(
            substituted
                .err()
                .unwrap()
                .to_string()
                .contains("differs from review")
        );
        assert!(capture(&recipe).is_err());
        let mut sent = Vec::new();
        reviewed
            .stream_to(&[Sha256::digest(&big_bundle).into()], |b| {
                sent.extend(b);
                Ok(())
            })
            .unwrap();
        assert_eq!(sent, big_bundle);
        assert_eq!(stage(&mut stager, &reviewed), initial);
        fs::write(&path, &big_bundle[..BUNDLE_LEN - 1]).unwrap();
        assert!(
            capture(&recipe)
                .err()
                .unwrap()
                .to_string()
                .contains("differs from review")
        );
        fs::remove_file(&path).unwrap();
        assert!(
            capture(&recipe)
                .err()
                .unwrap()
                .to_string()
                .contains("missing reviewed asset")
        );
        fs::write(&path, &big_bundle).unwrap();
        let extra = build_dir.join("extra");
        fs::write(&extra, b"").unwrap();
        assert!(
            capture(&recipe)
                .err()
                .unwrap()
                .to_string()
                .contains("unexpected asset")
        );
        fs::remove_file(extra).unwrap();
        let mut wrong = recipe.clone();
        wrong.launch.grants[0].values =
            vec![hirsel_core_ids::launch::read_only_dir_slot("other").unwrap()];
        assert!(
            capture(&wrong)
                .err()
                .unwrap()
                .to_string()
                .contains("ReadOnlyDir")
        );
        let mut saved = reviewed.manifest.clone();
        super::assets::validate_saved(&saved, Some(&recipe)).unwrap();
        assert!(super::assets::validate_saved(&saved, Some(&wrong)).is_err());
        saved.roots.push("web/sub".into());
        assert!(super::assets::validate_saved(&saved, None).is_err());
        saved.roots.pop();
        saved.files[0].digest.pop();
        assert!(super::assets::validate_saved(&saved, None).is_err());
        saved.files[0].digest.push(1);
        saved.files[0].path = "web2/sub".into();
        assert!(super::assets::validate_saved(&saved, None).is_err());
        make_writable(&root.join("prior"));
    }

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

    let evil_link = build_dir.join("escape.link");
    symlink("/etc/hosts", &evil_link).unwrap();
    {
        let args = [
            app_dir.to_str().unwrap(),
            "--package-store",
            packages.to_str().unwrap(),
            "--code-store",
            code_dir.to_str().unwrap(),
            "--context",
            pin.to_str().unwrap(),
        ];
        let req = super::app_fixture::deploy(&args, &bound);
        let mut env = Envelope::read("deploy");
        let err = submit::submit_for_test(req, &mut env)
            .expect_err("symlink inside deploy.assets source must be refused");
        assert!(
            format!("{err:?}").contains("unexpected file in asset tree front web"),
            "expected the symlink refused, got: {err:?}"
        );
    }
    fs::remove_file(&evil_link).unwrap();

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

    let state_server = state.clone();
    let recipe_hash_bytes = recipe_hash.0.to_vec();
    let server = thread::spawn(move || {
        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::ObserveGroup("front".into()));
        write_ans(
            &mut s,
            Answer::Precondition(Precondition {
                name: "front".into(),
                generation: 0,
                predecessor: None,
                assembly: vec![],
                store_id: None,
                policy_digest: vec![],
            }),
        );
        drop(s);

        let (mut s, req) = accept_pinned(&listener);
        assert!(!String::from_utf8_lossy(&req.encode()).contains("operator-packages"));
        let Ask::DeploymentSave(plan) = req else {
            panic!("expected DeploymentSave, got {req:?}");
        };
        let receipts = plan
            .roots
            .iter()
            .map(|root| {
                let Ask::Register(request, _, _, _, _, subject, _) =
                    Ask::decode(&root.begin).unwrap()
                else {
                    panic!("expected a Register root for the absent group");
                };
                DeploymentReceipt {
                    name: subject.name,
                    request,
                    intent_digest: root.intent_digest.clone(),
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
        let revision = crate::operator_cli::receipt::fleet::revision(authority, &plan);
        write_ans(&mut s, Answer::DeploymentSaved(revision.clone()));
        let (mut s, req) = accept_pinned(&listener);
        assert_eq!(req, Ask::DeploymentStatus(revision.clone()));
        write_ans(&mut s, Answer::DeploymentStatus(revision, true, receipts));
        let (mut s, req) = accept_pinned(&listener);
        let (op_id, registration) = match req {
            Ask::Register(id, reg, Input::Attested(_), ..) => (id, reg),
            other => panic!("expected an attested Register, got {other:?}"),
        };
        let manifest = registration
            .assets
            .clone()
            .expect("Registration.assets must be populated");
        let mut roots = manifest.roots.clone();
        roots.sort();
        assert_eq!(roots, vec!["web"]);
        let mut manifest_paths: Vec<&str> =
            manifest.files.iter().map(|f| f.path.as_str()).collect();
        manifest_paths.sort_unstable();
        assert_eq!(
            manifest_paths,
            vec![
                "web/.svelte-kit/immutable/entry.js",
                "web/.well-known/security.txt",
                "web/app.bundle.js",
            ]
        );

        assert_eq!(registration.packages, [library.0]);
        let bundle = manifest
            .files
            .iter()
            .find(|f| f.path == "web/app.bundle.js")
            .unwrap();
        assert_eq!(bundle.len, BUNDLE_LEN as u64);

        let mut stager = AssetStager::new(&state_server);
        let attempt = Attempt { hi: 0, lo: 1 };
        let mfiles: Vec<ManifestFile> = manifest
            .files
            .iter()
            .map(|f| ManifestFile {
                path: f.path.clone(),
                digest: f.digest.clone(),
                len: f.len,
            })
            .collect();
        let events = stager.start(attempt, manifest.roots.clone(), mfiles, None);
        let [Event::AssetsNeed(got_a, digests, true)] = events.as_slice() else {
            panic!("expected single AssetsNeed, got {events:?}");
        };
        assert_eq!(*got_a, attempt);
        assert_eq!(digests.len(), 3);

        let needed: Vec<Needed> = digests
            .iter()
            .map(|d| Needed::AssetBlob(d.as_slice().try_into().unwrap()))
            .collect();
        write_ans(&mut s, Answer::Need(op_id.clone(), attempt, needed, true));

        let staged = loop {
            match read_ask(&mut s) {
                Ask::Data(id, a, chunk) => {
                    assert_eq!(id, op_id);
                    assert_eq!(a, attempt);
                    let evs = stager.data(attempt, &chunk);
                    assert!(
                        evs.is_empty(),
                        "unexpected error events during data: {evs:?}"
                    );
                }
                Ask::End(id, a) => {
                    assert_eq!(id, op_id);
                    assert_eq!(a, attempt);
                    let evs = stager.end(attempt);
                    let [Event::AssetsStaged(a, digest)] = evs.as_slice() else {
                        panic!("expected AssetsStaged, got {evs:?}");
                    };
                    assert_eq!(*a, attempt);
                    let staged = digest.clone();
                    write_ans(
                        &mut s,
                        Answer::State(
                            op_id.clone(),
                            Principal::Uid(operator_uid()),
                            Group {
                                name: registration.name.clone(),
                                incarnation: 1,
                            },
                            Input::Attested(recipe_hash_bytes.clone()),
                            Phase::Installed(
                                1,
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
                    break staged;
                }
                other => panic!("unexpected Ask during asset stream: {other:?}"),
            }
        };
        staged
    });

    let args = [
        app_dir.to_str().unwrap(),
        "--package-store",
        packages.to_str().unwrap(),
        "--code-store",
        code_dir.to_str().unwrap(),
        "--context",
        pin.to_str().unwrap(),
        "--json",
        "--wait",
        "--set",
        "deploy.trusted=true",
    ];
    let req = super::app_fixture::deploy(&args, &bound);
    let mut env = Envelope::read("deploy");
    submit::submit_for_test(req, &mut env).unwrap();
    assert_eq!(env.exit, 0, "expected exit 0, got: {:?}", env.error);
    assert_eq!(env.outcome.kind, "DeploymentSaved");

    let generation = server.join().unwrap();
    let operations = hirsel_cli_launcher::operator_cli::receipt::operations_dir().unwrap();
    let request = env.operation.as_ref().unwrap()["children"][0]["request"]
        .as_str()
        .unwrap();
    let path = operations.join(format!("host-{authority:032x}-{request}.json"));
    let receipt = fs::read_to_string(path).unwrap();
    assert!(!receipt.contains("operator-packages"));
    let receipt: super::receipt::Receipt = serde_json::from_str(&receipt).unwrap();
    assert_eq!(receipt.inputs.code.as_deref(), Some(code_dir.as_path()));
    let workdir = root.join("work");
    fs::create_dir_all(&workdir).unwrap();
    let tree = crate::launcher::assets::open_tree(&state, &generation).unwrap();
    let work = fs::File::open(&workdir).unwrap();
    let grant = |path: &str| {
        hirsel_rt_host::os::directory_grant::open_read_only(
            Some(work.as_fd()),
            Some(tree.as_fd()),
            Path::new(path),
        )
        .unwrap()
    };
    fn beneath(dir: &OwnedFd, rel: &str) -> OwnedFd {
        use rustix::fs::{Mode, OFlags};
        let mut at = dir.try_clone().unwrap();
        for name in rel.split('/') {
            at = rustix::fs::openat(
                &at,
                name,
                OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::empty(),
            )
            .unwrap_or_else(|e| panic!("`{rel}` does not resolve beneath its grant: {e}"));
        }
        at
    }
    let read = |dir: &OwnedFd, rel: &str| {
        let mut out = Vec::new();
        fs::File::from(beneath(dir, rel))
            .read_to_end(&mut out)
            .unwrap();
        out
    };
    let mode = |dir: &OwnedFd, rel: &str| {
        fs::File::from(beneath(dir, rel))
            .metadata()
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };

    let web = grant("web");
    assert_eq!(read(&web, ".svelte-kit/immutable/entry.js"), svelte_entry);
    assert_eq!(read(&web, ".well-known/security.txt"), security_txt);
    assert_eq!(read(&web, "app.bundle.js"), big_bundle);
    assert_eq!(mode(&web, ".svelte-kit/immutable/entry.js"), 0o444);
    assert_eq!(mode(&web, ".svelte-kit"), 0o555);
    assert_eq!(mode(&web, "."), 0o555);

    fs::create_dir_all(workdir.join("web/img")).unwrap();
    fs::write(workdir.join("web/img/stale.png"), b"stale").unwrap();
    let dropped = hirsel_rt_host::os::directory_grant::open_read_only(
        Some(work.as_fd()),
        Some(tree.as_fd()),
        Path::new("web/img"),
    );
    assert_eq!(
        dropped.err().map(|e| e.kind()),
        Some(std::io::ErrorKind::NotFound),
        "a grant under a staged root fell back to the workdir"
    );
    let parent = hirsel_rt_host::os::directory_grant::open_read_only(
        Some(work.as_fd()),
        Some(tree.as_fd()),
        Path::new("web/../web/img"),
    );
    assert_eq!(
        parent.err().map(|e| e.kind()),
        Some(std::io::ErrorKind::InvalidInput),
        "a `..` grant skipped the staged tree"
    );
    fs::create_dir(workdir.join("data")).unwrap();
    grant("data");

    // Restore writable permissions so `tempfile::TempDir` cleans up cleanly.
    make_writable(&workdir);
    make_writable(&state);
}

/// A registration saved before the app cutover keeps its declaring package only inside the
/// retired `deploy`-bearing desired row; library assets still resolve through that row.
#[test]
fn saved_pre_cutover_desired_rows_still_resolve_library_assets() {
    use crate::operator::Registration;
    use hirsel_config_schema::{Config, Limits, pkg_v1::Package};
    if !isolated_store() {
        return;
    }
    let packages = tempfile::tempdir().unwrap();
    let store = PackageStore::new(Some(packages.path().to_owned())).unwrap();
    let (direct, _) = libraries(&store);
    let mut desired: serde_json::Value =
        serde_json::from_str(include_str!("saved_desired_v1.json")).unwrap();
    let package = &mut desired[1]["front"]["package"];
    let template = br#"pkg_v1.Package(name: "local/front", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([ReadOnlyDir("static")]))))"#;
    let mut current = hirsel_data::structure(template, &[Package::schema()], Limits::default())
        .unwrap()
        .value;
    current["deploy"] = package["deploy"].take();
    current["dependencies"] = package["dependencies"].take();
    current["dependencies"][0][1]["fields"]["root"] = direct.to_string().into();
    *package = current;
    let registration = Registration {
        stream_listen: String::new(),
        name: "front".into(),
        tenant: "front".into(),
        listen: "127.0.0.1:0".into(),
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
        desired: serde_json::to_vec(&desired).unwrap(),
    };
    let declared = [hirsel_config_schema::pkg_v1::Asset::LibraryAssets {
        dependency: "gfx".into(),
        files: vec!["web/loader.js".into(), "web/cmd.wasm".into()],
        to: "static".into(),
    }];
    let temp = tempfile::tempdir().unwrap();
    let capture = || {
        super::assets::AssetBundle::capture(
            temp.path(),
            &declared,
            &registration,
            None,
            None,
            Some(&store),
        )
    };
    let bundle = capture().unwrap();
    libraries(&PackageStore::new(None).unwrap());
    packages.close().unwrap();
    let refused = capture().err().unwrap();
    assert!(
        refused.to_string().contains("missing from package store"),
        "{refused:?}"
    );
    let mut output = Vec::new();
    bundle
        .stream_to(
            &[Sha256::digest(JS).into(), Sha256::digest(WASM).into()],
            |chunk| {
                output.extend(chunk);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(output, [JS, WASM].concat());
}
