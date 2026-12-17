use super::*;
use crate::launcher::session::{ClassBound, FrontCall, HubTicket, Serve, ServingRoom};
use hirsel_core_driver::native::recipe_build::dev_config::{
    EntryFact, HostDirection, Startup, StartupPlan,
};
use sha2::{Digest, Sha256};

// A Catalog-issued incoming call from the class "items". Its source slot is
// independent of the Random input in the Hub's own program header.
fn authorize(serve: &mut Serve, row: &EntryFact) {
    let (HostDirection::ToHub, key, result) = row.host.as_ref().unwrap() else {
        panic!()
    };
    let mut hash = Sha256::new();
    hash.update(b"hirsel.place.class.v1\x01\0\0\0g\x05\0\0\0items");
    let tag = hash.finalize()[..5].to_vec();
    serve.classes.push(ClassBound {
        param: 0,
        tag: tag.clone(),
        bound: 4,
        fence: vec![7; 32],
        key_bytes: 64,
        seed_bytes: 64,
        front_origin: String::new(),
        name: "items".into(),
        incarnation: 2,
        room: crate::operator::ClassRoom::Pool("apps".into()),
        tenant: "tenant".into(),
        hub: ("g".into(), 1),
    });
    let mut w = Writer::default();
    w.u32(1);
    w.bytes(b"g");
    w.u64(serve.activation);
    w.0.extend_from_slice(&[42; 16]);
    w.u32(1);
    w.bytes(b"items");
    w.0.extend_from_slice(&tag);
    w.bytes(&[7; 32]);
    w.u32(0);
    w.bytes(b"client");
    w.u64(0);
    w.u32(0);
    w.bytes(b"consult");
    w.bytes(key);
    w.bytes(&row.schema);
    w.bytes(result);
    w.u64(65536);
    w.u64(100000);
    w.u64(65536);
    w.u32(0);
    w.u32(0);
    serve.hub_bindings = w.0;
}

fn consult(life: &mut UnixStream, sequence: u64, release: &[u8], subject: &[u8]) -> u64 {
    let birth = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let mut challenge = Writer::default();
    for field in [
        birth,
        "example.test",
        "members",
        "/hirsel",
        "https://example.test",
    ] {
        challenge.bytes(field.as_bytes());
    }
    challenge.u32(0);
    challenge.u64(sequence);
    challenge.bytes(release);
    for n in [7, 1, sequence, u64::MAX] {
        challenge.u64(n);
    }
    let mut arg = Writer(challenge.0.clone());
    arg.u32(0);
    let ticket = HubTicket {
        session: [42; 16],
        sequence,
    };
    let command = HostCommand::FrontCall(FrontCall {
        ticket,
        slot: "consult".into(),
        birth: birth.into(),
        limit: 65536,
        end_ns: hirsel_host_tools::monotonic_ns().unwrap() + 5_000_000_000,
        arg: arg.0,
    });
    write_message(life, &command.encode(), &[]).unwrap();
    let answer = reply(life);
    let HostReply::CallAnswer(returned, bytes) = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(returned, ticket);
    let mut r = Reader::new(&bytes);
    assert_eq!(r.fixed::<1>().unwrap(), [0], "Hub answer {bytes:?}");
    assert_eq!(&bytes[1..1 + challenge.0.len()], challenge.0);
    let mut decision = Reader::new(&bytes[1 + challenge.0.len()..]);
    let seed = decision.u64().unwrap();
    assert_eq!(decision.fixed::<1>().unwrap(), [2]);
    assert_eq!(decision.slice().unwrap(), subject);
    assert_eq!(decision.u32().unwrap(), 0);
    assert_eq!(decision.u64().unwrap(), u64::MAX);
    assert_eq!(decision.u32().unwrap(), 0);
    assert!(decision.finished());
    seed
}

#[test]
fn fixed_hub_uses_a_live_authorized_seed_and_publishes_the_new_handler() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let driver = repo.join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap());
    let work = tempfile::tempdir().unwrap();
    let artifacts = match std::env::var_os("HIRSEL_PACKED_TEST_ARTIFACTS") {
        Some(path) => tempfile::tempdir_in(path),
        None => tempfile::tempdir(),
    }
    .unwrap();
    let dir = artifacts.path();
    let libraries = dir.join("libraries");
    let sources = fixture_sources(&repo, &libraries);
    let compiler = hirsel_compiler_id::IDENTITY;
    // The local compiler store holds the checked cursor receipt for each
    // published recipe. The exchangeable code store never grants this right.
    let compiler_store = std::env::var_os("HIRSEL_CACHE_DIR")
        .map(|dir| PathBuf::from(dir).join("store"))
        .unwrap_or_else(|| work.path().join("compiler-store"));
    let decoded_bytes =
        hirsel_core_driver::code_admission::limits::control_limits().decoded_bytes as u64;
    let child = Child {
        group: crate::launcher::laws::group(),
        role: Role::Serving(1),
    };
    let mut frames = hirsel_core_driver::code_admission::DevFrames::default();
    let mut build = |name: &str, body: &str| {
        let code = dir.join(name);
        let module = dir.join(format!("{name}.mod"));
        fs::write(sources.join("main.hirsel"), body).unwrap();
        let build = Command::new(&driver)
            .arg("build")
            .arg(&sources)
            .arg("--libraries")
            .arg(&libraries)
            .args([
                "--source-core",
                "--backend",
                "cranelift",
                "--emit",
                "module",
                "--set",
                "place.n_place=4194304",
            ])
            .arg("-o")
            .arg(&module)
            .arg("--code-store")
            .arg(&code)
            .arg("--store")
            .arg(&compiler_store)
            .env("XDG_CACHE_HOME", work.path().join("cache"))
            .env("XDG_DATA_HOME", work.path().join("data"))
            .env("HIRSEL_MEMORY_LIMIT", "2G")
            .env("HIRSEL_JOBS", "2")
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}: {}",
            build.status,
            String::from_utf8_lossy(&build.stderr)
        );
        let mut recipes = fs::read_dir(code.join("recipes")).unwrap();
        let name = recipes.next().unwrap().unwrap().file_name();
        assert!(recipes.next().is_none());
        let hash = parse_root(name.to_str().unwrap()).unwrap();
        let root = listed(&code, hash);
        let (release, plan) =
            admit_packed(compiler, &code, root, decoded_bytes, Some(&mut frames)).unwrap();
        let revision = release
            .serving_recipe()
            .unwrap()
            .unwrap()
            .factory
            .revision
            .0;
        let n_place = release.recipe().launch.n_place;
        let digest = hirsel_mod::digest(&fs::read(&module).unwrap()).0;
        (
            Stage {
                dev_pause_ms: Some(10000),
                generation: [0; 32],
                child: child.clone(),
                code,
                root,
                decoded_bytes,
                module,
                digest,
                n_place,
            },
            revision,
            plan.target,
            release.checked_startup().unwrap().unwrap(),
        )
    };
    let source = include_str!("../../testdata/dev_hub/main.hirsel");
    let (a, _, _, first) = build("first", source);
    // A real module with the same handler ABI, but a call provider operation
    // the serving grant does not authorize. Its install must not displace A.
    let (denied, _, _, unfunded) = build(
        "denied",
        &source.replace(r#"operations: ["random"]"#, r#"operations: ["write"]"#),
    );
    assert_ne!(unfunded.binding.config, first.binding.config);
    assert_eq!(unfunded.binding.output, first.binding.output);
    let (b, revision, target, second) = build("next", &source.replace("b\"first\"", "b\"next\""));
    assert_ne!(a.digest, b.digest);
    let store = work.path().join("store");
    let scratch = work.path().join("scratch");
    fs::create_dir(&store).unwrap();
    fs::create_dir(&scratch).unwrap();
    let (control, mut life) = UnixStream::pair().unwrap();
    let (front, mut ingress) = UnixStream::pair().unwrap();
    let (notices, mut launcher) = UnixStream::pair().unwrap();
    for stream in [&life, &ingress, &launcher] {
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
    }
    HostPool::scope(2, POOL_BYTES, move |pool| {
        let mut host = Host {
            compiler,
            pool,
            workspace: WorkspacePool::new(WorkspaceSettings::DEFAULT),
            installer: start_installer(hirsel_compiler::DEFAULT_RETIRED_BYTES).unwrap(),
            board: Arc::new(Mutex::new(Board::new(notices).unwrap())),
            places: BTreeMap::new(),
            reapable: BTreeSet::new(),
            admitted: AdmittedCache::default(),
        };
        let group = fs::File::open(&store).unwrap();
        let stderr = std::io::stderr();
        ContainedWorker::scope(move |runtime| {
            let (plan, _, image, _) = host
                .install(
                    &a.code,
                    a.root,
                    decoded_bytes,
                    &a.module,
                    ContentHash(a.digest),
                )
                .unwrap();
            let started = std::time::Instant::now();
            let startup = candidate::supplier::startup(
                compiler,
                &a.code,
                a.root,
                decoded_bytes,
                &image,
                &plan,
            )
            .unwrap();
            assert!(started.elapsed() < Duration::from_secs(10));
            for field in 0..5 {
                let mut pin = first.binding;
                let wrong = match field {
                    0 => &mut pin.config,
                    1 => &mut pin.constructor,
                    2 => &mut pin.table,
                    3 => &mut pin.supply,
                    _ => &mut pin.output,
                };
                wrong.0[0] ^= 1;
                assert!(
                    Startup::read_packed(
                        &hirsel_core_driver::code_store::CodeStore::new(&a.code),
                        a.root,
                        decoded_bytes,
                        compiler,
                        &plan,
                        pin,
                    )
                    .is_err()
                );
            }
            assert_eq!(startup.binding, first.binding);
            assert_eq!(startup.plan, first.plan);
            let StartupPlan::Fixed(fixed) = &startup.plan else {
                panic!()
            };
            let mut serve = serve_fixture(0, None);
            serve.room = ServingRoom::OwnerPool("apps".into());
            serve.idle = 60000;
            authorize(&mut serve, &fixed.hub.as_ref().unwrap().entries[0]);
            let start = Start {
                dev: true,
                launch: Launch {
                    group: child.group.clone(),
                    assembly: a.digest.to_vec(),
                    args: vec![],
                    mode: Mode::Serving(1, serve),
                    recording: None,
                    generation: a.generation,
                    place: None,
                    seat: None,
                    memory: None,
                    net_allowances: None,
                    core_allowances: None,
                },
                root: a.root,
                decoded_bytes,
                code: a.code,
                module: a.module,
                digest: a.digest,
                n_place: a.n_place,
                scratch,
                places: false,
                journal: false,
                entry_rights: false,
                resolver: None,
                assets: false,
                store: false,
            };
            let rights = [
                control.as_raw_fd(),
                front.as_raw_fd(),
                group.as_raw_fd(),
                stderr.as_raw_fd(),
            ];
            for bad in 0..4 {
                let mut other = start.clone();
                let Mode::Serving(_, serve) = &mut other.launch.mode else {
                    unreachable!()
                };
                match bad {
                    0 => serve.hub_bindings.clear(),
                    1 => serve.classes[0].fence[0] ^= 1,
                    2 => serve.activation += 1,
                    _ => {
                        serve.hub_bindings.truncate(33);
                        serve.hub_bindings.extend_from_slice(&[0; 12]);
                    }
                }
                order(&mut host, runtime, Order::Start(Box::new(other)), &rights);
                assert_eq!(
                    notice(&mut launcher),
                    Notice::Refused(
                        child.clone(),
                        "no authorized development Hub list and typed call provider".into()
                    )
                );
                assert!(host.places.is_empty());
            }
            order(&mut host, runtime, Order::Start(Box::new(start)), &rights);
            drop((control, front, group, image));
            assert_eq!(notice(&mut launcher), Notice::Started(child.clone()));
            let opened = reply(&mut life);
            let HostReply::Opened(ready) = opened else {
                panic!("{opened:?}")
            };
            let before = hirsel_sdk::Describe::read(&ready.describe).unwrap();
            let send = |stream: &mut UnixStream, cmd: HostCommand| {
                write_message(stream, &cmd.encode(), &[]).unwrap()
            };
            send(&mut life, HostCommand::StoreAccepted);
            let route = status_route(&mut ingress);
            check_status(&mut ingress, route, 1, &ready.release);
            let seed = consult(&mut life, 1, &ready.release, b"first");
            let current = &host.places[&child];
            let version = current.head.version();
            let handle = current.head.registration_handle().unwrap();
            let generation = current.generation;
            let mut stale = b.clone();
            stale.generation[0] ^= 1;
            order(&mut host, runtime, Order::Stage(Box::new(stale)), &[]);
            assert_eq!(
                notice(&mut launcher),
                Notice::Unstaged(child.clone(), Unstaged::Generation)
            );
            order(&mut host, runtime, Order::Stage(Box::new(denied)), &[]);
            assert_eq!(
                notice(&mut launcher),
                Notice::Unstaged(
                    child.clone(),
                    Unstaged::Failed(
                        "the candidate has no authorized supplier for this generation".into()
                    )
                )
            );
            let live = &host.places[&child];
            assert!(live.staged.is_none());
            assert_eq!(live.generation, generation);
            assert_eq!(live.head.version(), version);
            assert_eq!(live.head.registration_handle(), Some(handle));
            candidate::supplier::RANDOM_DRAWS.with_borrow(|draws| assert!(draws.is_empty()));
            assert_eq!(consult(&mut life, 2, &ready.release, b"first"), seed);
            let unchanged = ready_status(&mut ingress, route, 2);
            assert_eq!(
                unchanged["deployment"],
                hirsel_core_ids::hex::encode(&a.digest)
            );
            let (next, _, candidate, _) = host
                .install(
                    &b.code,
                    b.root,
                    decoded_bytes,
                    &b.module,
                    ContentHash(b.digest),
                )
                .unwrap();
            let held = &host.places[&child];
            let issuer = held.dev.as_ref().unwrap();
            let admitted = candidate::supplier::startup(
                compiler,
                &b.code,
                b.root,
                decoded_bytes,
                &candidate,
                &next,
            )
            .unwrap();
            assert_eq!(admitted.binding, second.binding);
            assert_eq!(admitted.plan, second.plan);
            for bad in 0..11 {
                let mut who = child.clone();
                let mut config = Startup {
                    plan: admitted.plan.clone(),
                    binding: admitted.binding,
                    supply: admitted.supply.clone(),
                };
                let mut plan = next.clone();
                let mut digest = ContentHash(b.digest);
                let mut version = held.head.version();
                let StartupPlan::Fixed(arm) = &mut config.plan else {
                    panic!()
                };
                match bad {
                    0 => version += 1,
                    1 => digest.0[0] ^= 1,
                    2 => plan.target.push('x'),
                    3 => arm.needs[0].operations[0] = "write".into(),
                    4 => arm.hub.as_mut().unwrap().entries.clear(),
                    5 => arm.needs[0].slot += 1,
                    6 => {
                        let mut wrong = arm.clone();
                        wrong.needs[0].purpose = "attempt".into();
                        config.plan = StartupPlan::HasArg {
                            flag: "--other".into(),
                            yes: arm.clone(),
                            no: wrong,
                        };
                    }
                    7 => arm.hub.as_mut().unwrap().entries[0].schema.push(0),
                    8 => config.binding.config.0[0] ^= 1,
                    9 => who.group.incarnation += 1,
                    _ => {
                        arm.hub.as_mut().unwrap().entries[0]
                            .host
                            .as_mut()
                            .unwrap()
                            .0 = HostDirection::FromHub
                    }
                }
                let refused = issuer.authorize(
                    &who,
                    version,
                    digest,
                    &plan,
                    Some(candidate::supplier::Target {
                        head: &held.head,
                        image: &candidate,
                        generation: b.generation,
                        n_place: b.n_place,
                        startup: config,
                    }),
                );
                assert_eq!(
                    refused.err(),
                    Some(if bad == 2 {
                        Unstaged::LaunchResources
                    } else {
                        Unstaged::Failed(
                            "the candidate has no authorized supplier for this generation".into(),
                        )
                    })
                );
            }
            candidate::supplier::RANDOM_DRAWS.with_borrow(|draws| assert!(draws.is_empty()));
            drop(candidate);
            order(&mut host, runtime, Order::Stage(Box::new(b.clone())), &[]);
            assert_eq!(notice(&mut launcher), Notice::Staged(child.clone()));
            send(
                &mut life,
                HostCommand::Stage {
                    generation: b.generation,
                    revision: revision.to_vec(),
                    digest: b.digest.to_vec(),
                    target,
                    store: (ready.store_hi, ready.store_lo),
                    activation: ready.version,
                    predecessor: ready.read[20..52].to_vec(),
                    max_pause_ms: 10000,
                },
            );
            let staged = reply(&mut life);
            let HostReply::Staged(installed, describe) = staged else {
                panic!("{staged:?}")
            };
            // Opening creates the missing class row in a separate Store commit.
            assert_eq!(installed, ready.version + 2);
            let after = hirsel_sdk::Describe::read(&describe).unwrap();
            assert_eq!(after.digest, b.digest);
            assert_eq!(after.revision, revision);
            assert_eq!(before.host_entries[0].entry, after.host_entries[0].entry);
            assert_ne!(
                before.host_entries[0].revision,
                after.host_entries[0].revision
            );
            order(&mut host, runtime, Order::Publish(child.clone()), &[]);
            assert_eq!(notice(&mut launcher), Notice::Published(child.clone()));
            send(&mut life, HostCommand::Published);
            answer_cut(&mut ingress);
            assert_eq!(reply(&mut life), HostReply::Published);
            let observed = consult(&mut life, 3, &b.digest, b"next");
            candidate::supplier::RANDOM_DRAWS.with_borrow(|draws| assert_eq!(draws, &[observed]));
            let published = ready_status(&mut ingress, route, 3);
            assert_eq!(
                published["deployment"],
                hirsel_core_ids::hex::encode(&b.digest)
            );
            order(&mut host, runtime, Order::Stop(child.clone()), &[]);
            assert_eq!(notice(&mut launcher), Notice::Drain(child.clone()));
            send(&mut life, HostCommand::Drain);
            assert_eq!(notice(&mut launcher), Notice::Ended(child, Status::Code(0)));
        })
        .unwrap();
    })
    .unwrap();
}
