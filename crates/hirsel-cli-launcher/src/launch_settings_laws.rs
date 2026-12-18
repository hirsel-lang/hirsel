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

#[test]
fn edge_start_refuses_missing_unreadable_or_malformed_dns_credentials() {
    run_isolated_config(
        "launch_settings::tests::edge_start_refuses_missing_unreadable_or_malformed_dns_credentials",
        "HIRSEL_TEST_EDGE_START_DNS01",
        |work| {
            let (vault, recipient) = test_edge_vault(work);
            let edge = Edge { kek: vec![1] };

            let missing_file = work.join("missing-cf-token");
            let certs = certs_with_dns(vec![DnsEntry {
                name: "cloudflare".into(),
                provider: DnsProviderSpec::Cloudflare {
                    zone_id: "zone-1".into(),
                    token: Binding::File(missing_file.display().to_string()),
                },
            }]);
            let err = edge_start(&edge, Some(&certs), work)
                .err()
                .expect("missing Cloudflare token file must refuse edge_start");
            assert_eq!(err.kind(), ErrorKind::NotFound);
            let typed = dns_error(&err);
            assert_eq!(typed.scope, "host.certs.dns");
            assert_eq!(typed.entry, "cloudflare");
            assert_eq!(typed.provider, "cloudflare");
            assert!(matches!(
                typed.failure,
                DnsCredentialFailure::UnreadableFile { .. }
            ));

            let dir_path = work.join("not-a-file");
            std::fs::create_dir(&dir_path).unwrap();
            let certs = certs_with_dns(vec![DnsEntry {
                name: "aws-primary".into(),
                provider: DnsProviderSpec::Route53 {
                    hosted_zone: "Z123".into(),
                    access_key_id: "AKIATEST".into(),
                    secret_key: Binding::File(dir_path.display().to_string()),
                },
            }]);
            let err = edge_start(&edge, Some(&certs), work)
                .err()
                .expect("unreadable Route 53 secret path must refuse edge_start");
            let typed = dns_error(&err);
            assert_eq!(typed.entry, "aws-primary");
            assert_eq!(typed.provider, "route53");
            assert!(matches!(
                typed.failure,
                DnsCredentialFailure::UnreadableFile { .. }
            ));

            let env_name = "HIRSEL_TEST_MISSING_DNS01_CREDENTIAL_9225";
            assert!(std::env::var_os(env_name).is_none());
            let certs = certs_with_dns(vec![DnsEntry {
                name: "cf-env".into(),
                provider: DnsProviderSpec::Cloudflare {
                    zone_id: "zone-1".into(),
                    token: Binding::Environment(env_name.into()),
                },
            }]);
            let err = edge_start(&edge, Some(&certs), work)
                .err()
                .expect("missing env DNS credential must refuse edge_start");
            assert_eq!(err.kind(), ErrorKind::NotFound);
            let typed = dns_error(&err);
            assert_eq!(typed.entry, "cf-env");
            assert_eq!(
                typed.failure,
                DnsCredentialFailure::MissingEnv(env_name.into())
            );

            let certs = certs_with_dns(vec![DnsEntry {
                name: "cf-sealed-missing".into(),
                provider: DnsProviderSpec::Cloudflare {
                    zone_id: "zone-1".into(),
                    token: Binding::Sealed("cf_missing".into()),
                },
            }]);
            let err = edge_start(&edge, Some(&certs), work)
                .err()
                .expect("missing sealed DNS credential must refuse edge_start");
            let typed = dns_error(&err);
            assert_eq!(typed.entry, "cf-sealed-missing");
            assert!(matches!(
                &typed.failure,
                DnsCredentialFailure::UnreadableSealed { name, .. } if name == "cf_missing"
            ));

            let certs = certs_with_dns(vec![DnsEntry {
                name: "cf-sealed-invalid".into(),
                provider: DnsProviderSpec::Cloudflare {
                    zone_id: "zone-1".into(),
                    token: Binding::Sealed("../escape".into()),
                },
            }]);
            let err = edge_start(&edge, Some(&certs), work)
                .err()
                .expect("invalid sealed secret name must refuse edge_start");
            assert_eq!(err.kind(), ErrorKind::InvalidInput);
            let typed = dns_error(&err);
            assert_eq!(
                typed.failure,
                DnsCredentialFailure::InvalidSealedName("../escape".into())
            );

            let cases: &[(&str, &[u8], &str, bool)] = &[
                ("empty", b"", "empty", true),
                ("newlines-only", b"\r\n\n", "newlines-only", true),
                ("embedded-newline", b"secretA\nsecretB", "secretA", false),
                ("control-byte", b"secretNul\x00tail", "secretNul", false),
                ("whitespace", b"secret space", "secret", false),
                ("non-ascii", b"secret\xffbyte", "secret", false),
            ];
            for (label, raw, forbidden_leak, expect_empty) in cases {
                let path = work.join(format!("bad-{label}"));
                std::fs::write(&path, raw).unwrap();
                let certs = certs_with_dns(vec![DnsEntry {
                    name: format!("cf-{label}"),
                    provider: DnsProviderSpec::Cloudflare {
                        zone_id: "zone-1".into(),
                        token: Binding::File(path.display().to_string()),
                    },
                }]);
                let err = edge_start(&edge, Some(&certs), work)
                    .err()
                    .unwrap_or_else(|| panic!("malformed credential {label} must refuse"));
                assert_eq!(err.kind(), ErrorKind::InvalidData);
                let typed = dns_error(&err);
                assert_eq!(typed.entry, format!("cf-{label}"));
                if *expect_empty {
                    assert_eq!(typed.failure, DnsCredentialFailure::Empty);
                } else {
                    assert!(matches!(typed.failure, DnsCredentialFailure::Malformed(_)));
                    let msg = err.to_string();
                    assert!(
                        !msg.contains(forbidden_leak),
                        "diagnostic for {label} leaked secret bytes: {msg}"
                    );
                }
            }

            let good_cf = work.join("good-cf");
            std::fs::write(&good_cf, b"valid-cf-token-123\r\n").unwrap();
            let mixed = certs_with_dns(vec![
                DnsEntry {
                    name: "good".into(),
                    provider: DnsProviderSpec::Cloudflare {
                        zone_id: "zone-good".into(),
                        token: Binding::File(good_cf.display().to_string()),
                    },
                },
                DnsEntry {
                    name: "broken".into(),
                    provider: DnsProviderSpec::Cloudflare {
                        zone_id: "zone-bad".into(),
                        token: Binding::File(missing_file.display().to_string()),
                    },
                },
            ]);
            let err = edge_start(&edge, Some(&mixed), work)
                .err()
                .expect("mixed valid+missing DNS entries must refuse edge_start");
            assert_eq!(dns_error(&err).entry, "broken");

            let sealed_r53 =
                crate::sealed_store::encrypt("r53_key", 1, &recipient, b"valid-r53-secret\n")
                    .unwrap();
            vault.install("r53_key", &sealed_r53, false).unwrap();
            let valid = certs_with_dns(vec![
                DnsEntry {
                    name: "cf".into(),
                    provider: DnsProviderSpec::Cloudflare {
                        zone_id: "zone-good".into(),
                        token: Binding::File(good_cf.display().to_string()),
                    },
                },
                DnsEntry {
                    name: "aws".into(),
                    provider: DnsProviderSpec::Route53 {
                        hosted_zone: "ZGOOD".into(),
                        access_key_id: "AKIAGOOD".into(),
                        secret_key: Binding::Sealed("r53_key".into()),
                    },
                },
            ]);
            let (rights, words) = edge_start(&edge, Some(&valid), work).unwrap();
            assert_eq!(rights.len(), 3, "expected 1 KEK + 2 DNS rights");
            assert_eq!(rights[1].policy, "tls_send(api.cloudflare.com)");
            assert_eq!(rights[1].material.as_slice(), b"valid-cf-token-123");
            assert_eq!(
                rights[2].label,
                hirsel_core_net::secret_rights::label(
                    hirsel_core_net::secret_rights::EDGE_DNS_CRED,
                    1
                )
            );
            assert_eq!(rights[2].policy, "kdf");
            assert_eq!(
                rights[2].material.as_slice(),
                format!(
                    r#"{{"AccessKeyId":"AKIAGOOD","SecretAccessKey":"{}","Token":"","Expiration":"never"}}"#,
                    "valid-r53-secret"
                )
                .as_bytes()
            );
            assert!(
                words.iter().any(|w| {
                    w.starts_with("--certs-dns-grants=") && w != "--certs-dns-grants=00000000"
                }),
                "expected encoded DNS grants in {words:?}"
            );
            let key_hex = hirsel_core_ids::hex::encode(b"AKIAGOOD");
            assert!(
                words
                    .iter()
                    .all(|w| !w.contains("AKIAGOOD") && !w.to_lowercase().contains(&key_hex)),
                "an argument names the Route 53 key id: {words:?}"
            );

            for (label, key_id, secret) in [
                ("secret-quote", "AKIAGOOD", &b"bad\"secret"[..]),
                ("secret-backslash", "AKIAGOOD", b"bad\\secret"),
                ("id-quote", "AKIA\"BAD", b"valid-r53-secret"),
                ("id-backslash", "AKIA\\BAD", b"valid-r53-secret"),
                ("id-space", "AKIA BAD", b"valid-r53-secret"),
                ("id-empty", "", b"valid-r53-secret"),
            ] {
                let path = work.join(format!("r53-{label}"));
                std::fs::write(&path, secret).unwrap();
                let certs = certs_with_dns(vec![DnsEntry {
                    name: format!("aws-{label}"),
                    provider: DnsProviderSpec::Route53 {
                        hosted_zone: "ZGOOD".into(),
                        access_key_id: key_id.into(),
                        secret_key: Binding::File(path.display().to_string()),
                    },
                }]);
                let err = edge_start(&edge, Some(&certs), work)
                    .err()
                    .unwrap_or_else(|| panic!("Route 53 {label} must refuse"));
                assert_eq!(err.kind(), ErrorKind::InvalidData, "{label}");
                let typed = dns_error(&err);
                assert_eq!(typed.entry, format!("aws-{label}"));
                assert!(matches!(typed.failure, DnsCredentialFailure::Malformed(_)));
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

fn assert_no_secrets(texts: &[&str], forbidden: &[&str], context: &str) {
    for secret in forbidden {
        let hex = hirsel_core_ids::hex::encode(secret.as_bytes());
        assert!(
            texts
                .iter()
                .all(|t| !t.contains(secret) && !t.to_lowercase().contains(&hex)),
            "{context}: secret material leaked"
        );
    }
}

fn fleet_steering_doc(
    record: &str,
    zone: &str,
    provider: &str,
    edges: &[(u64, &[&str])],
) -> String {
    let edges: Vec<_> = edges
        .iter()
        .map(|(node, addrs)| {
            let quoted: Vec<_> = addrs.iter().map(|a| format!("{a:?}")).collect();
            format!(
                "FleetEdgeHost(node: {node}, addresses: [{}])",
                quoted.join(", ")
            )
        })
        .collect();
    format!(
        "host_v1.FleetDnsSteering(record_name: {record:?}, address_zone: {zone:?}, provider: {provider}, edges: [{}])",
        edges.join(", ")
    )
}

fn run_fleet_control_dns_check(
    binary: &std::path::Path,
    cwd: &std::path::Path,
    dns_arg: &str,
    right: Option<&hirsel_core_net::secret_rights::SecretRight>,
) -> (Option<i32>, String) {
    use hirsel_core_net::secret_rights::{
        ENTRY_CRED, SECRET_RIGHTS_ENV, SecretRight, blocking_pipe, credential_document,
        designation, encode, label,
    };
    use std::io::Write;
    use std::os::fd::AsRawFd;

    let mut cmd = std::process::Command::new(binary);
    cmd.current_dir(cwd)
        .args([
            "127.0.0.1:0",
            dns_arg,
            "",
            "64",
            "64",
            "64",
            "1",
            "10",
            "10000",
            "64",
        ])
        .env_remove(SECRET_RIGHTS_ENV);
    hirsel_launch::services(binary)
        .unwrap()
        .direct(&mut cmd)
        .unwrap();
    let mut rights = vec![SecretRight {
        label: label(ENTRY_CRED, 0),
        policy: "kdf".into(),
        material: credential_document(b"AKIAENTRYTEST", b"synthetic-entry", b"", b"never").unwrap(),
    }];
    if let Some(right) = right {
        rights.push(SecretRight {
            label: right.label,
            policy: right.policy.clone(),
            material: right.material.clone(),
        });
    }
    let (read, write) = blocking_pipe().unwrap();
    let read = rustix::io::fcntl_dupfd_cloexec(&read, 16).unwrap();
    std::fs::File::from(write)
        .write_all(&encode(&rights).unwrap())
        .unwrap();
    rustix::io::fcntl_setfd(&read, rustix::io::FdFlags::empty()).unwrap();
    cmd.env(
        SECRET_RIGHTS_ENV,
        designation(std::process::id() as i32, read.as_raw_fd()),
    );
    let out = cmd.output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn dns_wire_outputs_match_golden_and_refuse_invalid_inputs() {
    run_isolated_config(
        "launch_settings::tests::dns_wire_outputs_match_golden_and_refuse_invalid_inputs",
        "HIRSEL_TEST_DNS_WIRE_READERS",
        |work| {
            let (_vault, _recipient) = test_edge_vault(work);
            let edge = Edge { kek: vec![1] };
            let cf_token = work.join("cf-token");
            let r53_secret = work.join("r53-secret");
            std::fs::write(&cf_token, b"synthetic-cf-token\n").unwrap();
            std::fs::write(&r53_secret, b"synthetic-r53-secret\n").unwrap();

            let certs = certs_with_dns(vec![
                DnsEntry {
                    name: "cf-primary".into(),
                    provider: DnsProviderSpec::Cloudflare {
                        zone_id: "zone-alpha".into(),
                        token: Binding::File(cf_token.display().to_string()),
                    },
                },
                DnsEntry {
                    name: "r53-café-日本".into(),
                    provider: DnsProviderSpec::Route53 {
                        hosted_zone: "Z-λ-Ω".into(),
                        access_key_id: "AKIAPUBLICTEST".into(),
                        secret_key: Binding::File(r53_secret.display().to_string()),
                    },
                },
                DnsEntry {
                    name: "cf-ümlaut".into(),
                    provider: DnsProviderSpec::Cloudflare {
                        zone_id: "zone-naïve-42".into(),
                        token: Binding::File(cf_token.display().to_string()),
                    },
                },
            ]);
            let (_, words) = edge_start(&edge, Some(&certs), work).unwrap();
            let refs: Vec<_> = words.iter().map(String::as_str).collect();
            assert_no_secrets(
                &refs,
                &[
                    "synthetic-cf-token",
                    "synthetic-r53-secret",
                    "AKIAPUBLICTEST",
                ],
                "certs",
            );
            let certs_hex = words
                .iter()
                .find_map(|w| w.strip_prefix("--certs-dns-grants="))
                .unwrap();
            assert_eq!(
                certs_hex,
                "0300000000000000020000000a00000063662d7072696d617279000000000a0000007a6f6e652d616c7068610100000006000000100000007235332d636166c3a92de697a5e69cac01000000070000005a2dcebb2dcea902000000020000000a00000063662dc3bc6d6c617574000000000e0000007a6f6e652d6e61c3af76652d3432"
            );

            let empty_state = work.join("fleet-none");
            let control_cwd = work.join("fleet-control-cwd");
            std::fs::create_dir_all(&empty_state).unwrap();
            std::fs::create_dir_all(control_cwd.join("identity")).unwrap();
            let mut no_dns_cmd = std::process::Command::new("fleet_control");
            assert!(fleet_dns(&empty_state, &mut no_dns_cmd).unwrap().is_none());
            assert_eq!(no_dns_cmd.get_args().collect::<Vec<_>>(), [""]);

            let control_bin = std::env::var_os("HIRSEL_FLEET_TEST_CONTROL")
                .map(|dir| std::path::PathBuf::from(dir).join("fleet_control"));
            let assert_control = |dns_arg: &str,
                                  right: Option<&hirsel_core_net::secret_rights::SecretRight>,
                                  expected_code: i32,
                                  needle: &str,
                                  ctx: &str| {
                if let Some(binary) = control_bin.as_deref() {
                    let (code, stderr) =
                        run_fleet_control_dns_check(binary, &control_cwd, dns_arg, right);
                    assert_eq!(code, Some(expected_code), "{ctx}: {stderr}");
                    assert!(stderr.contains(needle), "{ctx}: {stderr}");
                }
            };
            assert_control("", None, 66, "STATE/identity needs key.der", "no-settings");

            let fleet_cases: &[(&str, String, &str, bool)] = &[
                (
                    "cf-3-edges",
                    fleet_steering_doc(
                        "edge.example.test",
                        "example.test",
                        r#"Cloudflare(zone_id: "zone-public-01", token: File("cf.key"))"#,
                        &[
                            (11, &["203.0.113.10", "2001:db8::10"]),
                            (22, &["198.51.100.20"]),
                            (33, &["192.0.2.30", "2001:db8::30", "2001:db8::31"]),
                        ],
                    ),
                    "0c0000006578616d706c652e74657374000000000200000011000000656467652e6578616d706c652e74657374000000000e0000007a6f6e652d7075626c69632d3031030000000b00000000000000020000000c0000003230332e302e3131332e31300c000000323030313a6462383a3a31301600000000000000010000000d0000003139382e35312e3130302e32302100000000000000030000000a0000003139322e302e322e33300c000000323030313a6462383a3a33300c000000323030313a6462383a3a3331",
                    true,
                ),
                (
                    "r53-2-edges",
                    fleet_steering_doc(
                        "edge.example.org",
                        "example.org",
                        r#"Route53(hosted_zone: "ZPUBLIC99", access_key_id: "AKIAPUBLICSTEER", secret_key: File("r53.key"))"#,
                        &[
                            (7, &["203.0.113.7", "2001:db8::7"]),
                            (9, &["198.51.100.9", "2001:db8::9"]),
                        ],
                    ),
                    "0b0000006578616d706c652e6f7267000000000600000010000000656467652e6578616d706c652e6f726701000000090000005a5055424c49433939020000000700000000000000020000000b0000003230332e302e3131332e370b000000323030313a6462383a3a370900000000000000020000000c0000003139382e35312e3130302e390b000000323030313a6462383a3a39",
                    true,
                ),
                (
                    "cf-1-edge-non-ascii",
                    fleet_steering_doc(
                        "café.example.test",
                        "zône-日本.test",
                        r#"Cloudflare(zone_id: "zone-Ω-ü", token: File("cf.key"))"#,
                        &[(41, &["203.0.113.41", "addr-λ"])],
                    ),
                    "110000007ac3b46e652de697a5e69cac2e74657374000000000200000012000000636166c3a92e6578616d706c652e74657374000000000a0000007a6f6e652dcea92dc3bc010000002900000000000000020000000c0000003230332e302e3131332e343107000000616464722dcebb",
                    false,
                ),
                (
                    "r53-0-edges",
                    fleet_steering_doc(
                        "edge.empty.test",
                        "empty.test",
                        r#"Route53(hosted_zone: "ZEMPTY01", access_key_id: "AKIAPUBLICEMPTY", secret_key: File("r53.key"))"#,
                        &[],
                    ),
                    "0a000000656d7074792e7465737400000000060000000f000000656467652e656d7074792e7465737401000000080000005a454d505459303100000000",
                    true,
                ),
            ];

            let fleet_state = work.join("fleet-valid");
            let identity = fleet_state.join("identity");
            std::fs::create_dir_all(&identity).unwrap();
            std::fs::write(identity.join("cf.key"), b"synthetic-fleet-cf-token\n").unwrap();
            std::fs::write(identity.join("r53.key"), b"synthetic-fleet-r53-secret\n").unwrap();
            for (case, doc, expected_hex, valid_for_control) in fleet_cases {
                std::fs::write(identity.join("dns.hcfg"), doc).unwrap();
                let mut cmd = std::process::Command::new("fleet_control");
                let right = fleet_dns(&fleet_state, &mut cmd)
                    .unwrap_or_else(|e| panic!("{case}: {e}"))
                    .expect("expected fleet DNS right");
                let args: Vec<_> = cmd
                    .get_args()
                    .map(|a| a.to_str().unwrap().to_owned())
                    .collect();
                assert_eq!(args.as_slice(), [*expected_hex], "{case}");
                assert_no_secrets(
                    &[args[0].as_str()],
                    &[
                        "synthetic-fleet-cf-token",
                        "synthetic-fleet-r53-secret",
                        "AKIAPUBLICSTEER",
                        "AKIAPUBLICEMPTY",
                    ],
                    case,
                );
                if *valid_for_control {
                    assert_control(
                        &args[0],
                        Some(&right),
                        66,
                        "STATE/identity needs key.der",
                        case,
                    );
                    assert_control(
                        &args[0],
                        None,
                        64,
                        "invalid STATE/identity/dns.hcfg steering",
                        case,
                    );
                } else {
                    assert_control(
                        &args[0],
                        Some(&right),
                        64,
                        "invalid STATE/identity/dns.hcfg steering",
                        case,
                    );
                }
            }

            for (case, doc) in [
                ("syntax", "not valid hcfg".to_owned()),
                (
                    "empty-zone",
                    fleet_steering_doc(
                        "edge.example",
                        "example",
                        r#"Cloudflare(zone_id: "", token: File("cf.key"))"#,
                        &[],
                    ),
                ),
                (
                    "bad-r53-id",
                    fleet_steering_doc(
                        "edge.example",
                        "example",
                        r#"Route53(hosted_zone: "Z1", access_key_id: "AKIA BAD", secret_key: File("r53.key"))"#,
                        &[],
                    ),
                ),
                (
                    "missing-cred",
                    fleet_steering_doc(
                        "edge.example",
                        "example",
                        r#"Cloudflare(zone_id: "z1", token: File("missing.key"))"#,
                        &[],
                    ),
                ),
            ] {
                std::fs::write(identity.join("dns.hcfg"), doc).unwrap();
                let mut cmd = std::process::Command::new("fleet_control");
                assert!(
                    fleet_dns(&fleet_state, &mut cmd).is_err(),
                    "{case} must refuse"
                );
                assert_eq!(cmd.get_args().count(), 0, "{case} must emit no arg");
            }

            for (case, raw) in [
                ("empty", vec![]),
                ("unknown-kind", vec![2]),
                ("truncated-count", vec![0, 1, 0]),
                ("oversized-count", vec![0, 0xff, 0xff, 0xff, 0xff]),
                (
                    "bad-provider-tag",
                    vec![
                        0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, b'c', b'f', 2, 0, 0, 0,
                        1, 0, 0, 0, b'z',
                    ],
                ),
                (
                    "invalid-utf8",
                    vec![
                        0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 0xff, 0xfe, 0, 0, 0, 0,
                        1, 0, 0, 0, b'z',
                    ],
                ),
                ("trailing-bytes", vec![0, 0, 0, 0, 0, 0]),
            ] {
                assert!(
                    encode_dns_wire_raw(raw).is_err(),
                    "sealed encoder must refuse {case}"
                );
            }

            for bad_hex in [
                "zz",
                "0",
                "0a000000656d707479",
                "0a000000656d7074792e7465737400000000060000000f000000656467652e656d7074792e7465737401000000080000005a454d50545930310000000000",
                "010000007a0000000002000000010000006102000000010000007a00000000",
                "02000000fffe0000000002000000010000006100000000010000007a00000000",
            ] {
                assert_control(
                    bad_hex,
                    None,
                    64,
                    "invalid STATE/identity/dns.hcfg steering",
                    bad_hex,
                );
            }
        },
    );
}
