#[test]
fn test_dependencies_are_scoped_to_test_files_and_the_test_lock() {
    let law = PackageLaw::new();
    law.write(
        "work/hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["app", "support"])"#,
    );
    law.library(
        "work/support",
        "fixture.test/support",
        "1.0.0",
        "pub type Sample = TestMarker(u64) | Empty\npub fn answer() -> u64 { 42u64 }\n",
        "",
    );
    law.app(
        "work/app",
        r#"dependencies: [], tests: Some(Tests(
            sources: [("answer.hirsel", "main")], root_limit: None, grants: [], runs: [],
        )),"#,
    );
    law.write(
        "work/app/answer.hirsel",
        "@test\nfn answer() -> Result[(), ()] {\n\
            let sample: probe.Sample = TestMarker(probe.answer())\n\
            match sample { TestMarker(n) => { assert(n == 42u64); Ok(()) }, _ => Error(()) }\n\
        }\n",
    );
    law.write(
        "work/app/main.hirsel",
        "type Config { answer: u64 }\n\
         fn own() -> u64 { 42u64 }\n\
         pub fn main() -> Result[(), Exit] {\n\
             let probe = Config(answer: main.own())\n\
             assert(option.is_some(Some(probe.answer)))\n\
             Ok(())\n\
         }\n",
    );
    let production = law.path("work/hirsel.lock");
    let test_lock = law.path("work/hirsel.test.lock");
    let (status, out, err) = law.run(&["lock", "work"]);
    assert_eq!(status, Some(0), "{out}\n{err}");
    let saved = std::fs::read(&production).unwrap();

    for alias in ["probe", "main", "option"] {
        PackageLaw::pass(invoke(
            &law,
            "work/app",
            &["../support", "--test", "--as", alias],
        ));
        assert_eq!(fs::read(&production).unwrap(), saved);
    }
    let rows = hirsel_pkg::package_lock::parse_rows(&fs::read(&test_lock).unwrap()).unwrap();
    let app = rows
        .iter()
        .find(|(id, _)| id.to_string() == "local/app@1")
        .unwrap();
    assert_eq!(
        app.1
            .edges
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["fixture.test/support@1"]
    );
    PackageLaw::pass(law.run(&["check", "work/app", "--locked"]));
    fs::remove_file(&test_lock).unwrap();
    let (status, _, err) = law.run(&["check", "work/app", "--locked"]);
    assert_ne!(status, Some(0));
    assert!(
        err.contains("hirsel.test.lock is missing under --locked"),
        "{err}"
    );
    assert!(!test_lock.exists());

    let (status, out, err) = law.run(&["test", "work/app", "--json"]);
    assert_eq!(status, Some(0), "{out}\n{err}");
    let result: serde_json::Value = serde_json::from_str(&out).unwrap();
    let [answer] = result["result"]["tests"].as_array().unwrap().as_slice() else {
        panic!("expected the single test to run: {out}")
    };
    assert_eq!(answer["definition"], "local/app@1/main/answer", "{out}");
    assert_eq!(answer["passed"], true, "{out}");
    assert_eq!(std::fs::read(&production).unwrap(), saved);
    assert!(test_lock.exists());
    let (status, out, err) = law.run(&["check", "work/app", "--locked"]);
    assert_eq!(status, Some(0), "{out}\n{err}");

    law.write(
        "work/app/main.hirsel",
        "pub fn main() -> Result[(), Exit] { let _ = TestMarker(42u64); Ok(()) }\n",
    );
    let (status, _, err) = law.run(&["check", "work/app", "--locked"]);
    assert_ne!(status, Some(0));
    assert!(err.contains("name `TestMarker` was not found"), "{err}");

    law.write(
        "work/app/main.hirsel",
        "pub fn main() -> Result[(), Exit] { assert(probe.answer() == 42u64); Ok(()) }\n",
    );
    for command in ["check", "build"] {
        let (status, out, err) = law.run(&[command, "work/app", "--locked"]);
        assert_ne!(status, Some(0), "{out}\n{err}");
        assert!(err.contains("dependency `probe` is test-only"), "{err}");
    }
}

#[test]
fn test_dependency_edits_refresh_only_the_test_lock() {
    let law = a7_fixture();
    PackageLaw::pass(law.run(&["lock", "app"]));
    let production = law.path("app/hirsel.lock");
    let tests = law.path("app/hirsel.test.lock");
    let saved = fs::read(&production).unwrap();
    let snapshot = || {
        [
            law.path("app/hirsel.hcfg"),
            production.clone(),
            tests.clone(),
        ]
        .map(|p| fs::read(p).ok())
    };
    for (command, operand, adding) in [("add", "json.hpkg", true), ("remove", "json", false)] {
        let run = |args: &[&str]| {
            let out = PackageLaw::pass(result(
                invocation_command(&law, "app", command, args)
                    .output()
                    .unwrap(),
            ));
            serde_json::from_str::<serde_json::Value>(&out).unwrap()
        };
        let before = snapshot();
        let planned = run(&[operand, "--test", "--plan", "--json"]);
        assert_eq!(snapshot(), before);
        let applied = run(&[operand, "--test", "--json"]);
        assert_eq!(applied["result"]["plan"], planned["result"]["plan"]);
        assert_eq!(
            applied["result"]["plan"]["bindings"][0]["table"],
            "tests.dependencies"
        );
        assert_eq!(
            applied["result"]["committed"],
            serde_json::json!(["hirsel.hcfg", "hirsel.test.lock"])
        );
        assert_eq!(fs::read(&production).unwrap(), saved);
        let rows = hirsel_pkg::package_lock::parse_rows(&fs::read(&tests).unwrap()).unwrap();
        let json = rows
            .iter()
            .find(|(id, _)| id.to_string() == "fixture.test/json@1");
        assert_eq!(
            json.and_then(|(_, row)| row.root()).map(|r| r.to_string()),
            adding.then(|| PACKAGE_X.to_owned())
        );
        PackageLaw::pass(law.run(&["check", "app", "--frozen"]));
        PackageLaw::pass(law.with_store(&["fetch", "app", "--frozen"], "empty"));
        assert_eq!(fs::read(&production).unwrap(), saved);
    }
}

#[test]
fn test_dependency_refuses_production_alias_and_identity() {
    let law = a7_fixture();
    PackageLaw::pass(invoke(&law, "app", &["json.hpkg"]));
    let snapshot = || {
        ["hirsel.hcfg", "hirsel.lock", "hirsel.test.lock"]
            .map(|p| fs::read(law.path(&format!("app/{p}"))).ok())
    };
    let saved = snapshot();
    for (source, alias) in [
        ("json.hpkg", "json"),
        ("json.hpkg", "other"),
        ("wrap.hpkg", "json"),
    ] {
        let (status, out, err) = invoke(&law, "app", &[source, "--test", "--as", alias]);
        assert_eq!(status, Some(2), "{out}\n{err}");
        assert!(
            err.contains("dependencies.json already binds fixture.test/json@1 in production"),
            "{err}"
        );
        assert_eq!(snapshot(), saved);
    }
    PackageLaw::refuse(
        remove(&law, &["json", "--test"]),
        "no test dependency alias \"json\" in hirsel.hcfg",
    );
    PackageLaw::refuse(
        invoke(&law, "app", &["json.hpkg", "--test", "--workspace"]),
        "--test and --workspace cannot be combined",
    );
    assert_eq!(snapshot(), saved);
}

#[test]
fn test_dependency_batch_rechecks_the_test_lock_before_publication() {
    let law = a7_fixture();
    PackageLaw::pass(law.run(&["lock", "app"]));
    let before = ["app/hirsel.hcfg", "app/hirsel.lock"].map(|p| fs::read(law.path(p)).unwrap());
    let store = law.path("packages");
    let args = [
        "add",
        "json.hpkg",
        "wrap.hpkg",
        "--test",
        "--package-store",
        store.to_str().unwrap(),
    ];
    let tests = law.path("app/hirsel.test.lock");
    let error = run_at(
        hirsel_compiler_id::IDENTITY,
        invocation(&args),
        &law.path("app"),
        |step| {
            if step == Checkpoint::ArchiveCaptured {
                fs::write(&tests, "concurrent edit").unwrap();
            }
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("hirsel.test.lock changed while hirsel add ran"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&tests).unwrap(), "concurrent edit");
    assert_eq!(
        ["app/hirsel.hcfg", "app/hirsel.lock"].map(|p| fs::read(law.path(p)).unwrap()),
        before
    );
    fs::remove_file(&tests).unwrap();
    PackageLaw::pass(invoke(&law, "app", &["json.hpkg", "wrap.hpkg", "--test"]));
    PackageLaw::pass(remove(&law, &["wrap", "--test"]));
    PackageLaw::pass(law.run(&["check", "app", "--frozen"]));
    let rows = hirsel_pkg::package_lock::parse_rows(&fs::read(tests).unwrap()).unwrap();
    assert_eq!(
        rows.keys().map(ToString::to_string).collect::<Vec<_>>(),
        ["fixture.test/json@1", "local/app@1"]
    );
    assert_eq!(fs::read(law.path("app/hirsel.lock")).unwrap(), before[1]);
}

#[test]
fn staging_a_toolchain_package_checks_only_production_sources_and_bindings() {
    let law = PackageLaw::new();
    let toolchain = |dir: &str, name: &str, fields: &str| {
        law.write(
            &format!("stage/{dir}/hirsel.hcfg"),
            format!(
                "pkg_v1.Package(name: {name:?}, version: \"1.0.0\", charge: ChargeV1, {fields})\n"
            ),
        );
    };
    toolchain(
        "claim_rule",
        "claim_rule",
        r#"sources: [("claim_rule.hirsel", "claim_rule")], dependencies: [],"#,
    );
    law.write(
        "stage/claim_rule/claim_rule.hirsel",
        "pub fn rule() -> u64 { 1u64 }\n",
    );
    law.library(
        "stage/helper",
        "fixture.test/helper",
        "1.0.0",
        "pub fn probe() -> u64 { 7u64 }\n",
        "",
    );
    toolchain(
        "fleet_kernel",
        "fleet_kernel",
        r#"sources: [("kernel.hirsel", "kernel")],
        dependencies: [
            ("claim_rule", Path(package: "claim_rule", major: 1, path: "../claim_rule", authority: [])),
            ("std", Toolchain(package: "std", major: 1, authority: [])),
        ],
        tests: Some(Tests(
            sources: [("kernel_law.hirsel", "kernel")], root_limit: None, grants: [], runs: [],
        )),"#,
    );
    law.write(
        "stage/fleet_kernel/kernel.hirsel",
        "pub fn rule() -> u64 { claim_rule.rule() }\n",
    );
    law.write(
        "stage/fleet_kernel/kernel_law.hirsel",
        "@test\nfn probe() -> Result[(), ()] { assert(helper.probe() == 7u64); Ok(()) }\n",
    );
    law.write(
        "stage/hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["claim_rule", "fleet_kernel", "helper"])"#,
    );
    PackageLaw::pass(invoke(
        &law,
        "stage/fleet_kernel",
        &[
            "../helper",
            "--test",
            "--libraries",
            law.libraries.to_str().unwrap(),
        ],
    ));
    fs::remove_file(law.path("stage/hirsel.hcfg")).unwrap();
    // The same libraries root tools/toolchain-dist/toolchain_programs.py stages.
    let libraries = law.path("libraries");
    std::fs::create_dir_all(libraries.join("programs")).unwrap();
    for name in ["core", "std"] {
        std::os::unix::fs::symlink(law.libraries.join(name), libraries.join(name)).unwrap();
    }
    for name in ["claim_rule", "fleet_kernel"] {
        let staged = law.path(&format!("stage/{name}"));
        std::os::unix::fs::symlink(staged, libraries.join("programs").join(name)).unwrap();
    }
    let package = law.path("stage/fleet_kernel");
    let stage = || {
        law.tool(&[
            "--stage-toolchain-package",
            package.to_str().unwrap(),
            libraries.to_str().unwrap(),
        ])
    };
    let manifest = package.join("hirsel.hcfg");
    let original = std::fs::read(&manifest).unwrap();
    law.write("stage/fleet_kernel/hirsel.hcfg", PackageLaw::pass(stage()));

    PackageLaw::pass(law.run(&[
        "pack",
        "stage/fleet_kernel",
        "--libraries",
        libraries.to_str().unwrap(),
        "--output",
        "kernel.hpkg",
    ]));
    let bytes = std::fs::read(law.path("kernel.hpkg")).unwrap();
    let archive =
        hirsel_pkg::package_content::PackageArchive::decode_as(bytes.into(), true).unwrap();
    let head = &archive.entries[&archive.head].content;
    assert_eq!(
        head.files.keys().map(String::as_str).collect::<Vec<_>>(),
        ["kernel.hirsel"]
    );
    assert_eq!(
        head.bindings.keys().map(String::as_str).collect::<Vec<_>>(),
        ["claim_rule", "std"]
    );
    assert!(
        archive
            .entries
            .values()
            .all(|entry| entry.content.id.name != "fixture.test/helper")
    );

    std::fs::write(&manifest, original).unwrap();
    law.write(
        "stage/fleet_kernel/kernel.hirsel",
        "pub fn rule() -> u64 { helper.probe() }\n",
    );
    let (status, out, err) = stage();
    assert_ne!(status, Some(0), "{out}\n{err}");
    assert!(err.contains("LANG-7"), "{err}");
}
