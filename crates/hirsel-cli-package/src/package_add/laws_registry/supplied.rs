use super::*;

#[test]
fn supplied_plan_requires_the_routed_release_and_current_status() {
    use hirsel_compiler::Refusal;
    use hirsel_core_ids::{CompilerIdentity, ContentHash, encoding::encode_fixed};

    hirsel_core_eval::validate::install();
    let (id, version, root, content) = library_at(NAME, "1.0.0", LIB, BTreeMap::new(), "0.6.0");
    let row = serde_json::to_vec(&json!([
        "release",
        id.to_string(),
        version.to_string(),
        "0.6.0",
        hex(&root.0),
        "fixture",
        null,
        "1",
        "1",
        "aa".repeat(32),
        "bb".repeat(32),
        "128",
        auth()
    ]))
    .unwrap();
    let rows = [row];
    let release = note(HOST, Log::Release, 1, merkle(&rows), Some(NOW));
    let check = |origin: &str, time: u64, retired: bool, wrong_root: bool| {
        let status = if retired {
            vec![
                serde_json::to_vec(&json!([
                    "retire",
                    hex(&root.0),
                    null,
                    "security",
                    "retired",
                    "200",
                    auth()
                ]))
                .unwrap(),
            ]
        } else {
            Vec::new()
        };
        let mut entries = bundle(&rows);
        if wrong_root {
            *entries.last_mut().unwrap() ^= 1;
        }
        let mut objects = vec![
            ("log/checkpoint", release.clone()),
            ("log/tile/entries/000.p/1", entries),
            (
                "status/checkpoint",
                note(
                    HOST,
                    Log::Status,
                    status.len() as u64,
                    merkle(&status),
                    Some(time),
                ),
            ),
        ];
        if retired {
            objects.push(("status/tile/entries/000.p/1", bundle(&status)));
        }
        let manifest = r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])"#;
        let input = encode_fixed(&(
            0u8,
            ".",
            vec![("hirsel.hcfg", manifest), ("main.hirsel", APP)],
            vec![(hex(&root.0), &content)],
            vec![(0u8, "json", hex(&root.0), origin, Vec::<String>::new())],
            1u8,
            route("*", HOST, false, 3),
            NOW,
            vec![(NAME, objects)],
        ))
        .unwrap();
        crate::dependencies::plan(
            CompilerIdentity::new(ContentHash([1; 32])),
            1 << 20,
            16,
            1 << 20,
            &input,
        )
    };
    let origin = "https://alpha.test";
    let success = check(origin, NOW, false, false).unwrap();
    assert_eq!(success[0], 0, "{}", String::from_utf8_lossy(&success));
    assert!(String::from_utf8_lossy(&success).contains(&format!("Registry(\"{origin}\")")));
    for (result, reason) in [
        (check("https://beta.test", NOW, false, false), "alpha.test"),
        (check(origin, 0, false, false), "freshness"),
        (check(origin, NOW, true, false), "is retired"),
        (check(origin, NOW, false, true), "checkpoint root"),
    ] {
        let Err(Refusal::Rejected(message)) = result else {
            panic!("expected {reason}")
        };
        assert!(message.contains(reason), "{message}");
    }
}

#[test]
fn supplied_resolution_ignores_a_warm_transitive_entry() {
    use hirsel_pkg::{
        package_content::Library,
        package_store::{Entry, PackageStore},
        package_workspace::Workspace,
    };
    use hirsel_pkg_registry::{
        package_resolve::Resolution, package_sources::PackageSources, registry_route::Routes,
    };
    hirsel_core_eval::validate::install();
    let (id, _, root, bytes) = library_at(NAME, "1.0.0", LIB, BTreeMap::new(), "0.6.0");
    let (_, _, head, encoded) = library_at(
        "fixture.test/head",
        "1.0.0",
        LIB,
        [("json".to_owned(), (id, Binding::Exact(root)))].into(),
        "0.6.0",
    );
    let encoded = encoded.into();
    let library = Library {
        content: Content::decode_as(&encoded, false).unwrap(),
        encoded,
    };
    let mut store = PackageSources::from_content(
        [(head, library)].into(),
        Routes::from_supplied(None).unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    store.cache = PackageStore::new(Some(dir.path().into())).unwrap();
    store.cache.install_entry(root, &bytes).unwrap();
    assert!(matches!(store.cache.read(root).unwrap(), Entry::Present(_)));
    let manifest = format!(
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("head", Published(package: "fixture.test/head", major: 1, root: "{head}", locator: Store, authority: []))])"#
    );
    let files = [
        (
            "hirsel.hcfg".into(),
            b"pkg_v1.Workspace(members: [\"app\"])".as_slice().into(),
        ),
        ("app/hirsel.hcfg".into(), manifest.as_bytes().into()),
        ("app/main.hirsel".into(), APP.as_bytes().into()),
    ]
    .into();
    let workspace = Workspace::from_files(&files, Path::new("app"), 1).unwrap();
    let Err(error) = Resolution::resolve(workspace, store, true) else {
        panic!("resolved a pin from disk")
    };
    let reason = error.to_string();
    assert!(
        reason.contains(&root.to_string()) && reason.contains("--offline does not fetch"),
        "{reason}"
    );
}
