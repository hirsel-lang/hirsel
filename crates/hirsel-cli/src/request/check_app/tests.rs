use super::*;
use hirsel_compiler::{
    GrantSettings,
    grant::{Designation, app::MAGIC},
    workspace::Reader,
};
use hirsel_core_driver::app::{Discovery, discover_with_sources};
use hirsel_pkg::{
    package_content::{Binding, Content, Id, Source},
    package_manifest::name::Version,
    package_store::Transport,
};
use hirsel_pkg_registry::package_sources::PackageSources;
use std::{collections::BTreeMap, fs, path::Path};

#[test]
fn check_app_reopens_two_places_with_tested_and_selected_libraries() {
    hirsel_core_eval::validate::install();
    let dir = tempfile::tempdir().unwrap();
    let store =
        PackageSources::with_transport(Some(dir.path().join("packages")), Transport::offline())
            .unwrap();
    let id = |name: &str| Id {
        name: format!("acme.dev/{name}"),
        major: 1,
    };
    let install = |name: &str, version: &str, bindings| {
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
    let worker = std::env::current_dir()
        .unwrap()
        .join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap());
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
