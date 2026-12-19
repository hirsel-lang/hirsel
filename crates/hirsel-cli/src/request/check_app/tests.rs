use hirsel_compiler::{
    GrantSettings,
    grant::{
        Designation,
        app::{MAGIC, SOURCES},
    },
    workspace::Reader,
};
use hirsel_core_driver::app::{Discovery, Evaluator, Selection, discover_with_sources};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_pkg::{
    package_content::{Binding, Content, Id, Root, Source},
    package_manifest::name::Version,
    package_store::Transport,
};
use hirsel_pkg_registry::package_sources::PackageSources;
use std::{collections::BTreeMap, fs, path::Path};

fn driver_path() -> std::path::PathBuf {
    let path = std::path::PathBuf::from(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap());
    if path.is_absolute() {
        path
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
            .canonicalize()
            .unwrap()
    }
}

fn id(name: &str) -> Id {
    Id {
        name: format!("acme.dev/{name}"),
        major: 1,
    }
}

fn library(
    name: &str,
    version: &str,
    bindings: BTreeMap<String, (Id, Binding)>,
) -> (Root, Vec<u8>) {
    let content = Content {
        id: id(name),
        version: Version::parse(version).unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 6, 0),
        bindings,
        files: BTreeMap::from([(
            "lib.hirsel".into(),
            Source {
                module: vec![name.into()],
                bytes: "pub fn value() -> u64 { 42u64 }\n".into(),
            },
        )]),
        assets: Default::default(),
        comptime: Default::default(),
        foreign: Default::default(),
        extension: Default::default(),
    };
    let (root, bytes) = content.inventory().unwrap().encode().unwrap();
    (root, bytes.to_vec())
}

#[test]
fn check_app_reopens_two_places_with_tested_and_selected_libraries() {
    hirsel_core_eval::validate::install();
    let dir = tempfile::tempdir().unwrap();
    let store =
        PackageSources::with_transport(Some(dir.path().join("packages")), Transport::offline())
            .unwrap();
    let install = |name: &str, version: &str, bindings| {
        let (root, bytes) = library(name, version, bindings);
        store.cache.install_entry(root, &bytes).unwrap();
        root
    };
    let tested = install("leaf", "1.0.0", BTreeMap::new());
    let selected = install("leaf", "1.1.0", BTreeMap::new());
    let reader = install(
        "reader",
        "1.0.0",
        BTreeMap::from([(
            "leaf".into(),
            (
                id("leaf"),
                Binding::Floor {
                    minor: 0,
                    patch: 0,
                    tested,
                },
            ),
        )]),
    );
    let root = dir.path().join("source");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("hirsel.hcfg"), format!(r#"pkg_v1.Workspace(members: ["api", "worker"], selections: Some([("acme.dev/leaf@1", Selection(root: "{selected}", locator: Store))]))"#)).unwrap();
    for key in ["api", "worker"] {
        let member = root.join(key);
        fs::create_dir(&member).unwrap();
        fs::write(member.join("hirsel.hcfg"), format!(r#"pkg_v1.Package(name: "local/{key}", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
            sources: [("main.hirsel", "main")], dependencies: [("reader", Published(package: "acme.dev/reader", major: 1, root: "{reader}", locator: Store, authority: []))],
            program: Some(Program(grants: Some([]))))"#)).unwrap();
        fs::write(
            member.join("main.hirsel"),
            "pub fn main() -> Result[(), ()] { let _ = reader.value()\nOk(()) }",
        )
        .unwrap();
    }
    fs::write(root.join("app.hirsel"), r#"pub fn compose() -> app.App {
        app.new("notes", [app.host(app.place("api", "api")), app.host(app.place("worker", "worker"))])
    }"#).unwrap();
    let Discovery::Composition(capture) =
        discover_with_sources(&root, Path::new("app.hirsel"), store).unwrap()
    else {
        panic!("no App")
    };
    let compiler = CompilerIdentity::new(ContentHash([1; 32]));
    let mut evaluator = Evaluator::new(compiler, dir.path()).unwrap();
    let (content, _) = evaluator.portable(&capture, &Selection::default()).unwrap();
    assert_eq!(content.members()["worker"], None);
    assert_eq!(content.members()["api"], None);
    let mut roots = [tested, selected, reader];
    roots.sort();
    assert!(content.libraries().map(|(root, _)| root).eq(roots));
    let archive = content.archive(None).unwrap();
    drop(capture);
    drop(evaluator);
    drop(dir);
    let worker = driver_path();
    let mut settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    let service = Designation::new(worker.clone(), settings.clone());
    let mut input = [MAGIC, &archive].concat();
    let (tag, result) = service.check(&input);
    match hirsel_core_driver::host::HOST_TARGET.os() {
        hirsel_core_layout::Os::Linux => {}
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => {
            assert_eq!(tag, 9);
            assert!(String::from_utf8_lossy(&result).contains("aggregate memory cap"));
            return;
        }
    }
    assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&result));
    let mut fields = Reader(&result);
    assert_eq!(
        fields.text().unwrap(),
        ContentHash(content.root().0).to_string()
    );
    assert_eq!(
        fields.text().unwrap(),
        ContentHash(content.declarations().0).to_string()
    );
    assert_eq!(fields.bytes().unwrap(), content.requirements().encode());
    assert_eq!(fields.count().unwrap(), roots.len());
    for root in roots {
        assert_eq!(fields.text().unwrap(), ContentHash(root.0).to_string());
    }
    fields.finish().unwrap();
    use hirsel_core_driver::app::distribution::{Lineage, ReleaseStatement, Signing};
    let statement = ReleaseStatement {
        lineage: Lineage {
            origin: hirsel_pkg::origin::Origin::parse("https://pkg.example").unwrap(),
            scope: "acme.dev".into(),
            genesis: [1; 32],
        },
        scoped_name: "acme.dev/item".into(),
        version: "1.2.0".into(),
        root: content.root(),
        declarations: content.declarations(),
        requirements: content.requirements().clone(),
    };
    let unverified = content
        .archive(Some(Signing {
            statement: &statement,
            sign: &mut |_| Ok(vec![0; 64]),
        }))
        .unwrap();
    assert_eq!(
        service.check(&[MAGIC, &unverified].concat()),
        (
            1,
            b"embedded App signatures require wire proof verification".to_vec()
        )
    );
    settings.check.max_packages = 2;
    assert_eq!(
        Designation::new(worker, settings).check(&input),
        (3, vec![])
    );
    *input.last_mut().unwrap() ^= 1;
    assert_eq!(
        service.check(&input),
        (1, b"App wire digest mismatch".to_vec())
    );
}

fn frame(
    files: &[(String, Vec<u8>)],
    libraries: &[&(Root, Vec<u8>)],
    review: Option<&str>,
) -> Vec<u8> {
    let mut out = SOURCES.to_vec();
    let mut put = |out: &mut Vec<u8>, bytes: &[u8]| {
        out.extend((bytes.len() as u64).to_le_bytes());
        out.extend(bytes);
    };
    out.extend((files.len() as u64).to_le_bytes());
    for (path, bytes) in files {
        put(&mut out, path.as_bytes());
        put(&mut out, bytes);
    }
    out.extend((libraries.len() as u64).to_le_bytes());
    for (root, bytes) in libraries {
        put(&mut out, ContentHash(root.0).to_string().as_bytes());
        put(&mut out, bytes);
    }
    out.push(review.is_some() as u8);
    if let Some(root) = review {
        put(&mut out, root.as_bytes());
    }
    out
}

fn tree(root: &Path, at: &Path, files: &mut Vec<(String, Vec<u8>)>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            tree(root, &path, files);
        } else {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            files.push((name, fs::read(&path).unwrap()));
        }
    }
}

#[test]
fn prepare_app_matches_cli_pack_and_refuses_review_drift_and_missing_libraries() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("packages");
    let store =
        PackageSources::with_transport(Some(packages.clone()), Transport::offline()).unwrap();
    let tested = library("leaf", "1.0.0", BTreeMap::new());
    let selected = library("leaf", "1.1.0", BTreeMap::new());
    let floor = Binding::Floor {
        minor: 0,
        patch: 0,
        tested: tested.0,
    };
    let reader = library(
        "reader",
        "1.0.0",
        BTreeMap::from([("leaf".into(), (id("leaf"), floor))]),
    );
    let probe = library("probe", "1.0.0", BTreeMap::new());
    for (root, bytes) in [&tested, &selected, &reader, &probe] {
        store.cache.install_entry(*root, bytes).unwrap();
    }
    let source = dir.path().join("source");
    let write = |path: &str, text: String| {
        let path = source.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write(
        "hirsel.hcfg",
        format!(
            r#"pkg_v1.Workspace(members: ["api", "worker"], selections: Some([("acme.dev/leaf@1", Selection(root: "{}", locator: Store))]))"#,
            selected.0
        ),
    );
    for (key, grants, params) in [
        ("api", r#"ReadOnlyDir("static")"#, "static: Dir"),
        ("worker", "", ""),
    ] {
        write(
            &format!("{key}/hirsel.hcfg"),
            format!(
                r#"pkg_v1.Package(name: "local/{key}", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
            sources: [("main.hirsel", "main")], dependencies: [("reader", Published(package: "acme.dev/reader", major: 1, root: "{}", locator: Store, authority: []))],
            tests: Some(Tests(sources: [("probe.hirsel", "main")], dependencies: Some([("probe", Published(package: "acme.dev/probe", major: 1, root: "{}", locator: Store, authority: []))]), root_limit: None, grants: [], runs: [])),
            program: Some(Program(grants: Some([{grants}]))))"#,
                reader.0, probe.0
            ),
        );
        write(
            &format!("{key}/main.hirsel"),
            format!("pub fn main({params}) -> Result[(), ()] {{ let _ = reader.value()\nOk(()) }}"),
        );
        write(
            &format!("{key}/probe.hirsel"),
            "fn probed() -> u64 { probe.value() }".into(),
        );
    }
    write("assets/icon.svg", "<svg/>".into());
    write("app.hirsel", r#"pub fn compose() -> app.App {
        let a = app.place("api", "api")
        app.new("notes", [app.host(a), app.host(app.place("worker", "worker")), app.place_assets(a, "static", "assets")])
    }"#.into());
    let driver = driver_path();
    let packed = dir.path().join("cli.happ");
    let out = std::process::Command::new(&driver)
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .arg("pack")
        .arg(source.join("app.hirsel"))
        .arg("-o")
        .arg(&packed)
        .arg("--package-store")
        .arg(&packages)
        .arg("--offline")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cli = fs::read(&packed).unwrap();
    let mut files = Vec::new();
    tree(&source, &source, &mut files);
    let production = [&tested, &selected, &reader];
    let mut settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    let service = Designation::new(driver.clone(), settings.clone());
    let (tag, reply) = service.check(&frame(&files, &production, None));
    match hirsel_core_driver::host::HOST_TARGET.os() {
        hirsel_core_layout::Os::Linux => {}
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => return,
    }
    assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&reply));
    let mut fields = Reader(&reply);
    let root = fields.text().unwrap().to_owned();
    assert_eq!(root, hirsel_core_ids::hex::encode(&cli[10..42]));
    let declarations = fields.text().unwrap().to_owned();
    let requirements = fields.bytes().unwrap().to_vec();
    let mut roots = production.map(|(root, _)| ContentHash(root.0).to_string());
    roots.sort();
    assert_eq!(fields.count().unwrap(), roots.len());
    for expected in &roots {
        assert_eq!(fields.text().unwrap(), expected);
    }
    let prepared = fields.bytes().unwrap().to_vec();
    fields.finish().unwrap();
    hirsel_core_eval::validate::install();
    let compiler = CompilerIdentity::new(ContentHash([1; 32]));
    let mut evaluator = Evaluator::new(compiler, dir.path()).unwrap();
    let prepared_reopened = evaluator
        .reopen(&prepared, None, &Selection::default(), |_, _, _| {
            Err("unexpected signed App".into())
        })
        .unwrap();
    let cli_reopened = evaluator
        .reopen(&cli, None, &Selection::default(), |_, _, _| {
            Err("unexpected signed App".into())
        })
        .unwrap();
    assert_eq!(
        prepared_reopened.content.root(),
        cli_reopened.content.root()
    );
    assert_eq!(
        ContentHash(prepared_reopened.content.root().0).to_string(),
        root
    );
    assert_eq!(
        prepared_reopened.content.declarations(),
        cli_reopened.content.declarations()
    );
    assert_eq!(
        ContentHash(prepared_reopened.content.declarations().0).to_string(),
        declarations
    );
    assert_eq!(
        prepared_reopened.content.requirements().encode(),
        cli_reopened.content.requirements().encode()
    );
    assert_eq!(
        prepared_reopened.content.requirements().encode(),
        requirements
    );
    assert_eq!(
        prepared_reopened.content.libraries().collect::<Vec<_>>(),
        cli_reopened.content.libraries().collect::<Vec<_>>()
    );
    assert_eq!(
        prepared_reopened.content.members(),
        cli_reopened.content.members()
    );
    assert_eq!(
        prepared_reopened.content.paths().collect::<Vec<_>>(),
        cli_reopened.content.paths().collect::<Vec<_>>()
    );
    assert_eq!(prepared_reopened.content.archive(None).unwrap(), cli);
    let (check_tag, check_reply) = service.check(&[MAGIC, prepared.as_slice()].concat());
    assert_eq!(check_tag, 0, "{}", String::from_utf8_lossy(&check_reply));
    let mut check_fields = Reader(&check_reply);
    assert_eq!(check_fields.text().unwrap(), root);
    assert_eq!(check_fields.text().unwrap(), declarations);
    assert_eq!(check_fields.bytes().unwrap(), requirements);
    assert_eq!(check_fields.count().unwrap(), roots.len());
    for expected in &roots {
        assert_eq!(check_fields.text().unwrap(), expected);
    }
    check_fields.finish().unwrap();
    let supplied = [&tested, &selected, &reader, &probe];
    let (tag, again) = service.check(&frame(&files, &supplied, Some(&root)));
    assert_eq!((tag, again), (0, reply));
    let icon = files
        .iter()
        .position(|(p, _)| p == "assets/icon.svg")
        .unwrap();
    let mut changed = files.clone();
    changed[icon].1 = b"<svg></svg>".to_vec();
    assert_eq!(
        service.check(&frame(&changed, &production, Some(&root))),
        (1, b"App differs from its review".to_vec())
    );
    let (tag, why) = service.check(&frame(&files, &[&tested, &selected], None));
    assert_eq!(tag, 1);
    assert!(
        String::from_utf8_lossy(&why).contains(&reader.0.to_string()),
        "{}",
        String::from_utf8_lossy(&why)
    );
    let forged = (reader.0, tested.1.clone());
    assert_eq!(
        service.check(&frame(&files, &[&tested, &selected, &forged], None)),
        (
            1,
            format!("library content does not match {}", ContentHash(reader.0.0)).into_bytes()
        )
    );
    settings.check.max_packages = 3;
    assert_eq!(
        Designation::new(driver, settings).check(&frame(&files, &production, None)),
        (3, vec![])
    );
}
