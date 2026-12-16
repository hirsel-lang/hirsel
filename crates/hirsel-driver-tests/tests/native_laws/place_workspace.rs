fn workspace_host() -> CheckLibraryHost {
    let host = CheckLibraryHost::new();
    std::fs::copy(&host.worker, host.compiler.with_file_name("hirsel-worker")).unwrap();
    host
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

#[test]
fn workspace_revalidates_transitive_toolchain_before_reusing_facts() {
    use hirsel_compiler::{GrantSettings, grant::Designation, workspace::Reader};
    use hirsel_pkg::package_content::PackageArchive;

    fn component(input: &mut Vec<u8>, bytes: &[u8]) {
        input.extend((bytes.len() as u64).to_le_bytes());
        input.extend(bytes);
    }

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
