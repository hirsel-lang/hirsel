use crate::remote::Remote;
use hirsel_config_schema::user_v1::{Tester, Tier};
use hirsel_pkg::package_store::Transport;

#[test]
fn sealed_bearer_binding_refuses_the_depot_session() {
    let cache = tempfile::tempdir().unwrap();
    for field in ["read_auth", "write_auth"] {
        let config = hirsel_config_schema::user_config::decode(
            format!(
                r#"user_v1.Config(routes: [], cache: Some(Remote(
                    url: "https://cache.invalid", trusted: ["{}"], trusted_checkers: [], trusted_testers: [], verdict_epochs: [],
                    {field}: Some(Bearer(Sealed("depot-token"))),
                    settings: Some(RemoteSettings(record_bytes: Some(4096),
                        blob_bytes: Some(4096), work_bytes: Some(65536))))))"#,
                "01".repeat(32),
            )
            .as_bytes(),
        )
        .unwrap();
        let result = Remote::new(
            config.cache.unwrap(),
            &Transport::online(),
            Default::default(),
            hirsel_compiler_id::IDENTITY,
            cache.path(),
        );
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
    let config = hirsel_config_schema::user_config::decode(r#"user_v1.Config(routes: [],
        cache: Some(Remote(url: "https://cache.invalid", trusted: [], trusted_checkers: [], trusted_testers: [], verdict_epochs: [],
            settings: Some(RemoteSettings(record_bytes: Some(4096), blob_bytes: Some(4096), work_bytes: Some(65536))))))"#.as_bytes())
        .unwrap().cache.unwrap();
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
            let result = Remote::new(
                config.clone(),
                &transport,
                Default::default(),
                hirsel_compiler_id::IDENTITY,
                cache.path(),
            );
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
    let config = hirsel_config_schema::user_config::decode(
        format!(
            r#"user_v1.Config(routes: [], cache: Some(Remote(
                url: "https://cache.invalid", trusted: [], trusted_checkers: [],
                trusted_testers: [Tester(key: "{}", tier: Sentinel)],
                verdict_epochs: [VerdictEpoch(domain: "tool:lean-v01", epoch: 5)],
                settings: Some(RemoteSettings(record_bytes: Some(4096),
                    blob_bytes: Some(4096), work_bytes: Some(65536))))))"#,
            "01".repeat(32),
        )
        .as_bytes(),
    )
    .unwrap()
    .cache
    .unwrap();
    assert!(
        Remote::new(
            config,
            &Transport::online(),
            Default::default(),
            hirsel_compiler_id::IDENTITY,
            cache.path(),
        )
        .is_err()
    );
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
        let config = hirsel_config_schema::user_config::decode(
            format!(
                r#"user_v1.Config(routes: [], cache: Some(Remote(
                    url: {url:?}, trusted: [{trusted:?}], trusted_checkers: [], trusted_testers: [], verdict_epochs: [],
                    settings: Some(RemoteSettings(
                        connect_s: Some(1), read_s: Some(1), down_s: Some(1),
                        record_bytes: Some(4096), blob_bytes: Some(4096), work_bytes: Some(65536))))))"#,
            )
            .as_bytes(),
        )
        .unwrap()
        .cache
        .unwrap();
        Remote::new(
            config,
            transport,
            Default::default(),
            hirsel_compiler_id::IDENTITY,
            &dir.path().join(name),
        )
        .unwrap()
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
