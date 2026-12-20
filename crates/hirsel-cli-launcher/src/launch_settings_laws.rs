use super::*;
use hirsel_config_schema::Config;
use hirsel_config_schema::host_v1::{Binding, DnsEntry, DnsProviderSpec, Host};
use std::io::ErrorKind;

#[test]
fn registry_readiness_host_settings_require_opt_in_and_keep_the_limits() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let arguments = || {
        vec![
            "--hirsel-compiler-settings=/etc/hirsel/registry/settings.hcfg".into(),
            format!("{REGISTRY_HOST_SETTINGS}{}", file.path().display()),
            "--set".into(),
            "host.registry.http_slots=8".into(),
        ]
    };
    for (fields, recording) in [
        ("threshold_ms: Some(12)", None),
        ("enabled: Some(false), memory_bytes: Some(8192)", None),
        (
            "enabled: Some(true)",
            Some("--registry-readiness-flight=1000,65536,60000"),
        ),
        (
            "enabled: Some(true), threshold_ms: Some(250), memory_bytes: Some(8192), interval_ms: Some(90000)",
            Some("--registry-readiness-flight=250,8192,90000"),
        ),
    ] {
        std::fs::write(
            file.path(),
            format!("host_v1.Host(registry_readiness: Some(RegistryReadiness({fields})))"),
        )
        .unwrap();
        let expected = ["--hirsel-compiler-settings=/etc/hirsel/registry/settings.hcfg"]
            .into_iter()
            .chain(recording)
            .chain(["--set", "host.registry.http_slots=8"])
            .collect::<Vec<_>>();
        assert_eq!(registry_readiness_arguments(arguments()).unwrap(), expected);
    }
    for (setting, value) in [
        ("enabled", "1"),
        ("memory_bytes", "8191"),
        ("threshold_ms", "0"),
        ("threshold_ms", "18446744073709551615"),
        ("interval_ms", "59999"),
    ] {
        std::fs::write(
            file.path(),
            format!("host_v1.Host(registry_readiness: Some(RegistryReadiness({setting}: Some({value}))))"),
        )
        .unwrap();
        assert!(
            registry_readiness_arguments(arguments())
                .unwrap_err()
                .to_string()
                .contains(setting)
        );
    }
}

fn test_edge_vault(work: &std::path::Path) -> (crate::sealed_store::Vault, [u8; 32]) {
    let vault = crate::sealed_store::Vault::at(work);
    vault
        .init(hirsel_core_net::host_envelope::public(&[37; 32]).unwrap())
        .unwrap();
    let recipient = vault.recipient().unwrap();
    let ciphertext = crate::sealed_store::encrypt("edge.1", 1, &recipient, &[42; 32]).unwrap();
    vault.install("edge.1", &ciphertext, false).unwrap();
    (vault, recipient)
}

fn certs_with_dns(entries: Vec<DnsEntry>) -> CertSettings {
    CertSettings {
        directory: Some("https://acme-staging-v02.api.letsencrypt.org/directory".into()),
        contact: Some("mailto:ops@example.org".into()),
        terms_agreed: Some(true),
        dns: Some(entries),
    }
}

fn dns_error(err: &std::io::Error) -> &DnsCredentialError {
    err.get_ref()
        .and_then(|inner| inner.downcast_ref::<DnsCredentialError>())
        .unwrap_or_else(|| panic!("expected typed DnsCredentialError, got: {err}"))
}

fn run_isolated_config(law: &str, marker: &str, body: impl FnOnce(&std::path::Path)) {
    if let Some(work) = std::env::var_os(marker) {
        body(std::path::Path::new(&work));
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let mut child = hirsel_test_platform::process::command();
    child
        .env(marker, work.path())
        .env("XDG_CONFIG_HOME", work.path().join("config"));
    hirsel_test_platform::process::run_exactly(child, law);
}

#[test]
fn edge_start_allows_http01_only_hosts_without_dns_entries() {
    run_isolated_config(
        "launch_settings::tests::edge_start_allows_http01_only_hosts_without_dns_entries",
        "HIRSEL_TEST_EDGE_START_HTTP01",
        |work| {
            let (_vault, _recipient) = test_edge_vault(work);
            let edge = Edge { kek: vec![1] };

            for certs in [
                None,
                Some(CertSettings {
                    directory: None,
                    contact: None,
                    terms_agreed: None,
                    dns: None,
                }),
                Some(certs_with_dns(Vec::new())),
            ] {
                let (rights, words) = edge_start(&edge, certs.as_ref(), work).unwrap();
                assert_eq!(rights.len(), 1, "expected only the single KEK right");
                assert!(
                    words.iter().any(|w| w == "--certs-dns-grants=00000000"),
                    "expected empty DNS grant list in {words:?}"
                );
            }
        },
    );
}

fn cf_entry(name: impl Into<String>, zone: &str, token: Binding) -> DnsEntry {
    DnsEntry {
        name: name.into(),
        provider: DnsProviderSpec::Cloudflare {
            zone_id: zone.into(),
            token,
        },
    }
}

fn r53_entry(name: impl Into<String>, zone: &str, id: &str, secret_key: Binding) -> DnsEntry {
    DnsEntry {
        name: name.into(),
        provider: DnsProviderSpec::Route53 {
            hosted_zone: zone.into(),
            access_key_id: id.into(),
            secret_key,
        },
    }
}

#[test]
fn edge_start_refuses_missing_unreadable_or_malformed_dns_credentials() {
    run_isolated_config(
        "launch_settings::tests::edge_start_refuses_missing_unreadable_or_malformed_dns_credentials",
        "HIRSEL_TEST_EDGE_START_DNS01",
        |work| {
            let (vault, recipient) = test_edge_vault(work);
            let edge = Edge { kek: vec![1] };
            let file_bind = |p: &std::path::Path| Binding::File(p.display().to_string());
            let write_bind = |name: &str, raw: &[u8]| {
                let p = work.join(name);
                std::fs::write(&p, raw).unwrap();
                file_bind(&p)
            };
            let refuse_one = |entry: DnsEntry| {
                edge_start(&edge, Some(&certs_with_dns(vec![entry])), work)
                    .err()
                    .expect("refused")
            };

            let missing_file = work.join("missing-cf-token");
            let dir_path = work.join("not-a-file");
            std::fs::create_dir(&dir_path).unwrap();
            const ENV_NAME: &str = "HIRSEL_TEST_MISSING_DNS01_CREDENTIAL_9225";
            assert!(std::env::var_os(ENV_NAME).is_none());

            use DnsCredentialFailure as F;
            let sealed = |n: &str| Binding::Sealed(n.into());
            let env = Binding::Environment(ENV_NAME.into());
            let bad = |entry: DnsEntry, kind, provider, ok: fn(&F) -> bool| {
                let name = entry.name.clone();
                let err = refuse_one(entry);
                if let Some(kind) = kind {
                    assert_eq!(err.kind(), kind, "{name}");
                }
                let t = dns_error(&err);
                assert_eq!(
                    (t.scope, t.entry.as_str(), t.provider),
                    ("host.certs.dns", name.as_str(), provider)
                );
                assert!(ok(&t.failure), "{name}: {:?}", t.failure);
            };
            bad(
                cf_entry("cloudflare", "zone-1", file_bind(&missing_file)),
                Some(ErrorKind::NotFound),
                "cloudflare",
                |f| matches!(f, F::UnreadableFile { .. }),
            );
            bad(
                r53_entry("aws-primary", "Z123", "AKIATEST", file_bind(&dir_path)),
                None,
                "route53",
                |f| matches!(f, F::UnreadableFile { .. }),
            );
            bad(
                cf_entry("cf-env", "zone-1", env),
                Some(ErrorKind::NotFound),
                "cloudflare",
                |f| matches!(f, F::MissingEnv(n) if n == ENV_NAME),
            );
            bad(
                cf_entry("cf-sealed-missing", "zone-1", sealed("cf_missing")),
                None,
                "cloudflare",
                |f| matches!(f, F::UnreadableSealed { name, .. } if name == "cf_missing"),
            );
            bad(
                cf_entry("cf-sealed-invalid", "zone-1", sealed("../escape")),
                Some(ErrorKind::InvalidInput),
                "cloudflare",
                |f| matches!(f, F::InvalidSealedName(n) if n == "../escape"),
            );

            for (label, raw, forbidden, expect_empty) in [
                ("empty", &b""[..], "empty", true),
                ("newlines-only", b"\r\n\n", "newlines-only", true),
                ("embedded-newline", b"secretA\nsecretB", "secretA", false),
                ("control-byte", b"secretNul\x00tail", "secretNul", false),
                ("whitespace", b"secret space", "secret", false),
                ("non-ascii", b"secret\xffbyte", "secret", false),
            ] {
                let err = refuse_one(cf_entry(
                    format!("cf-{label}"),
                    "zone-1",
                    write_bind(&format!("bad-{label}"), raw),
                ));
                assert_eq!(err.kind(), ErrorKind::InvalidData);
                let t = dns_error(&err);
                assert_eq!(t.entry, format!("cf-{label}"));
                if expect_empty {
                    assert_eq!(t.failure, DnsCredentialFailure::Empty);
                } else {
                    assert!(matches!(t.failure, DnsCredentialFailure::Malformed(_)));
                    assert!(
                        !err.to_string().contains(forbidden),
                        "{label} leaked: {err}"
                    );
                }
            }

            let cf_bind = write_bind("good-cf", b"valid-cf-token-123\r\n");
            let mixed = certs_with_dns(vec![
                cf_entry("good", "zone-good", cf_bind.clone()),
                cf_entry("broken", "zone-bad", file_bind(&missing_file)),
            ]);
            let err = edge_start(&edge, Some(&mixed), work)
                .err()
                .expect("refused");
            assert_eq!(dns_error(&err).entry, "broken");

            let sealed_r53 =
                crate::sealed_store::encrypt("r53_key", 1, &recipient, b"r53-test-val\n").unwrap();
            vault.install("r53_key", &sealed_r53, false).unwrap();
            let valid = certs_with_dns(vec![
                cf_entry("cf-primary", "zone-alpha", cf_bind.clone()),
                r53_entry(
                    "r53-café-日本",
                    "Z-λ-Ω",
                    "AKIAPUBLICTEST",
                    Binding::Sealed("r53_key".into()),
                ),
                cf_entry("cf-ümlaut", "zone-naïve-42", cf_bind),
            ]);
            let (rights, words) = edge_start(&edge, Some(&valid), work).unwrap();
            use hirsel_core_net::secret_rights as sr;
            assert_eq!(rights.len(), 4);
            assert_eq!(rights[1].policy, "tls_send(api.cloudflare.com)");
            assert_eq!(rights[1].material.as_slice(), b"valid-cf-token-123");
            assert_eq!(rights[2].label, sr::label(sr::EDGE_DNS_CRED, 1));
            assert_eq!(rights[2].policy, "kdf");
            assert_eq!(
                rights[2].material.as_slice(),
                br#"{"AccessKeyId":"AKIAPUBLICTEST","SecretAccessKey":"r53-test-val","Token":"","Expiration":"never"}"#
            );
            let hex = words
                .iter()
                .find_map(|w| w.strip_prefix("--certs-dns-grants="))
                .unwrap();
            assert_eq!(
                hex,
                "0300000000000000020000000a00000063662d7072696d617279000000000a0000007a6f6e652d616c7068610100000006000000100000007235332d636166c3a92de697a5e69cac01000000070000005a2dcebb2dcea902000000020000000a00000063662dc3bc6d6c617574000000000e0000007a6f6e652d6e61c3af76652d3432"
            );
            assert_no_secrets(
                &words,
                &["valid-cf-token-123", "r53-test-val", "AKIAPUBLICTEST"],
            );

            for (label, key_id, secret) in [
                ("secret-quote", "AKIAGOOD", &b"bad\"secret"[..]),
                ("secret-backslash", "AKIAGOOD", b"bad\\secret"),
                ("id-space", "AKIA BAD", b"r53-test-val"),
            ] {
                let err = refuse_one(r53_entry(
                    format!("aws-{label}"),
                    "ZGOOD",
                    key_id,
                    write_bind(&format!("r53-{label}"), secret),
                ));
                assert_eq!(err.kind(), ErrorKind::InvalidData, "{label}");
                assert!(matches!(
                    dns_error(&err).failure,
                    DnsCredentialFailure::Malformed(_)
                ));
                assert!(
                    !err.to_string().to_lowercase().contains("bad"),
                    "{label} leaked: {err}"
                );
            }
        },
    );
}

#[test]
fn host_policy_binds_retired_code_budget() {
    fn resolve(value: Option<&str>) -> Result<u64, String> {
        let mut settings = Assignments::default();
        if let Some(value) = value {
            settings.insert(&format!("{}={value}", MODULE_RETIRED.key))?;
        }
        let policy = HostPolicy::resolve(&mut settings, None)?;
        settings.finish()?;
        Ok(policy.retired_code_bytes)
    }

    assert_eq!(resolve(None).unwrap(), 256 << 20);
    assert_eq!(resolve(Some("0")).unwrap(), 0);
    assert_eq!(resolve(Some("18446744073709551615")).unwrap(), u64::MAX);
    for invalid in ["-1", "18446744073709551616"] {
        assert!(
            resolve(Some(invalid))
                .unwrap_err()
                .contains(MODULE_RETIRED.key)
        );
    }
}

#[test]
fn host_policy_refuses_malformed_dns_credential_bindings() {
    for doc in [
        r#"host_v1.Host(certs: Some(CertSettings(dns: Some([
            DnsEntry(name: "cf", provider: Cloudflare(zone_id: "z1", token: Environment("")))
        ]))))"#,
        r#"host_v1.Host(certs: Some(CertSettings(dns: Some([
            DnsEntry(name: "cf", provider: Cloudflare(zone_id: "z1", token: File("")))
        ]))))"#,
        r#"host_v1.Host(certs: Some(CertSettings(dns: Some([
            DnsEntry(name: "cf", provider: Cloudflare(zone_id: "z1", token: Sealed("../bad")))
        ]))))"#,
    ] {
        let host = Host::read(doc.as_bytes(), Default::default()).unwrap();
        let err = HostPolicy::resolve(&mut Assignments::default(), Some(&host)).unwrap_err();
        assert!(
            err.contains("host.certs.dns"),
            "expected host.certs.dns refusal, got: {err}"
        );
    }
}

#[test]
fn dev_and_host_bind_open_publication_limits() {
    use hirsel_config_schema::host_v1::DevSession;
    let values = |policy: HostPolicy| {
        [
            policy.place_image_bytes,
            policy.place_publish_cpu_seconds,
            policy.place_publish_wall_ms,
            policy.place_publish_memory_bytes,
        ]
    };
    let defaults = HostPolicy::development(&mut Assignments::default(), None).unwrap();
    assert_eq!(values(defaults), values(HostPolicy::default()));
    assert_eq!(defaults.place_image_bytes, 128 << 20);
    for expected in [
        [64 << 20, 1, 23, 8 << 20],
        [192 << 20, 180, 400_000, 2 << 30],
    ] {
        let [image, cpu, wall, memory] = expected;
        let places = format!(
            "places: Some(PlacesSettings(image_bytes: Some({image}), publish: Some(PlacesPublishSettings(cpu_seconds: Some({cpu}), wall_ms: Some({wall}), memory_bytes: Some({memory})))))"
        );
        let file = format!("host_v1.DevSession(host: DevHost({places}))");
        let dev = DevSession::read(file.as_bytes(), Default::default()).unwrap();
        let file = format!("host_v1.Host({places})");
        let host = Host::read(file.as_bytes(), Default::default()).unwrap();
        assert_eq!(
            values(HostPolicy::development(&mut Assignments::default(), Some(&dev.host)).unwrap()),
            expected
        );
        assert_eq!(
            values(HostPolicy::resolve(&mut Assignments::default(), Some(&host)).unwrap()),
            expected
        );
        let mut cli = Assignments::default();
        for (field, n) in [
            PLACE_IMAGE_BYTES,
            PLACE_PUBLISH_CPU,
            PLACE_PUBLISH_WALL,
            PLACE_PUBLISH_MEMORY,
        ]
        .into_iter()
        .zip(expected)
        {
            let pair = format!("{}={n}", field.key);
            cli.insert(&pair).unwrap();
            let mut conflict = Assignments::default();
            conflict.insert(&pair).unwrap();
            assert!(
                HostPolicy::development(&mut conflict, Some(&dev.host))
                    .unwrap_err()
                    .contains(field.key)
            );
            let mut invalid = Assignments::default();
            invalid.insert(&format!("{}=0", field.key)).unwrap();
            assert!(
                HostPolicy::development(&mut invalid, None)
                    .unwrap_err()
                    .contains(field.key)
            );
        }
        assert_eq!(
            values(HostPolicy::resolve(&mut cli.clone(), None).unwrap()),
            expected
        );
        assert_eq!(
            values(HostPolicy::development(&mut cli, None).unwrap()),
            expected
        );
        cli.finish().unwrap();
    }
}

fn assert_no_secrets<S: AsRef<str>>(texts: &[S], forbidden: &[&str]) {
    for secret in forbidden {
        let hex = hirsel_core_ids::hex::encode(secret.as_bytes());
        assert!(
            texts
                .iter()
                .all(|t| !t.as_ref().contains(secret) && !t.as_ref().to_lowercase().contains(&hex)),
            "secret material leaked"
        );
    }
}

#[test]
fn dns_wire_outputs_match_golden_and_refuse_invalid_inputs() {
    use hirsel_core_net::secret_rights as sr;
    use std::io::Write;
    use std::os::fd::AsRawFd;

    let dir = tempfile::tempdir().unwrap();
    let (empty_state, cwd) = (dir.path().join("none"), dir.path().join("cwd"));
    std::fs::create_dir_all(&empty_state).unwrap();
    std::fs::create_dir_all(cwd.join("identity")).unwrap();
    let mut cmd = std::process::Command::new("fleet_control");
    assert!(fleet_dns(&empty_state, &mut cmd).unwrap().is_none());
    assert_eq!(cmd.get_args().collect::<Vec<_>>(), [""]);

    let bin = std::env::var_os("HIRSEL_FLEET_TEST_CONTROL")
        .map(|d| std::path::PathBuf::from(d).join("fleet_control"));
    let services = bin
        .as_deref()
        .map(|b| hirsel_host_tools::launch::services(b).unwrap());
    let check_ctrl = |arg: &str, right: Option<sr::SecretRight>, code: i32, needle: &str| {
        let (Some(binary), Some(svc)) = (bin.as_deref(), services.as_ref()) else {
            return;
        };
        let mut c = std::process::Command::new(binary);
        c.current_dir(&cwd)
            .args(["127.0.0.1:0", arg, ""])
            .args(["64", "64", "64", "1", "10", "10000", "64"])
            .env_remove(sr::SECRET_RIGHTS_ENV);
        svc.direct(&mut c).unwrap();
        let entry = sr::credential_document(b"AKIAENTRYTEST", b"synthetic-entry", b"", b"never");
        let mut rights = vec![sr::SecretRight {
            label: sr::label(sr::ENTRY_CRED, 0),
            policy: "kdf".into(),
            material: entry.unwrap(),
        }];
        rights.extend(right);
        let (read, write) = sr::blocking_pipe().unwrap();
        let read = rustix::io::fcntl_dupfd_cloexec(&read, 16).unwrap();
        let bytes = sr::encode(&rights).unwrap();
        std::fs::File::from(write).write_all(&bytes).unwrap();
        rustix::io::fcntl_setfd(&read, rustix::io::FdFlags::empty()).unwrap();
        let target = sr::designation(std::process::id() as i32, read.as_raw_fd());
        let out = c.env(sr::SECRET_RIGHTS_ENV, target).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{err}");
        assert!(err.contains(needle), "{err}");
    };
    check_ctrl("", None, 66, "STATE/identity needs key.der");

    let state = dir.path().join("fleet");
    let id = state.join("identity");
    std::fs::create_dir_all(&id).unwrap();
    std::fs::write(id.join("cf.key"), b"synthetic-fleet-cf-token\n").unwrap();
    std::fs::write(id.join("r53.key"), b"synthetic-fleet-r53-secret\n").unwrap();
    let secrets = [
        "synthetic-fleet-cf-token",
        "synthetic-fleet-r53-secret",
        "AKIAPUBLICSTEER",
    ];
    for (case, doc, expected) in [
        (
            "cf-3-edges",
            r#"host_v1.FleetDnsSteering(record_name: "edge.example.test", address_zone: "example.test", provider: Cloudflare(zone_id: "zone-public-01", token: File("cf.key")), edges: [FleetEdgeHost(node: 11, addresses: ["203.0.113.10", "2001:db8::10"]), FleetEdgeHost(node: 22, addresses: ["198.51.100.20"]), FleetEdgeHost(node: 33, addresses: ["192.0.2.30", "2001:db8::30", "2001:db8::31"])])"#,
            "0c0000006578616d706c652e74657374000000000200000011000000656467652e6578616d706c652e74657374000000000e0000007a6f6e652d7075626c69632d3031030000000b00000000000000020000000c0000003230332e302e3131332e31300c000000323030313a6462383a3a31301600000000000000010000000d0000003139382e35312e3130302e32302100000000000000030000000a0000003139322e302e322e33300c000000323030313a6462383a3a33300c000000323030313a6462383a3a3331",
        ),
        (
            "r53-2-edges",
            r#"host_v1.FleetDnsSteering(record_name: "edge.example.org", address_zone: "example.org", provider: Route53(hosted_zone: "ZPUBLIC99", access_key_id: "AKIAPUBLICSTEER", secret_key: File("r53.key")), edges: [FleetEdgeHost(node: 7, addresses: ["203.0.113.7", "2001:db8::7"]), FleetEdgeHost(node: 9, addresses: ["198.51.100.9", "2001:db8::9"])])"#,
            "0b0000006578616d706c652e6f7267000000000600000010000000656467652e6578616d706c652e6f726701000000090000005a5055424c49433939020000000700000000000000020000000b0000003230332e302e3131332e370b000000323030313a6462383a3a370900000000000000020000000c0000003139382e35312e3130302e390b000000323030313a6462383a3a39",
        ),
    ] {
        std::fs::write(id.join("dns.hcfg"), doc).unwrap();
        let mut c = std::process::Command::new("fleet_control");
        let right = fleet_dns(&state, &mut c).unwrap().expect(case);
        let arg = c.get_args().next().unwrap().to_str().unwrap().to_owned();
        assert_eq!(
            (c.get_args().count(), arg.as_str()),
            (1, expected),
            "{case}"
        );
        assert_no_secrets(&[arg.as_str()], &secrets);
        check_ctrl(&arg, Some(right), 66, "STATE/identity needs key.der");
        check_ctrl(&arg, None, 64, "invalid STATE/identity/dns.hcfg steering");
    }

    for doc in [
        "not valid hcfg",
        r#"host_v1.FleetDnsSteering(record_name: "e", address_zone: "e", provider: Cloudflare(zone_id: "", token: File("cf.key")), edges: [])"#,
        r#"host_v1.FleetDnsSteering(record_name: "e", address_zone: "e", provider: Cloudflare(zone_id: "z1", token: File("missing.key")), edges: [])"#,
    ] {
        std::fs::write(id.join("dns.hcfg"), doc).unwrap();
        let mut c = std::process::Command::new("fleet_control");
        assert!(fleet_dns(&state, &mut c).is_err());
        assert_eq!(c.get_args().count(), 0);
    }
    let bad_kind = dns_wire_call(9, &()).unwrap_err().kind();
    assert_eq!(bad_kind, ErrorKind::InvalidData);
    check_ctrl("zz", None, 64, "invalid STATE/identity/dns.hcfg steering");
}
