use super::*;

#[test]
fn add_of_a_version_another_member_pins_names_the_pin_and_the_update_that_moves_it() {
    let server = Server::start();
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    config(dir, false);
    fs::write(
        dir.join("hirsel.hcfg"),
        "pkg_v1.Workspace(members: [\"app\", \"ui\"])\n",
    )
    .unwrap();
    for member in ["app", "ui"] {
        fs::create_dir(dir.join(member)).unwrap();
        fs::write(dir.join(member).join("hirsel.hcfg"), format!("pkg_v1.Package(name: \"local/{member}\", version: \"1.0.0\", min_hirsel: \"0.5.0\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [])\n")).unwrap();
        fs::write(dir.join(member).join("main.hirsel"), APP).unwrap();
    }
    let mut catalog = Catalog {
        server: &server,
        rows: vec![],
        hints: BTreeMap::new(),
    };
    let old = catalog.publish(NAME, "1.1.0", LIB, NOW - WAIT, BTreeMap::new());
    serve_log(&server, Log::Status, &[], true);
    for member in ["app", "ui"] {
        invoke_at(&server, dir, &dir.join(member), NOW, &["add", NAME], 0);
    }
    let next = catalog.publish(NAME, "1.2.0", LIB, NOW, BTreeMap::new());
    let manifests = || ["app", "ui"].map(|m| fs::read(dir.join(m).join("hirsel.hcfg")).unwrap());
    let before = (manifests(), snapshot(dir));
    let app = dir.join("app");
    let refused = invoke_at(
        &server,
        dir,
        &app,
        NOW,
        &["add", &format!("{NAME}@1.2.0"), "--plan"],
        2,
    );
    let expected = format!(
        "{NAME}@1 1.2.0 {next} is blocked because local/ui@1 -> {NAME}@1 pins {old} exactly\nto move every binding of {NAME}@1, run: hirsel update {NAME}@1.2.0"
    );
    assert!(refused.contains(&expected), "{refused}");
    assert_eq!((manifests(), snapshot(dir)), before);

    let command = expected.rsplit_once("run: hirsel ").unwrap().1;
    let args: Vec<&str> = command.split(' ').collect();
    invoke_at(&server, dir, &app, NOW, &args, 0);
    for manifest in manifests() {
        let manifest = String::from_utf8(manifest).unwrap();
        assert!(manifest.contains(&next.to_string()), "{manifest}");
    }
}
