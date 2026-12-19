struct WorkspaceHost {
    law: PackageLaw,
    compiler: std::path::PathBuf,
}

/// An installed compiler with the engine-free worker beside it.
fn workspace_host() -> WorkspaceHost {
    let law = PackageLaw::new();
    let compiler = installed_compiler(&law);
    let worker = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_ENGINE_FREE_WORKER").expect("the engine-free worker"))
        .canonicalize()
        .unwrap();
    std::fs::copy(&worker, compiler.with_file_name("hirsel-worker")).unwrap();
    WorkspaceHost { law, compiler }
}

#[test]
fn ordinary_place_workspace_from_hirsel() {
    use hirsel_pkg::package_content::{Binding, Content, Id, Source};
    let host = workspace_host();
    let law = &host.law;
    let id = |name: &str| Id {
        name: name.into(),
        major: 1,
    };
    let content = Content {
        id: id("fixture.test/auth"),
        version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 6, 0),
        bindings: BTreeMap::from([("jwtbind".into(), (id("jwtbind"), Binding::Toolchain))]),
        files: BTreeMap::from([("auth.hirsel".into(), Source {
            module: vec!["auth".into()],
            bytes: "pub fn share(g: jwtbind.PublicGrant) -> jwtbind.PublicGrant { jwtbind.share_public(g) }".into(),
        })]),
        assets: Default::default(),
        comptime: Default::default(),
        foreign: Default::default(),
        extension: Default::default(),
    };
    let (root, pin) = content.inventory().unwrap().encode().unwrap();
    let room = std::fs::read_to_string(
        law.libraries
            .join("programs/runner/fixtures/sized_room/main.hirsel"),
    )
    .unwrap();
    let literal = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|b| format!("\\x{b:02x}"))
            .collect::<String>()
    };
    let uses: Vec<_> = room
        .match_indices("room_entries")
        .skip(1)
        .map(|(start, _)| start.to_string())
        .collect();
    assert_eq!(uses.len(), 3);
    let caller = include_str!("place_workspace.hirsel")
        .replace("ROOM_CALL", &uses[0])
        .replace("MEDIA_CALL", &uses[1])
        .replace("KEY_USE", &uses[2])
        .replace("PIN_ROOT", &ContentHash(root.0).to_string())
        .replace("PIN_BYTES", &literal(&pin))
        .replace("ROOM_BYTES", &literal(room.as_bytes()));
    law.manifest("analysis", "local/analysis", "1.0.0",
        r#"sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([Compiler])))"#);
    law.write("analysis/main.hirsel", caller);
    let output = std::process::Command::new(&host.compiler)
        .current_dir(law.dir.path())
        .env("XDG_CACHE_HOME", law.path("cache"))
        .env("XDG_DATA_HOME", law.path("data"))
        .args(["run", "--backend", "cranelift", "analysis"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn component(input: &mut Vec<u8>, bytes: &[u8]) {
    input.extend((bytes.len() as u64).to_le_bytes());
    input.extend(bytes);
}

#[test]
fn workspace_shared_pins_and_tests_fit_the_worker_budget() {
    use hirsel_compiler::{GrantSettings, grant::Designation, workspace::Reader};
    use hirsel_pkg::package_content::{Id, toolchain_supply};

    // Supply published dependencies both explicitly and through an installed
    // parent. Renaming them before image lookup forces the parent to rebuild.
    let (_, pins) = toolchain_supply(vec![Id {
        name: "store".into(),
        major: 1,
    }])
    .unwrap();
    assert!(pins.len() >= 2);
    let mut dependencies =
        vec![r#"("runner", Toolchain(package: "runner", major: 1, authority: []))"#.to_owned()];
    for (index, (root, pin)) in pins.iter().enumerate() {
        let id = &pin.content.id;
        dependencies.push(format!(
            r#"("dep{index}", Published(package: "{}", major: {}, root: "{root}", locator: Store, authority: []))"#,
            id.name, id.major
        ));
    }
    let manifest = format!(
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
        sources: [("main.hirsel", "main")], dependencies: [{}],
        tests: Some(Tests(sources: [("test.hirsel", "main")], root_limit: None, grants: [], runs: [])))"#,
        dependencies.join(", ")
    );
    let mut open = b"HIRSELWS\x00\x01".to_vec();
    component(&mut open, b"host");
    open.extend((1 + pins.len() as u64).to_le_bytes());
    component(&mut open, b"app");
    open.extend(3u64.to_le_bytes());
    for (path, text) in [
        ("hirsel.hcfg", manifest.as_str()),
        ("main.hirsel", "pub fn value() -> u64 { 7u64 }"),
        ("test.hirsel", "fn verify_value() -> u64 { value() }"),
    ] {
        component(&mut open, path.as_bytes());
        component(&mut open, text.as_bytes());
    }
    for (root, pin) in &pins {
        component(&mut open, format!("@{}", ContentHash(root.0)).as_bytes());
        open.extend(1u64.to_le_bytes());
        component(&mut open, b"content");
        component(&mut open, &pin.encoded);
    }

    let host = workspace_host();
    let mut settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    assert_eq!(settings.check.memory_bytes, 512 << 20);
    assert_eq!(settings.check.wall_ms, 20_000);
    assert_eq!(settings.check.cpu_seconds, 20);
    let grant = Designation::new(host.compiler.clone(), settings.clone());
    let (tag, result) = grant.check(&open);
    assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&result));
    let mut state = Reader(&result);
    state.text().unwrap();
    state.text().unwrap();
    assert_eq!(state.byte().unwrap(), 1);
    state.text().unwrap();
    assert_eq!(state.count().unwrap(), 1 + pins.len());
    let mut test_use = false;
    for _ in 0..=pins.len() {
        let dir = state.text().unwrap();
        for _ in 0..state.count().unwrap() {
            state.text().unwrap();
            state.bytes().unwrap();
        }
        state.text().unwrap();
        let mut facts = Reader(state.bytes().unwrap());
        facts.text().unwrap();
        let coverage = facts.byte().unwrap();
        let reason = facts.text().unwrap();
        assert_eq!(coverage, 0, "{dir}: {reason}");
        assert_eq!(facts.bytes().unwrap(), &[0; 20], "{dir}");
        for _ in 0..facts.count().unwrap() {
            let name = facts.text().unwrap();
            let path = facts.text().unwrap();
            facts.count().unwrap();
            facts.count().unwrap();
            let declaration = facts.byte().unwrap();
            test_use |=
                name == "local/app@1/main/value" && path == "app/test.hirsel" && declaration == 0;
        }
    }
    state.finish().unwrap();
    assert!(test_use);

    // Refuse the same real open independently on wall and on memory.
    let mut short = settings.clone();
    short.check.wall_ms = 1;
    assert_eq!(
        Designation::new(host.compiler.clone(), short).check(&open),
        (5, vec![])
    );

    settings.check.memory_bytes = 32 << 20;
    assert_eq!(
        Designation::new(host.compiler, settings).check(&open),
        (6, vec![])
    );
}

#[test]
fn workspace_revalidates_transitive_toolchain_before_reusing_facts() {
    use hirsel_compiler::{GrantSettings, grant::Designation, workspace::Reader};
    use hirsel_pkg::package_content::PackageArchive;

    let host = workspace_host();
    let grant = Designation::new(
        host.compiler.clone(),
        GrantSettings::read(None, &[], 2 << 30).unwrap(),
    );
    let mut open = b"HIRSELWS\x00\x00".to_vec();
    component(&mut open, b"host");
    open.extend(1u64.to_le_bytes());
    component(&mut open, b"app");
    open.extend(2u64.to_le_bytes());
    component(&mut open, b"hirsel.hcfg");
    component(&mut open, br#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
        sources: [("main.hirsel", "main")], dependencies: [("jwtbind", Toolchain(package: "jwtbind", major: 1, authority: []))])"#);
    component(&mut open, b"main.hirsel");
    component(
        &mut open,
        b"pub fn share(g: jwtbind.PublicGrant) -> jwtbind.PublicGrant { jwtbind.share_public(g) }",
    );
    let run = |input: &[u8], coverage: u8| {
        let (tag, result) = grant.check(input);
        assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&result));
        let mut state = Reader(&result);
        state.text().unwrap();
        let revision = state.text().unwrap().to_owned();
        state.byte().unwrap();
        state.text().unwrap();
        assert_eq!(state.count().unwrap(), 1);
        assert_eq!(state.text().unwrap(), "app");
        for _ in 0..state.count().unwrap() {
            state.text().unwrap();
            state.bytes().unwrap();
        }
        let reusable = !state.text().unwrap().is_empty();
        let mut facts = Reader(state.bytes().unwrap());
        assert_eq!(facts.text().unwrap(), "local/app@1");
        let status = facts.byte().unwrap();
        let message = facts.text().unwrap().to_owned();
        let mut report = Reader(facts.bytes().unwrap());
        report.word().unwrap();
        let count = report.count().unwrap();
        assert_eq!(
            status,
            coverage,
            "{message} {:?}",
            String::from_utf8_lossy(report.0)
        );
        assert_eq!(reusable, coverage == 0);
        assert_eq!(count > 0, coverage != 0);
        (result, revision, message)
    };
    let (base, original, _) = run(&open, 0);
    let mut edit = b"HIRSELWS\x01".to_vec();
    component(&mut edit, &base);
    edit.extend(0u64.to_le_bytes());
    let store = host.law.path("install/core-packages/store-1.hpkg");
    let bytes = std::fs::read(&store).unwrap();
    std::fs::remove_file(&store).unwrap();
    let (_, absent, message) = run(&edit, 2);
    assert_ne!(absent, original);
    assert!(message.contains("store@1"), "{message}");
    std::fs::copy(host.law.path("install/core-packages/runner-1.hpkg"), &store).unwrap();
    let (_, wrong, message) = run(&edit, 2);
    assert_ne!(wrong, original);
    assert!(
        message.contains("store@1") && message.contains("runner@1"),
        "{message}"
    );
    let archive = PackageArchive::read(&bytes[..], true).unwrap().0;
    let repacked = archive.embedded_bytes().unwrap();
    assert_ne!(bytes, repacked);
    std::fs::write(&store, repacked).unwrap();
    let (changed, revision, _) = run(&edit, 0);
    assert_ne!(original, revision);
    assert_eq!(changed, run(&open, 0).0);
}
