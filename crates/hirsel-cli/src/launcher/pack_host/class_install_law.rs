use super::super::{
    Event, Launcher, Request,
    cgroup::Lifecycle,
    laws::{Rig, group},
    objects::AssembledArtifact,
    session::{
        Child, HostCommand, HostReply, InstallKind, InstallRefusal, Launch, Mode, Status, Wire,
        tests::serve_fixture,
    },
    stores::Stores,
};
use super::admit_packed;
use hirsel_core_driver::AssemblyRecord;
use hirsel_core_ids::ContentHash;
use std::{
    fs,
    io::{self, Read, Write},
    net::TcpStream,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const N_PLACE: u64 = 16 << 20;
const LAW: &str = "launcher::pack_host::class_install_law::packed_class_install_uses_child_seed_and_reopens_exact_successor";
const CHILD: &str = "HIRSEL_PACKED_CLASS_INSTALL_LAW";

struct Release {
    assembly: Vec<u8>,
    module: PathBuf,
    digest: [u8; 32],
    binding: [u8; 32],
}

fn release(
    install: &Path,
    state: &Path,
    src: &Path,
    stores: &Stores,
    helper: &Path,
    name: &str,
) -> Release {
    let output = state.join(format!("{name}.mod"));
    let code = state.join("code");
    let built = Command::new(install.join("hirsel"))
        .arg("build")
        .arg(src)
        .args([
            "--emit",
            "module",
            "--backend",
            "cranelift",
            "--set",
            "place.n_place=16777216",
            "--code-store",
        ])
        .arg(&code)
        .arg("-o")
        .arg(&output)
        .env("HIRSEL_JOBS", "1")
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let root = hirsel_mod::Module::parse(&bytes).unwrap().header.coreir;
    let record = AssemblyRecord::new_packed(root, ContentHash::default(), &bytes);
    let records = stores.records();
    records
        .put_assembly(&record, AssembledArtifact::Packed(&bytes))
        .unwrap();
    let (release, plan) = admit_packed(hirsel_compiler_id::IDENTITY, &code, root, None).unwrap();
    let recipe = release.serving_recipe().unwrap().unwrap();
    let described = Command::new(helper)
        .current_dir(state)
        .arg("--describe")
        .arg(&code)
        .arg(root.to_string())
        .arg(&output)
        .arg(N_PLACE.to_string())
        .output()
        .unwrap();
    assert!(
        described.status.success(),
        "{}",
        String::from_utf8_lossy(&described.stderr)
    );
    let (desc, binding) = hirsel_sdk::Describe::read_with_identity(&described.stdout).unwrap();
    assert_eq!(
        (
            desc.digest.as_slice(),
            desc.target.as_str(),
            desc.n_place,
            desc.revision.as_slice()
        ),
        (
            record.digest.0.as_slice(),
            plan.target.as_str(),
            N_PLACE,
            recipe.factory.revision.0.as_slice()
        )
    );
    if name == "new" {
        assert!(
            !state.join("child").exists(),
            "inspection had a child Store"
        );
        let preview = Command::new(helper)
            .current_dir(state)
            .arg("--preview")
            .arg(&code)
            .arg(root.to_string())
            .arg(&output)
            .arg(N_PLACE.to_string())
            .stdin(Stdio::from(
                crate::describe::packed_law::empty_preview_catalog(),
            ))
            .output()
            .unwrap();
        assert!(
            preview.status.success(),
            "{}",
            String::from_utf8_lossy(&preview.stderr)
        );
        let mut reader = hirsel_sdk::Reader::new(&preview.stdout);
        assert_eq!(reader.byte().unwrap(), 0, "expected a Preview success");
        let candidate = hirsel_sdk::Describe::read_from(&mut reader).unwrap();
        assert_eq!(
            (
                candidate.digest,
                candidate.target,
                candidate.n_place,
                candidate.revision
            ),
            (desc.digest, desc.target, desc.n_place, desc.revision)
        );
    }
    records.put_description(&record, &described.stdout).unwrap();
    Release {
        assembly: record.identity.0.to_vec(),
        module: records.module_path(record.identity),
        digest: record.digest.0,
        binding,
    }
}

fn start(release: &Release, store: &Path, mode: Mode) -> Launch {
    Launch {
        group: group(),
        assembly: release.assembly.clone(),
        workdir: store.to_str().unwrap().into(),
        args: Vec::new(),
        mode,
        recording: None,
    }
}

fn with_wall_ms(mut launch: Launch, millis: u64) -> Launch {
    let Mode::Install(_, InstallKind::Class { wall_ms, .. }, _) = &mut launch.mode else {
        unreachable!("class Install fixture");
    };
    *wall_ms = millis;
    launch
}

fn await_seed(
    rig: &mut Rig<Stores>,
    launch: Launch,
    done: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    let child = launch.child();
    // A Packed wake asks for Seed before Started.
    rig.launcher.handle(Request::Start(launch));
    let mut events = rig.launcher.take_events();
    let seed_asked = |events: &[Event]| {
        events.iter().any(|e| {
            matches!(e, Event::PlacesAsked(c, 0, param, body)
            if *c == child && param.is_empty() && body.first() == Some(&4))
        }) || done(events)
    };
    if !seed_asked(&events) {
        events.extend(rig.until(seed_asked));
    }
    events
}

fn seed_start(
    rig: &mut Rig<Stores>,
    launch: Launch,
    body: &[u8],
    done: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    let child = launch.child();
    let mut events = await_seed(rig, launch, &done);
    if !done(&events) {
        let mut reply = vec![0];
        for field in [body, b"application-key", b"g"] {
            reply.extend((field.len() as u64).to_le_bytes());
            reply.extend(field);
        }
        events.extend(rig.ask(Request::PlacesAnswered(child, 0, reply)));
        if !done(&events) {
            events.extend(rig.until(done));
        }
    }
    events
}

fn ended(c: &Child, events: &[Event]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::Ended(child, _) | Event::Refused(child, _) if child == c))
}

#[test]
fn packed_class_install_uses_child_seed_and_reopens_exact_successor() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let install = repo
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .canonicalize()
        .unwrap();
    if std::env::var_os(CHILD).is_some() {
        exercise(&install);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let harness = dir.path().join("law");
    fs::copy(std::env::current_exe().unwrap(), &harness).unwrap();
    for entry in ["hirsel-core-toolchain.json", "core-packages"] {
        symlink(install.join(entry), dir.path().join(entry)).unwrap();
    }
    let output = Command::new(harness)
        .args(["--exact", LAW, "--nocapture"])
        .env(CHILD, "1")
        .env("HIRSEL_PLACE_TEST_INSTALL", &install)
        .env("HIRSEL_TEST_SUPERVISOR", install.join("libexec/hirsel"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn read_status(rig: &mut Rig<Stores>, digest: [u8; 32]) {
    let address = rig.launcher.listener_addr(&group()).unwrap();
    let mut client = TcpStream::connect(address).unwrap();
    client
        .write_all(b"GET /hirsel/status HTTP/1.1\r\nHost: local\r\nConnection: close\r\n\r\n")
        .unwrap();
    client.set_nonblocking(true).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let mut response = Vec::new();
    loop {
        rig.launcher.turn(Duration::from_millis(20)).unwrap();
        match client.read_to_end(&mut response) {
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => panic!("read status: {error}"),
        }
        assert!(Instant::now() < end, "no status response: {response:?}");
    }
    let response = String::from_utf8(response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let status: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(status["phase"], "ready");
    assert_eq!(status["digest"], hirsel_core_ids::hex::encode(&digest));
}

fn call(
    rig: &mut Rig<Stores>,
    install: &Path,
    release: &Release,
    entry: &str,
    argument: Option<&str>,
) -> serde_json::Value {
    let address = rig.launcher.listener_addr(&group()).unwrap();
    let mut command = Command::new(install.join("hirsel"));
    command
        .arg("call")
        .arg(&release.module)
        .arg("--url")
        .arg(format!("ws://{address}/hirsel"))
        .args([
            "--set",
            "place.n_place=16777216",
            "--set",
            "cli.call_timeout_ms=5000",
            "--",
            entry,
        ]);
    if let Some(argument) = argument {
        command.args(["--arg", argument]);
    }
    let output = std::thread::scope(|scope| {
        let call = scope.spawn(|| command.output().unwrap());
        let end = Instant::now() + Duration::from_secs(10);
        while !call.is_finished() {
            assert!(Instant::now() < end, "call timed out for {entry}");
            rig.launcher.turn(Duration::from_millis(20)).unwrap();
        }
        call.join().unwrap()
    });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    serde_json::from_str(stdout.lines().next_back().unwrap()).unwrap()
}

fn exercise(install: &Path) {
    let helper = install.join("libexec/hirsel/pack_host");
    let dir = tempfile::tempdir().unwrap();
    let state = super::super::private_dir(dir.path().join("state")).unwrap();
    fs::create_dir(state.join("catalog")).unwrap();
    let source = dir.path().join("package");
    fs::create_dir(&source).unwrap();
    let manifest = include_str!("../../testdata/hosted_open_place/hirsel.hcfg")
        .replace("Random, Tasks", "Random, Tasks, Stdout");
    fs::write(source.join("hirsel.hcfg"), manifest).unwrap();
    let main = include_str!("../../testdata/packed_class_install.hirsel");
    fs::write(source.join("main.hirsel"), main).unwrap();
    let open = || Stores::open(hirsel_compiler_id::IDENTITY, &state, Duration::ZERO);
    let stores = open().unwrap();
    let old = release(install, &state, &source, &stores, &helper, "old");
    fs::write(
        source.join("main.hirsel"),
        main.replace("status: 48u8", "status: 49u8"),
    )
    .unwrap();
    let new = release(install, &state, &source, &stores, &helper, "new");
    assert_ne!(old.binding, new.binding);
    drop(stores);
    let store = state.join("child");
    let wrapper = state.join("pack-host-law");
    // Drop the reply after the real helper runs. Keep its process identity
    // through exec so the parent and Store custody checks still apply.
    let late_reply: String = HostReply::Installed(u64::MAX, false)
        .encode()
        .into_iter()
        .map(|byte| format!("\\{byte:03o}"))
        .collect();
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$1\" = --class-install ]; then\n\
         if [ -f late-reply ]; then\nsleep 0.2\nprintf '{late_reply}' >&6\n\
         : > reply-written\nexit 0\nfi\n\
         if [ -f lose-reply ]; then\nexec '{}' \"$@\" 6>/dev/null\nfi\nfi\nexec '{}' \"$@\"\n",
            helper.display(),
            helper.display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let ingress = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_HOST").unwrap())
        .join("platform_main")
        .canonicalize()
        .unwrap();
    let boot = |dir| {
        let launcher = Launcher::new(&state, Lifecycle::Leader, open).unwrap();
        let mut rig = Rig { dir, launcher };
        rig.launcher.supervisor.stderr = Some(
            fs::OpenOptions::new()
                .write(true)
                .open("/dev/stderr")
                .unwrap(),
        );
        rig.bind();
        rig.launcher
            .supervise_ingress(ingress.clone(), state.clone(), None, Vec::new())
            .unwrap();
        rig.launcher
            .supervise_pack_host(wrapper.clone(), state.clone());
        rig
    };
    let mut rig = boot(dir);

    let serve = |rig: &mut Rig<Stores>, release: &Release, at, generation, id| {
        let mut spec = serve_fixture(at, None);
        spec.packed_only = true;
        spec.idle = 60_000;
        spec.store_id = id;
        let mut launch = start(release, &store, Mode::Serving(generation, spec));
        launch.args.push("serve".into());
        let child = launch.child();
        let events = seed_start(rig, launch, b"cold class seed", |events| {
            ended(&child, events)
                || events
                    .iter()
                    .any(|e| matches!(e, Event::Placed(c, HostReply::Opened(_)) if *c == child))
        });
        let ready = events
            .iter()
            .find_map(|e| match e {
                Event::Placed(c, HostReply::Opened(ready)) if *c == child => Some(ready.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected Store open: {events:?}"));
        let (desc, binding) = hirsel_sdk::Describe::read_with_identity(&ready.describe).unwrap();
        assert_eq!(
            (desc.digest, binding),
            (release.digest.to_vec(), release.binding)
        );
        (child, ready)
    };
    let (serving, ready) = serve(&mut rig, &old, 0, 1, None);
    rig.ask(Request::Command(
        serving.clone(),
        HostCommand::StoreAccepted,
    ));
    rig.ask(Request::SelectServing(serving.clone(), 1));
    read_status(&mut rig, old.digest);
    let wrote = call(&mut rig, install, &old, "main/write_value", Some("73"));
    assert_eq!(
        wrote["value"],
        serde_json::json!({"tag": "Ok", "value": 73}),
        "{wrote}"
    );
    let mut stopped = rig.ask(Request::Stop(serving.clone()));
    if !ended(&serving, &stopped) {
        stopped.extend(rig.until(|events| ended(&serving, events)));
    }
    assert!(
        stopped.iter().any(|e| matches!(
            e, Event::Ended(c, end) if *c == serving && end.status == Status::Code(0)
        )),
        "{stopped:?}"
    );
    rig.ask(Request::Acknowledge(serving));
    let id = (ready.store_hi, ready.store_lo);

    let install_launch =
        |release: &Release, generation, store_id, binding: [u8; 32], candidate: [u8; 32]| {
            let mode = Mode::Install(
                generation,
                InstallKind::Class {
                    activation: ready.version,
                    store: store_id,
                    binding: binding.into(),
                    candidate: candidate.into(),
                    wall_ms: 300_000,
                },
                Vec::new(),
            );
            start(release, &store, mode)
        };
    let operate = |rig: &mut Rig<Stores>, generation, store_id, binding, candidate, seed: &[u8]| {
        let launch = install_launch(&new, generation, store_id, binding, candidate);
        let child = launch.child();
        let events = seed_start(rig, launch, seed, |events| ended(&child, events));
        rig.ask(Request::Acknowledge(child));
        events
    };
    let replied = |events: &[Event], reply| {
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Placed(_, r) if *r == reply)),
            "{events:?}"
        );
    };
    replied(
        &operate(
            &mut rig,
            2,
            (id.0 ^ 1, id.1),
            old.binding,
            new.binding,
            b"cold class seed",
        ),
        HostReply::InstallRefused(InstallRefusal::Store),
    );
    replied(
        &operate(&mut rig, 3, id, [0; 32], new.binding, b"cold class seed"),
        HostReply::InstallRefused(InstallRefusal::Predecessor(old.binding.to_vec())),
    );
    replied(
        &operate(&mut rig, 4, id, old.binding, [0; 32], b"cold class seed"),
        HostReply::InstallRefused(InstallRefusal::Identity),
    );
    let refused = operate(
        &mut rig,
        5,
        id,
        old.binding,
        new.binding,
        b"another child's seed",
    );
    assert!(
        refused
            .iter()
            .any(|e| matches!(e, Event::Ended(_, end) if end.status == Status::Code(70)))
    );
    assert!(
        !refused.iter().any(|e| matches!(e, Event::Placed(_, _))),
        "{refused:?}"
    );
    let unavailable = operate(&mut rig, 8, id, old.binding, new.binding, b"try stdout");
    assert!(
        unavailable
            .iter()
            .any(|e| matches!(e, Event::Ended(_, end) if end.status == Status::Code(70)))
    );
    assert!(
        !unavailable.iter().any(|e| matches!(e, Event::Placed(_, _))),
        "{unavailable:?}"
    );
    let early = with_wall_ms(install_launch(&new, 9, id, old.binding, new.binding), 1_500);
    let interrupted = early.child();
    rig.launcher.handle(Request::Start(early.clone()));
    // Reattach while the slot is reserved and before the launcher relays Seed.
    rig.ask(Request::Hello);
    let waiting_seed = |events: &[Event]| {
        events
            .iter()
            .any(|e| matches!(e, Event::PlacesAsked(c, 0, _, _) if *c == interrupted))
    };
    let pending = rig.until(|events| waiting_seed(events) || ended(&interrupted, events));
    assert!(waiting_seed(&pending), "{pending:?}");
    let duplicate = rig.ask(Request::Start(with_wall_ms(early, 300_000)));
    assert!(
        duplicate.iter().any(|e| matches!(
            e, Event::Launched(c, _) if *c == interrupted
        )),
        "{duplicate:?}"
    );
    let contender = install_launch(&new, 12, id, old.binding, new.binding);
    assert!(
        rig.ask(Request::Start(contender))
            .iter()
            .any(|e| matches!(e, Event::Refused(_, super::super::session::Refusal::Held)))
    );
    let stopped = rig.until(|events| ended(&interrupted, events));
    assert!(stopped.iter().any(|e| matches!(
        e, Event::Ended(c, end) if *c == interrupted && end.status == Status::Signal(libc::SIGKILL)
    )), "{stopped:?}");
    assert!(!stopped.iter().any(|e| matches!(e, Event::Placed(_, _))));
    assert!(!rig.launcher.is_child_live(&interrupted));
    rig.ask(Request::Acknowledge(interrupted));

    // The launcher must still enforce the deadline if an exit and its answer
    // are both ready when it wakes after expiry.
    fs::write(store.join("late-reply"), b"").unwrap();
    let late = with_wall_ms(
        install_launch(&new, 13, id, old.binding, new.binding),
        1_500,
    );
    let late_child = late.child();
    let started = rig.ask(Request::Start(late.clone()));
    assert!(
        started
            .iter()
            .any(|e| matches!(e, Event::Launched(c, _) if *c == late_child))
    );
    std::thread::sleep(Duration::from_millis(1_600));
    assert!(
        store.join("reply-written").is_file(),
        "fixture did not write the late answer"
    );
    let late_events = rig.until(|events| ended(&late_child, events));
    assert!(
        late_events.iter().any(|e| matches!(
            e, Event::Ended(c, end) if *c == late_child && end.status == Status::Code(0)
        )),
        "{late_events:?}"
    );
    assert!(!late_events.iter().any(|e| matches!(e, Event::Placed(_, _))));
    assert!(
        !rig.ask(Request::Start(late))
            .iter()
            .any(|e| matches!(e, Event::Placed(_, _)))
    );
    rig.ask(Request::Acknowledge(late_child));
    fs::remove_file(store.join("late-reply")).unwrap();
    fs::remove_file(store.join("reply-written")).unwrap();
    let Rig { dir, launcher } = rig;
    drop(launcher);
    let mut rig = boot(dir);

    fs::write(store.join("lose-reply"), b"").unwrap();
    let lost = operate(
        &mut rig,
        9,
        id,
        old.binding,
        new.binding,
        b"cold class seed",
    );
    assert!(
        lost.iter()
            .any(|e| matches!(e, Event::Ended(_, end) if end.status == Status::Code(0))),
        "{lost:?}"
    );
    assert!(
        !lost.iter().any(|e| matches!(e, Event::Placed(_, _))),
        "{lost:?}"
    );
    fs::remove_file(store.join("lose-reply")).unwrap();
    let Rig { dir, launcher } = rig;
    drop(launcher);
    let mut rig = boot(dir);
    let launch = install_launch(&new, 9, id, old.binding, new.binding);
    let installer = launch.child();
    let installed = seed_start(&mut rig, launch.clone(), b"cold class seed", |events| {
        ended(&installer, events)
    });
    let at = installed
        .iter()
        .find_map(|e| match e {
            Event::Placed(_, HostReply::Installed(at, false)) => Some(*at),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected activation: {installed:?}"));
    assert!(
        at > ready.version + 1,
        "activation ignored the intervening Store versions"
    );
    // A disconnected Catalog can replay the completed Start before it
    // publishes. The same launcher returns the saved answer.
    rig.ask(Request::Hello);
    replied(
        &rig.ask(Request::Start(launch)),
        HostReply::Installed(at, false),
    );
    rig.ask(Request::Acknowledge(installer));
    // With no saved process answer, the repeated Start must recover the version
    // from the closed Store.
    replied(
        &operate(
            &mut rig,
            9,
            id,
            old.binding,
            new.binding,
            b"cold class seed",
        ),
        HostReply::Installed(at, false),
    );
    let other = install_launch(&old, 10, id, old.binding, old.binding);
    let other_child = other.child();
    replied(
        &seed_start(&mut rig, other, b"cold class seed", |events| {
            ended(&other_child, events)
        }),
        HostReply::InstallRefused(InstallRefusal::Predecessor(new.binding.to_vec())),
    );
    rig.ask(Request::Acknowledge(other_child));
    let (child, reopened) = serve(&mut rig, &new, at, 11, Some(id));
    assert_eq!(reopened.version, at);
    assert_eq!((reopened.store_hi, reopened.store_lo), id);
    rig.ask(Request::Command(child.clone(), HostCommand::StoreAccepted));
    rig.ask(Request::SelectServing(child.clone(), 11));
    read_status(&mut rig, new.digest);
    let retained = call(&mut rig, install, &new, "main/read_value", None);
    assert_eq!(retained["tag"], "Cut");
    assert_eq!(retained["complete"], true);
    assert_eq!(
        retained["value"],
        serde_json::json!({"tag": "Some", "value": 73})
    );
    let stopping = rig.ask(Request::Stop(child.clone()));
    if !ended(&child, &stopping) {
        rig.until(|events| ended(&child, events));
    }
}
