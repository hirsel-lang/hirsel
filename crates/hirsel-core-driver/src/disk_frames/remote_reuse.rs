use super::*;

#[test]
fn remote_two_worktree_reuse_forced_offline_and_unavailable_visibility() {
    use crate::remote::Builder;
    use hirsel_core_net::key_wrap;
    use std::sync::atomic::Ordering;

    let dir = disk_tempdir();
    let root = dir.path();
    let hirsel = installed_test_hirsel(root);

    let wt_a = root.join("worktree-alpha");
    let wt_b = root.join("worktree-beta");
    for wt in [&wt_a, &wt_b] {
        std::fs::create_dir_all(wt).unwrap();
        write_locked_app(&hirsel, wt);
    }

    let key_b = key_wrap::ed25519_generate();
    let key_b_path = root.join("builder_b.pk8");
    std::fs::write(&key_b_path, &key_b).unwrap();
    let builder_b = Builder::new(key_wrap::ed25519_public(&key_b).unwrap());
    let b_hex = hirsel_core_ids::hex::encode(&builder_b.public);

    let files = Files::default();
    let (http_url, requests) = remote_fixture(files, Serve::default());

    let modes: [(&str, &[&str]); 3] = [
        ("dev-cranelift", &["--debug-lines", "on"]),
        ("dev-llvm", &["--backend", "llvm", "--debug-lines", "on"]),
        (
            "release-llvm",
            &["--release", "--set", "build.root_limit=67108864"],
        ),
    ];
    for (label, extra) in modes {
        let w1 = root.join(format!("worker1-{label}"));
        write_remote_config(
            &w1.join("config"),
            &http_url,
            &[],
            &[],
            &[],
            Some(&key_b_path),
        );
        let (_, w1_compiled, _) = run_json(&hirsel, &wt_a, &w1, extra);
        assert!(w1_compiled > 0, "{label}: worker 1 must compile cold");

        let w2 = root.join(format!("worker2-{label}"));
        write_remote_config(&w2.join("config"), &http_url, &[&b_hex], &[], &[], None);
        let (w2_id, w2_compiled, _) = run_json(&hirsel, &wt_b, &w2, extra);
        assert_eq!(
            w2_compiled, 0,
            "{label}: clean second worktree must reuse depot objects with 0 local compiles"
        );

        let mut second_out = extra.to_vec();
        let out_path = w2.join("second-exe").display().to_string();
        second_out.extend(["-o", &out_path]);
        let (w2_warm_id, w2_warm_compiled, _) = run_json(&hirsel, &wt_b, &w2, &second_out);
        assert_eq!(
            (w2_warm_id, w2_warm_compiled),
            (w2_id, 0),
            "{label}: warm second run in worktree B must reuse depot-fetched parts"
        );

        let before_offline = requests.load(Ordering::SeqCst);
        let mut offline_args = extra.to_vec();
        offline_args.push("--offline");
        let (offline_id, _, offline_linked) = run_json(&hirsel, &wt_b, &w2, &offline_args);
        assert_eq!(
            requests.load(Ordering::SeqCst),
            before_offline,
            "{label}: --offline must make zero HTTP requests to depot"
        );
        assert_ne!(
            offline_id, w2_id,
            "{label}: --offline must not serve builder-bound remote identity"
        );
        assert!(
            offline_linked,
            "{label}: --offline must link locally without remote trust"
        );
    }

    let (_, _, tester) = builder_key(root, "tester");
    let tester_hex = hirsel_core_ids::hex::encode(&tester.public);
    let (empty_url, _) = remote_fixture(Files::default(), Serve::default());
    let (denied_url, _) = remote_fixture(
        Files::default(),
        Serve {
            read_bearer: Some("Bearer secret.fixture"),
            ..Serve::default()
        },
    );
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);

    let domain = format!(
        "host:{}:{}",
        crate::host::HOST_TARGET.triple(),
        hirsel_compiler_id::IDENTITY.0
    );
    let key = "11".repeat(32);
    let verdict_get = |slot_name: &str, url: &str, extra: &[&str]| {
        let slot = root.join(slot_name);
        write_remote_config(&slot.join("config"), url, &[], &[], &[&tester_hex], None);
        std::process::Command::new(&hirsel)
            .args([
                "cache",
                "verdict",
                "get",
                "--domain",
                &domain,
                "--key",
                &key,
                "--test-cache",
            ])
            .arg(slot.join("passes"))
            .args(extra)
            .current_dir(&wt_b)
            .env("XDG_CACHE_HOME", slot.join("cache"))
            .env("XDG_CONFIG_HOME", slot.join("config"))
            .env("XDG_STATE_HOME", slot.join("state"))
            .output()
            .unwrap()
    };

    let miss_out = verdict_get("vg-miss", &empty_url, &["--json"]);
    assert_eq!(miss_out.status.code(), Some(1));
    let miss_doc: serde_json::Value = serde_json::from_slice(&miss_out.stdout).unwrap();
    assert_eq!(miss_doc["result"]["remote"]["reached"], true);
    assert_eq!(miss_doc["result"]["remote"]["failures"], 0);

    let denied_out = verdict_get("vg-denied", &denied_url, &["--json"]);
    assert_eq!(denied_out.status.code(), Some(1));
    let denied_doc: serde_json::Value = serde_json::from_slice(&denied_out.stdout).unwrap();
    assert_eq!(denied_doc["result"]["remote"]["reached"], false);
    assert_eq!(denied_doc["result"]["remote"]["last_http_status"], 401);
    assert_eq!(
        denied_doc["result"]["remote"]["failure_kind"],
        "proxy_or_auth"
    );
    assert_ne!(miss_out.stdout, denied_out.stdout);
    let denied_text = String::from_utf8_lossy(&denied_out.stdout);
    assert!(!denied_text.contains(&denied_url), "{denied_text}");
    assert!(!denied_text.contains("secret.fixture"), "{denied_text}");

    let dead_out = verdict_get("vg-dead", &dead_url, &["--json"]);
    assert_eq!(dead_out.status.code(), Some(1));
    let dead_doc: serde_json::Value = serde_json::from_slice(&dead_out.stdout).unwrap();
    assert_eq!(dead_doc["result"]["remote"]["reached"], false);
    assert_eq!(dead_doc["result"]["remote"]["failure_kind"], "transport");
    assert_ne!(miss_out.stdout, dead_out.stdout);

    let offline_out = verdict_get("vg-offline", &dead_url, &["--offline", "--json"]);
    assert_eq!(offline_out.status.code(), Some(1));
    let offline_doc: serde_json::Value = serde_json::from_slice(&offline_out.stdout).unwrap();
    assert!(offline_doc["result"]["remote"].is_null());

    std::fs::write(
        wt_b.join("app/main.hirsel"),
        "@test fn ok_case() -> Result[(), ()] { Ok(()) }\n",
    )
    .unwrap();
    let test_slot = root.join("test-denied");
    write_remote_config(
        &test_slot.join("config"),
        &denied_url,
        &[],
        &[],
        &[&tester_hex],
        None,
    );
    let test_out = std::process::Command::new(&hirsel)
        .args([
            "test",
            "app",
            "--json",
            "--set",
            "tests.root_limit=16777216",
            "--test-cache",
        ])
        .arg(test_slot.join("passes"))
        .current_dir(&wt_b)
        .env("XDG_CACHE_HOME", test_slot.join("cache"))
        .env("XDG_CONFIG_HOME", test_slot.join("config"))
        .env("XDG_STATE_HOME", test_slot.join("state"))
        .output()
        .unwrap();
    assert!(
        test_out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&test_out.stdout),
        String::from_utf8_lossy(&test_out.stderr)
    );
    let test_doc: serde_json::Value = serde_json::from_slice(&test_out.stdout).unwrap();
    assert_eq!(test_doc["result"]["remote"]["reached"], false);
    assert_eq!(test_doc["result"]["remote"]["last_http_status"], 401);
    let test_stderr = String::from_utf8_lossy(&test_out.stderr);
    assert!(
        test_stderr.contains("remote cache unavailable"),
        "expected stderr warning, got: {test_stderr}"
    );
    assert!(!test_stderr.contains(&denied_url), "{test_stderr}");
}
