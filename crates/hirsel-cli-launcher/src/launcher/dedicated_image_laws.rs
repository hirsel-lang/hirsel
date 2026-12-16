use super::*;
use hirsel_core_ids::ContentHash;

// Exercise the same source admission, law gate, Describe and retained image
// as an open class with room: Process. Each case starts with empty stores.
fn publish(web: bool, refuse: bool) {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let exe = super::super::super::admit::test_installation::path().join("hirsel");
    let app = work.join("app");
    fs::create_dir(&app).unwrap();
    let mut manifest = include_str!("../testdata/hosted_open_place/hirsel.hcfg").to_owned();
    let mut source = include_str!("../testdata/hosted_open_place/main.hirsel").replace("_registry", "registry").replacen(
        "    Ok(())",
        "    runner.query(mut registry, code.describe(count), runner.slots(), 65536u64, runner.DEFAULT_STEPS)", 1,
    );
    source.push_str(
        r#"
fn count(_tx: store.Tx, _handles: (), take _arg: ()) -> Result[runner.Answer[u64], Capacity] {
    Ok(runner.Answer(value: 7u64, covers: runner.covers()))
}
"#,
    );
    if web {
        manifest = manifest.replace("Random, Tasks", "Random, Tasks, Stderr");
        source = source
            .replace("    args: Args,", "    errors: Stderr,\n    args: Args,")
            .replace("tasks, args)?", "tasks, errors, args)?")
            .replace(
                "http: None,",
                r#"http: Some(runner.fallback_http(dir, "public", None, errors)),"#,
            );
    }
    fs::write(app.join("hirsel.hcfg"), &manifest).unwrap();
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
    let packages = hirsel_pkg::package_lock::pinned_roots(&lock)
        .unwrap()
        .into_iter()
        .map(|(_, root, _)| root.0)
        .collect();
    let tree = Tree {
        package: ".".into(),
        files: vec![
            ("hirsel.hcfg".into(), manifest.into_bytes()),
            ("hirsel.lock".into(), lock),
            ("main.hirsel".into(), source.into_bytes()),
        ],
        ..Default::default()
    };
    let state = super::super::super::private_dir(work.join("host")).unwrap();
    let (_launcher, mut session) = bound_launcher(command(), &state);
    let limit = if refuse { 1 } else { 64 << 20 };
    let id = attempt(1);
    let start = Instant::now();
    let deadline = std::time::SystemTime::now() + Duration::from_secs(300);
    let admitted = ask(
        &mut session,
        Request::Admit(
            group(),
            id,
            Input::HubSource(tree.encode(), limit, vec![]),
            Approvals {
                packages,
                publish: Some(PublishLimits {
                    cpu_seconds: 120,
                    memory_bytes: 1 << 30,
                    wall_ms: 300_000,
                }),
                room: Some(crate::operator::ClassRoom::Process),
                ..Default::default()
            },
            deadline
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
                .try_into()
                .unwrap(),
        ),
    );
    let Event::PublishAdmitted(owner, root, summary, evidence) = admitted else {
        panic!("{admitted:?}")
    };
    assert_eq!(owner, id);
    assert_eq!(root, evidence.inputs.recipe);
    assert!(summary.dedicated.is_some());
    let assembled = ask(&mut session, Request::Assemble(id, None));
    assert!(start.elapsed() < Duration::from_secs(300));
    let objects = state.join("objects");
    if refuse {
        assert_eq!(
            assembled,
            Event::AdmissionFailed(id, Failure::ImageFull(limit))
        );
        for name in ["images", "assemblies"] {
            assert!(fs::read_dir(objects.join(name)).unwrap().next().is_none());
        }
        return;
    }
    let Event::PublishAssembled(owner, key, len, recipe_len, describe) = assembled else {
        panic!("{assembled:?}")
    };
    assert_eq!(owner, id);
    let records = super::super::super::objects::Records::read_only(&objects).unwrap();
    let record = records
        .assembly(ContentHash(key.try_into().unwrap()))
        .unwrap();
    assert!(!record.packed);
    assert_eq!(record.recipe.0.as_slice(), root);
    assert_eq!(record.recipe_len, recipe_len);
    let image = records.open_image(record.digest).unwrap();
    assert_eq!(image.metadata().unwrap().len(), len);
    assert!((1..=limit).contains(&len));
    let description = hirsel_sdk::Describe::read(&describe).unwrap();
    assert_eq!(description.digest, record.digest.0);
    assert_eq!(description.exported.len(), 1);
    assert!(matches!(
        description.exported[0].kind(),
        hirsel_sdk::EntryKind::Query
    ));
    eprintln!(
        "dedicated Place web={web} bytes={len} elapsed={:?}",
        start.elapsed()
    );
}

#[test]
fn cold_query_place_fits_64_mib_image() {
    publish(false, false);
}

#[test]
fn cold_web_place_fits_64_mib_image() {
    publish(true, false);
}

#[test]
fn cold_dedicated_image_over_limit_refuses_before_retention() {
    publish(false, true);
}

#[test]
fn publisher_compiler_jobs_fit_the_memory_allowance_and_operator_cap() {
    for (child, request, expected) in [
        (PublishChild::Build, None, "2"),
        (PublishChild::Gate, Some("32"), "2"),
        (PublishChild::Build, Some("1"), "1"),
    ] {
        let mut command = Command::new("sh");
        command
            .env_clear()
            .args(["-c", r#"printf %s "$HIRSEL_JOBS""#]);
        if let Some(jobs) = request {
            command.env("HIRSEL_JOBS", jobs);
        }
        let result = super::super::super::admit::bounded::run(
            &mut command,
            None,
            child,
            PublishLimits {
                cpu_seconds: 10,
                memory_bytes: 1 << 30,
                wall_ms: 10_000,
            },
            &Default::default(),
            Instant::now() + Duration::from_secs(10),
            Some(64),
            64,
            "compiler jobs",
        )
        .unwrap()
        .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, expected.as_bytes());
    }
}
