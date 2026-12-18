//! Bugs each case alone catches are named on the case. Plans are built by hand in the
//! checked shape the compiler produces, so the consumers run without evaluating composition.
use super::*;
use hirsel_cli_args::{CompilerOption as Opt, Request};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn fact(kind: Kind, key: &str, package: &str, slot: &str, value: &str) -> Fact {
    Fact {
        address: String::new(),
        class_policy: None,
        program: true,
        kind,
        key: key.into(),
        package: package.into(),
        slot: slot.into(),
        value: value.into(),
        peer: String::new(),
        selector: String::new(),
        protocol: Protocol::Http,
        required: false,
        amount: 0,
        publications: 0,
    }
}

fn binding(
    consumer: &str,
    slot: &str,
    required: bool,
    source: Binding,
    address: &str,
) -> EndpointValue {
    EndpointValue {
        consumer: consumer.into(),
        argv_index: None,
        slot: slot.into(),
        provider: "sync".into(),
        export: "sync.example/".into(),
        address: address.into(),
        protocol: Protocol::Http,
        delivery: Kind::Link,
        required,
        source,
    }
}

fn site() -> Span {
    Span {
        source: "app.hirsel".into(),
        line: 1,
        column: 1,
        start: 0,
        end: 0,
    }
}

fn notes(command: Command, selected: &[&str]) -> CheckedPlan {
    CheckedPlan {
        selection: Selection {
            command,
            ..Selection::default()
        },
        key: "notes".into(),
        source: "app.hirsel".into(),
        selected: selected.iter().map(|s| s.to_string()).collect(),
        workspace: PathBuf::new(),
        ship: Ship::default(),
        connect: Connect::default(),
        own: Own::default(),
        release: Release::default(),
        explicit: false,
        capture_digest: String::new(),
        desired_state_digest: String::new(),
        operator_decision_digest: None,
        provenance: Vec::new(),
        requested_grants: BTreeMap::new(),
        class_ceilings: BTreeMap::new(),
        effective_grants: BTreeMap::new(),
        root_limits: BTreeMap::new(),
        unresolved: Vec::new(),
        sources: hirsel_core_driver::app::StoredSources::new(
            hirsel_pkg_registry::package_sources::PackageSources::new(None).unwrap(),
        ),
    }
}

/// A run must never hand the editor the shell's value for an absent optional link, and must
/// refuse the importer's absent required link before anything is invoked.
#[test]
fn run_inputs_clear_absent_optional_and_refuse_absent_required() {
    let mut plan = notes(Command::Run, &["editor", "import"]);
    plan.ship.slots = vec![fact(Kind::Entry, "editor", "desktop", "", "main")];
    plan.connect.bindings = vec![
        binding("editor", "NOTES_SYNC", false, Binding::Absent, ""),
        binding("import", "NOTES_SYNC", true, Binding::Absent, ""),
    ];
    let (editor, _, _) = launch_plan(&plan, "editor", &|_| None).unwrap();
    let env = vec![
        ("NOTES_SYNC".into(), "http://shell.example".into()),
        ("KEEP".into(), "1".into()),
    ];
    assert_eq!(
        launched(&env, &editor),
        vec![
            ("KEEP".into(), Some("1".into())),
            ("NOTES_SYNC".into(), None)
        ]
    );
    let refused = launch_plan(&plan, "import", &|_| None).unwrap_err();
    assert_eq!(
        (refused.category.as_str(), refused.slot.as_str()),
        ("APP-BIND", "NOTES_SYNC")
    );

    plan.connect.bindings = vec![binding("editor", "NOTES_SYNC", false, Binding::Session, "")];
    let (bound, _, _) = launch_plan(&plan, "editor", &|b| {
        (b.provider == "sync").then(|| "http://127.0.0.1:4100".into())
    })
    .unwrap();
    let env = vec![("NOTES_SYNC".into(), "http://shell.example".into())];
    assert_eq!(
        launched(&env, &bound),
        vec![("NOTES_SYNC".into(), Some("http://127.0.0.1:4100".into()))]
    );

    let argument = |slot: &str, index: u64, address: &str| EndpointValue {
        argv_index: Some(index),
        delivery: Kind::Argument,
        ..binding("editor", slot, true, Binding::External, address)
    };
    plan.connect.bindings = vec![
        argument("peer", 2, "127.0.0.1:4200"),
        argument("sync", 1, "127.0.0.1:4100"),
    ];
    let (_, ordered, _) = launch_plan(&plan, "editor", &|_| None).unwrap();
    assert_eq!(ordered, ["127.0.0.1:4100", "127.0.0.1:4200"]);
}

/// The environment changes the launched command carries, sorted by name: `None` is a removal.
fn launched(
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    reserved: &hirsel_core_net::ReservedEnv,
) -> Vec<(std::ffi::OsString, Option<std::ffi::OsString>)> {
    let command = crate::request::Launch::command(&["/bin/true".into()], env, reserved);
    let mut out: Vec<_> = command
        .get_envs()
        .map(|(n, v)| (n.to_owned(), v.map(ToOwned::to_owned)))
        .collect();
    out.sort();
    out
}

struct Fixed {
    plan: Option<CheckedPlan>,
    stale: bool,
}

impl Planner for Fixed {
    fn plan(&mut self, _: &Path, _: &Path, _: &Selection) -> Result<Planned, Diagnostic> {
        Ok(Planned::Composition(Box::new(self.plan.take().unwrap())))
    }
    fn revalidate(&mut self, plan: &CheckedPlan) -> Result<(), Diagnostic> {
        if self.stale {
            Err(refusal("APP-STALE", "captured lock changed", &plan.key, ""))
        } else {
            Ok(())
        }
    }
    fn bundle(
        &mut self,
        _: &mut CheckedPlan,
        _: &Path,
        _: &str,
    ) -> Result<Vec<crate::app_bundle::Built>, Diagnostic> {
        unreachable!("the bundle writer's own tests cover build selection and staleness")
    }
}

fn request(name: &str, members: &[&str]) -> Request<Opt> {
    let mut args = vec![name.to_string()];
    for m in members {
        args.extend(["--member".to_string(), m.to_string()]);
    }
    let hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Compiler(request)) =
        hirsel_cli_args::parse(args).unwrap()
    else {
        panic!("expected a compiler request");
    };
    request
}

#[test]
fn explicit_artifact_builds_the_package_and_refuses_app_selections() {
    for (explicit, members) in [(false, &[][..]), (true, &[][..]), (false, &["editor"][..])] {
        for kind in ["module", "recipe", "staticlib", "wasm"] {
            let mut plan = notes(Command::Build, &["editor"]);
            plan.explicit = explicit;
            let mut planner = Fixed {
                plan: Some(plan),
                stale: false,
            };
            let mut build = request("build", members);
            build.options.extend([
                Opt::Frozen,
                Opt::Emit(kind.into()),
                Opt::Output("artifact".into()),
            ]);
            let options = build.options.clone();
            let result = route(build, &mut planner, &mut |_| unreachable!());
            if explicit || !members.is_empty() {
                let Err(error) = result else {
                    panic!("App selection accepted --emit {kind}")
                };
                assert!(error.to_string().contains("APP-SELECT"), "{error}");
            } else {
                let Ok(Err(package)) = result else {
                    panic!("lost --emit {kind}")
                };
                assert_eq!(package.options, options);
            }
        }
    }
}

/// A lock or asset changed after the plan was reviewed must refuse before the ordinary
/// command launches anything, and a required binding refuses before invocation.
#[test]
fn run_refuses_before_effects() {
    let mut plan = notes(Command::Run, &["editor"]);
    plan.own.foreground = Some("editor".into());
    plan.ship.slots = vec![fact(Kind::Entry, "editor", "desktop", "", "main")];
    let mut invoked = 0;
    let mut ordinary =
        |_: Request<Opt>| -> Result<crate::request::Outcome, Box<dyn std::error::Error>> {
            invoked += 1;
            Ok(crate::request::Outcome::Exit(0))
        };
    let mut stale = Fixed {
        plan: Some(plan),
        stale: true,
    };
    let Err(refused) = route(request("run", &["editor"]), &mut stale, &mut ordinary) else {
        panic!("a stale plan ran")
    };
    assert!(refused.to_string().contains("APP-STALE"), "{refused}");

    let mut plan = notes(Command::Run, &["import"]);
    plan.own.foreground = Some("import".into());
    plan.ship.slots = vec![fact(Kind::Entry, "import", "tools/importer", "", "main")];
    plan.connect.bindings = vec![binding("import", "NOTES_SYNC", true, Binding::Absent, "")];
    let mut current = Fixed {
        plan: Some(plan),
        stale: false,
    };
    let Err(refused) = route(request("run", &["import"]), &mut current, &mut ordinary) else {
        panic!("an unbound input ran")
    };
    assert!(
        refused.to_string().contains("missing required binding"),
        "{refused}"
    );
    assert_eq!(invoked, 0);
}

/// Inspection tells a missing required recipe apart from a supplied one not yet verified.
#[test]
fn inspect_distinguishes_missing_and_unverified_recipes() {
    let mut plan = notes(Command::Inspect, &["sync"]);
    plan.release.recipes = BTreeMap::from([
        ("sync".into(), None),
        ("worker".into(), Some("ab".repeat(32))),
    ]);
    plan.unresolved = vec!["recipe sync".into(), "unverified recipe worker".into()];
    let text = summary(&plan);
    assert!(text.contains("recipe sync missing\n"), "{text}");
    assert!(
        text.contains("recipe worker supplied, unverified\n"),
        "{text}"
    );
}

#[test]
fn run_delivers_only_the_foregrounds_inputs_to_the_selected_program() {
    let mut plan = notes(Command::Run, &["editor", "sync"]);
    plan.own.foreground = Some("editor".into());
    plan.ship.slots = vec![
        fact(Kind::Entry, "sync", "other", "", ""),
        fact(Kind::Host, "editor", "service", "", ""),
        fact(Kind::LocalProgram, "editor", "desktop", "", ""),
    ];
    let argument = |index, address| EndpointValue {
        argv_index: Some(index),
        delivery: Kind::Argument,
        ..binding("editor", "endpoint", true, Binding::External, address)
    };
    plan.connect.bindings = vec![
        binding("sync", "OTHER", true, Binding::Absent, ""),
        argument(2, "second"),
        EndpointValue {
            delivery: Kind::PrivateEnv,
            ..binding("editor", "CLEAR_ME", false, Binding::Absent, "")
        },
        argument(1, "first"),
        EndpointValue {
            delivery: Kind::ProgramInput,
            ..binding("editor", "ENDPOINT", true, Binding::Session, "bound")
        },
    ];
    let mut run = request("run", &["editor"]);
    run.arguments.push("caller".into());
    let mut planner = Fixed {
        plan: Some(plan),
        stale: false,
    };
    let result = route(run, &mut planner, &mut |request| {
        assert_eq!(request.positional.as_deref(), Some("desktop"));
        let mut argv = vec![
            "/bin/sh".into(),
            "-c".into(),
            r#"printf '%s\n' "${CLEAR_ME-unset}" "$ENDPOINT" "$@""#.into(),
            "editor".into(),
        ];
        argv.extend(request.arguments.into_iter().map(std::ffi::OsString::from));
        Ok(Outcome::Launch(crate::request::Launch {
            argv,
            env: vec![
                ("CLEAR_ME".into(), "shell".into()),
                ("ENDPOINT".into(), "shell".into()),
            ],
            reserved: hirsel_core_net::ReservedEnv::EMPTY,
            image: "/bin/sh".into(),
            image_file: None,
            mode: Default::default(),
            keep: None,
            json_helper: None,
        }))
    })
    .unwrap();
    let Ok(Outcome::Launch(launch)) = result else {
        panic!("no App launch")
    };
    let output = crate::request::Launch::command(&launch.argv, &launch.env, &launch.reserved)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"unset\nbound\ncaller\nfirst\nsecond\n");
}

#[test]
fn app_root_cannot_widen_host_or_release_memory() {
    let root =
        |requested, explicit, release| app_root("service", requested, explicit, 8192, release);
    assert_eq!(root(Some(4096), None, Some(8192)).unwrap(), Some(4096));
    assert_eq!(root(Some(4096), Some(4096), None).unwrap(), None);
    for (request, explicit, release, setting) in [
        (8193, None, None, "build.root_limit"),
        (4097, Some(4096), None, "build.root_limit"),
        (4096, None, Some(4095), "app.limits"),
    ] {
        let why = root(Some(request), explicit, release)
            .unwrap_err()
            .to_string();
        assert!(
            why.contains(setting) && why.contains(&format!("{request} bytes")),
            "{why}"
        );
    }
}

#[test]
fn app_run_binds_the_checked_root_before_compilation() {
    let dir = tempfile::tempdir().unwrap();
    let mut calls = Vec::new();
    for root in [1 << 20, 128 << 20] {
        let mut plan = notes(Command::Run, &["editor"]);
        plan.workspace = dir.path().to_owned();
        plan.own.foreground = Some("editor".into());
        plan.ship.slots = vec![fact(Kind::Entry, "editor", ".", "", "main")];
        plan.root_limits.insert("editor".into(), root);
        let mut checked = Fixed {
            plan: Some(plan),
            stale: false,
        };
        let answer = route(request("run", &["editor"]), &mut checked, &mut |request| {
            calls.push(request.options);
            Ok(Outcome::Exit(1))
        });
        if root == 1 << 20 {
            assert!(matches!(answer, Ok(Ok(Outcome::Exit(1)))));
        } else {
            assert!(
                answer
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("build.root_limit")
            );
        }
    }
    assert_eq!(
        calls,
        [vec![Opt::Setting("build.root_limit=1048576".into())]]
    );
}
