//! APP-5 laws for `hirsel build --member` over a real toolchain installation: each member's
//! image is compiled by the installation's own compiler, with the member's entry and grants.
use super::PackageLaw;
use super::dev_laws::place_starter::installed;
use hirsel_driver_fixtures::{PACKAGE_X, PACKAGE_X_SOURCE};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const STD: &str = r#"dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))]"#;

fn package(law: &PackageLaw, dir: &str, name: &str, sources: &str, fields: &str) {
    law.write(
        &format!("{dir}/hirsel.hcfg"),
        format!(
            r#"pkg_v1.Package(name: "local/{name}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [{sources}], {fields})"#
        ),
    );
}

fn build(hirsel: &Path, law: &PackageLaw, args: &[&str]) -> Output {
    Command::new(hirsel)
        .arg("build")
        .args(args)
        .current_dir(law.dir.path())
        .env("XDG_CACHE_HOME", law.path("cache"))
        .env("HIRSEL_NO_RESIDENT", "1")
        .output()
        .unwrap()
}

fn report(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The installation root of a built program, as its bundle manifest names it.
fn root(out: &Path, key: &str) -> PathBuf {
    use hirsel_core_layout::Os;
    let root = match hirsel_core_driver::host::HOST_TARGET.os() {
        Os::Macos => out.join(format!("{key}.app/Contents/MacOS")),
        Os::Linux | Os::Ios => out.join(key),
    };
    assert!(root.join("bundle.json").is_file(), "{}", root.display());
    root
}

/// A member placed at a named function builds that function: its image never needs a grant
/// only the package's default entry asks for, and the default entry still asks for it.
#[test]
fn named_entry_member_builds_its_own_function() {
    let law = PackageLaw::new();
    let hirsel = installed(&law);
    package(
        &law,
        ".",
        "split",
        r#"("main.hirsel", "main"), ("front.hirsel", "front")"#,
        "dependencies: []",
    );
    law.write(
        "main.hirsel",
        "pub fn main(data: Dir) -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "front.hirsel",
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "app.hirsel",
        r#"pub fn compose() -> app.App {
    let root = app.program("main", ".")
    let front = app.place_entry("front", ".", "front.main")
    app.new("split", [app.entry(root), app.host(front)])
}
"#,
    );
    let front = build(
        &hirsel,
        &law,
        &[".", "--member", "front", "-o", "front-out"],
    );
    assert!(front.status.success(), "{}", report(&front));
    let main = build(&hirsel, &law, &[".", "--member", "main", "-o", "main-out"]);
    assert!(!main.status.success(), "{}", report(&main));
    assert!(report(&main).contains("data"), "{}", report(&main));
}

/// A member placed at a named function takes, of its package's program grants, only those
/// its parameters ask for, and still refuses when one it asks for is not granted.
#[test]
fn named_entry_member_takes_only_its_parameters_program_grants() {
    let law = PackageLaw::new();
    let hirsel = installed(&law);
    package(
        &law,
        ".",
        "split",
        r#"("main.hirsel", "main"), ("front.hirsel", "front"), ("timer.hirsel", "timer")"#,
        "dependencies: [], program: Some(Program(grants: Some([Random, Stdout])))",
    );
    law.write(
        "main.hirsel",
        "pub fn main(rng: Random) -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "front.hirsel",
        "pub fn main(out: Stdout) -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "timer.hirsel",
        "pub fn main(clock: Clock) -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "app.hirsel",
        r#"pub fn compose() -> app.App {
    let root = app.program("main", ".")
    let front = app.place_entry("front", ".", "front.main")
    let timer = app.place_entry("timer", ".", "timer.main")
    app.new("split", [app.entry(root), app.host(front), app.host(timer)])
}
"#,
    );
    let front = build(
        &hirsel,
        &law,
        &[".", "--member", "front", "-o", "front-out"],
    );
    assert!(front.status.success(), "{}", report(&front));
    let timer = build(
        &hirsel,
        &law,
        &[".", "--member", "timer", "-o", "timer-out"],
    );
    assert!(!timer.status.success(), "{}", report(&timer));
    assert!(report(&timer).contains("clock"), "{}", report(&timer));
}

/// A member placed at a named function binds, of its package's program grants, exactly those
/// its App grant ceiling names: never another entry's directory, though both bind a `Dir`
/// parameter and the other directory comes first in the manifest.
#[test]
fn named_entry_member_binds_only_its_ceiling_directories() {
    let law = PackageLaw::new();
    let hirsel = installed(&law);
    let (wide, narrow) = (law.path("wide"), law.path("narrow"));
    let (wide, narrow) = (wide.to_str().unwrap(), narrow.to_str().unwrap());
    package(
        &law,
        ".",
        "shared",
        r#"("main.hirsel", "main"), ("reader.hirsel", "reader")"#,
        &format!(
            r#"{STD}, program: Some(Program(grants: Some([Dir("{wide}"), ReadOnlyDir("{narrow}")])))"#
        ),
    );
    law.write(
        "main.hirsel",
        "pub fn main(wide: Dir, narrow: Dir) -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "reader.hirsel",
        r#"pub fn main(conf: Dir) -> Result[(), Exit] waits {
    let mut data: Bytes = list.new()
    let Ok(()) = std.file.read(conf, mut data, "conf.txt") else { return Error(Exit(status: 3u8)) }
    if data != b"narrow" {
        return Error(Exit(status: 4u8))
    }
    Ok(())
}
"#,
    );
    law.write("wide/conf.txt", "wide");
    law.write("narrow/conf.txt", "narrow");
    law.write(
        "app.hirsel",
        format!(
            r#"pub fn compose() -> app.App {{
    let root = app.program("main", ".")
    let reader = app.program_entry("reader", ".", "reader.main")
    app.new("split", [app.entry(root), app.entry(reader), app.program_grants(reader, ["ReadOnlyDir(\"{narrow}\")"])])
}}
"#
        ),
    );
    let built = build(&hirsel, &law, &[".", "--member", "reader", "-o", "out"]);
    assert!(built.status.success(), "{}", report(&built));
    let ran = Command::new(root(&law.path("out"), "reader").join("reader"))
        .current_dir("/")
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", report(&ran));
}

/// A member's image resolves the bundling command's locked dependencies from its explicit
/// package store, with no private store under `HOME` or XDG to fall back on.
#[test]
fn member_image_resolves_from_the_explicit_package_store() {
    let law = PackageLaw::new();
    let hirsel = installed(&law);
    law.library("jx", "fixture.test/json", "1.0.0", PACKAGE_X_SOURCE, "");
    std::fs::create_dir_all(law.path("app/vendor")).unwrap();
    law.fixture("jx", "app/vendor/jx.hpkg");
    law.app(
        "app",
        &format!(
            r#"dependencies: [("json", Published(package: "fixture.test/json", major: 1, root: "{PACKAGE_X}", locator: Archive("vendor/jx.hpkg"), authority: []))],"#
        ),
    );
    law.write(
        "app/main.hirsel",
        "pub fn main() -> Result[(), Exit] {\n    if json.version() == 1u64 { Ok(()) } else { Error(Exit(status: 3u8)) }\n}\n",
    );
    law.write(
        "app/app.hirsel",
        r#"pub fn compose() -> app.App {
    let main = app.program("main", ".")
    app.new("stored", [app.entry(main)])
}
"#,
    );
    PackageLaw::pass(law.run(&["lock", "app"]));
    std::fs::remove_file(law.path("app/vendor/jx.hpkg")).unwrap();
    let mut command = Command::new(&hirsel);
    command
        .args([
            "build",
            "app",
            "--member",
            "main",
            "-o",
            "out",
            "--package-store",
        ])
        .arg(law.path("packages"))
        .args(["--locked", "--offline"])
        .current_dir(law.dir.path())
        .env("HIRSEL_NO_RESIDENT", "1");
    for (variable, dir) in [
        ("HOME", "home"),
        ("XDG_CACHE_HOME", "xdg/cache"),
        ("XDG_DATA_HOME", "xdg/data"),
        ("XDG_CONFIG_HOME", "xdg/config"),
    ] {
        std::fs::create_dir_all(law.path(dir)).unwrap();
        command.env(variable, law.path(dir));
    }
    let built = command.output().unwrap();
    assert!(built.status.success(), "{}", report(&built));
}

/// A program reads its declared assets from the bundle wherever the bundle is moved and
/// whatever directory it starts from, though its manifest grants them as a `ReadOnlyDir`
/// beside the package.
#[test]
fn moved_program_bundle_reads_its_assets_from_any_directory() {
    let law = PackageLaw::new();
    let hirsel = installed(&law);
    law.write("hirsel.hcfg", r#"pkg_v1.Workspace(members: ["viewer"])"#);
    package(
        &law,
        "viewer",
        "viewer",
        r#"("main.hirsel", "main")"#,
        &format!(r#"{STD}, program: Some(Program(grants: Some([ReadOnlyDir("art")])))"#),
    );
    law.write(
        "viewer/main.hirsel",
        r#"pub fn main(art: Dir) -> Result[(), Exit] waits {
    let mut data: Bytes = list.new()
    let Ok(()) = std.file.read(art, mut data, "greeting.txt") else { return Error(Exit(status: 3u8)) }
    if data != b"asset contents" {
        return Error(Exit(status: 4u8))
    }
    Ok(())
}
"#,
    );
    law.write("viewer/art/greeting.txt", "asset contents");
    law.write(
        "app.hirsel",
        r#"pub fn compose() -> app.App {
    let viewer = app.program("viewer", "viewer")
    app.new("gallery", [app.entry(viewer), app.assets(viewer, "art", "viewer/art")])
}
"#,
    );
    let built = build(&hirsel, &law, &[".", "--member", "viewer", "-o", "out"]);
    assert!(built.status.success(), "{}", report(&built));
    let moved = law.path("moved");
    std::fs::rename(law.path("out"), &moved).unwrap();
    let ran = Command::new(root(&moved, "viewer").join("viewer"))
        .current_dir("/")
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", report(&ran));
}
