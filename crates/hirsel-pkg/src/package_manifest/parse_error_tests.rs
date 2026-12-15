#[test]
fn dashed_names_suggest_valid_underscore_spellings() {
    let manifest = |name: &str, dependencies: &str| {
        format!(
            r#"pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.4.4",
                charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [{dependencies}])"#
        )
    };
    let parse = |text: &str| {
        super::Manifest::parse_tolerant(text.as_bytes(), std::path::Path::new("hirsel.hcfg"))
    };
    for (name, dependencies, field, fixed) in [
        ("local/auth-reopen", "", "package.name", "local/auth_reopen"),
        (
            "my-registry.test/my-tenant/auth-reopen",
            "",
            "package.name",
            "my-registry.test/my-tenant/auth_reopen",
        ),
        (
            "local/demo",
            r#"("auth", Path(package: "local/auth-reopen", major: 1, path: "../auth", authority: []))"#,
            "dependencies.auth.package",
            "local/auth_reopen",
        ),
        (
            "local/demo",
            r#"("auth", Published(package: "my-registry.test/my-tenant/auth-reopen", major: 1, root: "unused", locator: Url("https://example.test/pkg.hpkg"), authority: []))"#,
            "dependencies.auth.package",
            "my-registry.test/my-tenant/auth_reopen",
        ),
        (
            "local/demo",
            r#"("auth-reopen", Path(package: "local/auth_reopen", major: 1, path: "../auth", authority: []))"#,
            "dependencies.auth-reopen",
            "auth_reopen",
        ),
        (
            "local/demo",
            r#"("auth_reopen", Toolchain(package: "auth-reopen", major: 1, authority: []))"#,
            "dependencies.auth_reopen.package",
            "auth_reopen",
        ),
    ] {
        let error = parse(&manifest(name, dependencies)).err().unwrap();
        assert!(error.contains(&format!("{field}:")), "{error}");
        assert!(error.contains("do not allow `-`"), "{error}");
        assert!(error.ends_with(&format!("use `{fixed}`")), "{error}");
    }
    let error = parse(&manifest("local/-auth", "")).err().unwrap();
    assert!(!error.contains("; use"), "{error}");
    assert!(parse(&manifest("my-registry.test/my-tenant/auth_reopen", "")).is_ok());

    let workspace = |identity| {
        format!(
            r#"pkg_v1.Workspace(members: [], selections: Some([
                ("{identity}", Selection(root: "unused", locator: Store))]))"#
        )
    };
    let error = parse(&workspace("my-registry.test/my-tenant/auth-reopen@1"))
        .err()
        .unwrap();
    assert!(error.contains("selections:"), "{error}");
    assert!(
        error.ends_with("use `my-registry.test/my-tenant/auth_reopen@1`"),
        "{error}"
    );
    let error = parse(&workspace("my-registry.test/my-tenant/auth-reopen@01"))
        .err()
        .unwrap();
    assert!(!error.contains("; use"), "{error}");
}

#[test]
fn manifest_parse_errors_show_path_line_column_and_suggestion() {
    let bad = br#"pkg_v1.Package(
name: "local/demo",
version: "0.1.0",
min_hirsel: "0.4.4",
charge: ChargeV1,
sources: [("main.hirsel", "main")],
depndencies: [],
)
"#;
    let err = super::Manifest::parse(bad, std::path::Path::new("demo/hirsel.hcfg"))
        .err()
        .unwrap();
    assert!(
        err.contains("demo/hirsel.hcfg:7:1: unknown field `depndencies`"),
        "{err}"
    );
    assert!(err.contains("did you mean `dependencies`?"), "{err}");
    assert!(err.contains("legal fields:"), "{err}");
    assert!(!err.contains("Invalid("), "{err}");
}

/// Bug: a retired authoring location still decodes, so a fresh manifest can
/// state deployment or dev facts outside the App (APP-9). The oracle is the
/// decoder's unknown-field refusal for each field and the absent Stack root.
#[test]
fn retired_author_inputs_are_refused() {
    let parse =
        |text: &str| super::Manifest::parse(text.as_bytes(), std::path::Path::new("hirsel.hcfg"));
    let package = |extra: &str| {
        format!(
            r#"pkg_v1.Package(name: "local/demo", version: "1.0.0", min_hirsel: "0.4.4",
                charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [],
                program: Some(Program(grants: Some([Clock]))){extra})"#
        )
    };
    assert!(parse(&package("")).is_ok());
    for (text, field) in [
        (package(", deploy: Some(Deploy(places: []))"), "deploy"),
        (
            r#"pkg_v1.Workspace(members: [], dev: Some([("app", DevPlace())]))"#.into(),
            "dev",
        ),
        (
            r#"pkg_v1.Workspace(members: [], dev_edges: Some([("site", [("/", "app")])]))"#.into(),
            "dev_edges",
        ),
    ] {
        let error = parse(&text).err().unwrap();
        assert!(
            error.contains(&format!("unknown field `{field}`")),
            "{error}"
        );
    }
    let stack = r#"pkg_v1.Stack(members: [])"#;
    assert!(parse(stack).is_err());
    assert!(hirsel_config_schema::schema("pkg_v1.Stack").is_none());
}

/// Bug: the source-free exception for a Published-only class template leaks
/// into the ordinary reader, or the template reader accepts a field it would
/// ignore, a workspace path it cannot pin, or no grant ceiling.
#[test]
fn published_template_manifests_are_manifest_only() {
    let path = std::path::Path::new("template/hirsel.hcfg");
    let manifest = |sources: &str, extra: &str, grants: &str| {
        format!(
            r#"pkg_v1.Package(name: "local/worker", version: "2.1.0", min_hirsel: "0.4.4",
                charge: ChargeV1, sources: [{sources}], dependencies: [{extra}]{grants})"#
        )
    };
    let ceiling = ", program: Some(Program(grants: Some([Clock])))";
    let template = manifest("", "", ceiling);
    let ordinary = super::Manifest::parse(template.as_bytes(), path)
        .err()
        .unwrap();
    assert!(
        ordinary.contains("sources: a package lists at least one source"),
        "{ordinary}"
    );
    let read = super::Manifest::published_template(template.as_bytes(), path).unwrap();
    assert_eq!((read.id.name.as_str(), read.id.major), ("local/worker", 2));
    assert_eq!(read.grants, [hirsel_config_schema::pkg_v1::Grant::Clock]);
    assert!(read.dependencies.is_empty());
    let root = format!("sha256:{}", "a".repeat(64));
    let published = format!(
        r#"("lib", Published(package: "registry.test/team/lib", major: 1, root: "{root}", locator: Store, authority: []))"#
    );
    let pinned =
        super::Manifest::published_template(manifest("", &published, ceiling).as_bytes(), path)
            .unwrap();
    assert!(matches!(
        pinned.dependencies.get("lib"),
        Some(super::Dependency::Published(id, ..)) if id.name == "registry.test/team/lib"
    ));
    for (text, field) in [
        (
            manifest(r#"("main.hirsel", "main")"#, "", ceiling),
            "sources",
        ),
        (manifest("", "", ""), "program.grants"),
        (
            manifest(
                "",
                "",
                r#", program: Some(Program(module: Some("main"), grants: Some([Clock])))"#,
            ),
            "program.module",
        ),
        (
            manifest(
                "",
                "",
                &format!("{ceiling}, build: Some(Build(recording: Some(true)))"),
            ),
            "build",
        ),
        (
            manifest(
                "",
                r#"("lib", Path(package: "local/lib", major: 1, path: "../lib", authority: []))"#,
                ceiling,
            ),
            "dependencies.lib",
        ),
    ] {
        let error = super::Manifest::published_template(text.as_bytes(), path)
            .err()
            .unwrap();
        assert!(
            error.starts_with(&format!("{}: {field}:", path.display())),
            "{error}"
        );
    }
    let workspace = br#"pkg_v1.Workspace(members: [])"#;
    assert!(super::Manifest::published_template(workspace, path).is_err());
}
