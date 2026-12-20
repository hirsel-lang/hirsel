use super::*;
use crate::launcher::session::{ClassBound, Recording, ServingRoom};
use crate::launcher::supervision::ChildSupervisor;
use hirsel_host_tools::launch::{CallSource, CalledSlot, PlacesService};

fn runs_class(param: u32, owner: &str) -> ClassBound {
    ClassBound {
        param,
        tag: vec![1; 5],
        bound: 2,
        fence: vec![7; 32],
        key_bytes: 128,
        seed_bytes: 4096,
        front_origin: String::new(),
        name: "runs".into(),
        incarnation: 1,
        room: crate::operator::ClassRoom::Process,
        tenant: String::new(),
        hub: (owner.into(), 1),
    }
}

#[test]
fn child_call_requires_its_own_installed_manager_at_launch() {
    let asm = [0u8; 32];
    let mut image = TestImages {
        paths: vec![PathBuf::from("unused")],
    }
    .resolve(asm)
    .unwrap();
    image.services.places = Some(PlacesService {
        params: vec![(2, "other".into()), (5, "runs".into())],
        called: vec![CalledSlot {
            position: 6,
            name: "stop".into(),
            source: CallSource::OwningHub {
                manager: "runs".into(),
            },
        }],
        seed: false,
    });
    let accepted = |manager, room, recording| {
        let mut assignment = serve(1, None);
        assignment.room = room;
        assignment.classes.push(runs_class(manager, "owner"));
        let Request::Start(mut launch) = start_req(grp("owner"), 0, Mode::Serving(1, assignment))
        else {
            unreachable!("start fixture always produces Start")
        };
        launch.recording = recording;
        ChildSupervisor::check_launched_recipe(&launch, asm, &image).is_ok()
    };
    let root = ServingRoom::OwnerPool("owner".into());
    assert!(accepted(5, root.clone(), None));
    assert!(!accepted(2, root.clone(), None));
    assert!(!accepted(
        5,
        ServingRoom::Required(crate::launcher::session::ResolvedRoom::Process),
        None
    ));
    assert!(!accepted(
        5,
        root,
        Some(Recording {
            id: vec![1; 16],
            capture: None
        })
    ));
}

#[test]
fn required_process_only_passes_caller_birth_to_class_children() {
    use crate::launcher::{
        laws,
        session::{HostCommand, PoolId, ResolvedRoom, Status},
        supervision::DevDirs,
    };
    use hirsel_core_net::{LaunchBinding, LaunchParameter, LaunchPlan};

    for (binding, expected) in [
        (
            LaunchBinding::ChildCall(Some(("runs".into(), "stop".into()))),
            None,
        ),
        (LaunchBinding::DelegatedPlaces("stop".into()), Some("g")),
        (LaunchBinding::Hub(Some("stop".into())), Some("g")),
        (LaunchBinding::Hub(None), None),
    ] {
        let mut rig = laws::rig(&[r#"printf '%s\n' "$@" > arguments
exec dd bs=1 count=8 <&4 >/dev/null 2>&1"#]);
        let work = rig.dir.path();
        let launcher = &mut rig.launcher;
        launcher
            .supervisor
            .supervise_dev_pack_host("/bin/false".into(), work.into());
        launcher.supervisor.add_dev_member(
            "g",
            DevDirs {
                workdir: work.into(),
                store: work.into(),
                assets: None,
            },
        );
        launcher.supervisor.dev_trace = Some(
            crate::dev_telemetry::Session::start(work, "test".into(), "g".into(), false).unwrap(),
        );
        let plan = LaunchPlan {
            parameters: vec![
                LaunchParameter {
                    index: 0,
                    name: "runs".into(),
                    binding: LaunchBinding::Places,
                },
                LaunchParameter {
                    index: u64::from(matches!(binding, LaunchBinding::DelegatedPlaces(_))),
                    name: "stop".into(),
                    binding: binding.clone(),
                },
            ],
            net_rules: vec![],
            unix_roots: Default::default(),
            env_patterns: None,
            root_limit: 1 << 20,
            place_allowance: Some(1 << 16),
            accepts_place_links: false,
            target: "x86_64-unknown-linux-gnu".into(),
        };
        let places = crate::launch_config::services(&plan)
            .unwrap()
            .places
            .unwrap();
        if matches!(binding, LaunchBinding::ChildCall(_)) {
            assert!(matches!(places.called.as_slice(),
                [CalledSlot { source: CallSource::OwningHub { manager }, .. }] if manager == "runs"));
        }
        launcher.objects.images.dev_places = Some(places);
        rig.bind();
        let mut assignment = serve(0, None);
        assignment.room = ServingRoom::Required(ResolvedRoom::Process);
        assignment.classes.push(runs_class(0, "g"));
        let child = serving_child(grp("g"), 1);
        let request = start_req(grp("g"), 0, Mode::Serving(1, assignment.clone()));
        assert_eq!(
            rig.ask(request),
            [Event::Launched(child.clone(), Phase::Started)]
        );
        rig.launcher
            .handle(Request::Command(child, HostCommand::Drain));
        let events = rig.until(|events| {
            events
                .iter()
                .any(|e| matches!(e, Event::Ended(..) | Event::Refused(..)))
        });
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Ended(_, end) if end.status == Status::Code(0))),
            "{events:?}"
        );
        let args =
            fs::read_to_string(rig.launcher.groups.path("g").unwrap().join("arguments")).unwrap();
        assert!(args.lines().any(|arg| arg == "--hirsel-generation=1"));
        assert!(args.lines().any(|arg| arg.starts_with("--hirsel-class=0:")));
        let callers: Vec<_> = args
            .lines()
            .filter_map(|arg| arg.strip_prefix("--hirsel-caller="))
            .collect();
        assert_eq!(callers, expected.as_slice(), "{binding:?}");

        assignment.room = ServingRoom::Required(ResolvedRoom::Pool(PoolId::Static("apps".into())));
        let Request::Start(packed) = start_req(grp("g"), 0, Mode::Serving(1, assignment)) else {
            unreachable!()
        };
        assert_eq!(
            packed.packed_caller_birth(&plan).as_deref(),
            expected,
            "{binding:?}"
        );
    }
}
