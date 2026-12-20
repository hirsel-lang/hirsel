use std::path::Path;

/// Publish a one-module library into `store` through the compiler's own `pack`
/// and pin it into `member`'s manifest.
pub fn pin_library(compiler: &Path, workspace: &Path, member: &str, store: &Path) {
    let scratch = store.parent().unwrap();
    let library = scratch.join("colors-library");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(
        library.join("hirsel.hcfg"),
        "pkg_v1.Package(name: \"fixture.test/colors\", version: \"1.0.0\", min_hirsel: \"0.6.0\", charge: ChargeV1, sources: [(\"colors.hirsel\", \"colors\")], dependencies: [],)\n",
    )
    .unwrap();
    std::fs::write(
        library.join("colors.hirsel"),
        "pub fn red() -> u64 { 1u64 }\n",
    )
    .unwrap();
    let output = std::process::Command::new(compiler)
        .current_dir(scratch)
        .arg("pack")
        .arg(&library)
        .arg("--output")
        .arg(scratch.join("colors.hpkg"))
        .arg("--package-store")
        .arg(store)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let root = stdout.split_whitespace().last().unwrap();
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
