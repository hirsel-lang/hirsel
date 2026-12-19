use hirsel_core_driver::prelude::*;
#[test]
fn fixed_class_projects_the_verified_secret_slots() {
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_code_admission::limits::control_limits;
    use hirsel_core_driver::native::recipe_grants::EntryBinding;
    use hirsel_core_driver::test_fixtures::{native_options, source_request};
    use hirsel_core_driver::{Driver, native::Backend};
    use hirsel_core_ids::DefPath;
    use hirsel_core_ids::launch::GrantKind;
    use hirsel_meter::Meter;
    use std::sync::Arc;

    let mut rig = rig(&[SLEEP]);
    rig.bind();
    let work = rig.dir.path().to_owned();
    let state = work.join("state");
    let code = CodeStore::new(state.join("code"));
    let records = Arc::new(super::objects::Records::open(&work.join("objects")).unwrap());
    let limits = control_limits();
    let compiler = hirsel_compiler_id::IDENTITY;
    let admission = super::Admission::open(
        compiler,
        &state,
        records,
        limits,
        64 << 20,
        Default::default(),
    )
    .unwrap();
    rig.launcher.admit_with(admission).unwrap();

    let mut options = native_options(compiler, Backend::Cranelift, &work);
    for name in ["pin", "spare"] {
        options
            .secret_grants
            .push(hirsel_core_net::SecretGrant::new(name, "sealed:churn_pin", "mac").unwrap());
    }
    let source =
        "pub fn main(pin: Secret[Bytes], spare: Secret[Bytes]) -> Result[(), Exit] { Ok(()) }";
    let inputs = hirsel_driver_fixtures::native_source_inputs(source, &work);
    let core = work.join("core.hirsel");
    let mut declarations = fs::read_to_string(&core).unwrap();
    declarations.push_str(
        "pub opaque type List[T]\npub type Bytes = List[u8]\npub opaque resource type Secret[T]\n",
    );
    fs::write(core, declarations).unwrap();
    let mut driver = Driver::new(compiler);
    let checked = driver
        .check(source_request(inputs, &work), &mut Meter::new(false))
        .unwrap();
    assert!(checked.accepted(), "{:?}", checked.diagnostics);
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let reached = checked.reachable_recipe(&entry, &options).unwrap();
    let published = checked
        .publish_release(&entry, &reached, &options, &code, 1 << 16)
        .unwrap();
    let root = published.root();
    assert!(code.path(ObjectKind::Recipe, root).exists());
    drop(published);

    let id = attempt(51);
    rig.ask(Request::Admit(
        group(),
        id,
        Input::Publication(root.0.to_vec()),
        Approvals::default(),
        super::admit::fixture_deadline_ms(),
    ));
    let events = rig.until(|events| {
        events
            .iter()
            .any(|e| matches!(e, Event::Admitted(..) | Event::AdmissionFailed(..)))
    });
    let summary = events
        .iter()
        .find_map(|e| match e {
            Event::Admitted(owner, digest, summary, _) if *owner == id && digest == &root.0 => {
                Some(summary)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("template publication was not admitted: {events:?}"));
    let expected = ["pin", "spare"]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| EntryBinding {
            kind: GrantKind::Secret,
            slot: slot as u32,
            param: name.into(),
            values: vec!["sealed:churn_pin".into(), "mac".into()],
            policy: None,
            hub: None,
        })
        .collect::<Vec<_>>();
    assert_eq!(summary.bindings, expected);
    assert_eq!(summary.dedicated.as_deref(), Some("Program"));
    assert_eq!(summary.grants.added.len(), 1);
}

#[test]
fn dev_child_startup_refusal_survives_restart_without_guest_stderr() {
    use super::dev::{CatalogLink, ClassChild, StartupCause};

    let mut rig = rig(&[r#"echo 'private guest stderr' >&2
cat refusal >&4
exit 1"#]);
    let work = rig.work();
    rig.bind();
    rig.launcher.dev = Some(CatalogLink::default());
    let root = "OpeningShare: executable root grant: 80 bytes requested, 64 available; raise build.root_limit to at least 144 bytes";
    for (generation, reason) in [(1, root), (2, "private refusal detail")] {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &HostReply::Refused(reason.into())).unwrap();
        fs::write(work.join("refusal"), bytes).unwrap();
        let child = serving(generation);
        // Dispatch the script in the fixture's local group, then supervise its
        // lifecycle as a non-member in dev. No service or seat is needed.
        rig.launcher.supervisor.dev_members = None;
        rig.launcher
            .handle(launch(0, Mode::Serving(generation, serve(0, None))));
        rig.launcher.supervisor.dev_members = Some(Default::default());
        let events = rig.until(|events| ended(events, &child));
        assert!(events.contains(&Event::Placed(
            child.clone(),
            HostReply::Refused(reason.into())
        )));
        assert!(rig.launcher.supervisor.logged_stderr.is_empty());
        let dev = rig.launcher.dev.as_mut().unwrap();
        let changes = dev.take_children();
        assert!(matches!(&changes[..], [
            ClassChild::Started { child: started, .. },
            ClassChild::Ended { child: ended, status: Status::Code(1), startup_cause: Some(cause), .. }
        ] if started == &child && ended == &child && *cause == StartupCause::refused(reason)));
        assert!(!format!("{changes:?}").contains("private"));
        assert_eq!(
            dev.first_failure.get(),
            Some(&ClassChild::Ended {
                child: serving(1),
                status: Status::Code(1),
                startup_cause: Some(StartupCause::refused(root)),
                end_reason: Some("OpeningShare"),
            })
        );
    }
}

#[test]
fn dev_child_end_reason_is_recorded_without_forwarding_place_ended() {
    use super::dev::{CatalogLink, ClassChild};

    let mut rig = rig(&[r#"trap 'cat reply >&4; exit $(cat code)' TERM
echo ready > ready
while true; do sleep 1; done"#]);
    let work = rig.work();
    rig.bind();
    rig.launcher.dev = Some(CatalogLink::default());
    for (generation, reply, code, expected) in [
        (1, HostReply::Ended(4, 1), 1, "Start(Listen)"),
        (2, HostReply::Drained, 0, "Stopped"),
        (3, HostReply::Ended(1, 0), 0, "Unstarted"),
    ] {
        let _ = fs::remove_file(work.join("ready"));
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &reply).unwrap();
        fs::write(work.join("reply"), bytes).unwrap();
        fs::write(work.join("code"), code.to_string()).unwrap();
        let child = serving(generation);
        rig.launcher.supervisor.dev_members = None;
        rig.launcher
            .handle(launch(0, Mode::Serving(generation, serve(0, None))));
        rig.launcher.supervisor.dev_members = Some(Default::default());
        rig.until(|_| work.join("ready").exists());
        rig.launcher.handle(Request::Stop(child.clone()));
        let events = rig.until(|events| ended(events, &child));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::Placed(_, HostReply::Ended(..)))),
            "{events:?}"
        );
        let changes = rig.launcher.dev.as_mut().unwrap().take_children();
        assert!(
            matches!(
                &changes[..],
                [
                    ClassChild::Started { .. },
                    ClassChild::Ended {
                        child: ended,
                        status,
                        end_reason: Some(reason),
                        ..
                    }
                ] if ended == &child && *status == Status::Code(code) && *reason == expected
            ),
            "{changes:?}"
        );
    }
}
