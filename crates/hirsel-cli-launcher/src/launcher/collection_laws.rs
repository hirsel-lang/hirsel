#[test]
fn collect_reservation_handoff() {
    let mut rig = rig(&[]);
    let objects = rig.launcher.objects.images.objects.clone();
    let name = |n: u8| [n; 32];
    let exists = |n: u8| objects.join(hex::encode(&name(n))).exists();
    for n in [1, 2, 3] {
        fs::write(objects.join(hex::encode(&name(n))), b"object").unwrap();
    }
    rig.launcher.reserve(attempt(5), BTreeSet::from([name(2)]));
    let roots = Request::Collect(vec![name(1).to_vec()]);
    let mut settings = crate::launch_settings::Assignments::default();
    settings.insert("host.gc.interval=1").unwrap();
    let faster = crate::launch_settings::HostPolicy::resolve(&mut settings, None).unwrap();
    assert_eq!(faster.interval, 1);
    assert!(faster.interval < crate::launch_settings::HostPolicy::default().interval);
    for seconds in [faster.interval, 2 * faster.interval] {
        assert_eq!(rig.ask(Request::CollectBegin), [Event::Fenced]);
        let removed = u64::from(seconds == faster.interval);
        assert_eq!(rig.ask(roots.clone()), [Event::Collected(removed)]);
        assert!(exists(1) && exists(2) && !exists(3));
    }
    assert_eq!(rig.ask(Request::CollectBegin), [Event::Fenced]);
    assert!(rig.ask(Request::Release(attempt(5))).is_empty());
    assert_eq!(rig.ask(roots.clone()), [Event::Collected(0)]);
    assert!(exists(1) && exists(2) && !exists(3));

    rig.ask(Request::CollectBegin);
    assert_eq!(rig.ask(roots), [Event::Collected(1)]);
    assert!(exists(1) && !exists(2));

    rig.ask(Request::CollectBegin);
    assert!(matches!(
        &rig.ask(Request::Hello)[..],
        [Event::Inventory(..)]
    ));
    assert_eq!(rig.ask(Request::Collect(vec![])), [Event::Collected(0)]);
    assert!(exists(1));

    fs::write(objects.join(hex::encode(&name(4))), b"object").unwrap();
    rig.launcher.reserve(attempt(6), BTreeSet::from([name(4)]));
    rig.ask(Request::CollectBegin);
    assert!(rig.ask(Request::Release(attempt(6))).is_empty());
    assert_eq!(rig.ask(Request::CollectAbort), [Event::Collected(0)]);
    assert!(exists(1) && exists(4));
    rig.ask(Request::CollectBegin);
    assert_eq!(
        rig.ask(Request::Collect(vec![name(1).to_vec()])),
        [Event::Collected(1)]
    );
    assert!(exists(1) && !exists(4));
}
