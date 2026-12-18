use crate::remote::Remote;
use hirsel_compiler_id::IDENTITY;
use hirsel_config_schema::user_v1::{Remote as Config, Tester, Tier};
use hirsel_pkg::package_store::Transport;
use std::path::Path;

fn reader(url: &str, extra: &str) -> Config {
    hirsel_config_schema::user_config::decode(format!(
        r#"user_v1.Config(routes: [], cache: Some(Remote(
            url: {url:?}, trusted: [], trusted_checkers: [], trusted_testers: [], verdict_epochs: [],
            {extra} settings: Some(RemoteSettings(connect_s: Some(1), read_s: Some(1), down_s: Some(1),
                record_bytes: Some(4096), blob_bytes: Some(4096), work_bytes: Some(65536))))))"#
    ).as_bytes()).unwrap().cache.unwrap()
}

fn session(config: Config, transport: &Transport, cache: &Path) -> Result<Option<Remote>, String> {
    Remote::new(config, transport, Default::default(), IDENTITY, cache)
}

#[test]
fn verdict_reader_preserves_local_recipe_job_shares_and_unit_order() {
    use crate::native::{Backend, recipe_build::assemble_in_order};
    let cache = tempfile::tempdir().unwrap();
    let mut config = reader(&format!("file://{}", cache.path().display()), "");
    config.trusted_testers.push(Tester {
        key: "ab".repeat(32),
        tier: Tier::Sentinel,
    });
    hirsel_guard::with_job_share(2, || {
        let jobs = hirsel_guard::jobs();
        for (builder, foreign, share) in [(false, false, 1), (true, false, jobs), (true, true, 1)] {
            let mut config = config.clone();
            let mut options =
                crate::test_fixtures::native_options(IDENTITY, Backend::Cranelift, cache.path());
            if builder {
                config.trusted.push("cd".repeat(32));
            }
            if foreign {
                options.foreign_grants.insert("local/law@1/m/Calls".into());
            }
            let remote = session(config, &Transport::offline(), cache.path())
                .unwrap()
                .unwrap();
            options.remote = Some(remote.into());
            let units =
                assemble_in_order(&options, vec![7, 3], |n| Ok((n, hirsel_guard::jobs()))).unwrap();
            assert_eq!(units, [(7, share), (3, share)]);
        }
    });
}

#[test]
fn sealed_bearer_binding_refuses_the_depot_session() {
    let cache = tempfile::tempdir().unwrap();
    for field in ["read_auth", "write_auth"] {
        let mut config = reader(
            "https://cache.invalid",
            &format!(r#"{field}: Some(Bearer(Sealed("depot-token"))),"#),
        );
        config.trusted.push("01".repeat(32));
        let result = session(config, &Transport::online(), cache.path());
        assert_eq!(
            result.err().as_deref(),
            Some("sealed depot tokens are not supported; use env or file binding"),
            "{field}"
        );
    }
}

#[test]
fn depot_reader_refuses_key_reuse_across_all_three_roles() {
    let cache = tempfile::tempdir().unwrap();
    let config = reader("https://cache.invalid", "");
    let key = "ab".repeat(32);
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        let mut config = config.clone();
        for (role, key) in [(a, key.clone()), (b, key.to_uppercase())] {
            match role {
                0 => config.trusted.push(key),
                1 => config.trusted_checkers.push(key),
                _ => config.trusted_testers.push(Tester {
                    key,
                    tier: Tier::Sentinel,
                }),
            }
        }
        for transport in [Transport::offline(), Transport::online()] {
            let result = session(config.clone(), &transport, cache.path());
            assert!(
                result
                    .err()
                    .is_some_and(|error| error.contains("only one role")),
                "roles {a} and {b}"
            );
        }
    }
}

#[test]
fn verdict_domain_rejects_leading_zero_versions() {
    use crate::remote::verdict::Domain;
    assert!("tool:lean-v01".parse::<Domain>().is_err());
    assert!("tool:lean-v00".parse::<Domain>().is_err());
    assert_eq!(
        "tool:lean-v0".parse::<Domain>().unwrap().to_string(),
        "tool:lean-v0"
    );
    assert_eq!(
        "tool:lean-v1".parse::<Domain>().unwrap().to_string(),
        "tool:lean-v1"
    );
    let cache = tempfile::tempdir().unwrap();
    let mut config = reader("https://cache.invalid", "");
    config.trusted_testers.push(Tester {
        key: "01".repeat(32),
        tier: Tier::Sentinel,
    });
    config
        .verdict_epochs
        .push(hirsel_config_schema::user_v1::VerdictEpoch {
            domain: "tool:lean-v01".into(),
            epoch: 5,
        });
    assert!(session(config, &Transport::online(), cache.path()).is_err());
}

#[test]
fn remote_status_distinguishes_miss_from_unreachable_and_http_403() {
    use crate::remote::RemoteFailureKind;
    use crate::store::Store;
    use hirsel_core_ids::ContentHash;
    use std::io::{BufRead, BufReader, Write};

    let spawn_status = |status_line: &'static str| -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                let mut stream = reader.into_inner();
                let response = format!(
                    "HTTP/1.1 {status_line}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        url
    };

    let dir = tempfile::tempdir().unwrap();
    let trusted = "22".repeat(32);
    let open = |url: &str, transport: &Transport, name: &str| {
        let mut config = reader(url, "");
        config.trusted.push(trusted.clone());
        session(config, transport, &dir.path().join(name)).unwrap()
    };

    let key = ContentHash::of_bytes(b"missing-key");
    let store = Store::cas(&dir.path().join("store")).unwrap();

    let ok_url = spawn_status("404 Not Found");
    let ok_remote = open(&ok_url, &Transport::online(), "ok-cache").unwrap();
    assert!(ok_remote.object(&store, key).unwrap().is_none());
    let ok_status = ok_remote.status();
    assert!(ok_status.reached && ok_status.failures == 0 && !ok_status.unavailable());
    assert!(ok_remote.unavailable_warning().is_none());

    let denied_url = spawn_status("403 Forbidden");
    let denied_remote = open(&denied_url, &Transport::online(), "denied-cache").unwrap();
    assert!(denied_remote.object(&store, key).unwrap().is_none());
    let denied_status = denied_remote.status();
    assert!(!denied_status.reached && denied_status.failures >= 1 && denied_status.unavailable());
    assert_eq!(denied_status.last_http_status, Some(403));
    assert_eq!(
        denied_status.failure_kind,
        Some(RemoteFailureKind::ProxyOrAuth)
    );
    let warning = denied_remote.unavailable_warning().unwrap();
    assert!(warning.contains("HTTP 403"), "{warning}");
    assert!(!warning.contains(&denied_url), "{warning}");

    let error_url = spawn_status("503 Service Unavailable");
    let error_remote = open(&error_url, &Transport::online(), "error-cache").unwrap();
    assert!(error_remote.object(&store, key).unwrap().is_none());
    let error_status = error_remote.status();
    assert!(!error_status.reached && error_status.failures >= 1 && error_status.unavailable());
    assert_eq!(error_status.last_http_status, Some(503));
    assert_eq!(
        error_status.failure_kind,
        Some(RemoteFailureKind::HttpStatus)
    );

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let dead_remote = open(&dead_url, &Transport::online(), "dead-cache").unwrap();
    assert!(dead_remote.object(&store, key).unwrap().is_none());
    let dead_status = dead_remote.status();
    assert!(!dead_status.reached && dead_status.failures >= 1 && dead_status.unavailable());
    assert_eq!(dead_status.failure_kind, Some(RemoteFailureKind::Transport));
    let warning = dead_remote.unavailable_warning().unwrap();
    assert!(warning.contains("transport error"), "{warning}");
    assert!(!warning.contains(&dead_url), "{warning}");

    assert!(open(&denied_url, &Transport::offline(), "offline-http").is_none());

    let file_dir = dir.path().join("file-depot");
    std::fs::create_dir_all(&file_dir).unwrap();
    let file_url = format!("file://{}", file_dir.display());
    let file_remote = open(&file_url, &Transport::offline(), "offline-file").unwrap();
    assert!(file_remote.object(&store, key).unwrap().is_none());
    assert!(file_remote.status().reached && !file_remote.status().unavailable());
}
