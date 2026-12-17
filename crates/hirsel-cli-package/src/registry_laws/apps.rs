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
    let statuses = |rows: &[Vec<u8>]| {
        let n = rows.len();
        server.serve(
            ALPHA,
            "/status/checkpoint",
            note(ALPHA, Log::Status, n as u64, merkle(rows), None),
        );
        server.serve(
            ALPHA,
            &format!("/status/tile/entries/000.p/{n}"),
            bundle(rows),
        );
        server.serve(
            ALPHA,
            &format!("/status/tile/0/000.p/{n}"),
            rows.iter()
                .flat_map(|row| merkle(std::slice::from_ref(row)))
                .collect(),
        );
    };
    let unrelated = Root([19; 32]);
    statuses(&[retire(unrelated)]);
    let resolve = |selector: &str| {
        crate::registry_publish::apps::resolve_at(client(), &format!("{TARGET}@{selector}"))
    };
    let (s, bytes, active) = resolve("1").unwrap();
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
    server.serve(
        ALPHA,
        &format!("/apps/{}.hpkg", hex(&s.mapping().unwrap())),
        bytes,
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
    let verified = verify(wire).unwrap();
    let (proof, report) = (verified.proof, verified.report);
    assert_eq!(proof[0], subject);
    assert_eq!(report["release_prefix"], "5");
    let with_inclusion = |index| {
        let export = client_online
            .app_export(&head, scope, time, Some(index))
            .unwrap();
        let data = serde_json::to_vec(&(&proof, export)).unwrap();
        crate::registry_publish::apps::verify_file(&verifier, &s, wire, &data)
            .map(|file| file.report)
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
    let (id, leaf, leaf_c) = content("unlogged.test/json", BTreeMap::new());
    let (_, top, top_c) = content(TARGET, [("json".into(), (id, Binding::Exact(leaf)))].into());
    let dependency = format!(
        r#"("wrap", Published(package: "{TARGET}", major: 1, root: "{top}", locator: Registry("{origin}"), authority: []))"#
    );
    for (key, name, deps) in [
        ("api", "fixture.test/tenant/api", dependency.as_str()),
        ("jobs", "local/jobs", ""),
    ] {
        fs::create_dir(root.join(key)).unwrap();
        fs::write(root.join(key).join("hirsel.hcfg"),format!(r#"pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [{deps}], program: Some(Program(grants: Some([]))))"#)).unwrap();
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
    store.cache.install_entry(top, &top_c).unwrap();
    store.cache.install_entry(leaf, &leaf_c).unwrap();
    let content = crate::apps::capture(&mut evaluator, root, store).unwrap();
    let mut real = s.clone();
    real.version = "3.0.0".into();
    real.root = content.root();
    real.declarations = content.declarations();
    real.requirements = content.requirements().clone();
    let mapping = real.proof_digest(&subject.to_string(), 1).unwrap();
    let signed = |evidence: &hirsel_pkg_registry::registry_fetch::AppEvidence| {
        let mut sign = |wire: [u8; 32]| {
            let proof = json!([
                subject,
                "1",
                b64(owner.sign(&mapping).as_ref()),
                b64(owner.sign(&wire).as_ref())
            ]);
            serde_json::to_vec(&(proof, evidence)).map_err(|e| e.to_string())
        };
        content
            .archive(Some(Signing {
                statement: &real,
                sign: &mut sign,
            }))
            .unwrap()
    };
    let bytes = signed(&evidence);
    drop(src);
    let mut recipient = Evaluator::new(compiler, &empty.path().join("compiler")).unwrap();
    let open = |recipient: &mut Evaluator, bytes: &[u8], client, offline| {
        crate::apps::reopen_file_at(
            recipient,
            bytes,
            &Selection {
                command: Command::Deploy,
                offline,
                ..Default::default()
            },
            Some(real.root),
            |statement, digest, proof| {
                crate::registry_publish::apps::verify(client, offline, statement, digest, proof)
            },
        )
        .map_err(|e| e.to_string())
    };
    let (reopened, report) = open(&mut recipient, &bytes, verifier, true).unwrap();
    let (_, online_report) = open(&mut recipient, &bytes, client(), false).unwrap();
    assert_eq!(online_report, report);
    assert_eq!(
        reopened
            .content
            .libraries()
            .map(|(r, _)| r)
            .collect::<std::collections::BTreeSet<_>>(),
        [leaf, top].into()
    );
    assert_eq!(reopened.release.as_ref(), Some(&real));
    assert_eq!(reopened.plan.release.roots, ["api", "jobs"]);
    assert_eq!(reopened.content.members()["api"], content.members()["api"]);

    let item = crate::apps::Resolved {
        archive: bytes.clone(),
        app: reopened,
        prefix: report,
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
    let mut logged = |data: &[u8], statement: &ReleaseStatement, pin, status| {
        crate::apps::reopen_logged(
            &mut recipient,
            data,
            &Selection::default(),
            pin,
            statement,
            status,
        )
        .map(|app| app.release)
        .map_err(|e| e.to_string())
    };
    assert_eq!(
        logged(&unsigned, &real, None, &active).unwrap(),
        Some(real.clone())
    );
    assert_eq!(
        logged(&unsigned, &real, Some(AppRoot([0; 32])), &active).unwrap_err(),
        "registry App root differs from trusted pin"
    );
    assert_eq!(
        logged(&bytes, &real, None, &active).unwrap_err(),
        "registry App closure must be unsigned"
    );
    let mut other = real.clone();
    other.declarations = DeclarationDigest([0; 32]);
    assert_eq!(
        logged(&unsigned, &other, None, &active).unwrap_err(),
        "App archive differs from logged release"
    );
    let mut other = real.clone();
    other.requirements.std = [0; 32];
    assert_eq!(
        logged(&unsigned, &other, None, &active).unwrap_err(),
        "App archive differs from logged release"
    );

    // The App and its direct dependency remain active. Only a transitive
    // dependency changes, in the same authenticated status log.
    statuses(&[retire(unrelated), retire(leaf)]);
    let fresh = client_online.after_submit();
    let (_, _, retired) = crate::registry_publish::apps::resolve_at(
        client_online.after_submit(),
        &format!("{TARGET}@1"),
    )
    .unwrap();
    let refusal = format!("inactive App library {leaf}");
    assert_eq!(
        logged(&unsigned, &real, None, &retired).unwrap_err(),
        refusal
    );
    // The original file still has a clean prefix, but an online reader must
    // also enforce the current replay.
    assert_eq!(
        open(&mut recipient, &bytes, client_online.after_submit(), false)
            .err()
            .unwrap(),
        refusal
    );
    let updated = fresh.app_evidence(&head, scope, time).unwrap();
    let offline_client = Client::new(
        &routes,
        routes.for_name(TARGET).unwrap(),
        &offline,
        empty.path(),
    );
    assert_eq!(
        open(&mut recipient, &signed(&updated), offline_client, true)
            .err()
            .unwrap(),
        refusal
    );
}
