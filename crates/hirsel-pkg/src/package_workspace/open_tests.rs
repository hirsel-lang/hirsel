//! DRV-2 resolver laws: each selecting application binds its driver's Open
//! alias on its own, in any discovery order, and every ambiguous or missing
//! target is refused before checking.
use super::open::{OpenInput, OpenTarget, resolve_open_targets};
use crate::package_content::Id;
use crate::package_dir::MANIFEST;
use crate::package_manifest::{Manifest, Package, capability_mask};
use std::collections::BTreeMap;
use std::path::Path;

fn id(name: &str) -> Id {
    Id {
        name: name.into(),
        major: 1,
    }
}

fn package(name: &str, dependencies: &str, program: &str) -> Package {
    let text = format!(
        r#"pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1,
            sources: [("main.hirsel", "main")], dependencies: [{dependencies}]{program})"#
    );
    Manifest::parse(text.as_bytes(), Path::new("hirsel.hcfg"))
        .unwrap()
        .package
        .unwrap()
}

fn selects(driver: &str, authority: &str) -> String {
    format!(
        r#", program: Some(Program(grants: Some([]), driver: Some(Path(package: "{driver}",
            major: 1, path: "../x", authority: [{authority}]))))"#
    )
}

const DRIVER: &str = r#", program: Some(Program(exports: Some([
    ("process", Export(role: Publish, function: "process"))])))"#;

type Row = (Package, BTreeMap<String, Id>);

#[derive(Default)]
struct Graph {
    resolved: Vec<Row>,
    installed: Vec<Row>,
}

fn row(package: Package, aliases: &[(&str, &str)]) -> Row {
    let aliases = aliases
        .iter()
        .map(|&(a, n)| (a.to_owned(), id(n)))
        .collect();
    (package, aliases)
}

fn inputs(rows: &[Row]) -> impl DoubleEndedIterator<Item = OpenInput<'_>> {
    rows.iter()
        .map(|(package, aliases)| OpenInput::manifest(package, aliases))
}

impl Graph {
    fn with(mut self, package: Package, aliases: &[(&str, &str)]) -> Self {
        self.resolved.push(row(package, aliases));
        self
    }

    fn with_row(mut self, row: Row) -> Self {
        self.resolved.push(row);
        self
    }

    fn installed(mut self, row: Row) -> Self {
        self.installed.push(row);
        self
    }

    fn resolve(&self) -> Result<BTreeMap<Id, OpenTarget>, String> {
        resolve_open_targets(inputs(&self.resolved), inputs(&self.installed))
    }

    fn reversed(&self) -> Result<BTreeMap<Id, OpenTarget>, String> {
        resolve_open_targets(inputs(&self.resolved).rev(), inputs(&self.installed).rev())
    }
}

fn graph() -> Graph {
    Graph::default()
}

#[test]
fn two_clients_bind_one_driver_separately_in_either_order() {
    let driver = || package("local/proc", r#"("client", Open)"#, DRIVER);
    let graph = graph()
        .with(
            package("local/one", "", &selects("local/proc", "Clock")),
            &[],
        )
        .with(driver(), &[("util", "local/util")])
        .with(package("local/util", "", ""), &[])
        .with(
            package("local/two", "", &selects("local/proc", "")),
            &[("util", "local/util")],
        );
    let targets = graph.resolve().unwrap();
    let expected = BTreeMap::from([
        (
            id("local/one"),
            OpenTarget {
                client: id("local/one"),
                driver: id("local/proc"),
                alias: "client".into(),
                ceiling: capability_mask("Clock").unwrap(),
            },
        ),
        (
            id("local/two"),
            OpenTarget {
                client: id("local/two"),
                driver: id("local/proc"),
                alias: "client".into(),
                ceiling: 0,
            },
        ),
    ]);
    assert_eq!(targets, expected);
    assert_eq!(graph.reversed().unwrap(), expected);
}

#[test]
fn ambiguous_missing_and_self_targets_are_refused() {
    let driver = || package("local/proc", r#"("client", Open)"#, DRIVER);
    let app = || package("local/app", "", &selects("local/proc", ""));
    for (graph, expected) in [
        (
            graph().with(app(), &[]),
            "local/app@1: program.driver: local/proc@1 is not among the resolved packages",
        ),
        (
            graph()
                .with(app(), &[])
                .with(package("local/proc", "", ""), &[]),
            "local/proc@1 declares no Open dependency and is not a driver",
        ),
        (
            graph().with(package("local/app", "", &selects("local/app", "")), &[]),
            "a package cannot select itself",
        ),
        (
            // An ordinary dependency on a driver, from a package that selects nothing.
            graph()
                .with(app(), &[])
                .with(driver(), &[])
                .with(package("local/lib", "", ""), &[("proc", "local/proc")]),
            "local/lib@1: dependencies.proc: local/proc@1 is a driver",
        ),
        (
            graph()
                .with(app(), &[])
                .with(driver(), &[("app", "local/app")]),
            "local/proc@1 already binds local/app@1 as app",
        ),
    ] {
        for result in [graph.resolve(), graph.reversed()] {
            let error = result.err().unwrap();
            assert!(error.contains(expected), "{error}");
        }
    }
}

#[test]
fn a_workspace_path_selection_reaches_the_selected_member() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(MANIFEST, r#"pkg_v1.Workspace(members: ["app", "proc"])"#);
    write("app/main.hirsel", "pub fn process(n: u64) -> u64 { n }\n");
    write("proc/main.hirsel", "pub fn main() {}\n");
    write(
        &format!("proc/{MANIFEST}"),
        &format!(
            r#"pkg_v1.Package(name: "local/proc", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1,
                sources: [("main.hirsel", "main")], dependencies: [("client", Open)]{DRIVER})"#
        ),
    );
    let app = |path: &str| {
        format!(
            r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1,
                sources: [("main.hirsel", "main")], dependencies: [],
                program: Some(Program(grants: Some([]), driver: Some(Path(package: "local/proc",
                    major: 1, path: "{path}", authority: [Clock])))))"#
        )
    };
    let open = |path: &str| {
        write(&format!("app/{MANIFEST}"), &app(path));
        let workspace = super::Workspace::discover(&dir.path().join("app"))
            .unwrap()
            .unwrap();
        (workspace.open_targets([]), workspace)
    };
    let (targets, workspace) = open("../proc");
    let target = &targets.unwrap()[&id("local/app")];
    assert_eq!(target.driver, id("local/proc"));
    assert_eq!(target.alias, "client");
    // The selection is not part of the application's library content.
    let root = |workspace: &super::Workspace| {
        let member = &workspace.members[&id("local/app")];
        member.content.inventory().unwrap().encode().unwrap().0
    };
    let selecting = root(&workspace);
    write(
        &format!("app/{MANIFEST}"),
        &app("../proc").replace(
            r#", driver: Some(Path(package: "local/proc",
                    major: 1, path: "../proc", authority: [Clock]))"#,
            "",
        ),
    );
    let plain = super::Workspace::discover(&dir.path().join("app"))
        .unwrap()
        .unwrap();
    assert!(plain.members[&id("local/app")].package.driver.is_none());
    assert_eq!(root(&plain), selecting);
    let error = open("../app").0.err().unwrap();
    assert!(
        error.contains("program.driver: ../app is not local/proc@1"),
        "{error}"
    );
}

/// A package the running toolchain supplies, other than the two it binds everywhere.
fn toolchain_package() -> (&'static str, u32) {
    hirsel_bundled::TOOLCHAIN
        .iter()
        .map(|&((name, major), _)| (name, major))
        .find(|(name, _)| !matches!(*name, "core" | "std"))
        .expect("the toolchain supplies a package")
}

/// A driver manifest of any identity, as an installed release would read.
fn driver_named(name: &str, major: u32, min_hirsel: &str) -> Package {
    let text = format!(
        r#"pkg_v1.Package(name: "{name}", version: "{major}.0.0", min_hirsel: "{min_hirsel}",
            charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("client", Open)],
            program: Some(Program(entry: Some(Hosted(key: "serve", produce: Some("client.configure"))),
                exports: Some([("serve", Export(role: Host, function: "serve"))]))))"#
    );
    Manifest::parse(text.as_bytes(), Path::new("hirsel.hcfg"))
        .unwrap()
        .package
        .unwrap()
}

fn selecting(binding: &str) -> Package {
    package(
        "local/app",
        "",
        &format!(", program: Some(Program(grants: Some([]), driver: Some({binding})))"),
    )
}

#[test]
fn an_installed_toolchain_or_published_driver_binds_its_client() {
    let (name, major) = toolchain_package();
    let toolchain = || driver_named(name, major, "");
    let tool_id = Id {
        name: name.into(),
        major,
    };
    let app = || {
        selecting(&format!(
            r#"Toolchain(package: "{name}", major: {major}, authority: [Clock])"#
        ))
    };
    let expected = |driver: &Id| OpenTarget {
        client: id("local/app"),
        driver: driver.clone(),
        alias: "client".into(),
        ceiling: capability_mask("Clock").unwrap(),
    };
    // Not a package of the resolution: the installed driver supplies it.
    let installed_tool = graph().with(app(), &[]).installed(row(toolchain(), &[]));
    for targets in [installed_tool.resolve(), installed_tool.reversed()] {
        assert_eq!(targets.unwrap()[&id("local/app")], expected(&tool_id));
    }
    // A resolved package of the same identity, built from source, wins over
    // the installed copy, which is then not consulted at all.
    let source = graph()
        .with(app(), &[])
        .with(toolchain(), &[])
        .installed(row(package_named(name, major), &[]));
    assert_eq!(
        source.resolve().unwrap()[&id("local/app")],
        expected(&tool_id)
    );
    // An installed driver is a driver for the ordinary-dependency refusal too.
    let lib = package("local/lib", "", "");
    let error = installed_tool
        .with_row((lib, BTreeMap::from([("tool".to_owned(), tool_id.clone())])))
        .resolve()
        .err()
        .unwrap();
    assert!(error.contains("dependencies.tool:"), "{error}");
    assert!(error.contains("is a driver"), "{error}");

    let published_id = Id {
        name: "example.test/team/proc".into(),
        major: 2,
    };
    let published = |major: u32| {
        selecting(&format!(
            r#"Published(package: "example.test/team/proc", major: {major}, root: "sha256:{}", locator: Store, authority: [Clock])"#,
            "ab".repeat(32)
        ))
    };
    let installed = row(driver_named(&published_id.name, 2, "0.5.0"), &[]);
    let installed_release = graph().with(published(2), &[]).installed(installed.clone());
    assert_eq!(
        installed_release.resolve().unwrap()[&id("local/app")],
        expected(&published_id)
    );
    // The installed release must be the selected identity exactly.
    for refused in [
        graph().with(published(3), &[]).installed(installed),
        graph().with(app(), &[]),
    ] {
        let error = refused.resolve().err().unwrap();
        assert!(
            error.contains("is neither resolved nor an installed driver"),
            "{error}"
        );
    }
    // A workspace path selection never resolves to an installed copy.
    let error = graph()
        .with(package("local/app", "", &selects("local/proc", "")), &[])
        .installed(row(driver_named("local/proc", 1, "0.5.0"), &[]))
        .resolve()
        .err()
        .unwrap();
    assert!(
        error.contains("local/proc@1 is not among the resolved packages"),
        "{error}"
    );
    // An installed package that is not a driver is refused as one.
    let error = graph()
        .with(published(2), &[])
        .installed(row(package_named("example.test/team/proc", 2), &[]))
        .resolve()
        .err()
        .unwrap();
    assert!(error.contains("declares no Open dependency"), "{error}");
}

/// A plain library of any identity.
fn package_named(name: &str, major: u32) -> Package {
    let min = if crate::package_content::toolchain_major(name).is_some() {
        ""
    } else {
        "0.5.0"
    };
    let text = format!(
        r#"pkg_v1.Package(name: "{name}", version: "{major}.0.0", min_hirsel: "{min}",
            charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])"#
    );
    Manifest::parse(text.as_bytes(), Path::new("hirsel.hcfg"))
        .unwrap()
        .package
        .unwrap()
}

#[test]
fn closed_example_accepts_matching_path_driver_and_refuses_mismatches() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let driver_manifest = r#"pkg_v1.Package(
        name: "acme.example/widget_driver",
        version: "1.0.0",
        min_hirsel: "0.6.0",
        charge: ChargeV1,
        sources: [("main.hirsel", "widget_driver")],
        dependencies: [("client", Open)],
        program: Some(Program(
            entry: Some(ExportsOnly),
            exports: Some([("invoke", Export(role: Host, module: Some("widget_driver"), function: "invoke"))]),
        )),
    )"#;
    write("driver/hirsel.hcfg", driver_manifest);
    write(
        "driver/main.hirsel",
        "pub fn invoke(n: u64) -> u64 { client.compute(n) }\n",
    );

    let example_manifest = |name: &str, driver_expr: &str| {
        format!(
            r#"pkg_v1.Package(
                name: "{name}",
                version: "1.0.0",
                min_hirsel: "0.6.0",
                charge: ChargeV1,
                sources: [("main.hirsel", "example_client")],
                dependencies: [],
                program: Some(Program(grants: Some([]){driver_expr})),
            )"#
        )
    };
    let driver_id = id("acme.example/widget_driver");
    let example_id = id("acme.example/widget_driver_example");

    // Nested standalone example inside driver/fixtures/example_client selecting Path("../..").
    write(
        "driver/fixtures/example_client/hirsel.hcfg",
        &example_manifest(
            "acme.example/widget_driver_example",
            r#", driver: Some(Path(package: "acme.example/widget_driver", major: 1, path: "../..", authority: [Clock]))"#,
        ),
    );
    write(
        "driver/fixtures/example_client/main.hirsel",
        "pub fn compute(n: u64) -> u64 { n }\n",
    );
    let mut ws = super::Workspace::discover_pack(&dir.path().join("driver"))
        .unwrap()
        .unwrap();
    let added = ws
        .add_closed_example(
            &dir.path().join("driver/fixtures/example_client"),
            &driver_id,
        )
        .unwrap();
    assert_eq!(added, example_id);
    let target = ws.open_target(&added, []).unwrap().unwrap();
    assert_eq!(target.client, example_id);
    assert_eq!(target.driver, driver_id);
    assert_eq!(target.alias, "client");
    assert_eq!(target.ceiling, capability_mask("Clock").unwrap());

    // Sibling standalone example outside the driver directory selecting Path("../driver").
    write(
        "sibling_example/hirsel.hcfg",
        &example_manifest(
            "acme.example/sibling_example",
            r#", driver: Some(Path(package: "acme.example/widget_driver", major: 1, path: "../driver", authority: []))"#,
        ),
    );
    write(
        "sibling_example/main.hirsel",
        "pub fn compute(n: u64) -> u64 { n }\n",
    );
    let mut ws = super::Workspace::discover_pack(&dir.path().join("driver"))
        .unwrap()
        .unwrap();
    let sibling_id = ws
        .add_closed_example(&dir.path().join("sibling_example"), &driver_id)
        .unwrap();
    let sibling_target = ws.open_target(&sibling_id, []).unwrap().unwrap();
    assert_eq!(sibling_target.driver, driver_id);
    assert_eq!(sibling_target.alias, "client");

    // Refusal 1: Path pointing to a different directory (even with identical driver manifest).
    write("other_driver/hirsel.hcfg", driver_manifest);
    write(
        "other_driver/main.hirsel",
        "pub fn invoke(n: u64) -> u64 { client.compute(n) }\n",
    );
    write(
        "wrong_path/hirsel.hcfg",
        &example_manifest(
            "acme.example/wrong_path",
            r#", driver: Some(Path(package: "acme.example/widget_driver", major: 1, path: "../other_driver", authority: []))"#,
        ),
    );
    write(
        "wrong_path/main.hirsel",
        "pub fn compute(n: u64) -> u64 { n }\n",
    );
    let mut ws = super::Workspace::discover_pack(&dir.path().join("driver"))
        .unwrap()
        .unwrap();
    let err = ws
        .add_closed_example(&dir.path().join("wrong_path"), &driver_id)
        .unwrap_err();
    assert!(
        err.contains("does not point to acme.example/widget_driver@1"),
        "{err}"
    );

    // Refusal 2: Path with absolute path to the driver directory.
    let abs_driver = dir
        .path()
        .join("driver")
        .to_string_lossy()
        .replace('\\', "/");
    write(
        "abs_path/hirsel.hcfg",
        &example_manifest(
            "acme.example/abs_path",
            &format!(
                r#", driver: Some(Path(package: "acme.example/widget_driver", major: 1, path: "{abs_driver}", authority: []))"#,
            ),
        ),
    );
    write(
        "abs_path/main.hirsel",
        "pub fn compute(n: u64) -> u64 { n }\n",
    );
    let mut ws = super::Workspace::discover_pack(&dir.path().join("driver"))
        .unwrap()
        .unwrap();
    let err = ws
        .add_closed_example(&dir.path().join("abs_path"), &driver_id)
        .unwrap_err();
    assert!(
        err.contains("does not point to acme.example/widget_driver@1"),
        "{err}"
    );

    // Refusal 3: Path naming a different package or major, or missing program.driver.
    for (case, expr) in [
        (
            "wrong_name",
            r#", driver: Some(Path(package: "acme.example/other_driver", major: 1, path: "../driver", authority: []))"#,
        ),
        (
            "wrong_major",
            r#", driver: Some(Path(package: "acme.example/widget_driver", major: 2, path: "../driver", authority: []))"#,
        ),
        ("no_driver", ""),
    ] {
        write(
            &format!("{case}/hirsel.hcfg"),
            &example_manifest(&format!("acme.example/{case}"), expr),
        );
        write(
            &format!("{case}/main.hirsel"),
            "pub fn compute(n: u64) -> u64 { n }\n",
        );
        let mut ws = super::Workspace::discover_pack(&dir.path().join("driver"))
            .unwrap()
            .unwrap();
        let err = ws
            .add_closed_example(&dir.path().join(case), &driver_id)
            .unwrap_err();
        assert!(
            err.contains("must select acme.example/widget_driver@1 with program.driver: Toolchain(...) or Path(...)"),
            "{case}: {err}"
        );
    }

    // Refusal 4: Non-driver package given --closed-example.
    write(
        "plain/hirsel.hcfg",
        r#"pkg_v1.Package(
            name: "acme.example/plain_lib",
            version: "1.0.0",
            min_hirsel: "0.6.0",
            charge: ChargeV1,
            sources: [("main.hirsel", "plain_lib")],
            dependencies: [],
        )"#,
    );
    write("plain/main.hirsel", "pub fn answer() -> u64 { 1u64 }\n");
    let mut ws = super::Workspace::discover_pack(&dir.path().join("plain"))
        .unwrap()
        .unwrap();
    let err = ws
        .add_closed_example(
            &dir.path().join("sibling_example"),
            &id("acme.example/plain_lib"),
        )
        .unwrap_err();
    assert!(
        err.contains("acme.example/plain_lib@1 declares no Open dependency and is not a driver"),
        "{err}"
    );
}
