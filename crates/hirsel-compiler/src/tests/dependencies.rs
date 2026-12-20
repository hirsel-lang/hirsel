use super::{
    ContentHash, GrantSettings, TestBinding, encode_c_v7,
    grant::{Designation, dependencies::MAGIC},
    real_worker_path,
};
use crate::workspace::Reader;
use serde_json::Value;
use std::fs;

const MANIFEST: &str = r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])"#;
const MAIN: &str = "pub fn main() -> Result[(), Exit] { Ok(()) }";

fn request(
    files: &[(&str, &[u8])],
    pins: &[(ContentHash, &[u8])],
    edits: &[(u8, &str, ContentHash, &str)],
) -> Vec<u8> {
    use hirsel_core_ids::encoding::write_fixed_vec;
    let mut out = MAGIC.to_vec();
    let pins = pins
        .iter()
        .map(|(root, bytes)| (root.to_string(), bytes))
        .collect::<Vec<_>>();
    write_fixed_vec(&mut out, &(0u8, ".", files, pins, edits.len() as u64)).unwrap();
    for (tag, alias, root, origin) in edits {
        write_fixed_vec(&mut out, &(tag, alias, root.to_string())).unwrap();
        if *tag < 2 {
            write_fixed_vec(&mut out, &(origin, Vec::<String>::new())).unwrap();
        }
    }
    out.push(0);
    out
}

fn read_lock<'a>(fields: &mut Reader<'a>, name: &str) -> (&'a [u8], Value) {
    assert_eq!(fields.text().unwrap(), name);
    let lock = fields.bytes().unwrap();
    for _ in 0..fields.count().unwrap() {
        for _ in 0..5 {
            fields.text().unwrap();
        }
    }
    for _ in 0..fields.count().unwrap() {
        fields.text().unwrap();
        fields.text().unwrap();
        for _ in 0..2 {
            for _ in 0..fields.count().unwrap() {
                fields.text().unwrap();
            }
        }
    }
    fields.byte().unwrap();
    (lock, serde_json::from_str(fields.text().unwrap()).unwrap())
}

#[test]
fn offline_plan_matches_add_and_rejects_missing_warm_pin() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let store = dir.join("packages");
    let (leaf, child) = encode_c_v7(
        "fixture.test/leaf",
        (1, 0, 0),
        "",
        &[],
        &[("leaf.hirsel", &["leaf"], b"pub fn one() -> u64 { 1u64 }")],
    );
    let (root, head) = encode_c_v7(
        "fixture.test/head",
        (1, 1, 0),
        "",
        &[("leaf", "fixture.test/leaf", 1, TestBinding::Exact(leaf))],
        &[(
            "head.hirsel",
            &["head"],
            b"pub fn value() -> u64 { leaf.one() }",
        )],
    );
    let pins = [(root, head.as_slice()), (leaf, child.as_slice())];
    let (ticks, clock) = encode_c_v7(
        "fixture.test/ticks",
        (1, 0, 0),
        "",
        &[],
        &[(
            "ticks.hirsel",
            &["ticks"],
            b"pub fn now(c: Clock) -> u64 { host.mono_ns(c) }\n",
        )],
    );
    for (pin, data) in pins.into_iter().chain([(ticks, clock.as_slice())]) {
        let hex = pin.to_string();
        let shard = store.join(&hex[..2]);
        fs::create_dir_all(&shard).unwrap();
        fs::write(shard.join(&hex[2..]), data).unwrap();
    }
    let files = [
        ("hirsel.hcfg", MANIFEST.as_bytes()),
        ("main.hirsel", MAIN.as_bytes()),
    ];
    for (path, data) in files {
        fs::write(dir.join(path), data).unwrap();
    }
    let cli = |root: ContentHash, apply: bool, exit| {
        let mut command = std::process::Command::new(real_worker_path());
        command
            .current_dir(dir)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("HIRSEL_CACHE_DIR", dir.join("cache"))
            .args([
                "add",
                &format!("sha256:{root}"),
                "--as",
                "head",
                "--offline",
                "--json",
                "--package-store",
            ])
            .arg(&store);
        if !apply {
            command.arg("--plan");
        }
        let result = command.output().unwrap();
        assert!(
            result.status.code() == Some(exit),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let offline = cli(root, false, 1);
    assert_eq!(offline["error"]["code"], "offline_refused", "{offline}");
    let settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    let service = Designation::new(real_worker_path(), settings.clone());
    let (tag, diagnostics) = service.check(&request(
        &files,
        &[(ticks, &clock)],
        &[(0, "head", ticks, "")],
    ));
    assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&diagnostics));
    let mut fields = Reader(&diagnostics);
    assert_eq!(fields.byte().unwrap(), 1);
    assert!(!fields.text().unwrap().is_empty());
    assert!(!fields.text().unwrap().is_empty());
    assert_eq!(fields.count().unwrap(), 1);
    assert_eq!(fields.text().unwrap(), "Clock");
    let actual: Value = serde_json::from_str(fields.text().unwrap()).unwrap();
    fields.finish().unwrap();
    assert!(
        actual.as_array().is_some_and(|items| !items.is_empty()),
        "{actual}"
    );
    let edits = [(0, "head", root, "")];
    let input = request(&files, &pins, &edits);
    let (tag, answer) = service.check(&input);
    assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&answer));
    let mut exact = settings.clone();
    exact.check.output_bytes = answer.len() as u64;
    assert_eq!(
        Designation::new(real_worker_path(), exact.clone())
            .check(&input)
            .1,
        answer
    );
    exact.check.output_bytes -= 1;
    assert_eq!(
        Designation::new(real_worker_path(), exact).check(&input),
        (7, vec![])
    );
    let mut fields = Reader(&answer);
    assert_eq!(
        fields.byte().unwrap(),
        0,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    assert_eq!(fields.count().unwrap(), 1);
    assert_eq!(fields.text().unwrap(), "hirsel.hcfg");
    let proposed = fields.bytes().unwrap();
    assert_eq!(fields.count().unwrap(), 1);
    let (lock, plan) = read_lock(&mut fields, "hirsel.lock");
    fields.finish().unwrap();
    let proposed_text = std::str::from_utf8(proposed).unwrap();
    assert!(
        proposed_text.contains("\"head\"") && proposed_text.contains(&root.to_string()),
        "{proposed_text}"
    );
    let lock_text = std::str::from_utf8(lock).unwrap();
    assert!(
        lock_text.contains(&root.to_string()) && lock_text.contains(&leaf.to_string()),
        "{lock_text}"
    );
    for field in [
        "files",
        "bindings",
        "selections",
        "locks",
        "graph_delta",
        "exports",
        "authority",
        "held",
        "registry",
        "member",
    ] {
        assert!(!plan[field].is_null(), "{field}: {plan}");
    }
    assert_eq!(plan["locks"][0]["after"]["root"], format!("sha256:{root}"));
    let (tag, why) = service.check(&request(&files, &pins[..1], &edits));
    assert_eq!(tag, 1);
    let why = String::from_utf8(why).unwrap();
    assert!(
        why.contains(&leaf.to_string()) && why.contains("--offline does not fetch"),
        "{why}"
    );
    let (tag, why) = service.check(&request(
        &files,
        &pins,
        &[(0, "head", root, "https://pkg.example")],
    ));
    assert_eq!(tag, 1);
    assert!(
        String::from_utf8_lossy(&why).contains("registry"),
        "{}",
        String::from_utf8_lossy(&why)
    );
    assert_eq!(
        service.check(&request(&files, &[(root, &child)], &edits)).0,
        1
    );
    for (kind, tag) in [(0, 3), (1, 3), (2, 3), (3, 7)] {
        let mut settings = settings.clone();
        match kind {
            0 => settings.check.max_packages = 2,
            1 => settings.check.max_raw_content_bytes = 16,
            2 => settings.check.max_total_content_bytes = (input.len() - MAGIC.len() - 1) as u64,
            _ => settings.check.output_bytes = 32,
        }
        assert_eq!(
            Designation::new(real_worker_path(), settings).check(&input),
            (tag, vec![])
        );
    }
    assert_eq!(
        fs::read(dir.join("hirsel.hcfg")).unwrap(),
        MANIFEST.as_bytes()
    );
    assert!(!dir.join("hirsel.lock").exists());
    let (next, bytes) = encode_c_v7(
        "fixture.test/head",
        (1, 2, 0),
        "",
        &[],
        &[("head.hirsel", &["head"], b"pub fn value() -> u64 { 2u64 }")],
    );
    let (tag, reason) = service.check(&request(
        &[
            ("hirsel.hcfg", proposed),
            ("hirsel.lock", b"not a lock"),
            files[1],
        ],
        &pins,
        &[],
    ));
    assert_eq!(tag, 1);
    assert!(String::from_utf8_lossy(&reason).contains("hirsel.lock"));
    let updated = request(
        &[("hirsel.hcfg", proposed), ("hirsel.lock", lock), files[1]],
        &[(next, &bytes), pins[0], pins[1]],
        &[(2, "head", next, ""), (1, "helper", leaf, "")],
    );
    let (tag, answer) = service.check(&updated);
    assert_eq!(tag, 0, "{}", String::from_utf8_lossy(&answer));
    let mut fields = Reader(&answer);
    assert_eq!(
        fields.byte().unwrap(),
        0,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    assert_eq!(fields.count().unwrap(), 1);
    fields.text().unwrap();
    fields.bytes().unwrap();
    assert_eq!(fields.count().unwrap(), 2);
    let (production, changes) = read_lock(&mut fields, "hirsel.lock");
    let (tests, _) = read_lock(&mut fields, "hirsel.test.lock");
    fields.finish().unwrap();
    let change = &changes["locks"][0];
    assert_eq!(change["before"]["root"], format!("sha256:{root}"));
    assert_eq!(change["after"]["root"], format!("sha256:{next}"));
    assert!(
        !std::str::from_utf8(production)
            .unwrap()
            .contains(&leaf.to_string())
    );
    assert!(
        std::str::from_utf8(tests)
            .unwrap()
            .contains(&leaf.to_string())
    );
}

struct EnvGuard {
    key: &'static str,
    prev: Option<std::ffi::OsString>,
}

impl EnvGuard {
    fn set(key: &'static str, value: Option<&std::path::Path>) -> Self {
        let prev = std::env::var_os(key);
        // SAFETY: This test runs in its own user-scope test process (`USER_SCOPE_TEST_CASES`).
        unsafe {
            match value {
                Some(path) => std::env::set_var(key, path),
                None => std::env::remove_var(key),
            }
        }
        Self { key, prev }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: Restores the original environment value before process exit.
        unsafe {
            match &self.prev {
                Some(val) => std::env::set_var(self.key, val),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

#[test]
fn plan_dependencies_loads_std_from_kit_capture_and_dir_fallback() {
    use hirsel_config_schema::install_layout::{LIBEXEC, REGISTRATION};
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let std_dir = temp.path().join("std");
    fs::create_dir(&std_dir).unwrap();
    fs::write(
        std_dir.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "std", version: "1.0.0", charge: ChargeV1, sources: [("hex.hirsel", "hex")], dependencies: [])"#,
    ).unwrap();
    fs::write(
        std_dir.join("hex.hirsel"),
        b"pub fn encode(input: Bytes) -> String { \"hex\" }\n",
    )
    .unwrap();
    let std_capture = crate::os_worker::encode_std_dir(&std_dir).unwrap();
    assert!(!std_capture.is_empty());

    // Verify wire layout matches `capture_part`: repeated (u32 path_len, path, u32 data_len, data).
    let mut at = 0usize;
    let mut saw_manifest = false;
    while at < std_capture.len() {
        let plen = u32::from_le_bytes(std_capture[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let path = std::str::from_utf8(&std_capture[at..at + plen]).unwrap();
        at += plen;
        let dlen = u32::from_le_bytes(std_capture[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        assert!(at + dlen <= std_capture.len());
        if path == "hirsel.hcfg" {
            saw_manifest = true;
        }
        at += dlen;
    }
    assert_eq!(at, std_capture.len());
    assert!(saw_manifest);

    // Stage an installed kit layout with `bin/hirsel`, `libexec/hirsel/hirsel-os-worker`,
    // and `libexec/hirsel/toolchain/std@1.capture`.
    let kit = temp.path().join("kit");
    let bin_dir = kit.join("bin");
    let libexec = kit.join(LIBEXEC);
    let toolchain_dir = libexec.join("toolchain");
    fs::create_dir_all(&bin_dir).unwrap();
    fs::create_dir_all(&toolchain_dir).unwrap();
    fs::write(kit.join(REGISTRATION), b"{}").unwrap();
    let compiler = bin_dir.join("hirsel");
    fs::write(&compiler, b"#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&compiler, fs::Permissions::from_mode(0o755)).unwrap();

    let worker = libexec.join(crate::os_worker::WORKER_NAME);
    fs::copy(super::os_worker_path(), &worker).unwrap();
    fs::set_permissions(&worker, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        libexec.join(crate::os_worker::PIN_NAME),
        crate::worker_digest(&worker).unwrap().0,
    )
    .unwrap();
    let capture_path = toolchain_dir.join("std@1.capture");
    fs::write(&capture_path, &std_capture).unwrap();

    let (leaf, child) = encode_c_v7(
        "fixture.test/leaf",
        (1, 0, 0),
        "",
        &[],
        &[("leaf.hirsel", &["leaf"], b"pub fn one() -> u64 { 1u64 }")],
    );
    let std_manifest = r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))])"#;
    let std_main = "pub fn main() -> Result[(), Exit] { let encoded = std.hex.encode(string.as_bytes(\"ab\"))\nOk(()) }";
    let files = [
        ("hirsel.hcfg", std_manifest.as_bytes()),
        ("main.hirsel", std_main.as_bytes()),
    ];
    let pins = [(leaf, child.as_slice())];
    let edits = [(0, "leaf", leaf, "")];
    let input = request(&files, &pins, &edits);
    let settings = GrantSettings::read(None, &[], 2 << 30).unwrap();

    // 1. Installed kit `libexec/hirsel/toolchain/std@1.capture` wins even when HIRSEL_STD_DIR is absent/invalid.
    let _guard = EnvGuard::set(
        "HIRSEL_STD_DIR",
        Some(&temp.path().join("nonexistent-std-dir")),
    );
    let (tag, answer) = Designation::new(compiler.clone(), settings.clone()).check(&input);
    assert_eq!(
        tag,
        0,
        "kit std@1.capture failed: {}",
        String::from_utf8_lossy(&answer)
    );
    let mut fields = Reader(&answer);
    assert_eq!(
        fields.byte().unwrap(),
        0,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    assert_eq!(fields.count().unwrap(), 1);
    assert_eq!(fields.text().unwrap(), "hirsel.hcfg");
    let _ = fields.bytes().unwrap();
    assert_eq!(fields.count().unwrap(), 1);
    let (lock, _) = read_lock(&mut fields, "hirsel.lock");
    fields.finish().unwrap();
    assert!(
        std::str::from_utf8(lock)
            .unwrap()
            .contains(&leaf.to_string())
    );

    // 2. Without `std@1.capture`, directory fallback via `HIRSEL_STD_DIR` also succeeds.
    fs::remove_file(&capture_path).unwrap();
    let (tag, why) = Designation::new(compiler.clone(), settings.clone()).check(&input);
    assert_eq!(tag, 1, "expected missing frozen std@1 refusal");
    assert!(
        String::from_utf8_lossy(&why).contains("missing frozen std@1"),
        "{}",
        String::from_utf8_lossy(&why)
    );

    let _dir_guard = EnvGuard::set("HIRSEL_STD_DIR", Some(&std_dir));
    let (tag, answer) = Designation::new(compiler, settings).check(&input);
    assert_eq!(
        tag,
        0,
        "HIRSEL_STD_DIR fallback failed: {}",
        String::from_utf8_lossy(&answer)
    );
    let mut fields = Reader(&answer);
    assert_eq!(
        fields.byte().unwrap(),
        0,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    assert_eq!(fields.count().unwrap(), 1);
    assert_eq!(fields.text().unwrap(), "hirsel.hcfg");
    let _ = fields.bytes().unwrap();
    assert_eq!(fields.count().unwrap(), 1);
    let (lock, _) = read_lock(&mut fields, "hirsel.lock");
    fields.finish().unwrap();
    assert!(
        std::str::from_utf8(lock)
            .unwrap()
            .contains(&leaf.to_string())
    );
}
