use super::*;

#[test]
fn process_template_checks_the_complete_image_on_each_publication() {
    use crate::launcher::{
        admit::{fixture_deadline_ms, test_installation},
        private_dir,
    };
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let app = work.join("app");
    fs::create_dir(&app).unwrap();
    let exe = test_installation::path().join("hirsel");
    let command = || {
        let mut command = Command::new(&exe);
        command
            .current_dir(&app)
            .env("HIRSEL_JOBS", "2")
            .env("XDG_RUNTIME_DIR", work.join("run"))
            .env("HIRSEL_CACHE_DIR", work.join("cache"));
        command
    };
    fs::write(
        app.join("hirsel.hcfg"),
        include_str!("../testdata/hosted_open_place/hirsel.hcfg")
            .replace(r#"Dir("."), Clock, Random, Tasks"#, "Clock"),
    )
    .unwrap();
    fs::write(
        app.join("main.hirsel"),
        include_str!("../testdata/packed_describe.hirsel"),
    )
    .unwrap();
    let locked = command().args(["lock", ".", "--offline"]).output().unwrap();
    assert!(locked.status.success(), "{locked:?}");
    let lock = fs::read(app.join("hirsel.lock")).unwrap();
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
                fs::read(app.join("main.hirsel")).unwrap(),
            ),
        ],
        ..Tree::default()
    };
    let approvals = Approvals {
        room: Some(crate::operator::ClassRoom::Process),
        packages: hirsel_pkg::package_lock::pinned_roots(&lock)
            .unwrap()
            .into_iter()
            .map(|(_, root, _)| root.0)
            .collect(),
        ..Approvals::default()
    };
    let state = private_dir(work.join("state")).unwrap();
    let (_launcher, mut session) = bound_launcher(command(), &state);
    let mut assemble = |n, cap| {
        let id = attempt(n);
        let admitted = ask(
            &mut session,
            Request::Admit(
                group(),
                id,
                Input::HubSource(tree.encode(), cap, vec![]),
                approvals.clone(),
                fixture_deadline_ms(),
            ),
        );
        assert!(
            matches!(admitted, Event::PublishAdmitted(a, ..) if a == id),
            "{admitted:?}"
        );
        let answer = ask(&mut session, Request::Assemble(id, None));
        write_frame(&mut session, &Request::Release(id)).unwrap();
        answer
    };
    let ceiling = crate::launch_settings::HostPolicy::default().place_image_bytes;
    let first = assemble(1, ceiling);
    let Event::PublishAssembled(_, _, bytes, ..) = first else {
        panic!("{first:?}")
    };
    assert!(bytes > 1 && bytes <= ceiling);
    eprintln!("process template {bytes} bytes, default {ceiling} bytes");
    for (n, cap) in [(2, 64 << 20), (3, bytes - 1), (4, bytes)] {
        let answer = assemble(n, cap);
        if cap < bytes {
            assert!(
                matches!(answer, Event::AdmissionFailed(a, Failure::ImageFull(bound))
                if a == attempt(n) && bound == cap),
                "{answer:?}"
            );
        } else {
            assert!(
                matches!(answer, Event::PublishAssembled(a, _, size, ..)
                if a == attempt(n) && size == bytes),
                "{answer:?}"
            );
        }
    }
}
