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
