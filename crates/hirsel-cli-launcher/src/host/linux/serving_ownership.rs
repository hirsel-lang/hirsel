use super::*;
use crate::launcher::Lifecycle;
use hirsel_core_ids::launch::{Metadata, SupervisionEvidence};
use std::process::Command;

fn grp(name: &str) -> Group {
    Group {
        name: name.into(),
        incarnation: 1,
    }
}

fn serving_child(group: Group, generation: u64) -> Child {
    Child {
        group,
        role: Role::Serving(generation),
    }
}

fn start_req(group: Group, image: u8, mode: Mode) -> Request {
    let Request::Start(mut start) = launch(image, mode) else {
        unreachable!()
    };
    start.group = group;
    Request::Start(start)
}

const LAW: &str = "launcher::laws::cgroup_lifecycle";
const ARGS: &[&str] = &[
    "--ignored",
    "--exact",
    LAW,
    "--nocapture",
    "--test-threads=1",
];

fn observe(generation: &str) {
    use hirsel_rt_host::entry::*;
    use hirsel_rt_kernel::process::View;
    let rules = [hirsel_core_net::RuleView::address(
        hirsel_core_net::Rule::parse("Listen 127.0.0.1/32 0-65535").unwrap(),
    )];
    let view = |text: &str| View {
        data: text.as_ptr(),
        len: text.len(),
    };
    let args = [view("--hirsel-wake"), view(generation)];
    let config = OsConfig {
        root_limit: 1 << 20,
        place: 1,
        args: args.as_ptr(),
        args_len: args.len(),
        grant_mask: GrantKind::Net.bit(),
        net_rules: rules.as_ptr(),
        net_rules_len: rules.len(),
        stdout_fd: 1,
        stderr_fd: 2,
        target: view("test-target"),
        ..OsConfig::default()
    };
    // SAFETY: this dedicated child owns its startup descriptors and pins the config.
    unsafe {
        let owner = hirsel_core_os_process_new(&config);
        assert!(!owner.process.is_null(), "{:?}", owner.error);
        let startup = (*owner.process).host_launch().unwrap();
        let data = startup.take_serving_fields();
        assert!(startup.take_serving_fields().is_empty());
        fs::write("observed.tmp", data).unwrap();
        fs::rename("observed.tmp", "observed").unwrap();
        std::thread::sleep(Duration::from_secs(30));
        hirsel_core_os_process_free(owner.process);
    }
}

fn open(state: &Path, lifecycle: Lifecycle) -> Launcher<Scripts> {
    let image = format!(
        r#"
for word in "$@"; do case "$word" in --hirsel-generation=*) export OBSERVE_GENERATION="$word";; esac; done
if [ "$OBSERVE_GENERATION" = "--hirsel-generation=3" ]; then sleep 30 & fi
exec "{}" {}"#,
        std::env::current_exe().unwrap().display(),
        ARGS.join(" ")
    );
    Launcher::new(state, lifecycle, || Ok(images(state, &[&image]))).unwrap()
}

fn bind(launcher: &mut Launcher<Scripts>, group: &Group, exclusive: bool) {
    let stream = if exclusive { "127.0.0.1:0" } else { "" };
    assert!(matches!(
        launcher
            .ask_request(Request::Bind(
                group.clone(),
                "127.0.0.1:0".into(),
                stream.into()
            ))
            .as_slice(),
        [Event::Bound(..)]
    ));
}

fn start(
    launcher: &mut Launcher<Scripts>,
    state: &Path,
    group: &Group,
    generation: u64,
    old: Option<u64>,
) -> Option<SupervisionEvidence> {
    let file = state.join("groups").join(&group.name).join("observed");
    if file.exists() {
        fs::remove_file(&file).unwrap();
    }
    let child = serving_child(group.clone(), generation);
    let events = launcher.ask_request(start_req(
        group.clone(),
        0,
        Mode::Serving(generation, serve(1, old)),
    ));
    assert_eq!(events, [Event::Launched(child.clone(), Phase::Started)]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !file.exists() {
        assert!(Instant::now() < deadline);
        launcher.turn(Duration::from_millis(10)).unwrap();
        let events = launcher.take_events();
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Ended(c, _) if *c == child)),
            "{events:?}"
        );
    }
    let fields = Metadata::from_serving_fields(&fs::read(file).unwrap()).unwrap();
    assert_eq!(fields.serving_generation(), generation);
    fields.supervision().cloned()
}

fn stop(launcher: &mut Launcher<Scripts>, child: &Child) {
    launcher.handle(Request::Kill(child.clone()));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !launcher
        .take_events()
        .iter()
        .any(|e| matches!(e, Event::Ended(c, _) if c == child))
    {
        assert!(Instant::now() < deadline);
        launcher.turn(Duration::from_millis(10)).unwrap();
    }
    launcher.handle(Request::Acknowledge(child.clone()));
}

pub(super) fn check() {
    if let Ok(word) = std::env::var("OBSERVE_GENERATION") {
        return observe(&word);
    }
    let exe = std::env::current_exe().unwrap();
    let group = grp("service");
    if let Some(state) = std::env::var_os("OWNERSHIP_LOSS") {
        let state = Path::new(&state);
        let mut launcher = open(state, Lifecycle::Managed);
        bind(&mut launcher, &group, false);
        let one = start(&mut launcher, state, &group, 1, None).unwrap();
        let two = start(&mut launcher, state, &group, 2, Some(1)).unwrap();
        assert!(!one.prior_retired && !two.prior_retired);
        assert_eq!(one.domain, two.domain);
        assert_eq!((one.generation, two.generation), (1, 2));
        let first = serving_child(group.clone(), 1);
        let second = serving_child(group.clone(), 2);
        launcher.handle(Request::Acknowledge(first.clone()));
        let hello = launcher.ask_request(Request::Hello);
        let [Event::Inventory(rows, ..)] = hello.as_slice() else {
            panic!("{hello:?}")
        };
        for child in [&first, &second] {
            assert!(
                rows.iter()
                    .any(|row| row.child == *child && row.phase == Phase::Started)
            );
        }
        stop(&mut launcher, &first);
        launcher.handle(Request::Acknowledge(first));
        assert!(matches!(launcher.ask_request(Request::Hello).as_slice(),
            [Event::Inventory(rows, ..)] if rows.len() == 1 && rows[0].child == second));
        stop(&mut launcher, &second);
        launcher.ask_request(Request::Close(group.clone()));
        bind(&mut launcher, &group, true);
        let third = start(&mut launcher, state, &group, 3, None).unwrap();
        assert!(third.prior_retired);
        assert_eq!(third.domain, one.domain);
        assert_eq!(third.group, "service");
        assert_eq!((third.incarnation, third.generation), (1, 3));
        assert_eq!(
            launcher.ask_request(start_req(
                group.clone(),
                0,
                Mode::Serving(4, serve(1, Some(3)))
            )),
            [Event::Refused(serving_child(group, 4), Refusal::Held)]
        );
        std::process::exit(0);
    }
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let status = Command::new(exe)
        .args(ARGS)
        .env("OWNERSHIP_LOSS", state)
        .status()
        .unwrap();
    assert!(status.success(), "predecessor launcher: {status}");
    let root = crate::launcher::cgroup::delegated(state).unwrap();
    let prior = root.join("c-73657276696365-1-3-serving");
    assert!(
        fs::read_to_string(prior.join("cgroup.events"))
            .unwrap()
            .lines()
            .any(|l| l == "populated 1")
    );
    let old =
        Metadata::from_serving_fields(&fs::read(state.join("groups/service/observed")).unwrap())
            .unwrap();
    let mut launcher = open(state, Lifecycle::Managed);
    assert!(!prior.exists());
    bind(&mut launcher, &group, true);
    assert!(
        matches!(launcher.ask_request(start_req(group.clone(), 0, Mode::Serving(3, serve(1, None)))).as_slice(),
        [Event::Refused(_, Refusal::Spawn(why))] if why == "stale serving identity")
    );
    launcher.ask_request(Request::Close(group.clone()));
    let next = Group {
        incarnation: 2,
        ..group.clone()
    };
    bind(&mut launcher, &next, true);
    let current = start(&mut launcher, state, &next, 1, None).unwrap();
    assert_eq!(current.domain, old.supervision().unwrap().domain);
    assert_eq!(
        (
            current.incarnation,
            current.generation,
            current.prior_retired
        ),
        (2, 1, true)
    );
    let live = root.join("c-73657276696365-2-1-serving");
    let boot = crate::host::current_boot_id().unwrap().unwrap();
    assert!(current.matches_membership(&live, &boot));
    assert!(!old.supervision().unwrap().matches_membership(&live, &boot));
    assert!(!current.matches_membership(&root.join("c-78-2-1-serving"), &boot));
    stop(&mut launcher, &serving_child(next, 1));
    let unknown = grp("unknown");
    fs::create_dir(state.join("groups/unknown")).unwrap();
    bind(&mut launcher, &unknown, true);
    assert!(
        !start(&mut launcher, state, &unknown, 1, None)
            .unwrap()
            .prior_retired
    );
    stop(&mut launcher, &serving_child(unknown.clone(), 1));
    assert!(
        !start(&mut launcher, state, &unknown, 2, None)
            .unwrap()
            .prior_retired
    );
    stop(&mut launcher, &serving_child(unknown, 2));
    drop(launcher);
    let mut dev = open(state, Lifecycle::Leader);
    let local = grp("local");
    bind(&mut dev, &local, true);
    assert!(start(&mut dev, state, &local, 1, None).is_none());
    stop(&mut dev, &serving_child(local, 1));
}
