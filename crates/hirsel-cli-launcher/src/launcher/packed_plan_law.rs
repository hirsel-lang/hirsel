#[test]
fn offline_plan_refuses_pinned_template_violating_pack7() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let install = isolated_install(work);
    let executable = install.join("hirsel");
    let state = super::super::private_dir(work.join("host")).unwrap();
    let command = |cwd: &Path| {
        let mut command = Command::new(&executable);
        command
            .current_dir(cwd)
            .env("XDG_RUNTIME_DIR", work.join("run"))
            .env("XDG_CACHE_HOME", work.join("cache"));
        command
    };
    let code = state.join("code");
    let template = |name: &str, compute: &str| {
        let app = work.join(name);
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("hirsel.hcfg"), format!(concat!(
            "pkg_v1.Package(\n",
            "    name: \"local/{}\",\n",
            "    version: \"1.0.0\",\n",
            "    min_hirsel: \"0.6.0\",\n",
            "    charge: ChargeV1,\n",
            "    sources: [(\"main.hirsel\", \"main\")],\n",
            "    dependencies: [\n",
            "        (\"runner\", Toolchain(package: \"runner\", major: 1, authority: [])),\n",
            "        (\"std\", Toolchain(package: \"std\", major: 1, authority: [])),\n",
            "        (\"store\", Toolchain(package: \"store\", major: 1, authority: [])),\n",
            "    ],\n",
            "    program: Some(Program(grants: Some([Clock, Random]))),\n",
            ")\n",
        ), name)).unwrap();
        fs::write(app.join("main.hirsel"), format!(concat!(
            "type Handles: shareable + send {{\n",
            "    table: store.Table[u64, u64],\n",
            "}}\n",
            "fn compute(take x: u64) -> Result[u64, Capacity] {{\n",
            "{}",
            "}}\n",
            "fn place(mut r: runner.Registry[(), Handles]) -> Result[(), runner.RegisterError] {{\n",
            "    runner.compute(mut r, code.describe(compute), 65536u64, 1000u64)\n",
            "}}\n",
            "fn schema(mut d: store.Declare) -> Result[Handles, store.Error] {{\n",
            "    let codec: std.codec.Codec[u64] = std.codec.of()\n",
            "    let declaration = store.declare_table_with(mut d, \"items\", std.codec.key_u64(), codec)?\n",
            "    Ok(Handles(table: store.finish(mut d, take declaration)?))\n",
            "}}\n",
            "fn serve(_a: Args, _c: Clock, _r: Random, _entry: places.ServingEntry) -> Result[(), Exit] {{\n",
            "    Ok(())\n",
            "}}\n",
            "pub fn main(a: Args, c: Clock, r: Random) -> Result[(), Exit] {{\n",
            "    let Some(_) = runner.launch_factory(c, code.describe(place), code.describe(schema), code.describe(runner.no_service), code.describe(serve))? else {{ return Ok(()) }}\n",
            "    Ok(())\n",
            "}}\n",
        ), compute)).unwrap();
        let built = command(&app)
            .args(["build", "--emit", "recipe", "--code-store"])
            .arg(&code)
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        String::from_utf8(built.stdout).unwrap().trim().to_owned()
    };
    let bad = template(
        "pack7_bad",
        "    let rights = runner.secret_rights()\n    Ok(x + list.len(rights))\n",
    );
    let clean = template("pack7_clean", "    Ok(x + 1u64)\n");
    let clean_other = template("pack7_clean_other", "    Ok(x + 2u64)\n");
    let release = work.join("release");
    for key in ["hub", "tmpl"] {
        fs::create_dir_all(release.join(key)).unwrap();
        fs::write(
            release.join(key).join("hirsel.hcfg"),
            format!(
                r#"pkg_v1.Package(name: "local/{key}", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([Clock, Random]))))"#
            ),
        )
        .unwrap();
        fs::write(
            release.join(key).join("main.hirsel"),
            "pub fn main() -> Result[(), ()] { Ok(()) }\n",
        )
        .unwrap();
    }
    fs::write(
        release.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["hub", "tmpl"])"#,
    )
    .unwrap();
    fs::write(
        release.join("app.hirsel"),
        r#"pub fn compose() -> app.App {
    let hub = app.place("hub", "hub")
    let tmpl = app.template("tmpl", "tmpl")
    app.new("release", [
        app.host(hub),
        app.class(hub, "apps", app.pinned(tmpl), app.ClassPolicy(children: 4u64, memory: 268435456u64, retire: app.Keep, room: app.Packed, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None)),
    ])
}
"#,
    )
    .unwrap();
    let plan = |recipe: &str| {
        command(work)
            .args([
                "deploy",
                "--plan",
                "--offline",
                "--json",
                "release",
                "--recipe",
            ])
            .arg(format!("hub={clean}"))
            .arg("--recipe")
            .arg(format!("tmpl={recipe}"))
            .args(["--set", "deploy.trusted.hub=true", "--code-store"])
            .arg(&code)
            .output()
            .unwrap()
    };
    let symbol = "hirsel_core_ingress_right";
    let row = hirsel_mod::row(symbol).unwrap();
    let refused = plan(&bad);
    let text = String::from_utf8_lossy(&refused.stdout);
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        text.contains(&format!(
            "Places `apps`: PACK-7: serving pool refuses import row {row} ({symbol}, class launch)"
        )),
        "{refused:?}"
    );
    assert!(!state.join("objects").exists());
    let mut launch = command(work);
    let diag = hirsel_core_ids::dev_diag::DevDiag::TraceRequestPhases
        .key()
        .unwrap();
    // Phase traces can exceed a pipe buffer. Keep the writer independent of
    // both the test thread's scheduling and the other process's diagnostics.
    let trace = work.join("assembly.trace");
    launch
        .env(diag, "1")
        .stderr(fs::File::create(&trace).unwrap());
    let (launcher, mut session) = bound_launcher(launch, &state);
    let planned = plan(&clean);
    assert!(planned.status.success(), "{planned:?}");
    let root = hirsel_core_driver::native::recipe_build::parse_root(&clean).unwrap();
    let offered = |session: &mut _, n, approvals| {
        ask(
            session,
            Request::Admit(
                group(),
                attempt(n),
                Input::Publication(root.0.to_vec()),
                approvals,
                super::super::admit::fixture_deadline_ms(),
            ),
        )
    };
    let refused = offered(
        &mut session,
        1,
        Approvals {
            recording: true,
            room: Some(crate::operator::ClassRoom::ScopedPool(2)),
            ..Default::default()
        },
    );
    assert!(
        matches!(refused, Event::AdmissionFailed(a, Failure::Denied(ref why)) if a == attempt(1) && why == "recording requires room: Process"),
        "{refused:?}"
    );
    write_frame(&mut session, &Request::Release(attempt(1))).unwrap();
    for dir in ["assemblies", "modules", "images"] {
        assert!(
            fs::read_dir(state.join("objects").join(dir))
                .unwrap()
                .next()
                .is_none()
        );
    }
    let publish = |session: &mut _, n| {
        let admitted = offered(session, n, Approvals::default());
        assert!(
            matches!(&admitted, Event::Admitted(a, got, ..) if *a == attempt(n) && got == &root.0),
            "{admitted:?}"
        );
        let assembled = ask(session, Request::Assemble(attempt(n), None));
        let Event::Assembled(a, key, digest, _, _, work) = assembled else {
            panic!("{assembled:?}")
        };
        assert_eq!(a, attempt(n));
        if n == 2 {
            assert!(
                work.app_partitions_lowered > 0,
                "packed assembly must report compilation work from pack_host: {work:?}"
            );
        }
        write_frame(&mut *session, &Request::Release(a)).unwrap();
        let records = super::super::objects::Records::read_only(&state.join("objects")).unwrap();
        let record = records
            .assembly(hirsel_core_ids::ContentHash(key.try_into().unwrap()))
            .unwrap();
        assert_eq!(record.digest.0.as_slice(), digest);
        assert!(record.packed);
        let module = fs::read(records.module_path(record.identity)).unwrap();
        assert_eq!(hirsel_mod::digest(&module), record.digest);
        assert_eq!(
            hirsel_mod::Module::parse(&module).unwrap().header.coreir,
            root
        );
        record.identity
    };
    let identity = publish(&mut session, 2);
    // Assembled precedes the final trace write. Read each byte once, keeping
    // a partial line across writes until both processes have reported.
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(fs::File::open(trace).unwrap());
    let until = Instant::now() + Duration::from_secs(10);
    let mut line = String::new();
    let mut report = String::new();
    while !report.contains(r#""packed compiler builds":"#)
        || !report.contains(r#""packed products built":"#)
    {
        assert!(Instant::now() < until, "missing build counters: {report}");
        if reader.read_line(&mut line).unwrap() == 0 {
            std::thread::sleep(Duration::from_millis(10));
        } else if line.ends_with('\n') {
            if line.contains("packed products built") || line.contains("packed compiler builds") {
                report.push_str(&line);
            }
            line.clear();
        }
    }
    assert_eq!(
        report.matches(r#""packed products built":1"#).count(),
        1,
        "{report}"
    );
    assert!(
        report.contains(r#""packed compiler builds":0"#)
            && report.contains(r#""packed compiler hits":1"#),
        "{report}"
    );
    let records = super::super::objects::Records::read_only(&state.join("objects")).unwrap();
    let digest = records.assembly(identity).unwrap().digest;
    drop((launcher, session));
    crate::packed_writer::laws::separate_receiver(&install, &code, root, digest);
    let other_root = hirsel_core_driver::native::recipe_build::parse_root(&clean_other).unwrap();
    crate::packed_writer::laws::session_reuses_compiled_units_and_cleans_up_on_drop(
        &install, &code, root, other_root,
    );
    let (_restarted, mut session) = bound_launcher(command(work), &state);
    assert_eq!(publish(&mut session, 3), identity);
    assert_eq!(
        fs::read_dir(state.join("objects/assemblies"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn offline_bound_is_positive_only_and_never_a_submission_verdict() {
    use hirsel_core_driver::code_admission::{limits::control_limits, read_stored_recipe};
    use hirsel_core_driver::code_store::CodeStore;
    use hirsel_meter::trace;
    let test = concat!(
        module_path!(),
        "::offline_bound_is_positive_only_and_never_a_submission_verdict"
    );
    if !super::super::admit::test_installation::in_installed_harness(
        test.split_once("::").unwrap().1,
    ) {
        return;
    }
    hirsel_core_eval::validate::install();
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let code = work.join("code");
    let store = CodeStore::new(&code);
    let limits = control_limits();
    let build = |name: &str, body: &str| {
        let app = work.join(name);
        fs::create_dir(&app).unwrap();
        fs::write(
            app.join("hirsel.hcfg"),
            include_str!("../testdata/hosted_open_place/hirsel.hcfg")
                .replace("Dir(\".\"), Clock, Random, Tasks", "Clock")
                .replace("hosted_open_place", name),
        )
        .unwrap();
        fs::write(
            app.join("main.hirsel"),
            include_str!("../testdata/packed_describe.hirsel").replace("Ok(value + 1u64)", body),
        )
        .unwrap();
        let built = Command::new(super::super::admit::test_installation::path().join("hirsel"))
            .current_dir(&app)
            .args(["build", "--release", "--emit", "recipe", "--code-store"])
            .arg(&code)
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        let root = hirsel_core_driver::native::recipe_build::parse_root(
            String::from_utf8_lossy(&built.stdout).trim(),
        )
        .unwrap();
        (
            root,
            read_stored_recipe(&store, root, &limits).unwrap().launch,
        )
    };
    let clean = build("clean", "Ok(value + 1u64)");
    let dead = build(
        "dead",
        "if (value ^ value) != 0u64 { return Ok(list.len(runner.secret_rights())) }\n    Ok(value)",
    );
    let live = build("live", "Ok(value + list.len(runner.secret_rights()))");
    let compiler = hirsel_compiler_id::IDENTITY;
    let mut offline = crate::toolchain::OfflinePreflight::new(compiler);
    trace::begin();
    let check = |audit: &mut crate::toolchain::OfflinePreflight, (root, launch): &(_, _)| {
        audit.pack7(&store, *root, launch, &limits)
    };
    assert_eq!(check(&mut offline, &clean), Ok(true));
    let checks = trace::work("admission body WF checks");
    assert!(checks > 0);
    assert_eq!(check(&mut offline, &clean), Ok(true));
    assert_eq!(trace::work("admission body WF checks"), checks);
    let fast = match hirsel_core_driver::host::HOST_TARGET.object_format() {
        hirsel_core_layout::ObjectFormat::Elf => 1,
        hirsel_core_layout::ObjectFormat::MachO => 0,
    };
    assert_eq!(trace::work("offline PACK-7 proofs"), fast);
    assert_eq!(trace::work("exact template preflights"), 1 - fast);
    if fast == 1 {
        assert_eq!(trace::work(trace::APP_OBJECTS_COMPILED), 0);
    }
    let mut submit = crate::toolchain::TemplatePreflight::new(compiler);
    assert_eq!(submit.pack7(&store, clean.0, &clean.1, &limits), Ok(true));
    assert_eq!(trace::work("exact template preflights"), 2 - fast);
    assert_eq!(check(&mut offline, &dead), Ok(true));
    assert_eq!(trace::work("exact template preflights"), 3 - fast);
    let row = hirsel_mod::row("hirsel_core_ingress_right").unwrap();
    let why = format!(
        "PACK-7: serving pool refuses import row {row} (hirsel_core_ingress_right, class launch)"
    );
    assert_eq!(check(&mut offline, &live), Err(why.clone()));
    assert_eq!(check(&mut offline, &live), Err(why));
    assert_eq!(trace::work("exact template preflights"), 4 - fast);
    let mut tiny = limits.clone();
    tiny.recipe_bytes = 1;
    assert_eq!(offline.pack7(&store, clean.0, &clean.1, &tiny), Ok(false));
    assert_eq!(trace::work("exact template preflights"), 5 - fast);
    assert_eq!(trace::work("offline PACK-7 proofs"), fast);
    trace::finish();
}
