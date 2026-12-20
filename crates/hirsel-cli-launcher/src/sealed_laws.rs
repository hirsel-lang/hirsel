use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const FIRST: &[u8] = b"9172 synthetic private fixture, version one";
const SECOND: &[u8] = b"9172 synthetic private fixture, version two";

fn assert_no_plaintext(bytes: &[u8]) {
    for marker in [FIRST, SECOND] {
        assert!(
            !bytes.windows(marker.len()).any(|part| part == marker),
            "cleartext escaped"
        );
    }
}

fn invoke(host: &Path, state: &Path, args: &[&str], input: &[u8]) -> Output {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap())
        .canonicalize()
        .unwrap();
    let mut command = Command::new(binary);
    command.arg("secret").args(args);
    if !matches!(args[0], "encrypt" | "recovery-public") {
        command.arg("--state").arg(state);
    }
    let mut child = command
        .env("XDG_CONFIG_HOME", host)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    assert_no_plaintext(&output.stdout);
    assert_no_plaintext(&output.stderr);
    output
}

#[test]
fn secret_status_manifest_reconciliation() {
    use serde_json::Value;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let temp = crate::operator_cli::test_root::operator_test_root();
    let root = temp.path().to_owned();

    let host = root.join("host");
    fs::create_dir_all(&host).unwrap();
    fs::set_permissions(&host, fs::Permissions::from_mode(0o700)).unwrap();
    let state = root.join("state");

    let run_ok = |args: &[&str], input: &[u8]| -> String {
        let out = invoke(&host, &state, args, input);
        assert!(
            out.status.success(),
            "{:?} failed ({:?}): {}\n{}",
            args,
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        String::from_utf8(out.stdout).unwrap()
    };

    let recovery = [0x42; 32];
    let recovery_pub = run_ok(&["recovery-public"], &recovery);
    let init_out = run_ok(&["init", "--recovery-recipient", recovery_pub.trim()], b"");
    let host_recipient = init_out
        .split_whitespace()
        .find_map(|s| s.strip_prefix("recipient="))
        .unwrap()
        .to_owned();

    let edge_blob = run_ok(&["edge-key", "4", "--recipient", &host_recipient], b"");
    run_ok(&["set", "edge.4", "--encrypted"], edge_blob.as_bytes());
    run_ok(&["set", "fleet_bucket"], FIRST);

    let app_dir = root.join("deploy-dir");
    let member = |key: &str, grants: &str| {
        fs::create_dir_all(app_dir.join(key)).unwrap();
        fs::write(
            app_dir.join(key).join("hirsel.hcfg"),
            format!(
                r#"pkg_v1.Package(name: "local/{key}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([{grants}]))))"#
            ),
        )
        .unwrap();
        fs::write(
            app_dir.join(key).join("main.hirsel"),
            "pub fn main() -> Result[(), ()] { Ok(()) }",
        )
        .unwrap();
    };
    member(
        "web",
        r#"Clock,
            Secret(parameter: "api", source: Sealed("api_token"), policy: "mac"),
            Secret(parameter: "signing", source: Sealed("signing_key"), policy: "kdf"),
            Secret(parameter: "env_only", source: Environment("IGNORED_ENV"), policy: "mac")"#,
    );
    member(
        "worker",
        r#"Secret(parameter: "api", source: Sealed("api_token"), policy: "mac")"#,
    );
    fs::write(
        app_dir.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["web", "worker"])"#,
    )
    .unwrap();
    fs::write(
        app_dir.join("app.hirsel"),
        r#"pub fn compose() -> app.App {
    let web = app.place("web", "web")
    let worker = app.place("worker", "worker")
    app.new("release", [app.host(web), app.host(worker)])
}
"#,
    )
    .unwrap();
    let direct_manifest = app_dir.join("app.hirsel");

    run_ok(&["set", "api_token"], FIRST);
    let missing_out = invoke(
        &host,
        &state,
        &["status", "--manifest", app_dir.to_str().unwrap()],
        b"",
    );
    assert_eq!(missing_out.status.code(), Some(1));
    let missing_text = String::from_utf8(missing_out.stdout).unwrap();
    assert!(
        missing_text.contains("api_token") && missing_text.contains("present"),
        "{missing_text}"
    );
    assert!(
        missing_text.contains("signing_key") && missing_text.contains("missing"),
        "{missing_text}"
    );
    assert!(!missing_text.contains("edge.4"), "{missing_text}");
    assert!(!missing_text.contains("fleet_bucket"), "{missing_text}");

    let missing_json_out = invoke(
        &host,
        &state,
        &[
            "status",
            "--manifest",
            direct_manifest.to_str().unwrap(),
            "--json",
        ],
        b"",
    );
    assert_eq!(missing_json_out.status.code(), Some(1));
    let missing_env: Value = serde_json::from_slice(&missing_json_out.stdout).unwrap();
    assert_eq!(missing_env["v"], 2);
    assert_eq!(missing_env["exit"], 1);
    assert_eq!(missing_env["error"]["code"], "credentials_required");
    let missing_doc = &missing_env["result"];
    assert_eq!(missing_doc["summary"]["present"], 1);
    assert_eq!(missing_doc["summary"]["missing"], 1);
    assert_eq!(missing_doc["summary"]["stale"], 0);
    assert_eq!(missing_doc["bindings"][0]["name"], "api_token");
    assert_eq!(missing_doc["bindings"][0]["status"], "present");
    assert_eq!(missing_doc["bindings"][0]["generation"], 1);
    assert_eq!(
        missing_doc["bindings"][0]["members"],
        serde_json::json!(["web", "worker"])
    );
    assert_eq!(missing_doc["bindings"][1]["name"], "signing_key");
    assert_eq!(missing_doc["bindings"][1]["status"], "missing");
    assert_eq!(missing_doc["bindings"][1]["generation"], Value::Null);

    run_ok(&["set", "signing_key"], SECOND);
    run_ok(&["rotate", "api_token"], SECOND);
    for target in [app_dir.to_str().unwrap(), direct_manifest.to_str().unwrap()] {
        let ok_json = run_ok(&["status", "--manifest", target, "--json"], b"");
        let env: Value = serde_json::from_str(&ok_json).unwrap();
        assert_eq!(env["exit"], 0, "{target}: {env}");
        let doc = &env["result"];
        assert_eq!(doc["summary"]["present"], 2, "{target}: {doc}");
        assert_eq!(doc["summary"]["missing"], 0, "{target}: {doc}");
        assert_eq!(doc["summary"]["stale"], 0, "{target}: {doc}");
        assert_eq!(doc["bindings"][0]["generation"], 2);
        assert_eq!(doc["bindings"][1]["generation"], 1);
    }

    run_ok(&["set", "unused_legacy"], FIRST);
    let stale_text = run_ok(
        &["status", "--manifest", direct_manifest.to_str().unwrap()],
        b"",
    );
    assert!(
        stale_text.contains("unused_legacy") && stale_text.contains("stale"),
        "{stale_text}"
    );
    let stale_json = run_ok(
        &[
            "status",
            "--manifest",
            direct_manifest.to_str().unwrap(),
            "--json",
        ],
        b"",
    );
    let stale_env: Value = serde_json::from_str(&stale_json).unwrap();
    assert_eq!(stale_env["exit"], 0);
    let stale_doc = &stale_env["result"];
    assert_eq!(stale_doc["summary"]["present"], 2);
    assert_eq!(stale_doc["summary"]["missing"], 0);
    assert_eq!(stale_doc["summary"]["stale"], 1);
    assert_eq!(stale_doc["bindings"][2]["name"], "unused_legacy");
    assert_eq!(stale_doc["bindings"][2]["status"], "stale");
    assert_eq!(stale_doc["bindings"][2]["generation"], 1);
    assert_eq!(stale_doc["bindings"][2]["members"], serde_json::json!([]));

    let hirsel_cfg = host.join("hirsel");
    fs::create_dir_all(&hirsel_cfg).unwrap();
    fs::set_permissions(&hirsel_cfg, fs::Permissions::from_mode(0o700)).unwrap();
    let contexts_path = hirsel_cfg.join("contexts.json");
    fs::write(
        &contexts_path,
        serde_json::json!({
            "active": "local-test",
            "entries": {
                "local-test": {
                    "kind": "local",
                    "state": state,
                    "authority": "0102030405060708090a0b0c0d0e0f10",
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(&contexts_path, fs::Permissions::from_mode(0o600)).unwrap();
    let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap())
        .canonicalize()
        .unwrap();
    let ctx_out = Command::new(&binary)
        .env("XDG_CONFIG_HOME", &host)
        .args([
            "secret",
            "status",
            "--context",
            "local-test",
            "--manifest",
            direct_manifest.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_no_plaintext(&ctx_out.stdout);
    assert_no_plaintext(&ctx_out.stderr);
    assert_eq!(
        ctx_out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ctx_out.stderr)
    );
    let ctx_env: Value = serde_json::from_slice(&ctx_out.stdout).unwrap();
    assert_eq!(ctx_env["exit"], 0);
    let ctx_doc = &ctx_env["result"];
    assert_eq!(ctx_doc["summary"]["present"], 2);
    assert_eq!(ctx_doc["summary"]["stale"], 1);

    let standalone_manifest = root.join("standalone.hcfg");
    fs::write(
        &standalone_manifest,
        r#"pkg_v1.Package(
    name: "local/solo",
    version: "1.0.0",
    min_hirsel: "0.4.4",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(grants: Some([
        Secret(parameter: "api", source: Sealed("api_token"), policy: "mac"),
    ]))),
)"#,
    )
    .unwrap();
    let solo_json = run_ok(
        &[
            "status",
            "--manifest",
            standalone_manifest.to_str().unwrap(),
            "--json",
        ],
        b"",
    );
    let solo_env: Value = serde_json::from_str(&solo_json).unwrap();
    assert_eq!(solo_env["exit"], 0);
    let solo_doc = &solo_env["result"];
    assert_eq!(solo_doc["summary"]["present"], 1);
    assert_eq!(solo_doc["summary"]["missing"], 0);
    assert_eq!(solo_doc["summary"]["stale"], 2);

    let host_json = run_ok(&["status", "--json"], b"");
    let host_env: Value = serde_json::from_str(&host_json).unwrap();
    let host_doc = &host_env["result"];
    assert_eq!(host_doc["recipient"], host_recipient);
    assert_eq!(host_doc["secrets"].as_array().unwrap().len(), 3);

    let bad_manifest = root.join("does-not-exist.hcfg");
    let bad_out = invoke(
        &host,
        &state,
        &["status", "--manifest", bad_manifest.to_str().unwrap()],
        b"",
    );
    assert!(!bad_out.status.success());

    run_ok(&["set", "cloudflare_dns_token"], FIRST);
    run_ok(&["set", "route53_dns_secret"], FIRST);
    run_ok(&["set", "otel_bearer_token"], FIRST);
    run_ok(&["set", "host_bucket_cred"], FIRST);
    run_ok(&["set", "steering_dns_token"], FIRST);

    let host_cfg_text = r#"host_v1.Host(
        edge: Some(EdgeSettings(kek: [4])),
        certs: Some(CertSettings(
            dns: Some([
                DnsEntry(
                    name: "cloudflare-main",
                    provider: Cloudflare(
                        zone_id: "zone-cf",
                        token: Sealed("cloudflare_dns_token"),
                    ),
                ),
                DnsEntry(
                    name: "route53-main",
                    provider: Route53(
                        hosted_zone: "Z123456",
                        access_key_id: "AKIAEXAMPLE",
                        secret_key: Sealed("route53_dns_secret"),
                    ),
                ),
            ]),
        )),
        telemetry: Some(TelemetrySettings(
            endpoint: Some("https://otel.example"),
            credential: Some("sealed:otel_bearer_token"),
        )),
        bucket: Some(BucketCredentials(cred: "sealed:host_bucket_cred")),
    )"#;
    let external_host_cfg = root.join("custom-host.hcfg");
    fs::write(&external_host_cfg, host_cfg_text).unwrap();
    fs::create_dir_all(state.join("identity")).unwrap();
    fs::write(
        state.join("identity/dns.hcfg"),
        r#"host_v1.FleetDnsSteering(
            record_name: "edge.example",
            address_zone: "example",
            provider: Cloudflare(
                zone_id: "zone-steer",
                token: Sealed("steering_dns_token"),
            ),
            edges: [],
        )"#,
    )
    .unwrap();

    let assert_host_bound = |env: &Value| {
        assert_eq!(env["exit"], 0, "{env}");
        let doc = &env["result"];
        assert_eq!(doc["summary"]["present"], 2, "{doc}");
        assert_eq!(doc["summary"]["missing"], 0, "{doc}");
        assert_eq!(doc["summary"]["host"], 5, "{doc}");
        assert_eq!(doc["summary"]["stale"], 1, "{doc}");
        let by_name: std::collections::BTreeMap<&str, &Value> = doc["bindings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["name"].as_str().unwrap(), row))
            .collect();
        for (name, expected_member) in [
            ("cloudflare_dns_token", "host.certs.dns"),
            ("route53_dns_secret", "host.certs.dns"),
            ("otel_bearer_token", "host.telemetry"),
            ("host_bucket_cred", "host.bucket"),
            ("steering_dns_token", "host.identity.dns"),
        ] {
            assert_eq!(by_name[name]["status"], "host", "{name}: {doc}");
            assert_eq!(by_name[name]["generation"], 1, "{name}: {doc}");
            assert_eq!(
                by_name[name]["members"],
                serde_json::json!([expected_member]),
                "{name}: {doc}"
            );
        }
        assert_eq!(by_name["unused_legacy"]["status"], "stale", "{doc}");
    };

    let explicit_json = run_ok(
        &[
            "status",
            "--manifest",
            direct_manifest.to_str().unwrap(),
            "--settings",
            external_host_cfg.to_str().unwrap(),
            "--json",
        ],
        b"",
    );
    assert_host_bound(&serde_json::from_str::<Value>(&explicit_json).unwrap());

    fs::write(state.join("host.hcfg"), host_cfg_text).unwrap();
    let auto_json = run_ok(
        &[
            "status",
            "--manifest",
            direct_manifest.to_str().unwrap(),
            "--json",
        ],
        b"",
    );
    assert_host_bound(&serde_json::from_str::<Value>(&auto_json).unwrap());

    let auto_text = run_ok(
        &["status", "--manifest", direct_manifest.to_str().unwrap()],
        b"",
    );
    assert!(
        auto_text
            .lines()
            .any(|line| line.contains("cloudflare_dns_token")
                && line.contains("host")
                && !line.contains("stale")),
        "{auto_text}"
    );

    let no_manifest = invoke(
        &host,
        &state,
        &["status", "--settings", external_host_cfg.to_str().unwrap()],
        b"",
    );
    assert!(!no_manifest.status.success());
    assert!(
        String::from_utf8_lossy(&no_manifest.stderr).contains("--settings requires --manifest"),
        "{}",
        String::from_utf8_lossy(&no_manifest.stderr)
    );
    let missing_settings = invoke(
        &host,
        &state,
        &[
            "status",
            "--manifest",
            direct_manifest.to_str().unwrap(),
            "--settings",
            root.join("missing-host.hcfg").to_str().unwrap(),
        ],
        b"",
    );
    assert!(!missing_settings.status.success());

    let packages = root.join("packages");
    crate::fixtures::pin_library(&binary, &app_dir, "web", &packages);
    crate::fixtures::lock_workspace(&binary, &app_dir, &packages);
    let path = packages.to_str().unwrap();
    let status = |args: &[&str]| {
        let out = Command::new(&binary)
            .env("HIRSEL_CACHE_DIR", root.join("empty-cache"))
            .env("XDG_CONFIG_HOME", &host)
            .args([
                "secret",
                "status",
                "--state",
                state.to_str().unwrap(),
                "--json",
            ])
            .args(args)
            .output()
            .unwrap();
        assert_no_plaintext(&out.stdout);
        assert_no_plaintext(&out.stderr);
        assert!(!String::from_utf8_lossy(&out.stdout).contains(path));
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["exit"], out.status.code().unwrap());
        doc
    };
    let no_manifest = status(&["--package-store", path]);
    assert_eq!(
        no_manifest["error"]["message"],
        "--package-store requires --manifest"
    );
    let manifest = direct_manifest.to_str().unwrap();
    let missing = status(&["--manifest", manifest]);
    assert!(
        missing["error"]["message"]
            .as_str()
            .unwrap()
            .contains("fixture.test/colors"),
        "{missing}"
    );
    let doc = status(&["--manifest", manifest, "--package-store", path]);
    assert_eq!(doc["exit"], 0, "{doc}");
    assert_eq!(doc["result"]["summary"]["present"], 2);
    assert_eq!(doc["result"]["bindings"][0]["name"], "api_token");
    assert_eq!(doc["result"]["bindings"][0]["generation"], 2);
}
