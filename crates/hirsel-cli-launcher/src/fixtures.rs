use std::path::Path;

pub fn pin_library(workspace: &Path, member: &str, store: &Path) {
    use hirsel_pkg::package_content::{Content, Id, Source};
    use hirsel_pkg::package_store::PackageStore;

    let content = Content {
        id: Id {
            name: "fixture.test/colors".into(),
            major: 1,
        },
        version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 4, 4),
        files: [(
            "colors.hirsel".into(),
            Source {
                module: vec!["colors".into()],
                bytes: "pub fn red() -> u64 { 1u64 }\n".into(),
            },
        )]
        .into(),
        bindings: Default::default(),
        comptime: Default::default(),
        foreign: Default::default(),
        assets: Default::default(),
        extension: Default::default(),
    };
    let (root, bytes) = content.inventory().unwrap().encode().unwrap();
    PackageStore::new(Some(store.to_owned()))
        .unwrap()
        .install_entry(root, &bytes)
        .unwrap();
    let path = workspace.join(member).join("hirsel.hcfg");
    let text = std::fs::read_to_string(&path).unwrap();
    let pin = format!(
        r#"dependencies: [("colors", Published(package: "fixture.test/colors", major: 1, root: "{root}", locator: Store, authority: []))]"#
    );
    assert!(text.contains("dependencies: []"));
    std::fs::write(path, text.replace("dependencies: []", &pin)).unwrap();
}

pub fn lock_workspace(compiler: &Path, workspace: &Path, store: &Path) {
    let output = std::process::Command::new(compiler)
        .current_dir(workspace)
        .args(["lock", ".", "--offline", "--package-store"])
        .arg(store)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
