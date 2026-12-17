use super::super::Launcher;
use super::super::admit::Tree;
use super::super::admit::test_installation::isolated_install;
use super::super::laws::{Rig, attempt, group};
use super::super::session::*;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn minimal_source_tree() -> Vec<u8> {
    Tree {
        package: ".".into(),
        files: vec![(
            "hirsel.hcfg".into(),
            b"pkg_v1.Package(name: \"local/app\", version: \"1.0.0\", min_hirsel: \"0.4.4\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [])\n".to_vec(),
        )],
        ..Tree::default()
    }
    .encode()
}

fn run_source_admit(
    compiler: super::super::Compiler,
    tree: Vec<u8>,
    gated: bool,
    limits: PublishLimits,
    timeout: Duration,
) -> Vec<Event> {
    use super::super::stores::Stores;
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let stores = Stores::open(
        hirsel_compiler_id::IDENTITY,
        &state,
        Duration::from_secs(86400),
    )
    .unwrap();
    let admission = super::super::Admission::open(
        hirsel_compiler_id::IDENTITY,
        &state,
        stores.records(),
        super::super::limits(),
        1 << 20,
        Default::default(),
    )
    .unwrap()
    .compile_with(compiler);
    let launcher = Launcher::new(&state, super::super::Lifecycle::Leader, || Ok(stores)).unwrap();
    let mut rig = Rig { dir, launcher };
    rig.launcher.admit_with(admission).unwrap();
    assert_eq!(
        rig.ask(Request::Bind(group(), String::new(), String::new())),
        [Event::Bound(group(), String::new(), String::new())]
    );
    let mut seen = rig.ask(Request::Admit(
        group(),
        attempt(1),
        Input::Source(tree, gated),
        Approvals {
            publish: Some(limits),
            ..Approvals::default()
        },
        super::super::admit::fixture_deadline_ms(),
    ));
    let end = Instant::now() + timeout;
    while !seen
        .iter()
        .any(|e| matches!(e, Event::Admitted(..) | Event::AdmissionFailed(..)))
    {
        assert!(Instant::now() < end, "timed out with {seen:?}");
        rig.launcher.turn(Duration::from_millis(25)).unwrap();
        seen.extend(rig.launcher.take_events());
    }
    rig.ask(Request::Release(attempt(1)));
    seen
}

#[test]
fn open_publish_refuses_wider_limits_before_starting_a_child() {
    let compiler: super::super::Compiler =
        Arc::new(|_| panic!("refused publication reached build"));
    let policy = crate::launch_settings::HostPolicy::default();
    for field in ["cpu_seconds", "wall_ms", "memory_bytes"] {
        let mut offered = PublishLimits {
            cpu_seconds: policy.place_publish_cpu_seconds,
            memory_bytes: policy.place_publish_memory_bytes,
            wall_ms: policy.place_publish_wall_ms,
        };
        match field {
            "cpu_seconds" => offered.cpu_seconds += 1,
            "wall_ms" => offered.wall_ms += 1,
            _ => offered.memory_bytes += 1,
        }
        let events = run_source_admit(
            compiler.clone(),
            minimal_source_tree(),
            false,
            offered,
            Duration::from_secs(5),
        );
        assert!(
            matches!(events.as_slice(), [Event::AdmissionFailed(_, Failure::Denied(text))]
            if text.contains(&format!("host.places.publish.{field} requested")) && text.contains("host allows")),
            "{events:?}"
        );
    }
}

#[test]
fn open_publish_cpu_limit_stops_spinning_child() {
    let limits = PublishLimits {
        cpu_seconds: 1,
        memory_bytes: 512 << 20,
        wall_ms: 15_000,
    };
    let spin_build: super::super::Compiler = Arc::new(|_args: &[String]| {
        let mut command = Command::new("sh");
        command.args(["-c", "while :; do :; done"]);
        Ok(command)
    });
    let answered = run_source_admit(
        spin_build,
        minimal_source_tree(),
        false,
        limits,
        Duration::from_secs(10),
    );
    assert!(
        matches!(
            answered.as_slice(),
            [Event::AdmissionFailed(
                a,
                Failure::Limited(PublishChild::Build, PublishLimit::Cpu(1), text)
            )] if *a == attempt(1) && text.contains("host.places.publish.cpu_seconds: used") && text.contains("allowed 1 s")
        ),
        "spinning build child was not stopped with typed CPU limit: {answered:?}"
    );

    let spin_gate: super::super::Compiler = Arc::new(|args: &[String]| {
        let mut command = Command::new("sh");
        match args[0].as_str() {
            "build" => {
                command.args(["-c", &format!("printf '%s\\n' '{}'", "0".repeat(64))]);
            }
            "check" => {
                command.args(["-c", "true"]);
            }
            _ => {
                command.args(["-c", "while :; do :; done"]);
            }
        }
        Ok(command)
    });
    let answered = run_source_admit(
        spin_gate,
        minimal_source_tree(),
        true,
        limits,
        Duration::from_secs(10),
    );
    assert!(
        matches!(
            answered.as_slice(),
            [Event::AdmissionFailed(
                a,
                Failure::Limited(PublishChild::Gate, PublishLimit::Cpu(1), _)
            )] if *a == attempt(1)
        ),
        "spinning gate child was not stopped with typed CPU limit: {answered:?}"
    );
}

#[test]
fn open_publish_memory_guard_stops_unbounded_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let core = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core")
        .canonicalize()
        .unwrap();
    let exe = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap())
        .canonicalize()
        .unwrap();
    let cap = match hirsel_core_driver::host::HOST_TARGET.os() {
        hirsel_core_layout::Os::Linux => 8 << 20,
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => 32 << 20,
    };
    let limits = PublishLimits {
        cpu_seconds: 60,
        memory_bytes: cap,
        wall_ms: 60_000,
    };
    let large = format!(
        "pub fn main() -> Result[(), Exit] {{ Ok(()) }}\nfn filler() {{ {} }}",
        "();".repeat(1_300_000)
    );
    let tree = Tree {
        package: ".".into(),
        files: vec![
            (
                "hirsel.hcfg".into(),
                b"pkg_v1.Package(name: \"local/app\", version: \"1.0.0\", min_hirsel: \"0.4.4\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [])\n".to_vec(),
            ),
            (
                "hirsel.lock".into(),
                b"// hirsel.lock: written by hirsel; do not edit.\npkg_v1.Lock(\n    packages: [\n        (\"local/app@1\", LockRow(\n            kind: Member(\n                version: \"1.0.0\",\n                dir: \".\",\n            ),\n            edges: [],\n        )),\n    ],\n)\n".to_vec(),
            ),
            ("main.hirsel".into(), large.into_bytes()),
        ],
        ..Tree::default()
    }
    .encode();

    let cache = root.join("cache");
    let run_dir = root.join("run");
    let build_compiler: super::super::Compiler = {
        let (exe, core, cache, run_dir) =
            (exe.clone(), core.clone(), cache.clone(), run_dir.clone());
        Arc::new(move |args: &[String]| {
            let mut args = args.to_vec();
            args.extend(["--libraries".into(), core.to_string_lossy().into_owned()]);
            let mut command = Command::new(&exe);
            command
                .args(args)
                .env("XDG_RUNTIME_DIR", &run_dir)
                .env("XDG_CACHE_HOME", &cache);
            Ok(command)
        })
    };
    let answered = run_source_admit(
        build_compiler,
        tree.clone(),
        false,
        limits,
        Duration::from_secs(60),
    );
    assert!(
        matches!(
            answered.as_slice(),
            [Event::AdmissionFailed(
                a,
                Failure::Limited(PublishChild::Build, PublishLimit::Memory(got), text)
            )] if *a == attempt(1) && *got == cap && text.contains("reached (HIRSEL_MEMORY_LIMIT)") && text.contains("host.places.publish.memory_bytes: guard exhausted, peak RSS")
        ),
        "unbounded build allocation did not report typed memory limit {cap}: {answered:?}"
    );

    let gate_compiler: super::super::Compiler = Arc::new(move |args: &[String]| {
        if args[0] == "build" {
            let mut command = Command::new("sh");
            command.args(["-c", &format!("printf '%s\\n' '{}'", "0".repeat(64))]);
            return Ok(command);
        }
        let mut args = args.to_vec();
        args.extend(["--libraries".into(), core.to_string_lossy().into_owned()]);
        let mut command = Command::new(&exe);
        command
            .args(args)
            .env("XDG_RUNTIME_DIR", &run_dir)
            .env("XDG_CACHE_HOME", &cache);
        Ok(command)
    });
    let answered = run_source_admit(gate_compiler, tree, true, limits, Duration::from_secs(60));
    assert!(
        matches!(
            answered.as_slice(),
            [Event::AdmissionFailed(
                a,
                Failure::Limited(PublishChild::Gate, PublishLimit::Memory(got), text)
            )] if *a == attempt(1) && *got == cap && text.contains("reached (HIRSEL_MEMORY_LIMIT)") && text.contains("host.places.publish.memory_bytes: guard exhausted, peak RSS")
        ),
        "unbounded gate allocation did not report typed memory limit {cap}: {answered:?}"
    );
}

#[test]
fn open_publish_wall_limit_kills_whole_process_group() {
    let dir = tempfile::tempdir().unwrap();
    let wall_ms = 400;
    let limits = PublishLimits {
        cpu_seconds: 30,
        memory_bytes: 512 << 20,
        wall_ms,
    };
    let sleep_script = r#"
        marker=$1
        sleep 30 &
        printf '%s %s\n' "$$" "$!" > "$marker.tmp"
        mv "$marker.tmp" "$marker"
        wait
    "#;
    let check_killed = |marker: &Path| {
        let pids = fs::read_to_string(marker).expect("child wrote its and grandchild's PIDs");
        let (leader, grandchild) = pids.trim().split_once(' ').unwrap();
        let leader: libc::pid_t = leader.parse().unwrap();
        let grandchild: libc::pid_t = grandchild.parse().unwrap();
        assert!(
            crate::host::fixtures::zombie(leader).is_none(),
            "leader PID {leader} still exists after wall limit"
        );
        assert_ne!(
            crate::host::fixtures::zombie(grandchild),
            Some(false),
            "grandchild PID {grandchild} survived process-group kill"
        );
    };

    let build_marker = dir.path().join("build-pids");
    let marker = build_marker.clone();
    let sleep_build: super::super::Compiler = Arc::new(move |_args: &[String]| {
        let mut command = Command::new("sh");
        command
            .args(["-ec", sleep_script, "hirsel-wall-law"])
            .arg(&marker);
        Ok(command)
    });
    let answered = run_source_admit(
        sleep_build,
        minimal_source_tree(),
        false,
        limits,
        Duration::from_secs(10),
    );
    assert!(
        matches!(
            answered.as_slice(),
            [Event::AdmissionFailed(
                a,
                Failure::Limited(PublishChild::Build, PublishLimit::Wall(got), text)
            )] if *a == attempt(1) && *got == wall_ms && text.contains("host.places.publish.wall_ms: elapsed") && text.contains("allowed 400 ms")
        ),
        "sleeping build child did not answer with typed wall limit: {answered:?}"
    );
    check_killed(&build_marker);

    let gate_marker = dir.path().join("gate-pids");
    let marker = gate_marker.clone();
    let sleep_gate: super::super::Compiler = Arc::new(move |args: &[String]| {
        let mut command = Command::new("sh");
        match args[0].as_str() {
            "build" => {
                command.args(["-c", &format!("printf '%s\\n' '{}'", "0".repeat(64))]);
            }
            "check" => {
                command.args(["-c", "true"]);
            }
            _ => {
                command
                    .args(["-ec", sleep_script, "hirsel-wall-law"])
                    .arg(&marker);
            }
        }
        Ok(command)
    });
    let answered = run_source_admit(
        sleep_gate,
        minimal_source_tree(),
        true,
        limits,
        Duration::from_secs(10),
    );
    assert!(
        matches!(
            answered.as_slice(),
            [Event::AdmissionFailed(
                a,
                Failure::Limited(PublishChild::Gate, PublishLimit::Wall(got), _)
            )] if *a == attempt(1) && *got == wall_ms
        ),
        "sleeping gate child did not answer with typed wall limit: {answered:?}"
    );
    check_killed(&gate_marker);
}

#[test]
fn open_publish_gate_reports_test_child_limits_as_typed() {
    use super::super::admit::gate::gate;
    use std::sync::atomic::AtomicBool;

    let limits = PublishLimits {
        cpu_seconds: 3,
        memory_bytes: 16 << 20,
        wall_ms: 30_000,
    };
    let run = |report: String| {
        let compiler: super::super::Compiler = Arc::new(move |args: &[String]| {
            let mut command = Command::new("sh");
            match args[0].as_str() {
                "test" => command.args(["-c", &format!("printf '%s' '{report}'")]),
                _ => command.args(["-c", "true"]),
            };
            Ok(command)
        });
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("scratch/tree");
        fs::create_dir_all(&source).unwrap();
        let tree = Tree {
            package: ".".into(),
            ..Tree::default()
        };
        let cancel = AtomicBool::new(false);
        let deadline = Instant::now() + Duration::from_secs(30);
        gate(
            &compiler,
            dir.path(),
            &dir.path().join("packages"),
            &tree,
            &source,
            limits,
            &cancel,
            deadline,
            64 << 10,
        )
        .unwrap()
    };

    let mem_report = format!(
        r#"{{"result":{{"passed":false,"tests":[{{"definition":"local/app@1/tests/oom","passed":false,"status":{},"timed_out":false}}]}}}}"#,
        hirsel_guard::EXIT_STATUS
    );
    assert!(
        matches!(
            run(mem_report),
            Err(Failure::Limited(
                PublishChild::Gate,
                PublishLimit::Memory(got),
                text
            )) if got == limits.memory_bytes && text.contains("local/app@1/tests/oom")
        ),
        "test child memory guard exit was not typed as PublishLimit::Memory"
    );

    let cpu_report = format!(
        r#"{{"result":{{"passed":false,"tests":[{{"definition":"local/app@1/tests/spin","passed":false,"status":null,"timed_out":false,"failure":{{"kind":"signal","detail":"signal {}"}}}}]}}}}"#,
        libc::SIGXCPU
    );
    assert!(
        matches!(
            run(cpu_report),
            Err(Failure::Limited(
                PublishChild::Gate,
                PublishLimit::Cpu(got),
                text
            )) if got == limits.cpu_seconds && text.contains("local/app@1/tests/spin")
        ),
        "test child SIGXCPU was not typed as PublishLimit::Cpu"
    );
}

struct LauncherProcess(std::process::Child);

impl Drop for LauncherProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn ask(session: &mut std::os::unix::net::UnixStream, request: Request) -> Event {
    use std::io::Read;
    write_frame(&mut *session, &request).unwrap();
    let mut len = [0; 4];
    session.read_exact(&mut len).unwrap();
    let len = u32::from_le_bytes(len) as usize;
    assert!(len <= MAX_FRAME, "launcher frame exceeded its limit");
    let mut frame = vec![0; len];
    session.read_exact(&mut frame).unwrap();
    Event::decode(&frame).unwrap()
}

fn bound_launcher(
    mut command: Command,
    state: &Path,
) -> (LauncherProcess, std::os::unix::net::UnixStream) {
    use std::os::unix::net::UnixStream;
    let control = state.join("control.sock");
    let mut launcher = LauncherProcess(
        command
            .args(["dev", "launcher", "--state"])
            .arg(state)
            .arg("--control")
            .arg(&control)
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(240);
    let mut session = loop {
        match UnixStream::connect(&control) {
            Ok(stream) => break stream,
            Err(error) => {
                assert!(
                    launcher.0.try_wait().unwrap().is_none(),
                    "launcher exited: {error}"
                );
                assert!(Instant::now() < end, "launcher control socket: {error}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    session
        .set_read_timeout(Some(Duration::from_secs(240)))
        .unwrap();
    let Event::Bound(owner, address, _) = ask(
        &mut session,
        Request::Bind(group(), String::new(), String::new()),
    ) else {
        panic!("group was not bound");
    };
    assert_eq!(owner, group());
    assert!(address.is_empty());
    (launcher, session)
}

#[test]
fn cold_managed_place_requires_its_own_clone_receipt() {
    use hirsel_core_ids::ContentHash;
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let exe = isolated_install(work).join("hirsel");
    let app = work.join("app");
    fs::create_dir(&app).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        include_str!("../testdata/hosted_open_place/hirsel.hcfg")
            .replace(r#"Dir("."), Clock, Random, Tasks"#, "Clock"),
    )
    .unwrap();
    let source = include_str!("../testdata/packed_describe.hirsel").replace(
        "    Ok(value + 1u64)",
        r#"    let mut xs: List[u64] = list.with_capacity(1025)
    list.fill(mut xs, 1025, value)
    let other: List[u64] = clone(xs)
    Ok(other[1024] + 1u64)"#,
    );
    fs::write(app.join("main.hirsel"), &source).unwrap();
    let command = || {
        let mut command = Command::new(&exe);
        command
            .current_dir(&app)
            .env("XDG_RUNTIME_DIR", work.join("run"))
            .env("HIRSEL_CACHE_DIR", work.join("cache"));
        command
    };
    let locked = command().args(["lock", ".", "--offline"]).output().unwrap();
    assert!(locked.status.success(), "{locked:?}");
    let lock = fs::read(app.join("hirsel.lock")).unwrap();
    let approvals = Approvals {
        packages: hirsel_pkg::package_lock::pinned_roots(&lock)
            .unwrap()
            .into_iter()
            .map(|(_, root, _)| root.0)
            .collect(),
        ..Default::default()
    };
    let admit = |name: &str, increment: &str| {
        let state = super::super::private_dir(work.join(name)).unwrap();
        let tree = Tree {
            package: ".".into(),
            files: vec![
                (
                    "hirsel.hcfg".into(),
                    fs::read(app.join("hirsel.hcfg")).unwrap(),
                ),
                ("hirsel.lock".into(), lock.clone()),
                (
                    "main.hirsel".into(),
                    source.replace("1u64", increment).into_bytes(),
                ),
            ],
            ..Default::default()
        };
        let (launcher, mut session) = bound_launcher(command(), &state);
        let id = attempt(1);
        let admitted = ask(
            &mut session,
            Request::Admit(
                group(),
                id,
                Input::HubSource(tree.encode(), 64 << 20, vec![]),
                approvals.clone(),
                super::super::admit::fixture_deadline_ms(),
            ),
        );
        let Event::PublishAdmitted(owner, root, summary, evidence) = admitted else {
            panic!("{admitted:?}")
        };
        assert_eq!(owner, id);
        assert_eq!(root, evidence.inputs.recipe);
        assert!(summary.dedicated.is_none());
        (state, launcher, session, root)
    };

    let (state, launcher, mut session, root) = admit("first", "1u64");
    let id = attempt(1);
    let assembled = ask(&mut session, Request::Assemble(id, None));
    let Event::PublishAssembled(owner, key, ..) = assembled else {
        panic!("{assembled:?}")
    };
    assert_eq!(owner, id);
    let records = super::super::objects::Records::read_only(&state.join("objects")).unwrap();
    let record = records
        .assembly(ContentHash(key.try_into().unwrap()))
        .unwrap();
    assert!(record.packed);
    assert_eq!(root, record.recipe.0);
    drop((session, launcher));

    // Substitute an authentic store for a different root after admission.
    // The second launcher has neither a retained assembly nor a writer hit.
    let (other, _launcher, mut session, other_root) = admit("second", "2u64");
    assert_ne!(root, other_root);
    let compiler = other.join("compiler");
    fs::rename(&compiler, other.join("removed")).unwrap();
    fs::rename(state.join("compiler"), &compiler).unwrap();
    let refused = ask(&mut session, Request::Assemble(id, None));
    assert!(
        matches!(&refused, Event::AdmissionFailed(a, Failure::Unassembled(why))
            if *a == id && why.contains("emit core@1/core/$clone: untrusted core work cursor")),
        "{refused:?}"
    );
}

#[test]
fn open_publish_assembly_refuses_pack7_violation() {
    use hirsel_pkg::package_content::{Id, toolchain_supply};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let prefix = isolated_install(&root);
    let exe = prefix.join("hirsel");
    let cache = root.join("cache");
    let run_dir = root.join("run");
    let command = || {
        let mut command = Command::new(&exe);
        command
            .env("XDG_RUNTIME_DIR", &run_dir)
            .env("XDG_CACHE_HOME", &cache);
        command
    };
    let app = root.join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        concat!(
            "pkg_v1.Package(\n",
            "    name: \"local/pack7_bad\",\n",
            "    version: \"1.0.0\",\n",
            "    min_hirsel: \"0.6.0\",\n",
            "    charge: ChargeV1,\n",
            "    sources: [(\"main.hirsel\", \"main\")],\n",
            "    dependencies: [\n",
            "        (\"runner\", Toolchain(package: \"runner\", major: 1, authority: [])),\n",
            "        (\"std\", Toolchain(package: \"std\", major: 1, authority: [])),\n",
            "        (\"store\", Toolchain(package: \"store\", major: 1, authority: [])),\n",
            "    ],\n",
            ")\n",
        ),
    )
    .unwrap();
    fs::write(
        app.join("main.hirsel"),
        concat!(
            "type Handles: shareable + send {\n",
            "    table: store.Table[u64, u64],\n",
            "}\n",
            "fn compute(take x: u64) -> Result[u64, Capacity] {\n",
            "    let rights = runner.secret_rights()\n",
            "    Ok(x + list.len(rights))\n",
            "}\n",
            "fn place(mut r: runner.Registry[(), Handles]) -> Result[(), runner.RegisterError] {\n",
            "    runner.compute(mut r, code.describe(compute), 65536u64, 1000u64)\n",
            "}\n",
            "fn schema(mut d: store.Declare) -> Result[Handles, store.Error] {\n",
            "    let codec: std.codec.Codec[u64] = std.codec.of()\n",
            "    let declaration = store.declare_table_with(mut d, \"items\", std.codec.key_u64(), codec)?\n",
            "    Ok(Handles(table: store.finish(mut d, take declaration)?))\n",
            "}\n",
            "fn serve(_a: Args, _c: Clock, _r: Random, _entry: places.ServingEntry) -> Result[(), Exit] {\n",
            "    Ok(())\n",
            "}\n",
            "pub fn main(a: Args, c: Clock, r: Random) -> Result[(), Exit] {\n",
            "    let Some(_) = runner.launch_factory(c, code.describe(place), code.describe(schema), code.describe(runner.no_service), code.describe(serve))? else { return Ok(()) }\n",
            "    Ok(())\n",
            "}\n",
        ),
    )
    .unwrap();
    let state = super::super::private_dir(root.join("state")).unwrap();
    let (_, supplied) = toolchain_supply(
        ["runner", "store"]
            .into_iter()
            .map(|name| Id {
                name: name.into(),
                major: 1,
            })
            .collect(),
    )
    .unwrap();
    let packages = supplied.into_keys().map(|root| root.0).collect();
    let output = command()
        .args(["lock", ".", "--offline", "--package-store"])
        .arg(state.join("packages"))
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let tree = Tree {
        package: ".".into(),
        grants: vec!["Clock".into(), "Random".into()],
        files: ["hirsel.hcfg", "hirsel.lock", "main.hirsel"]
            .into_iter()
            .map(|name| (name.to_owned(), fs::read(app.join(name)).unwrap()))
            .collect(),
        ..Tree::default()
    }
    .encode();

    let (_launcher, mut session) = bound_launcher(command(), &state);
    let admitted = ask(
        &mut session,
        Request::Admit(
            group(),
            attempt(1),
            Input::Source(tree, false),
            Approvals {
                packages,
                ..Approvals::default()
            },
            super::super::admit::fixture_deadline_ms(),
        ),
    );
    assert!(
        matches!(&admitted, Event::Admitted(a, ..) if *a == attempt(1)),
        "PACK-7 fixture did not admit: {admitted:?}"
    );
    let assembled = ask(&mut session, Request::Assemble(attempt(1), None));
    let expected_symbol = "hirsel_core_ingress_right";
    let expected_row = hirsel_mod::row(expected_symbol).unwrap();
    assert!(
        matches!(
            &assembled,
            Event::AdmissionFailed(
                a,
                Failure::Pack7 { row, symbol, class }
            ) if *a == attempt(1)
                && *row == expected_row
                && symbol == expected_symbol
                && class == "launch"
        ),
        "assembly violating PACK-7 did not refuse with row {expected_row} ({expected_symbol}): {assembled:?}"
    );
    for dir in ["images", "assemblies"] {
        assert!(
            fs::read_dir(state.join("objects").join(dir))
                .unwrap()
                .next()
                .is_none(),
            "refused PACK-7 assembly persisted an object in {dir}"
        );
    }
}

#[path = "dedicated_image_laws.rs"]
mod dedicated_image_laws;

include!("packed_plan_law.rs");

#[test]
fn cold_fleet_place_assembles_under_two_gib() {
    use hirsel_core_driver::native::recipe_build::parse_root;
    use hirsel_core_ids::ContentHash;

    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let state = super::super::private_dir(work.join("host")).unwrap();
    let app = work.join("app");
    fs::create_dir(&app).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        include_bytes!("../testdata/fleet_journal/hirsel.hcfg"),
    )
    .unwrap();
    fs::write(
        app.join("main.hirsel"),
        include_bytes!("../testdata/fleet_journal/main.hirsel"),
    )
    .unwrap();
    let executable = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .join("hirsel")
        .canonicalize()
        .unwrap();
    let command = || {
        let mut command = Command::new(&executable);
        command
            .current_dir(work)
            .env("XDG_RUNTIME_DIR", work.join("run"))
            .env("XDG_CACHE_HOME", work.join("cache"))
            .env("HIRSEL_JOBS", "1")
            .env("HIRSEL_MEMORY_LIMIT", "2G");
        command
    };
    let mut build = command();
    build
        .args([
            "build",
            "app",
            "--entry",
            "hirsel.ai/fleet_journal_law@1/main/main",
            "--emit",
            "recipe",
            "--backend",
            "cranelift",
            "--code-store",
        ])
        .arg(state.join("code"))
        .args([
            "--dir",
            "live",
            "--set",
            "build.root_limit=2147483648",
            "--set",
            "place.n_place=1048576",
        ]);
    for grant in [
        "Net=Listen 127.0.0.0/8 0-65535",
        "Clock",
        "Random",
        "Telemetry",
        "Tasks",
        "Process",
        "Stderr",
    ] {
        build.args(["--grant", grant]);
    }
    let built = build.output().unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let root = parse_root(std::str::from_utf8(&built.stdout).unwrap().trim()).unwrap();
    let (_launcher, mut session) = bound_launcher(command(), &state);
    session
        .set_read_timeout(Some(Duration::from_secs(480)))
        .unwrap();
    let id = attempt(1);
    let admitted = ask(
        &mut session,
        Request::Admit(
            group(),
            id,
            Input::Publication(root.0.to_vec()),
            Approvals::default(),
            super::super::admit::fixture_deadline_ms(),
        ),
    );
    assert!(
        matches!(&admitted, Event::Admitted(a, got, ..) if *a == id && got == &root.0),
        "{admitted:?}"
    );
    let assembled = ask(&mut session, Request::Assemble(id, None));
    let Event::Assembled(a, key, digest, ..) = assembled else {
        panic!("{assembled:?}");
    };
    assert_eq!(a, id);
    let key = ContentHash(key.try_into().unwrap());
    let objects = super::super::objects::Records::read_only(&state.join("objects")).unwrap();
    let record = objects.assembly(key).unwrap();
    assert_eq!(record.recipe, root);
    assert_eq!(record.digest.0.as_slice(), digest);
    assert!(record.packed, "fleet Place must assemble as Packed only");
    assert!(
        objects.open_image(record.digest).is_err(),
        "packed fleet Place must not emit a standalone ELF"
    );
    let bytes = fs::read(objects.open_module(key, record.digest).unwrap()).unwrap();
    assert_eq!(
        hirsel_mod::Module::parse(&bytes).unwrap().header.coreir,
        root
    );
}

#[test]
fn addressless_bind_opens_no_listener_and_listener_arrival_preserves_inflight_admission() {
    use super::super::stores::Stores;
    let open_rig = |compiler: super::super::Compiler| {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let stores = Stores::open(
            hirsel_compiler_id::IDENTITY,
            &state,
            Duration::from_secs(86400),
        )
        .unwrap();
        let admission = super::super::Admission::open(
            hirsel_compiler_id::IDENTITY,
            &state,
            stores.records(),
            super::super::limits(),
            1 << 20,
            Default::default(),
        )
        .unwrap()
        .compile_with(compiler);
        let launcher =
            Launcher::new(&state, super::super::Lifecycle::Leader, || Ok(stores)).unwrap();
        let mut rig = Rig { dir, launcher };
        rig.launcher.admit_with(admission).unwrap();
        rig
    };

    let fail_build: super::super::Compiler = Arc::new(|_args: &[String]| {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 1"]);
        Ok(command)
    });
    let mut addressless = open_rig(fail_build);
    assert_eq!(
        addressless.ask(Request::Bind(group(), String::new(), String::new())),
        [Event::Bound(group(), String::new(), String::new())]
    );
    assert!(
        addressless.launcher.listener_addr(&group()).is_none(),
        "addressless bind must not open a loopback TCP listener"
    );
    addressless.ask(Request::Admit(
        group(),
        attempt(1),
        Input::Source(minimal_source_tree(), false),
        Approvals::default(),
        super::super::admit::fixture_deadline_ms(),
    ));
    let events = addressless.until(|e| e.iter().any(|ev| matches!(ev, Event::AdmissionFailed(..))));
    assert!(
        !events.iter().any(|ev| matches!(ev, Event::Arrived(..))),
        "addressless bind must not emit Arrived: {events:?}"
    );
    addressless.ask(Request::Release(attempt(1)));

    let gate_dir = tempfile::tempdir().unwrap();
    let ready = gate_dir.path().join("ready");
    let release = gate_dir.path().join("release");
    let (ready_child, release_child) = (ready.clone(), release.clone());
    let gated_build: super::super::Compiler = Arc::new(move |_args: &[String]| {
        let mut command = Command::new("sh");
        command
            .args([
                "-c",
                "printf ok > \"$1\"; while [ ! -f \"$2\" ]; do sleep 0.01; done; exit 1",
                "hirsel-arrival-law",
            ])
            .arg(&ready_child)
            .arg(&release_child);
        Ok(command)
    });
    let mut listening = open_rig(gated_build);
    let addr = listening.bind();
    listening.ask(Request::Admit(
        group(),
        attempt(1),
        Input::Source(minimal_source_tree(), false),
        Approvals::default(),
        super::super::admit::fixture_deadline_ms(),
    ));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready.exists() {
        assert!(Instant::now() < deadline, "gated build child did not start");
        listening.launcher.turn(Duration::from_millis(10)).unwrap();
    }
    let _probe = std::net::TcpStream::connect(addr).unwrap();
    let arrived = listening.until(|e| e.contains(&Event::Arrived(group())));
    assert!(
        arrived.contains(&Event::Arrived(group())),
        "loopback connection on unserved group listener did not emit Arrived: {arrived:?}"
    );
    fs::write(&release, b"go").unwrap();
    let settled = listening.until(|e| {
        e.iter()
            .any(|ev| matches!(ev, Event::AdmissionFailed(a, _) if *a == attempt(1)))
    });
    assert!(
        settled
            .iter()
            .any(|ev| matches!(ev, Event::AdmissionFailed(a, _) if *a == attempt(1))),
        "in-flight admission did not settle after Arrived: {settled:?}"
    );
    listening.ask(Request::Release(attempt(1)));
}

#[path = "publication_image_law.rs"]
mod publication_image_law;
