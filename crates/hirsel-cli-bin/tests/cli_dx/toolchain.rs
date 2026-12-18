use super::{Path, hirsel_bin, stderr, write_registration};
use std::process::Command;

#[test]
fn toolchain_diagnostics_corpus() {
    use serde_json::json;
    use std::fs;

    let installer = "curl -fsSL https://hirsel.ai/install.sh | sh";
    let dir = tempfile::tempdir().unwrap();
    let prefix = dir.path().canonicalize().unwrap();
    let compiler = prefix.join("hirsel");
    fs::copy(hirsel_bin(), &compiler).unwrap();
    let app = prefix.join("app");
    fs::create_dir(&app).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1,
    sources: [("main.hirsel", "main")], dependencies: [])"#,
    )
    .unwrap();
    fs::write(
        app.join("main.hirsel"),
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
    )
    .unwrap();
    let lock = || {
        let output = Command::new(&compiler)
            .current_dir(&app)
            .args(["lock", "."])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
    };
    lock();

    let mut mismatches = Vec::new();
    let mut refuse = |compiler: &Path, args: &[&str], expected: String| {
        let output = Command::new(compiler)
            .current_dir(&app)
            .env_remove("LLVM_SYS_231_PREFIX")
            .args(args)
            .output()
            .unwrap();
        let diagnostic = stderr(&output);
        let expected = format!("hirsel: {expected}\n");
        if output.status.code() != Some(2) || diagnostic != expected {
            mismatches.push(format!(
                "{args:?} exited {}\nexpected: {expected}actual: {diagnostic}",
                output.status
            ));
        }
    };
    let registration = prefix.join("hirsel-core-toolchain.json");
    let target = hirsel_core_driver::host::HOST_TARGET.triple();

    refuse(
        &compiler,
        &["add", "store@2"],
        format!(
            "no toolchain supplier for store@2 in {}. Install the Hirsel toolchain with `{installer}`.",
            prefix.display()
        ),
    );
    refuse(
        &compiler,
        &["fleet", "sim"],
        format!(
            "fleet sim needs the toolchain registration at {}. Install the Hirsel toolchain with `{installer}`, or pass a package directory.",
            registration.display()
        ),
    );
    refuse(
        &compiler,
        &["build", ".", "--target", "riscv64-unknown-linux-gnu"],
        "unsupported target `riscv64-unknown-linux-gnu`".into(),
    );
    refuse(
        &compiler,
        &["build", "."],
        format!(
            "no core runtime archive for {target}. Install the Hirsel toolchain with `{installer}`, or pass --runtime with a core runtime archive."
        ),
    );
    // Runtime selection precedes link selection. Supply the actual archive so
    // both link failures below exercise the link path.
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let core_runtime = workspace
        .join(std::env::var_os("HIRSEL_CORE_RT_ARCHIVE").unwrap())
        .canonicalize()
        .unwrap();
    let link_args = ["build", ".", "--runtime", core_runtime.to_str().unwrap()];
    refuse(
        &compiler,
        &link_args,
        format!(
            "no link driver for {target}. Install the Hirsel toolchain with `{installer}`, pass --cc /path/to/clang, or set LLVM_SYS_231_PREFIX to an LLVM 23.1 installation with bin/clang."
        ),
    );
    write_registration(
        &registration,
        json!([]),
        json!({ (target): "link/native.json" }),
    );
    refuse(
        &compiler,
        &link_args,
        format!(
            "the installed link recipe for {target} is missing at {}. Reinstall the Hirsel toolchain with `{installer}`.",
            prefix.join("link/native.json").display()
        ),
    );
    fs::create_dir(prefix.join("link")).unwrap();
    fs::write(prefix.join("link/native.json"), "{}").unwrap();
    let runtime = format!("runtime/{target}/{}/libhirsel_core_rt.a", "0".repeat(64));
    write_registration(
        &registration,
        json!([{
            "target": target, "observation": "none", "record": false, "embedded": false,
            "path": &runtime
        }]),
        json!({ (target): "link/native.json" }),
    );
    refuse(
        &compiler,
        &["build", "."],
        format!(
            "the installed core runtime archive for {target} is missing at {}. Reinstall the Hirsel toolchain with `{installer}`.",
            prefix.join(&runtime).display()
        ),
    );
    refuse(
        &compiler,
        &["fleet", "sim"],
        format!(
            "the installed fleet simulator is missing at {}. Reinstall the Hirsel toolchain with `{installer}`.",
            prefix.join("libexec/hirsel/fleet_sim").display()
        ),
    );
    fs::remove_file(&registration).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("store", Toolchain(package: "store", major: 1, authority: []))])"#,
    )
    .unwrap();
    lock();
    refuse(
        &compiler,
        &["check", "."],
        format!(
            "store@1 needs the toolchain registration at {}. Install the Hirsel toolchain with `{installer}`.",
            registration.display()
        ),
    );
    write_registration(&registration, json!([]), json!({}));
    refuse(
        &compiler,
        &["check", "."],
        format!(
            "the installed archive for store@1 is missing at {}. Restore the archive from the build that supplied this toolchain.",
            prefix.join("core-packages/store-1.hpkg").display()
        ),
    );

    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

    let version = hirsel_core_driver::installation::version().unwrap();
    let tag = format!("v{version}");
    let id = "12".repeat(16);
    let digest = "ab".repeat(32);
    let owned = prefix.join("standalone");
    let state = owned.join(".install");
    let generation = owned
        .join("toolchains")
        .join(&tag)
        .join(target)
        .join(&digest);
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&generation)
        .unwrap();
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    let installed = generation.join("hirsel");
    fs::hard_link(&compiler, &installed)
        .or_else(|_| fs::copy(&compiler, &installed).map(|_| ()))
        .unwrap();
    fs::set_permissions(&installed, fs::Permissions::from_mode(0o700)).unwrap();
    write_registration(
        &generation.join("hirsel-core-toolchain.json"),
        json!([]),
        json!({}),
    );

    let write = |path, value| {
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap();
        serde_json::to_writer(file, &value).unwrap();
    };
    write(state.join("owner.json"), json!({"v": 2, "install_id": id}));
    let key = hirsel_distribution::Digest::of(tag.as_bytes());
    write(
        state.join(format!("generation-{key}.json")),
        json!({
            "tag": tag, "archive": digest, "record": "32".repeat(32),
            "inventory": "34".repeat(32), "compiler_leases": true,
        }),
    );
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o400)
        .open(state.join(format!("lease-{digest}")))
        .unwrap();
    let compiler_hash = hirsel_distribution::Digest::of(&fs::read(&compiler).unwrap());
    write(
        generation.join("hirsel-build.json"),
        json!({
            "version": version,
            "commit": "1".repeat(40),
            "hirsel_sha256": compiler_hash,
        }),
    );
    write(
        generation.join("install-receipt.json"),
        json!({
            "v": 1, "product": "hirsel", "install_id": id, "method": "standalone",
            "installed_by": "install.sh", "version": version, "target": target,
            "archive_sha256": digest, "prefix": owned,
            "path": {"policy": "no-modify", "status": "skipped"}
        }),
    );
    refuse(
        &generation.join("hirsel"),
        &["add", "store@2"],
        format!(
            "no toolchain supplier for store@2 in {} (toolchain_sha256 {digest}). Install the Hirsel toolchain with `{installer}`.",
            generation.display()
        ),
    );

    // The generation starts a CLI helper only as the executable regular file
    // its authenticated inventory records; any other image never runs.
    let helper_src = prefix.join("helper-src");
    fs::create_dir(&helper_src).unwrap();
    fs::write(
        helper_src.join("hirsel.hcfg"),
        r#"pkg_v1.Package(
            name: "local/verified_helper",
            version: "1.0.0",
            min_hirsel: "0.6.0",
            charge: ChargeV1,
            sources: [("main.hirsel", "main")],
            dependencies: [],
            program: Some(Program(module: Some("main"), function: Some("main"), grants: Some([Stdout]))),
        )"#,
    )
    .unwrap();
    fs::write(
        helper_src.join("main.hirsel"),
        "pub fn main(out: Stdout) -> Result[(), Exit] waits {\n    let _ = stdout.write(out, \"verified-helper\\n\")\n    Ok(())\n}\n",
    )
    .unwrap();
    let built_helper = prefix.join("verified-helper");
    let libraries = workspace.join("core").canonicalize().unwrap();
    let build_helper = Command::new(hirsel_bin())
        .current_dir(&helper_src)
        .env("HIRSEL_NO_RESIDENT", "1")
        .env("XDG_CONFIG_HOME", prefix.join("helper-config"))
        .env("XDG_RUNTIME_DIR", prefix.join("helper-run"))
        .args([
            "build",
            ".",
            "--backend",
            "cranelift",
            "--runtime",
            core_runtime.to_str().unwrap(),
            "--libraries",
            libraries.to_str().unwrap(),
            "-o",
            built_helper.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(build_helper.status.success(), "{}", stderr(&build_helper));
    let recorded = fs::read(&built_helper).unwrap();
    let canary = prefix.join("fleet-sim-ran");
    let swap_canary = prefix.join("fleet-sim-swapped");
    let libexec = generation.join("libexec/hirsel");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&libexec)
        .unwrap();
    let helper = libexec.join("fleet_sim");
    let place = |image: &[u8]| {
        let _ = fs::remove_file(&helper);
        fs::write(&helper, image).unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
    };
    let inventory = serde_json::to_vec(&json!([{
        "path": "libexec/hirsel/fleet_sim", "kind": "file", "executable": 0o100,
        "sha256": hirsel_distribution::Digest::of(&recorded),
    }]))
    .unwrap();
    fs::DirBuilder::new()
        .mode(0o700)
        .create(state.join("inventories"))
        .unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(state.join("inventories").join(format!("{digest}.json")))
        .and_then(|mut file| std::io::Write::write_all(&mut file, &inventory))
        .unwrap();
    let history = state.join(format!("generation-{key}.json"));
    fs::remove_file(&history).unwrap();
    write(
        history,
        json!({
            "tag": tag, "archive": digest, "record": "32".repeat(32),
            "inventory": hirsel_distribution::Digest::of(&inventory), "compiler_leases": true,
        }),
    );
    let simulator = "fleet simulator: helper fleet_sim";
    let changed = format!("#!/bin/sh\ntouch '{}'\n", canary.display());
    place(changed.as_bytes());
    refuse(
        &installed,
        &["fleet", "sim"],
        format!("{simulator} differs from its generation inventory"),
    );
    fs::remove_file(&helper).unwrap();
    refuse(
        &installed,
        &["fleet", "sim"],
        format!("{simulator} is missing from its generation"),
    );
    assert!(!canary.exists(), "a refused helper ran");
    place(&recorded);
    let output = Command::new(&installed)
        .current_dir(&app)
        .args(["fleet", "sim"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"verified-helper\n");

    // Swap the member file after generation_helper hashes it and before exec:
    // the verified descriptor must run, never the swapped image at the path.
    let checked = hirsel_distribution::startup::generation_helper(&generation, "fleet_sim")
        .unwrap()
        .expect("managed generation helper");
    let swapped = format!(
        "#!/bin/sh\ntouch '{}'\nprintf 'swapped-helper\\n'\n",
        swap_canary.display()
    );
    place(swapped.as_bytes());
    let after_swap = checked.command().output().unwrap();
    assert!(after_swap.status.success(), "{}", stderr(&after_swap));
    assert!(
        !swap_canary.exists(),
        "swapped helper executed after hash validation"
    );
    assert_eq!(after_swap.stdout, b"verified-helper\n");
    let release_after_swap = hirsel_host_tools::release_command(checked.file(), checked.path())
        .output()
        .unwrap();
    assert!(
        release_after_swap.status.success(),
        "{}",
        stderr(&release_after_swap)
    );
    assert!(
        !swap_canary.exists(),
        "swapped helper executed via release_command after hash validation"
    );
    assert_eq!(release_after_swap.stdout, b"verified-helper\n");
    let control = Command::new(&helper).output().unwrap();
    assert!(control.status.success(), "{}", stderr(&control));
    assert!(swap_canary.exists(), "swap control did not create canary");

    // Managed-generation explain helper: missing, changed, wrong-target and verified fd exec.
    let explain_src =
        workspace.join(std::env::var_os("HIRSEL_EXPLAIN_HELPER").expect("explain helper"));
    let explain_src = if explain_src.is_dir() {
        explain_src.join("explain")
    } else {
        explain_src
    };
    let explain_recorded = fs::read(explain_src.canonicalize().unwrap()).unwrap();
    let explain_helper = libexec.join("explain");
    let explain_canary = prefix.join("explain-ran");
    let place_explain = |image: &[u8]| {
        let _ = fs::remove_file(&explain_helper);
        fs::write(&explain_helper, image).unwrap();
        fs::set_permissions(&explain_helper, fs::Permissions::from_mode(0o700)).unwrap();
    };
    let explain_inventory = serde_json::to_vec(&json!([{
        "path": "libexec/hirsel/explain", "kind": "file", "executable": 0o100,
        "sha256": hirsel_distribution::Digest::of(&explain_recorded),
    }]))
    .unwrap();
    fs::write(
        state.join("inventories").join(format!("{digest}.json")),
        &explain_inventory,
    )
    .unwrap();
    let history = state.join(format!("generation-{key}.json"));
    fs::remove_file(&history).unwrap();
    write(
        history,
        json!({
            "tag": tag, "archive": digest, "record": "32".repeat(32),
            "inventory": hirsel_distribution::Digest::of(&explain_inventory), "compiler_leases": true,
        }),
    );
    let explain_changed = format!("#!/bin/sh\ntouch '{}'\n", explain_canary.display());
    place_explain(explain_changed.as_bytes());
    refuse(
        &installed,
        &["explain", "LANG-7"],
        "explain helper: helper explain differs from its generation inventory".into(),
    );
    fs::remove_file(&explain_helper).unwrap();
    refuse(
        &installed,
        &["explain", "LANG-7"],
        "explain helper: helper explain is missing from its generation".into(),
    );
    place_explain(&explain_recorded);
    let receipt_path = generation.join("install-receipt.json");
    let saved_receipt = fs::read(&receipt_path).unwrap();
    let (other_target, wrong_machine) = match hirsel_core_driver::host::HOST_TARGET.arch() {
        hirsel_core_layout::Arch::Aarch64 => ("x86_64-unknown-linux-gnu", [0x3e, 0x00]),
        hirsel_core_layout::Arch::X86_64 => ("aarch64-unknown-linux-gnu", [0xb7, 0x00]),
    };
    let mut wrong_receipt: serde_json::Value = serde_json::from_slice(&saved_receipt).unwrap();
    wrong_receipt["target"] = json!(other_target);
    fs::write(&receipt_path, serde_json::to_vec(&wrong_receipt).unwrap()).unwrap();
    let wrong_target_out = Command::new(&installed)
        .current_dir(&app)
        .args(["explain", "LANG-7"])
        .output()
        .unwrap();
    assert_eq!(wrong_target_out.status.code(), Some(1));
    assert!(
        stderr(&wrong_target_out)
            .contains("installer receipt does not bind this installation, generation and host"),
        "{}",
        stderr(&wrong_target_out)
    );
    fs::write(&receipt_path, &saved_receipt).unwrap();
    // An executable built for another target (aarch64 ELF header) is also refused by digest before exec.
    let mut wrong_arch = vec![0u8; 64];
    wrong_arch[..6].copy_from_slice(b"\x7fELF\x02\x01");
    wrong_arch[18..20].copy_from_slice(&wrong_machine);
    place_explain(&wrong_arch);
    refuse(
        &installed,
        &["explain", "LANG-7"],
        "explain helper: helper explain differs from its generation inventory".into(),
    );
    place_explain(&explain_recorded);
    assert!(!explain_canary.exists(), "a refused explain helper ran");
    let explain_ok = Command::new(&installed)
        .current_dir(&app)
        .args(["explain", "LANG-7"])
        .output()
        .unwrap();
    assert!(explain_ok.status.success(), "{}", stderr(&explain_ok));
    assert!(
        String::from_utf8_lossy(&explain_ok.stdout).starts_with("LANG-7: Names\n"),
        "{}",
        String::from_utf8_lossy(&explain_ok.stdout)
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn staged_toolchain_build_record_reports_commit() {
    use serde_json::json;
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let compiler = root.join("hirsel");
    fs::copy(hirsel_bin(), &compiler).unwrap();
    write_registration(
        &root.join("hirsel-core-toolchain.json"),
        json!([]),
        json!({}),
    );
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let digest = hirsel_distribution::Digest::of(&fs::read(&compiler).unwrap());
    fs::write(
        root.join("hirsel-build.json"),
        serde_json::to_vec(&json!({
            "version": "0.0.0-dev",
            "commit": commit,
            "hirsel_sha256": digest,
        }))
        .unwrap(),
    )
    .unwrap();

    let text = Command::new(&compiler).arg("version").output().unwrap();
    assert!(text.status.success(), "{}", stderr(&text));
    let stdout = String::from_utf8_lossy(&text.stdout);
    assert!(
        stdout.contains(commit),
        "missing commit in version output: {stdout}"
    );
    assert!(!stdout.contains("commit unknown"), "{stdout}");

    let json_out = Command::new(&compiler)
        .args(["version", "--json"])
        .output()
        .unwrap();
    assert!(json_out.status.success(), "{}", stderr(&json_out));
    let parsed: serde_json::Value = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(parsed["result"]["commit"], commit);
}

#[test]
fn workspace_test_skips_testless_members_and_accepts_attached_jobs() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::write(
        root.join("hirsel.hcfg"),
        "pkg_v1.Workspace(members: [\"iface\"])\n",
    )
    .unwrap();
    fs::create_dir(root.join("iface")).unwrap();
    fs::write(
        root.join("iface/hirsel.hcfg"),
        "pkg_v1.Package(name: \"local/iface\", version: \"1.0.0\", min_hirsel: \"0.4.4\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [])\n",
    )
    .unwrap();
    fs::write(
        root.join("iface/main.hirsel"),
        "pub fn one() -> u64 { 1u64 }\n",
    )
    .unwrap();

    let testless = Command::new(hirsel_bin())
        .current_dir(&root)
        .args(["test", ".", "--workspace", "-j2"])
        .output()
        .unwrap();
    assert!(
        testless.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&testless.stdout),
        stderr(&testless)
    );
    assert!(
        !String::from_utf8_lossy(&testless.stdout).contains("== iface"),
        "{}",
        String::from_utf8_lossy(&testless.stdout)
    );

    fs::write(
        root.join("hirsel.hcfg"),
        "pkg_v1.Workspace(members: [\"iface\", \"app\"])\n",
    )
    .unwrap();
    fs::create_dir(root.join("app")).unwrap();
    fs::write(
        root.join("app/hirsel.hcfg"),
        "pkg_v1.Package(name: \"local/app\", version: \"1.0.0\", min_hirsel: \"0.4.4\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [], tests: Some(Tests(sources: [(\"app_test.hirsel\", \"app_test\")], root_limit: Some(16777216), grants: [], runs: [])))\n",
    )
    .unwrap();
    fs::write(
        root.join("app/main.hirsel"),
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
    )
    .unwrap();
    fs::write(
        root.join("app/app_test.hirsel"),
        "@test\nfn ok() -> Result[(), ()] { Ok(()) }\n",
    )
    .unwrap();

    let locked = Command::new(hirsel_bin())
        .current_dir(&root)
        .args(["lock", "."])
        .output()
        .unwrap();
    assert!(locked.status.success(), "{}", stderr(&locked));

    let tested = Command::new(hirsel_bin())
        .current_dir(&root)
        .args(["test", ".", "--workspace", "--backend", "eval", "-j2"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&tested.stdout);
    let err = stderr(&tested);
    assert!(stdout.contains("== app"), "stdout: {stdout}\nstderr: {err}");
    assert!(
        !stdout.contains("== iface"),
        "stdout: {stdout}\nstderr: {err}"
    );
    assert!(!err.contains("root_limit"), "stderr: {err}");
    assert!(!err.contains("unknown option"), "stderr: {err}");
}

#[test]
fn compiler_worker_skips_manager_home_lease_under_inaccessible_home() {
    use serde_json::json;
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    use std::process::Stdio;

    let dir = tempfile::tempdir().unwrap();
    let prefix = dir.path().canonicalize().unwrap();
    let version = hirsel_core_driver::installation::version().unwrap();
    let tag = format!("v{version}");
    let target = hirsel_core_driver::host::HOST_TARGET.triple();
    let id = "12".repeat(16);
    let digest = "ab".repeat(32);
    let owned = prefix.join(".hirsel");
    let state = owned.join(".install");
    let generation = owned
        .join("toolchains")
        .join(&tag)
        .join(target)
        .join(&digest);
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&generation)
        .unwrap();
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    let installed = generation.join("hirsel");
    let source = hirsel_bin();
    fs::hard_link(&source, &installed)
        .or_else(|_| fs::copy(&source, &installed).map(|_| ()))
        .unwrap();
    fs::set_permissions(&installed, fs::Permissions::from_mode(0o700)).unwrap();

    let write = |path, value| {
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap();
        serde_json::to_writer(file, &value).unwrap();
    };
    write(state.join("owner.json"), json!({"v": 2, "install_id": id}));
    let key = hirsel_distribution::Digest::of(tag.as_bytes());
    write(
        state.join(format!("generation-{key}.json")),
        json!({
            "tag": tag, "archive": digest, "record": "32".repeat(32),
            "inventory": "34".repeat(32), "compiler_leases": true,
        }),
    );
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o400)
        .open(state.join(format!("lease-{digest}")))
        .unwrap();
    let compiler_hash = hirsel_distribution::Digest::of(&fs::read(&source).unwrap());
    write(
        generation.join("hirsel-build.json"),
        json!({
            "version": version,
            "commit": "1".repeat(40),
            "hirsel_sha256": compiler_hash,
        }),
    );
    write(
        generation.join("install-receipt.json"),
        json!({
            "v": 1, "product": "hirsel", "install_id": id, "method": "standalone",
            "installed_by": "install.sh", "version": version, "target": target,
            "archive_sha256": digest, "prefix": owned,
            "path": {"policy": "no-modify", "status": "skipped"}
        }),
    );

    struct RestoreMode(std::path::PathBuf);
    impl Drop for RestoreMode {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
        }
    }
    fs::set_permissions(&owned, fs::Permissions::from_mode(0o100)).unwrap();
    let _restore = RestoreMode(owned.clone());

    let top = Command::new(&installed)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        top.status.code(),
        Some(75),
        "top-level invocation must fail closed on inaccessible manager home: {}",
        stderr(&top)
    );
    assert!(
        stderr(&top).contains("open manager home"),
        "expected manager home error, got: {}",
        stderr(&top)
    );

    for worker_arg in [
        "__compile-source-module",
        "__restore-publication-module",
        "__build-module",
    ] {
        let out = Command::new(&installed)
            .arg(worker_arg)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let err = stderr(&out);
        assert_ne!(
            out.status.code(),
            Some(75),
            "{worker_arg} failed generation lease under inaccessible manager home: {err}"
        );
        assert!(
            !err.contains("open manager home"),
            "{worker_arg} attempted to open manager home: {err}"
        );
    }
}

#[test]
fn upgrade_rejects_conflicting_and_duplicate_options_before_install_discovery() {
    for (flags, contract, field, detail) in [
        (
            ["--dry-run", "--check"],
            "read",
            "mode",
            "--check and --dry-run are mutually exclusive",
        ),
        (
            ["--dry-run", "--dry-run"],
            "plan",
            "dry-run",
            "--dry-run given twice",
        ),
        (
            ["--channel", "invalid"],
            "submit",
            "channel",
            "expected latest, canary or nightly",
        ),
    ] {
        let run = |extra: &[&str]| {
            Command::new(hirsel_bin())
                .arg("upgrade")
                .args(flags)
                .args(extra)
                .output()
                .unwrap()
        };
        let text = run(&[]);
        assert_eq!(text.status.code(), Some(2));
        assert!(text.stdout.is_empty());
        assert_eq!(stderr(&text), format!("hirsel: invalid_input: {detail}\n"));
        let machine = run(&["--json"]);
        assert_eq!(machine.status.code(), Some(2));
        assert!(machine.stderr.is_empty());
        let reply: serde_json::Value = serde_json::from_slice(&machine.stdout).unwrap();
        assert_eq!(reply["contract"], contract);
        assert!(reply["target"].is_null());
        assert_eq!(reply["outcome"]["effect"], "none");
        assert_eq!(reply["error"]["code"], "invalid_input");
        assert_eq!(reply["error"]["field"], field);
        assert_eq!(reply["error"]["message"], detail);
    }
}
