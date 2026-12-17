use super::*;
use hirsel_core_driver::app::distribution::{
    AppRoot, DeclarationDigest, Lineage, ReleaseStatement, Requirements,
};
use hirsel_core_ids::hirsel_version::Core;

#[test]
fn app_registry_selects_verified_exact_and_stable() {
    hirsel_core_eval::validate::install();
    let cache = tempfile::tempdir().unwrap();
    let server = Server::start();
    let transport = server.transport();
    let routes = parse_routes(&route("*", ALPHA, true, 3)).unwrap();
    let client = || {
        Client::new(
            &routes,
            routes.for_name(TARGET).unwrap(),
            &transport,
            cache.path(),
        )
    };
    let owner = signer(5);
    let subject = json!(["ed25519", b64(owner.public_key().as_ref())]);
    let scope = "fixture.test/tenant";
    let origin = format!("https://{ALPHA}");
    let genesis = serde_json::to_vec(&json!([
        "scope-bind",
        scope,
        [["owner", subject]],
        "ab".repeat(32),
        "100",
        auth()
    ]))
    .unwrap();
    let mut rows = vec![genesis.clone()];
    let lineage = Lineage {
        origin: Origin::parse(&origin).unwrap(),
        scope: scope.into(),
        genesis: Sha256::digest(&genesis).into(),
    };
    for version in ["1.0.0", "1.1.0+build", "1.2.0-rc.1", "2.0.0"] {
        let statement = ReleaseStatement {
            lineage: lineage.clone(),
            scoped_name: TARGET.into(),
            version: version.into(),
            root: AppRoot([2; 32]),
            declarations: DeclarationDigest([3; 32]),
            requirements: Requirements {
                language: Core::new(0, 6, 0),
                compiler: Core::new(0, 6, 0),
                std: [4; 32],
                packages: Default::default(),
                protocols: Default::default(),
            },
        };
        let mapping = hex(&statement.mapping().unwrap());
        let release = statement.proof_digest(&subject.to_string(), 1).unwrap();
        let digest = hex(&Sha256::digest(version));
        let n = version.len().to_string();
        let intent = json!([
            "hirsel-intent-v1",
            origin,
            "publish-app",
            scope,
            "1",
            mapping,
            ["app-v1", digest, n]
        ]);
        let proof = json!([
            subject,
            "1",
            b64(owner.sign(&release).as_ref()),
            b64(owner.sign(&serde_json::to_vec(&intent).unwrap()).as_ref())
        ]);
        rows.push(
            serde_json::to_vec(&json!([
                "app-release-v1",
                b64(&statement.encode().unwrap()),
                digest,
                n,
                proof,
                "200"
            ]))
            .unwrap(),
        );
        server.serve(
            ALPHA,
            &format!("/apps/{mapping}.hpkg"),
            version.as_bytes().to_vec(),
        );
    }
    server.serve(
        ALPHA,
        "/log/checkpoint",
        note(ALPHA, Log::Release, 5, merkle(&rows), None),
    );
    server.serve(ALPHA, "/log/tile/entries/000.p/5", bundle(&rows));
    server.serve(
        ALPHA,
        "/status/checkpoint",
        note(ALPHA, Log::Status, 0, Sha256::digest([]).into(), None),
    );
    let resolve = |selector: &str| {
        crate::registry_publish::apps::resolve_at(client(), &format!("{TARGET}@{selector}"))
    };
    let (s, bytes) = resolve("1").unwrap();
    assert_eq!(s.version, "1.1.0+build");
    assert_eq!(bytes, b"1.1.0+build");
    assert_eq!(resolve("1.2.0-rc.1").unwrap().1, b"1.2.0-rc.1");
    assert_eq!(
        resolve("1.1.0").unwrap_err().to_string(),
        "no eligible App release"
    );
    server.serve(
        ALPHA,
        &format!("/apps/{}.hpkg", hex(&s.mapping().unwrap())),
        vec![1; bytes.len()],
    );
    assert_eq!(
        resolve("1").unwrap_err().to_string(),
        "registry App wire hash mismatch"
    );
    let client_online = client();
    let time = hirsel_pkg_registry::registry_fetch::now().unwrap();
    let head = client_online.release_head(time, false).unwrap();
    let evidence = client_online.app_evidence(&head, scope, time).unwrap();
    let offline = Transport::offline();
    let empty = tempfile::tempdir().unwrap();
    let verifier = Client::new(
        &routes,
        routes.for_name(TARGET).unwrap(),
        &offline,
        empty.path(),
    );
    let release = s.proof_digest(&subject.to_string(), 1).unwrap();
    let wire = [11u8; 32];
    let proof = json!([
        subject,
        "1",
        b64(owner.sign(&release).as_ref()),
        b64(owner.sign(&wire).as_ref())
    ]);
    let bytes = serde_json::to_vec(&(proof, &evidence)).unwrap();
    let verify = |digest| crate::registry_publish::apps::verify_file(&verifier, &s, digest, &bytes);
    let (proof, report) = verify(wire).unwrap();
    assert_eq!(proof[0], subject);
    assert_eq!(report["release_prefix"], "5");
    let with_inclusion = |index| {
        let export = client_online
            .app_export(&head, scope, time, Some(index))
            .unwrap();
        let data = serde_json::to_vec(&(&proof, export)).unwrap();
        crate::registry_publish::apps::verify_file(&verifier, &s, wire, &data).map(|(_, r)| r)
    };
    assert_eq!(with_inclusion(2).unwrap()["inclusion"], "2");
    assert_eq!(
        with_inclusion(1).unwrap_err().to_string(),
        "wrong App inclusion proof"
    );
    assert!(report["trust"].as_str().unwrap().contains("unwitnessed"));
    assert_eq!(
        verify([12; 32]).unwrap_err().to_string(),
        "invalid App signature"
    );
    assert_eq!(fs::read_dir(empty.path()).unwrap().count(), 0);
    use hirsel_core_driver::app::{Command, Evaluator, Selection, distribution::Signing};
    use hirsel_pkg_registry::package_sources::PackageSources;
    let src = tempfile::tempdir().unwrap();
    let root = src.path();
    fs::write(
        root.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["api", "jobs"])"#,
    )
    .unwrap();
    for (key, name) in [("api", "fixture.test/tenant/api"), ("jobs", "local/jobs")] {
        fs::create_dir(root.join(key)).unwrap();
        fs::write(root.join(key).join("hirsel.hcfg"),format!(r#"pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))"#)).unwrap();
        fs::write(
            root.join(key).join("main.hirsel"),
            "pub fn main() -> Result[(), ()] { Ok(()) }",
        )
        .unwrap();
    }
    fs::write(
        root.join("app.hirsel"),
        r#"pub fn compose() -> app.App {
    let a = app.place("api", "api")
    let b = app.place("jobs", "jobs")
    app.new("notes", [app.host(a), app.host(b), http.publish(http.site(app.origin("web"), a))])
}"#,
    )
    .unwrap();
    let compiler = hirsel_compiler_id::IDENTITY;
    let mut evaluator = Evaluator::new(compiler, &cache.path().join("compiler")).unwrap();
    let store =
        PackageSources::with_transport(Some(cache.path().join("libs")), Transport::offline())
            .unwrap();
    let content = crate::apps::capture(&mut evaluator, root, store).unwrap();
    let mut real = s.clone();
    real.version = "3.0.0".into();
    real.root = content.root();
    real.declarations = content.declarations();
    real.requirements = content.requirements().clone();
    let mapping = real.proof_digest(&subject.to_string(), 1).unwrap();
    let mut sign = |wire: [u8; 32]| {
        let proof = json!([
            subject,
            "1",
            b64(owner.sign(&mapping).as_ref()),
            b64(owner.sign(&wire).as_ref())
        ]);
        serde_json::to_vec(&(proof, &evidence)).map_err(|e| e.to_string())
    };
    let bytes = content
        .archive(Some(Signing {
            statement: &real,
            sign: &mut sign,
        }))
        .unwrap();
    drop(src);
    let mut recipient = Evaluator::new(compiler, &empty.path().join("compiler")).unwrap();
    let reopened = recipient
        .reopen(
            &bytes,
            Some(real.root),
            &Selection {
                command: Command::Deploy,
                offline: true,
                ..Default::default()
            },
            |statement, digest, proof| {
                crate::registry_publish::apps::verify_file(&verifier, statement, digest, proof)
                    .map(drop)
                    .map_err(|e| e.to_string())
            },
        )
        .unwrap();
    assert_eq!(reopened.release.as_ref(), Some(&real));
    assert_eq!(reopened.plan.release.roots, ["api", "jobs"]);
    assert_eq!(reopened.content.members()["api"], content.members()["api"]);

    let item = crate::apps::Resolved {
        archive: bytes.clone(),
        app: reopened,
        prefix: Some(report),
        evidence: Sha256::digest(&bytes).into(),
        provenance: "signed file",
    };
    let plan = crate::registry_publish::apps::publication_plan(&item).unwrap();
    let unsigned = content.archive(None).unwrap();
    let intent = json!([
        "hirsel-intent-v1",
        origin,
        "publish-app",
        scope,
        "1",
        hex(&real.mapping().unwrap()),
        [
            "app-v1",
            hex(&Sha256::digest(&unsigned)),
            unsigned.len().to_string()
        ]
    ]);
    assert_eq!(plan["submission"]["intent"], intent);
    assert_eq!(
        plan["submission"]["statement"],
        b64(&real.encode().unwrap())
    );
    assert_eq!(
        plan["submission"]["intent_sha256"],
        hex(&Sha256::digest(serde_json::to_vec(&intent).unwrap()))
    );
    assert_eq!(plan["effects"], "none");
    let mut logged = |data: &[u8], statement: &ReleaseStatement, pin| {
        crate::apps::reopen_logged(&mut recipient, data, &Selection::default(), pin, statement)
            .map(|app| app.release)
            .map_err(|e| e.to_string())
    };
    assert_eq!(logged(&unsigned, &real, None).unwrap(), Some(real.clone()));
    assert_eq!(
        logged(&unsigned, &real, Some(AppRoot([0; 32]))).unwrap_err(),
        "registry App root differs from trusted pin"
    );
    assert_eq!(
        logged(&bytes, &real, None).unwrap_err(),
        "registry App closure must be unsigned"
    );
    let mut other = real.clone();
    other.declarations = DeclarationDigest([0; 32]);
    assert_eq!(
        logged(&unsigned, &other, None).unwrap_err(),
        "App archive differs from logged release"
    );
    let mut other = real.clone();
    other.requirements.std = [0; 32];
    assert_eq!(
        logged(&unsigned, &other, None).unwrap_err(),
        "App archive differs from logged release"
    );
}
