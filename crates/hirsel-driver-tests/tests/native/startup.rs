use crate::support::{native_options, source_request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{Driver, Meter, native::Backend, package};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::{assert_not_started, host_triple, record_runtime, test_cc};
use std::path::Path;
use std::process::Command;

fn startup_refusals(backend: Backend) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let effects = dir.path().join("effects");
    std::fs::create_dir(&effects).unwrap();
    let mut options = native_options(backend, dir.path());
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let source = r#"pub fn main(files: Dir, output: Stdout) -> Result[(), Exit] waits {
        let f = result.unwrap(host.open(files, "effect", CreateNew));
        result.unwrap(host.close(take f));
        result.unwrap(stdout.write(output, "entered\n"));
        Ok(())
    }"#;
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{}",
        serde_json::to_string(&(
            product.machine_diagnostics().unwrap(),
            product.machine_incomplete().unwrap()
        ))
        .unwrap()
    );

    let three = r#"pub fn main(files: Dir, key: Secret[Bytes], output: Stdout) -> Result[(), Exit] waits {
        result.unwrap(stdout.write(output, "entered\n"));
        Ok(())
    }"#;
    let mut request = source_request(three, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let three = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(three.accepted());
    options.directories = vec![];
    options.grant_mask = 0;
    options.output = dir.path().join("missing-three");
    let built = three.build(&entry, &options).unwrap();
    assert_not_started(
        &Command::new(built.executable).output().unwrap(),
        "not started: grant `Dir` for parameter `files` is not in the run's configuration; pass --dir PATH\n\
         not started: grant `Secret` for parameter `key` is not in the run's configuration; for example, pass --grant 'Secret:key=env:APP_KEY verify'\n\
         not started: grant `Stdout` for parameter `output` is not in the run's configuration; pass --grant Stdout\n",
    );

    let kind = |name| 1 << hirsel_pkg::grant::kind(name).unwrap();
    let serving = r#"pub fn main(key: Secret[Bytes], output: Stdout) -> Result[(), Exit] waits {
        result.unwrap(stdout.write(output, "entered\n"))
        Ok(())
    }"#;
    let mut request = source_request(serving, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let serving = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(serving.accepted());
    let absent = "HIRSEL_ABSENT_SERVING_KEY";
    options.grant_mask = kind("Stdout");
    options.secret_grants =
        vec![hirsel_core_net::SecretGrant::new("key", &format!("env:{absent}"), "verify").unwrap()];
    options.output = dir.path().join("secret-absent");
    let built = serving.build(&entry, &options).unwrap();
    assert_not_started(
        &Command::new(&built.executable)
            .env_remove(absent)
            .output()
            .unwrap(),
        &format!(
            "not started: grant `key` [secret] source environment variable `{absent}` is not set\n"
        ),
    );
    let described = Command::new(&built.executable)
        .args(["--hirsel-describe", "--hirsel-n-place=1"])
        .env_remove(absent)
        .output()
        .unwrap();
    assert_eq!(described.status.code(), Some(102), "{described:?}");
    assert_eq!(described.stderr, b"run stop: DescribeCapability\n");
    assert!(described.stdout.is_empty());

    let source = |n| format!("env:HIRSEL_DUPLICATE_KEY_{n}");
    let grant = |n| hirsel_core_net::SecretGrant::new("key", &source(n), "verify").unwrap();
    options.secret_grants = vec![grant(1), grant(2)];
    options.output = dir.path().join("secret-twice");
    let refused = serving.build(&entry, &options).err().map(|e| e.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("entry: Secret grants must name distinct Secret parameters")
    );
    assert!(!options.output.exists());
    options.secret_grants = vec![grant(1)];
    options.output = dir.path().join("secret-once");
    serving.build(&entry, &options).unwrap();
    options.secret_grants.clear();

    let host_target = hirsel_core_layout::Target::from_triple(host_triple()).unwrap();
    let launcher = match host_target.os() {
        hirsel_core_layout::Os::Linux => {
            let launcher_source = dir.path().join("host.c");
            let launcher = dir.path().join("host");
            std::fs::write(&launcher_source, include_str!("deny_openat2.c")).unwrap();
            let compiled = Command::new(test_cc())
                .args(["-std=c11", "-O0"])
                .arg(&launcher_source)
                .arg("-o")
                .arg(&launcher)
                .output()
                .unwrap();
            assert!(
                compiled.status.success(),
                "{}",
                String::from_utf8_lossy(&compiled.stderr)
            );
            options.output = dir.path().join("unavailable-dir");
            options.directories = vec![effects.display().to_string()];
            options.grant_mask = 1 << 4;
            let built = product.build(&entry, &options).unwrap();
            assert_not_started(
                &Command::new(&launcher)
                    .arg(built.executable)
                    .output()
                    .unwrap(),
                "not started: Dir requires openat2 (Linux 5.6 or later, permitted by the sandbox)\n",
            );
            assert_eq!(std::fs::read_dir(&effects).unwrap().count(), 0);
            Some(launcher)
        }
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => None,
    };

    let source = r#"pub fn main(output: Stdout) -> Result[(), Exit] waits {
        result.unwrap(stdout.write(output, "entered\n"));
        Ok(())
    }"#;
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted());
    options.directories.clear();
    options.grant_mask = 1 << 4;
    for limit in [0, 287] {
        options.root_limit = limit;
        options.output = dir.path().join(format!("limit-{limit}"));
        let built = product.build(&entry, &options).unwrap();
        assert_not_started(
            &Command::new(built.executable).output().unwrap(),
            "not started: the root limit is below main's startup charge of 288 bytes\n",
        );
    }
    options.root_limit = 288;
    options.output = dir.path().join("no-dir");
    let built = product.build(&entry, &options).unwrap();
    let output = match &launcher {
        Some(launcher) => Command::new(launcher).arg(&built.executable).output(),
        None => Command::new(&built.executable).output(),
    }
    .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, b"entered\n");
    assert!(output.stderr.is_empty());
    assert_eq!(std::fs::read_dir(&effects).unwrap().count(), 0);

    if let Some(launcher) = launcher {
        options.runtime = record_runtime(&root);
        options.recording = true;
        options.output = dir.path().join("no-dir-recorded");
        let built = product.build(&entry, &options).unwrap();
        let tape = effects.join("run.tape");
        assert_not_started(
            &Command::new(launcher)
                .arg(built.executable)
                .env("HIRSEL_RECORD", &tape)
                .output()
                .unwrap(),
            "tape: the tape directory requires openat2 (Linux 5.6 or later, permitted by the sandbox)\n",
        );
        assert_eq!(std::fs::read_dir(effects).unwrap().count(), 0);
    }
}
fn installed_dir_moves_with_its_image(backend: Backend) {
    use hirsel_core_ids::launch::{INSTALLED_DIR_MARKER, READ_ONLY_DIR_PREFIX, installed_dir_slot};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut options = native_options(backend, dir.path());
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let source = r#"pub fn main(assets: Dir, output: Stdout) -> Result[(), Exit] waits {
        let mut file = result.unwrap(host.open(assets, "a.txt", Read))
        let mut data: Bytes = list.with_capacity(64)
        let _ = result.unwrap(host.read(mut file, mut data))
        result.unwrap(host.close(take file))
        result.unwrap(stdout.write_bytes(output, data))
        Ok(())
    }"#;
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted());
    options.grant_mask = 1 << hirsel_pkg::grant::kind("Stdout").unwrap();
    let mut bundle = |name: &str, slot: String| {
        options.directories = vec![slot];
        options.output = dir.path().join(format!("{name}.out"));
        let built = product.build(&entry, &options).unwrap();
        let staged = dir.path().join(format!("{name}.staged"));
        std::fs::create_dir_all(staged.join("assets")).unwrap();
        std::fs::copy(&built.executable, staged.join("app")).unwrap();
        std::fs::write(staged.join("assets/a.txt"), format!("{name} asset\n")).unwrap();
        let moved = dir.path().join(format!("{name}.moved"));
        std::fs::rename(&staged, &moved).unwrap();
        moved
    };
    let run = |image: &Path| Command::new(image).current_dir("/").output().unwrap();

    for (name, path, reason) in [
        (
            "parent",
            "../outside",
            "leaves the installation through `.` or `..`",
        ),
        (
            "absolute",
            "/tmp",
            "is absolute; an installed path is relative to the installation root",
        ),
    ] {
        assert!(installed_dir_slot(path).is_err());
        let moved = bundle(
            name,
            format!("{READ_ONLY_DIR_PREFIX}{INSTALLED_DIR_MARKER}{path}"),
        );
        let shown = match path.strip_prefix('/') {
            Some(_) => format!("`{path}`"),
            None => format!("`{path}` (/{path})"),
        };
        assert_not_started(
            &run(&moved.join("app")),
            &format!("not started: installed directory grant {shown}: {reason}\n"),
        );
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn installed_dir_moves_with_its_image_cranelift() {
    installed_dir_moves_with_its_image(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn prog3_startup_refusals_cranelift() {
    startup_refusals(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn prog3_startup_refusals_llvm() {
    startup_refusals(Backend::Llvm);
}
