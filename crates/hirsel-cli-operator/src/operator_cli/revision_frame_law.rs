//! DeploymentSave frame laws: an over-frame deployment revision is refused permanently, live and in the plan.

use super::offline_release;
use crate::operator_cli::finite::{Envelope, Failure};

/// A local host state with a pinned context and a listening operator socket, for laws that
/// play the host's side of the operator wire.
/// A written release and the recipe each of its Places binds.
struct Release {
    dir: std::path::PathBuf,
    bound: Vec<(String, String)>,
}

struct MockHost {
    _temp: tempfile::TempDir,
    root: std::path::PathBuf,
    code: std::path::PathBuf,
    pin: std::path::PathBuf,
    target: String,
    listener: std::os::unix::net::UnixListener,
    sock: std::path::PathBuf,
    hi: u64,
    lo: u64,
}

impl MockHost {
    fn new() -> Self {
        use std::{fs, os::unix::fs::PermissionsExt};
        let authority: u128 = 0x3333444455556666777788889999aaaa;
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
        let target = crate::operator_cli::bounds::to_wire(&limits, policy, &state)
            .unwrap()
            .target;
        let sock = state.join("operator.sock");
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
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
        Self {
            code: root.join("code-store"),
            root,
            pin,
            target,
            listener,
            sock,
            hi: (authority >> 64) as u64,
            lo: authority as u64,
            _temp: temp,
        }
    }

    fn recipe(&self, name: &str, inputs: u64) -> hirsel_core_ids::ContentHash {
        use hirsel_code_admission::ObjectKind;
        use hirsel_code_admission::code_store::CodeStore;
        use hirsel_core_ids::{ContentHash, DefPath};
        use hirsel_core_ir::{
            Identity,
            release_recipe::{Backend, Export, Launch, Recipe, Serve},
        };
        let path = format!("{name}@1/main/main");
        let recipe = Recipe {
            exports: vec![Export::serve(
                Identity::plain(DefPath::from_full(&path).unwrap()),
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
            prepared: (0..inputs)
                .map(|i| {
                    let mut digest = [0; 32];
                    digest[24..].copy_from_slice(&i.to_be_bytes());
                    ContentHash(digest)
                })
                .collect(),
            launch: Launch {
                backend: Backend::Cranelift,
                target: self.target.clone(),
                root_limit: 1,
                n_place: 1,
                unit: false,
                exit_status: false,
                accepts_place_links: false,
                sizing: None,
                grants: vec![],
            },
        };
        CodeStore::new(&self.code)
            .put(ObjectKind::Recipe, &recipe.encode())
            .unwrap()
            .hash
    }

    /// Write a release whose hosted Places `(name, recipe)` each deploy an attested recipe.
    fn app_release(&self, roots: &[(String, String)]) -> Release {
        use crate::operator_cli::app_fixture::{Member, workspace};
        let dir = self.root.join("release");
        let members = roots
            .iter()
            .map(|(name, _)| Member::plain(name))
            .collect::<Vec<_>>();
        let decls = roots
            .iter()
            .map(|(name, _)| format!("app.host({name})"))
            .collect::<Vec<_>>();
        workspace(&dir, &members, &decls);
        Release {
            dir,
            bound: roots.to_vec(),
        }
    }

    fn read_ask(socket: &mut std::os::unix::net::UnixStream) -> (crate::operator::Ask, usize) {
        use crate::launcher::session::Wire;
        use std::io::Read;
        let mut size = [0u8; 4];
        socket.read_exact(&mut size).unwrap();
        let mut body = vec![0u8; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).unwrap();
        (crate::operator::Ask::decode(&body).unwrap(), body.len())
    }

    fn write_ans(socket: &mut std::os::unix::net::UnixStream, ans: crate::operator::Answer) {
        use crate::launcher::session::Wire;
        use std::io::Write;
        let bytes = ans.encode();
        socket
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(&bytes).unwrap();
    }

    fn accept(&self) -> (std::os::unix::net::UnixStream, crate::operator::Ask, usize) {
        self.try_accept()
            .expect("the client ended before its next operator request")
    }

    fn try_accept(&self) -> Option<(std::os::unix::net::UnixStream, crate::operator::Ask, usize)> {
        use crate::launcher::session::Wire;
        use crate::operator::{Answer, Ask};
        use std::io::Read;
        let (mut socket, _) = self.listener.accept().unwrap();
        let mut size = [0u8; 4];
        if socket.read_exact(&mut size).is_err() {
            return None;
        }
        let mut body = vec![0u8; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).unwrap();
        assert_eq!(Ask::decode(&body).unwrap(), Ask::Identify);
        Self::write_ans(&mut socket, Answer::Catalog(self.hi, self.lo));
        let (Ask::Pinned(hi, lo, inner), size) = Self::read_ask(&mut socket) else {
            panic!("expected Pinned");
        };
        assert_eq!((hi, lo), (self.hi, self.lo));
        Some((socket, Ask::decode(&inner).unwrap(), size))
    }

    fn deploy_and_wake(
        &self,
        manifest: &Release,
        extra: &[&str],
    ) -> (Envelope, Result<(), Failure>) {
        let result = self.deploy(manifest, extra);
        drop(std::os::unix::net::UnixStream::connect(&self.sock));
        result
    }

    fn existing(&self, name: &str) {
        self.observe(name, || {});
    }

    fn observe(&self, name: &str, before_reply: impl FnOnce()) {
        use crate::operator::{Answer, Ask, Precondition};
        let (mut socket, ask, _) = self.accept();
        assert_eq!(ask, Ask::ObserveGroup(name.into()));
        before_reply();
        Self::write_ans(
            &mut socket,
            Answer::Precondition(Precondition {
                name: name.into(),
                generation: 5,
                predecessor: Some(1),
                assembly: vec![0x11; 32],
                store_id: None,
                policy_digest: vec![0x22; 32],
            }),
        );
    }

    fn deploy(&self, release: &Release, extra: &[&str]) -> (Envelope, Result<(), Failure>) {
        let args = [
            release.dir.to_str().unwrap(),
            "--code-store",
            self.code.to_str().unwrap(),
            "--context",
            self.pin.to_str().unwrap(),
            "--json",
        ];
        let args = args.iter().chain(extra).copied().collect::<Vec<_>>();
        let req = crate::operator_cli::app_fixture::deploy(&args, &release.bound);
        let mut env = Envelope::read("deploy");
        env.contract = crate::operator_cli::finite::ContractMode::Submit;
        let result = crate::operator_cli::submit::submit_for_test(req, &mut env);
        (env, result)
    }
}

#[test]
fn held_decision_reopens_the_pinned_recipe_under_current_limits() {
    use crate::operator_cli::{bounds, receipt::Inputs};
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;
    use std::fs;

    let host = MockHost::new();
    let state = host.root.join("state");
    let (limits, policy) = crate::launcher::admit::read_envelope(&state).unwrap();
    let mut bounds = bounds::to_wire(&limits, policy, &state).unwrap();
    let root = host.recipe("hub", 0);
    let pin = host.recipe("child", 4);
    let release = host.root.join("release");
    crate::operator_cli::app_fixture::workspace(
        &release,
        &[
            crate::operator_cli::app_fixture::Member::plain("hub"),
            crate::operator_cli::app_fixture::Member::plain("child"),
        ],
        &[
            "app.host(hub)".into(),
            r#"app.class(hub, "apps", app.pinned(app.template("worker", "child")), app.ClassPolicy(children: 1, memory: 1024, retire: app.Keep, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))"#.into(),
        ],
    );
    let packages = host.root.join("packages");
    hirsel_core_driver::test_fixtures::pin_library(&release, "hub", &packages);
    let inputs = Inputs {
        manifest: release,
        member: Some("hub".into()),
        code: Some(host.code.clone()),
        recipes: [
            ("hub".to_owned(), root.to_string()),
            ("worker".to_owned(), pin.to_string()),
        ]
        .into(),
        ..Default::default()
    };
    let store = CodeStore::new(&host.code);
    let template = store.path(ObjectKind::Recipe, pin);
    let size = fs::metadata(&template).unwrap().len();
    bounds.recipe_bytes = size;
    assert_eq!(
        inputs
            .reopen(crate::TEST_COMPILER, &bounds, None, Some(&packages))
            .unwrap()
            .upload
            .unwrap()
            .root,
        root
    );
    bounds.recipe_bytes = size - 1;
    let refused = inputs
        .reopen(crate::TEST_COMPILER, &bounds, None, Some(&packages))
        .err()
        .unwrap();
    assert_eq!(refused.field(), Some("template"));
    assert!(refused.to_string().contains("Places `apps`"));

    bounds.recipe_bytes = size;
    fs::remove_file(&template).unwrap();
    fs::copy(store.path(ObjectKind::Recipe, root), &template).unwrap();
    let refused = inputs
        .reopen(crate::TEST_COMPILER, &bounds, None, Some(&packages))
        .err()
        .unwrap();
    assert_eq!(refused.field(), Some("template"));
}

#[test]
fn dogfood_deployment_save_over_frame_is_a_permanent_refusal() {
    let host = MockHost::new();
    let recipe = host.recipe("app", 0).to_string();
    let names = (0..48).map(|i| format!("root{i:02}")).collect::<Vec<_>>();
    let arguments = format!(r#"deploy.arguments=["{}"]"#, "a".repeat(400_000));
    let manifest = host.app_release(
        &names
            .iter()
            .map(|name| (name.clone(), recipe.clone()))
            .collect::<Vec<_>>(),
    );
    let refused = |mut env: Envelope, failure: Failure| {
        let error = serde_json::to_value(&failure.refusal).unwrap();
        env.fail(failure);
        assert_eq!(env.exit, 1, "{error}");
        assert_eq!(env.outcome.kind, "Refused");
        assert_eq!(
            env.outcome.effect,
            crate::operator_cli::finite::Effect::None
        );
        assert_eq!(error["code"], "frame_too_large");
        assert_eq!(error["retry"], serde_json::json!({"kind": "none"}));
        let detail = error["message"].as_str().unwrap();
        assert!(
            detail.contains("DeploymentSave") && detail.contains("48 members"),
            "{detail}"
        );
        let bytes: usize = detail
            .split(" is ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap();
        assert!(bytes > crate::operator::MAX_FRAME, "{detail}");
    };

    let offline = offline_release(
        &[
            manifest.dir.to_str().unwrap(),
            "--code-store",
            host.code.to_str().unwrap(),
            "--set",
            &arguments,
            "--set",
            "deploy.trusted=true",
        ],
        &manifest.bound,
    );
    let mut env = Envelope::read("deploy");
    env.set_outcome("Planned", crate::operator_cli::finite::Effect::None);
    refused(
        env,
        offline
            .err()
            .expect("--plan --offline refuses the DeploymentSave frame"),
    );

    std::thread::scope(|scope| {
        use crate::operator::{Answer, Ask, Precondition};
        let client = scope.spawn(|| {
            host.deploy_and_wake(
                &manifest,
                &["--set", &arguments, "--set", "deploy.trusted=true"],
            )
        });
        let mut ended = false;
        for name in &names {
            let Some((mut socket, ask, _)) = host.try_accept() else {
                ended = true;
                break;
            };
            assert_eq!(ask, Ask::ObserveGroup(name.into()));
            MockHost::write_ans(
                &mut socket,
                Answer::Precondition(Precondition {
                    name: name.into(),
                    generation: 0,
                    predecessor: None,
                    assembly: vec![],
                    store_id: None,
                    policy_digest: vec![],
                }),
            );
        }
        let sent = if ended {
            None
        } else {
            host.try_accept().map(|(_, ask, size)| {
                (
                    format!("{ask:?}").chars().take(80).collect::<String>(),
                    size,
                )
            })
        };
        let (env, result) = client.join().unwrap();
        assert!(
            sent.is_none(),
            "the client sent {sent:?} past its refusal: {result:?}"
        );
        refused(
            env,
            result.expect_err("the live deploy refuses the DeploymentSave frame"),
        );
    });
}

#[test]
fn dogfood_revision_over_frame_uploads_recipes_on_demand() {
    use crate::{
        launcher::session::{Attempt, Group, Wire},
        operator::*,
    };
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;
    use std::io::Read;

    let host = MockHost::new();
    let roots = ["alpha", "beta"].map(|name| (name.to_owned(), host.recipe(name, 9 << 15)));
    let stored = roots.each_ref().map(|(_, root)| {
        let mut bytes = Vec::new();
        CodeStore::new(&host.code)
            .open(ObjectKind::Recipe, *root)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
    });
    assert!(stored.iter().map(Vec::len).sum::<usize>() > crate::operator::MAX_FRAME);
    let manifest = host.app_release(
        &roots
            .each_ref()
            .map(|(name, root)| (name.clone(), root.to_string())),
    );

    let serve = |holds: bool| -> (usize, usize) {
        let (mut received, mut sent) = (0, 0);
        for (name, _) in &roots {
            host.existing(name);
        }
        let (mut socket, ask, size) = host.accept();
        sent += size;
        let Ask::DeploymentSave(plan) = ask else {
            panic!("expected DeploymentSave, got {ask:?}");
        };
        let receipts = plan
            .roots
            .iter()
            .map(|root| {
                let Ask::Begin(request, subject, ..) = Ask::decode(&root.begin).unwrap() else {
                    panic!("expected a Begin root");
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
        let revision = crate::operator_cli::receipt::fleet::revision(
            (u128::from(host.hi) << 64) | u128::from(host.lo),
            &plan,
        );
        MockHost::write_ans(&mut socket, Answer::DeploymentSaved(revision.clone()));
        let (mut socket, ask, size) = host.accept();
        sent += size;
        assert_eq!(ask, Ask::DeploymentStatus(revision.clone()));
        MockHost::write_ans(
            &mut socket,
            Answer::DeploymentStatus(revision, true, receipts),
        );
        for _ in &roots {
            let (mut socket, ask, size) = host.accept();
            sent += size;
            let Ask::Begin(id, subject, BeginInput::Attested(digest), ..) = ask else {
                panic!("expected an attested Begin, got {ask:?}");
            };
            let i = roots
                .iter()
                .position(|(name, _)| *name == subject.name)
                .unwrap();
            assert_eq!(digest, roots[i].1.0);
            let attempt = Attempt { hi: 0, lo: 1 };
            if !holds {
                MockHost::write_ans(
                    &mut socket,
                    Answer::Need(
                        id.clone(),
                        attempt,
                        vec![Needed::Recipe(roots[i].1.0)],
                        true,
                    ),
                );
                let mut recipe = Vec::new();
                loop {
                    let (ask, size) = MockHost::read_ask(&mut socket);
                    sent += size;
                    match ask {
                        Ask::Data(d, a, chunk) if d == id && a == attempt => {
                            recipe.extend_from_slice(&chunk)
                        }
                        Ask::End(d, a) if d == id && a == attempt => break,
                        other => panic!("expected recipe Data or End, got {other:?}"),
                    }
                }
                assert!(recipe == stored[i], "recipe {i} arrived changed");
                received += recipe.len();
            }
            MockHost::write_ans(
                &mut socket,
                Answer::State(
                    id,
                    Principal::Uid(operator_uid()),
                    Group {
                        name: subject.name,
                        incarnation: 5,
                    },
                    Input::Attested(digest),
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
        }
        (received, sent)
    };
    std::thread::scope(|scope| {
        for holds in [false, true] {
            let client = scope.spawn(|| host.deploy_and_wake(&manifest, &["--wait"]));
            let served = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(holds)));
            let (received, sent) = match served {
                Ok(counts) => counts,
                Err(panic) => {
                    while host.try_accept().is_some() {}
                    eprintln!("client: {:?}", client.join().unwrap().1);
                    std::panic::resume_unwind(panic);
                }
            };
            let (env, result) = client.join().unwrap();
            result.unwrap();
            assert!(
                host.try_accept().is_none(),
                "the client sent more after its deploy"
            );
            assert_eq!(env.exit, 0);
            assert_eq!(env.outcome.kind, "DeploymentSaved");
            if holds {
                assert_eq!(received, 0);
                assert!(sent < stored[0].len(), "the redeploy sent {sent} bytes");
            } else {
                assert_eq!(received, stored.iter().map(Vec::len).sum::<usize>());
            }
            eprintln!(
                "deploy (host holds recipes: {holds}): {received} recipe bytes, {sent} bytes sent"
            );
        }
    });
}

#[test]
fn deployment_save_refusal_reports_no_effect() {
    use crate::operator::{Answer, Ask, Class};
    let host = MockHost::new();
    let recipe = host.recipe("app", 0).to_string();
    let names = ["control", "integrations"].map(str::to_owned);
    let manifest = host.app_release(&names.each_ref().map(|name| (name.clone(), recipe.clone())));
    for (class, code) in [
        (Class::BucketRequired, "bucket_required"),
        (Class::LifecycleUnknown, "lifecycle_unknown"),
    ] {
        std::thread::scope(|scope| {
            let client = scope.spawn(|| host.deploy_and_wake(&manifest, &[]));
            for name in &names {
                host.existing(name);
            }
            let (mut socket, ask, _) = host.accept();
            assert!(matches!(ask, Ask::DeploymentSave(_)), "{ask:?}");
            MockHost::write_ans(&mut socket, Answer::Error(class, "pitr_days root".into()));
            let (mut env, result) = client.join().unwrap();
            assert!(
                host.try_accept().is_none(),
                "the client sent more after its refusal"
            );
            let failure = result.expect_err("the host refused the DeploymentSave");
            let error = serde_json::to_value(&failure.refusal).unwrap();
            env.fail(failure);
            assert_eq!(env.exit, 1, "{error}");
            assert_eq!(env.outcome.kind, "Refused");
            assert_eq!(
                env.outcome.effect,
                crate::operator_cli::finite::Effect::None
            );
            assert_eq!(error["code"], code);
            assert_eq!(error["retry"], serde_json::json!({"kind": "none"}));
        });
    }
}

/// A live release is refused with no host effect when a recipe slot has no binding, or when a
/// reviewed package changes while the client reads the host's preconditions: the client sends
/// no DeploymentSave and no Begin.
#[test]
fn live_release_refuses_unresolved_and_stale_inputs_before_effects() {
    let host = MockHost::new();
    let recipe = host.recipe("app", 0).to_string();
    let names = ["control", "integrations"].map(str::to_owned);
    let mut manifest =
        host.app_release(&names.each_ref().map(|name| (name.clone(), recipe.clone())));
    let bound = std::mem::take(&mut manifest.bound);
    let (_, result) = host.deploy_and_wake(&manifest, &[]);
    let error = format!("{:?}", result.expect_err("an unbound slot refuses"));
    assert!(error.contains("the release is unresolved"), "{error}");
    assert!(
        host.try_accept().is_none(),
        "an unresolved release reached the host"
    );

    manifest.bound = bound;
    std::thread::scope(|scope| {
        let client = scope.spawn(|| host.deploy_and_wake(&manifest, &[]));
        host.existing(&names[0]);
        let member = manifest.dir.join("integrations/hirsel.hcfg");
        let text = std::fs::read_to_string(&member).unwrap();
        std::fs::write(&member, text.replace("[Clock]", "[Clock, Random]")).unwrap();
        host.existing(&names[1]);
        let (_, result) = client.join().unwrap();
        let error = format!("{:?}", result.expect_err("a changed package refuses"));
        assert!(error.contains("APP-STALE"), "{error}");
        assert!(
            host.try_accept().is_none(),
            "the client sent more after a stale review"
        );
    });
}

#[test]
fn explicit_package_store_binds_review_and_staging_without_default_fallback() {
    use crate::operator_cli::{app_fixture, asset_staging_law::isolated_store, submit};
    use hirsel_pkg::package_store::PackageStore;
    use std::{fs, path::Path};

    if !isolated_store() {
        return;
    }
    let host = MockHost::new();
    let recipe = host.recipe("web", 0).to_string();
    let release = host.app_release(&[("web".into(), recipe.clone())]);
    let first = host.root.join("first");
    let second = host.root.join("second");
    let root = hirsel_core_driver::test_fixtures::pin_library(&release.dir, "web", &first);
    let lock = release.dir.join("hirsel.lock");
    let frozen = fs::read(&lock).unwrap();
    let entry = Path::new(&hirsel_driver_fixtures::package_entry(
        first.to_str().unwrap(),
        &root.to_string(),
    ))
    .to_owned();
    let bytes = fs::read(&entry).unwrap();
    let install = |store: &PackageStore| store.install_entry(root, &bytes).unwrap();
    let default = PackageStore::new(None).unwrap();
    assert!(!default.path().exists());
    let plan = |path: Option<&Path>| {
        let mut args = vec![
            release.dir.to_str().unwrap(),
            "--plan",
            "--offline",
            "--json",
            "--code-store",
            host.code.to_str().unwrap(),
        ];
        if let Some(path) = path {
            args.extend(["--package-store", path.to_str().unwrap()]);
        }
        let mut env = Envelope::read("deploy");
        submit::submit_for_test(app_fixture::deploy(&args, &release.bound), &mut env)?;
        Ok::<_, Failure>(env.result_ref().clone())
    };
    let one = plan(Some(&first)).unwrap();
    assert_eq!(one["mode"], "offline");
    assert_eq!(one["roots"][0]["recipe"], recipe);
    assert_eq!(one["roots"][0]["recipe_resolved"], true);
    assert_eq!(
        one["roots"][0]["create"]["package_roots"],
        serde_json::json!([hirsel_core_ids::hex::encode(&root.0)])
    );
    assert!(!one.to_string().contains(first.to_str().unwrap()));
    assert!(!default.path().exists());
    install(&PackageStore::new(Some(second.clone())).unwrap());
    let two = plan(Some(&second)).unwrap();
    install(&default);
    let warm = plan(None).unwrap();
    for field in ["desired_state_digest", "operator_decision_digest"] {
        assert!(one["app"][field].is_string());
        assert_eq!(one["app"][field], two["app"][field]);
        assert_eq!(one["app"][field], warm["app"][field]);
    }

    std::thread::scope(|scope| {
        let client = scope.spawn(|| {
            host.deploy_and_wake(&release, &["--package-store", first.to_str().unwrap()])
        });
        host.observe("web", || fs::write(&entry, b"damaged").unwrap());
        assert!(host.try_accept().is_none());
        let (_, result) = client.join().unwrap();
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("APP-STALE") && err.contains("damaged"),
            "{err}"
        );
    });
    let err = plan(Some(&first)).unwrap_err().to_string();
    assert!(err.contains("is damaged in the package store"), "{err}");
    fs::remove_dir_all(&first).unwrap();
    let err = plan(Some(&first)).unwrap_err().to_string();
    assert!(err.contains("is not in the package store"), "{err}");
    assert_eq!(fs::read(&lock).unwrap(), frozen);
    fs::write(&lock, b"invalid").unwrap();
    let err = plan(Some(&second)).unwrap_err().to_string();
    assert!(err.contains("APP-PACKAGE") && err.contains("lock"), "{err}");
    assert_eq!(fs::read(&lock).unwrap(), b"invalid");
}

#[path = "fleet_revision_laws.rs"]
mod fleet_laws;
