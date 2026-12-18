use super::*;

struct HirselDnsReaders {
    certs: (hirsel_core_ir::Module, hirsel_core_ir::FuncId),
    fleet: (hirsel_core_ir::Module, hirsel_core_ir::FuncId),
}

impl HirselDnsReaders {
    fn compile() -> Self {
        use hirsel_core_driver::{
            CheckRequest, Driver, LibraryInput, Meter, PackageProduct, package,
        };
        use hirsel_core_ids::{DefPath, PackageId};
        use hirsel_core_layout::{BuildTarget, Target};
        use hirsel_core_resolve::{CapturedSource, CorpusManifest, ModuleSource, PackageManifest};

        const SCHEMA: &str = include_str!("../../../core/programs/runner/dns-grant-schema.hirsel");
        const PROBE: &str = r#"
fn put_u64(mut out: Bytes, v: u64) {
    for i in 0u64 .. 8u64 {
        list.push(mut out, int.narrow((v >> (i * 8u64)) & 255u64))
    }
}

fn put_text(mut out: Bytes, text: String) {
    let raw = string.as_bytes(text)
    put_u64(mut out, list.len(raw))
    list.append(mut out, raw)
}

fn put_grant(mut out: Bytes, grant: DnsGrantSpec) {
    put_u64(mut out, grant.label)
    put_text(mut out, grant.name)
    match view grant.provider {
        Cloudflare(zone) => {
            list.push(mut out, 0u8)
            put_text(mut out, zone)
        },
        Route53(zone) => {
            list.push(mut out, 1u8)
            put_text(mut out, zone)
        },
    }
}

pub fn decode_certs(hex_text: Bytes) -> Bytes {
    let mut raw: Bytes = list.new()
    if !std.hex.decode(mut raw, hex_text) {
        return [1u8]
    }
    let codec: std.codec.Codec[List[DnsGrantSpec]] = std.codec.of()
    let Ok(take grants) = std.codec.decode(codec, raw) else {
        return [2u8]
    }
    let mut out: Bytes = [0u8]
    put_u64(mut out, list.len(grants))
    for grant in grants {
        put_grant(mut out, grant)
    }
    take out
}

pub fn decode_fleet(hex_text: Bytes) -> Bytes {
    let mut raw: Bytes = list.new()
    if !std.hex.decode(mut raw, hex_text) {
        return [1u8]
    }
    let codec: std.codec.Codec[FleetDnsGrant] = std.codec.of()
    let Ok(take grant) = std.codec.decode(codec, raw) else {
        return [2u8]
    }
    let mut out: Bytes = [0u8]
    put_text(mut out, grant.zone)
    put_grant(mut out, grant.provider)
    put_u64(mut out, list.len(grant.edges))
    for edge in grant.edges {
        put_u64(mut out, edge.node)
        put_u64(mut out, list.len(edge.addresses))
        for addr in edge.addresses {
            put_text(mut out, addr)
        }
    }
    take out
}
"#;
        let scratch = tempfile::tempdir().unwrap();
        let captured = |name: &str, text: &'static str| ModuleSource {
            package_path: Some(name.into()),
            foreign: None,
            captured: Some(CapturedSource {
                bytes: bytes::Bytes::from_static(text.as_bytes()),
                name: None,
                on_disk: false,
                test: false,
            }),
            file: scratch.path().join(name),
            modules: vec!["runner".into()],
            signatures: false,
        };
        let inputs = CorpusManifest {
            core: package("core"),
            packages: vec![
                PackageManifest {
                    comptime: Default::default(),
                    namespace: None,
                    package: PackageId::v1("runner"),
                    sources: vec![
                        captured("dns-grant-schema.hirsel", SCHEMA),
                        captured("dns-grant-probe.hirsel", PROBE),
                    ],
                    dependencies: vec![package("core"), package("std")],
                    toolchain: false,
                },
                PackageProduct::bundled_manifest(scratch.path()),
                PackageProduct::bundled_std_manifest(scratch.path()),
            ],
        };
        let request = CheckRequest {
            manifest: None,
            inputs,
            store: scratch.path().join("store"),
            library: LibraryInput::Sources,
            entry: None,
        };
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(request, &mut Meter::new(false))
            .unwrap();
        assert!(
            product.diagnostics.is_empty(),
            "Hirsel DNS reader probe diagnostics: {:?}",
            product.diagnostics
        );
        let lower = |name: &str| {
            let path = DefPath::from_full(name).unwrap();
            product
                .evaluate_code(&path, BuildTarget::Native(Target::X86_64Linux))
                .unwrap()
        };
        Self {
            certs: lower("runner@1/runner/decode_certs"),
            fleet: lower("runner@1/runner/decode_fleet"),
        }
    }

    fn eval(
        (module, entry): &(hirsel_core_ir::Module, hirsel_core_ir::FuncId),
        hex_text: &str,
    ) -> Vec<u8> {
        let (ended, _) = hirsel_core_eval::validate::evaluate(
            module.clone(),
            *entry,
            hex_text.as_bytes().to_vec(),
            u64::MAX - 1,
            64 << 20,
        );
        match ended {
            hirsel_core_eval::validate::Evaluated::Returned(bytes) => bytes,
            other => panic!("unexpected Hirsel reader outcome: {other:?}"),
        }
    }

    fn decode_certs(&self, hex_text: &str) -> Result<Vec<(u64, String, u8, String)>, u8> {
        let bytes = Self::eval(&self.certs, hex_text);
        match bytes.split_first() {
            Some((0, payload)) => Ok(hirsel_core_ids::encoding::read_fixed(payload).unwrap()),
            Some((code, _)) => Err(*code),
            None => panic!("empty decoder reply"),
        }
    }

    fn decode_fleet(
        &self,
        hex_text: &str,
    ) -> Result<(String, (u64, String, u8, String), Vec<(u64, Vec<String>)>), u8> {
        let bytes = Self::eval(&self.fleet, hex_text);
        match bytes.split_first() {
            Some((0, payload)) => Ok(hirsel_core_ids::encoding::read_fixed(payload).unwrap()),
            Some((code, _)) => Err(*code),
            None => panic!("empty decoder reply"),
        }
    }
}

fn certs_grants_hex(words: &[String]) -> &str {
    words
        .iter()
        .find_map(|w| w.strip_prefix("--certs-dns-grants="))
        .unwrap_or_else(|| panic!("missing --certs-dns-grants in {words:?}"))
}

fn run_fleet_control_dns_check(
    binary: &std::path::Path,
    control_cwd: &std::path::Path,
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
    cmd.current_dir(control_cwd)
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
    let encoded = encode(&rights).unwrap();
    let mut writer = std::fs::File::from(write);
    writer.write_all(&encoded).unwrap();
    drop(writer);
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
fn dns_wire_outputs_decode_in_hirsel_and_refuse_invalid_inputs() {
    run_isolated_config(
        "launch_settings::tests::dns_wire::dns_wire_outputs_decode_in_hirsel_and_refuse_invalid_inputs",
        "HIRSEL_TEST_DNS_WIRE_READERS",
        |work| {
            use hirsel_core_net::secret_rights::{EDGE_DNS, EDGE_DNS_CRED, label};

            let readers = HirselDnsReaders::compile();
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
                let (_, words) = edge_start(&edge, certs.as_ref(), work).unwrap();
                let hex = certs_grants_hex(&words);
                assert_eq!(hex, "00000000");
                assert_eq!(readers.decode_certs(hex).unwrap(), vec![]);
            }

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
            let certs_hex = certs_grants_hex(&words);
            for forbidden in [
                "synthetic-cf-token",
                "synthetic-r53-secret",
                "AKIAPUBLICTEST",
            ] {
                let forbidden_hex = hirsel_core_ids::hex::encode(forbidden.as_bytes());
                assert!(
                    words
                        .iter()
                        .all(|w| !w.contains(forbidden)
                            && !w.to_lowercase().contains(&forbidden_hex)),
                    "secret material leaked into certs args: {words:?}"
                );
            }
            assert_eq!(
                readers.decode_certs(certs_hex).unwrap(),
                vec![
                    (
                        label(EDGE_DNS, 0),
                        "cf-primary".into(),
                        0,
                        "zone-alpha".into()
                    ),
                    (
                        label(EDGE_DNS_CRED, 1),
                        "r53-café-日本".into(),
                        1,
                        "Z-λ-Ω".into()
                    ),
                    (
                        label(EDGE_DNS, 2),
                        "cf-ümlaut".into(),
                        0,
                        "zone-naïve-42".into()
                    ),
                ]
            );

            let empty_state = work.join("fleet-none");
            std::fs::create_dir_all(&empty_state).unwrap();
            let mut no_dns_cmd = std::process::Command::new("fleet_control");
            assert!(fleet_dns(&empty_state, &mut no_dns_cmd).unwrap().is_none());
            let args: Vec<_> = no_dns_cmd
                .get_args()
                .map(|a| a.to_str().unwrap().to_owned())
                .collect();
            assert_eq!(args, vec![""]);

            let fleet_cases = [
                (
                    "cf-multi-edge",
                    r#"host_v1.FleetDnsSteering(
                        record_name: "edge.example.test",
                        address_zone: "example.test",
                        provider: Cloudflare(
                            zone_id: "zone-public-01",
                            token: File("cf.key"),
                        ),
                        edges: [
                            FleetEdgeHost(node: 11, addresses: ["203.0.113.10", "2001:db8::10"]),
                            FleetEdgeHost(node: 22, addresses: ["198.51.100.20"]),
                            FleetEdgeHost(node: 33, addresses: ["192.0.2.30", "2001:db8::30", "2001:db8::31"]),
                        ],
                    )"#,
                    "example.test",
                    (
                        label(EDGE_DNS, 0),
                        "edge.example.test",
                        0u8,
                        "zone-public-01",
                    ),
                    vec![
                        (11u64, vec!["203.0.113.10", "2001:db8::10"]),
                        (22, vec!["198.51.100.20"]),
                        (33, vec!["192.0.2.30", "2001:db8::30", "2001:db8::31"]),
                    ],
                    true,
                ),
                (
                    "r53-multi-edge",
                    r#"host_v1.FleetDnsSteering(
                        record_name: "edge.example.org",
                        address_zone: "example.org",
                        provider: Route53(
                            hosted_zone: "ZPUBLIC99",
                            access_key_id: "AKIAPUBLICSTEER",
                            secret_key: File("r53.key"),
                        ),
                        edges: [
                            FleetEdgeHost(node: 7, addresses: ["203.0.113.7", "2001:db8::7"]),
                            FleetEdgeHost(node: 9, addresses: ["198.51.100.9", "2001:db8::9"]),
                        ],
                    )"#,
                    "example.org",
                    (
                        label(EDGE_DNS_CRED, 0),
                        "edge.example.org",
                        1u8,
                        "ZPUBLIC99",
                    ),
                    vec![
                        (7u64, vec!["203.0.113.7", "2001:db8::7"]),
                        (9, vec!["198.51.100.9", "2001:db8::9"]),
                    ],
                    true,
                ),
                (
                    "cf-non-ascii",
                    r#"host_v1.FleetDnsSteering(
                        record_name: "café.example.test",
                        address_zone: "zône-日本.test",
                        provider: Cloudflare(
                            zone_id: "zone-Ω-ü",
                            token: File("cf.key"),
                        ),
                        edges: [
                            FleetEdgeHost(node: 41, addresses: ["203.0.113.41", "addr-λ"]),
                        ],
                    )"#,
                    "zône-日本.test",
                    (label(EDGE_DNS, 0), "café.example.test", 0u8, "zone-Ω-ü"),
                    vec![(41u64, vec!["203.0.113.41", "addr-λ"])],
                    false,
                ),
                (
                    "r53-empty-edges",
                    r#"host_v1.FleetDnsSteering(
                        record_name: "edge.empty.test",
                        address_zone: "empty.test",
                        provider: Route53(
                            hosted_zone: "ZEMPTY01",
                            access_key_id: "AKIAPUBLICEMPTY",
                            secret_key: File("r53.key"),
                        ),
                        edges: [],
                    )"#,
                    "empty.test",
                    (label(EDGE_DNS_CRED, 0), "edge.empty.test", 1u8, "ZEMPTY01"),
                    vec![],
                    true,
                ),
            ];

            let control_cwd = work.join("fleet-control-cwd");
            std::fs::create_dir_all(control_cwd.join("identity")).unwrap();
            let control_bin = std::env::var_os("HIRSEL_FLEET_TEST_CONTROL")
                .map(|dir| std::path::PathBuf::from(dir).join("fleet_control"));
            if let Some(binary) = control_bin.as_deref() {
                let (code, stderr) = run_fleet_control_dns_check(binary, &control_cwd, "", None);
                assert_eq!(code, Some(66), "no-settings fleet_control stderr: {stderr}");
                assert!(
                    stderr.contains("STATE/identity needs key.der"),
                    "no-settings fleet_control stderr: {stderr}"
                );
            }

            for (
                case,
                doc,
                expected_zone,
                (expected_label, expected_name, expected_tag, expected_provider_zone),
                expected_edges,
                valid_for_control,
            ) in fleet_cases
            {
                let state = work.join(format!("fleet-{case}"));
                let identity = state.join("identity");
                std::fs::create_dir_all(&identity).unwrap();
                std::fs::write(identity.join("cf.key"), b"synthetic-fleet-cf-token\n").unwrap();
                std::fs::write(identity.join("r53.key"), b"synthetic-fleet-r53-secret\n").unwrap();
                std::fs::write(identity.join("dns.hcfg"), doc).unwrap();
                let mut cmd = std::process::Command::new("fleet_control");
                let right = fleet_dns(&state, &mut cmd)
                    .unwrap_or_else(|e| panic!("{case}: {e}"))
                    .expect("expected fleet DNS right");
                let args: Vec<_> = cmd
                    .get_args()
                    .map(|a| a.to_str().unwrap().to_owned())
                    .collect();
                assert_eq!(args.len(), 1, "{case}: {args:?}");
                let fleet_hex = &args[0];
                for forbidden in [
                    "synthetic-fleet-cf-token",
                    "synthetic-fleet-r53-secret",
                    "AKIAPUBLICSTEER",
                    "AKIAPUBLICEMPTY",
                ] {
                    let forbidden_hex = hirsel_core_ids::hex::encode(forbidden.as_bytes());
                    assert!(
                        !fleet_hex.contains(forbidden)
                            && !fleet_hex.to_lowercase().contains(&forbidden_hex),
                        "{case}: secret leaked into fleet arg"
                    );
                }
                let expected = (
                    expected_zone.to_owned(),
                    (
                        expected_label,
                        expected_name.to_owned(),
                        expected_tag,
                        expected_provider_zone.to_owned(),
                    ),
                    expected_edges
                        .into_iter()
                        .map(|(node, addrs)| {
                            (
                                node,
                                addrs.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                            )
                        })
                        .collect::<Vec<_>>(),
                );
                assert_eq!(readers.decode_fleet(fleet_hex).unwrap(), expected, "{case}");

                if let Some(binary) = control_bin.as_deref() {
                    let (code, stderr) =
                        run_fleet_control_dns_check(binary, &control_cwd, fleet_hex, Some(&right));
                    if valid_for_control {
                        assert_eq!(code, Some(66), "{case} control stderr: {stderr}");
                        assert!(
                            stderr.contains("STATE/identity needs key.der"),
                            "{case} control stderr: {stderr}"
                        );
                        let (missing_code, missing_err) =
                            run_fleet_control_dns_check(binary, &control_cwd, fleet_hex, None);
                        assert_eq!(
                            missing_code,
                            Some(64),
                            "{case} missing right stderr: {missing_err}"
                        );
                        assert!(
                            missing_err.contains("invalid STATE/identity/dns.hcfg steering"),
                            "{case} missing right stderr: {missing_err}"
                        );
                    } else {
                        assert_eq!(code, Some(64), "{case} non-DNS name stderr: {stderr}");
                        assert!(
                            stderr.contains("invalid STATE/identity/dns.hcfg steering"),
                            "{case} non-DNS name stderr: {stderr}"
                        );
                    }
                }
            }

            for (case, doc) in [
                ("syntax", "not valid hcfg"),
                (
                    "empty-zone",
                    r#"host_v1.FleetDnsSteering(record_name: "edge.example", address_zone: "example", provider: Cloudflare(zone_id: "", token: File("cf.key")), edges: [])"#,
                ),
                (
                    "bad-r53-id",
                    r#"host_v1.FleetDnsSteering(record_name: "edge.example", address_zone: "example", provider: Route53(hosted_zone: "Z1", access_key_id: "AKIA BAD", secret_key: File("r53.key")), edges: [])"#,
                ),
                (
                    "missing-cred",
                    r#"host_v1.FleetDnsSteering(record_name: "edge.example", address_zone: "example", provider: Cloudflare(zone_id: "z1", token: File("missing.key")), edges: [])"#,
                ),
            ] {
                let state = work.join(format!("fleet-bad-{case}"));
                std::fs::create_dir_all(state.join("identity")).unwrap();
                std::fs::write(state.join("identity/dns.hcfg"), doc).unwrap();
                let mut cmd = std::process::Command::new("fleet_control");
                assert!(
                    fleet_dns(&state, &mut cmd).is_err(),
                    "invalid fleet dns.hcfg {case} must refuse"
                );
                assert_eq!(cmd.get_args().count(), 0, "{case} must emit no arg");
            }

            let mut bad_utf8 = vec![0u8];
            bad_utf8.extend_from_slice(&1u64.to_le_bytes());
            bad_utf8.extend_from_slice(&label(EDGE_DNS, 0).to_le_bytes());
            bad_utf8.extend_from_slice(&2u64.to_le_bytes());
            bad_utf8.extend_from_slice(&[0xff, 0xfe]);
            let mut trailing = hirsel_core_ids::encoding::encode_fixed(&(
                0u8,
                Vec::<(u64, &str, u8, &str)>::new(),
            ))
            .unwrap();
            trailing.push(0);
            let bad_provider = hirsel_core_ids::encoding::encode_fixed(&(
                0u8,
                vec![(label(EDGE_DNS, 0), "cf", 2u8, "zone")],
            ))
            .unwrap();
            for (case, raw) in [
                ("empty", vec![]),
                ("unknown-kind", vec![2u8]),
                ("truncated-count", vec![0u8, 1, 0, 0]),
                ("unknown-provider", bad_provider),
                ("invalid-utf8", bad_utf8),
                ("trailing-bytes", trailing),
            ] {
                assert!(
                    encode_dns_wire_raw(raw).is_err(),
                    "sealed dns encoder must refuse {case}"
                );
            }

            let valid_certs_bytes = hirsel_core_ids::hex::decode(certs_hex).unwrap();
            let mut bad_certs_trailing = valid_certs_bytes.clone();
            bad_certs_trailing.push(0);
            let bad_certs_tag = {
                let mut bytes = Vec::new();
                bytes.extend_from_slice(&1u32.to_le_bytes());
                bytes.extend_from_slice(&label(EDGE_DNS, 0).to_le_bytes());
                bytes.extend_from_slice(&2u32.to_le_bytes());
                bytes.extend_from_slice(b"cf");
                bytes.extend_from_slice(&2u32.to_le_bytes());
                bytes.extend_from_slice(&1u32.to_le_bytes());
                bytes.extend_from_slice(b"z");
                bytes
            };
            let bad_certs_utf8 = {
                let mut bytes = Vec::new();
                bytes.extend_from_slice(&1u32.to_le_bytes());
                bytes.extend_from_slice(&label(EDGE_DNS, 0).to_le_bytes());
                bytes.extend_from_slice(&2u32.to_le_bytes());
                bytes.extend_from_slice(&[0xff, 0xfe]);
                bytes.extend_from_slice(&0u32.to_le_bytes());
                bytes.extend_from_slice(&1u32.to_le_bytes());
                bytes.extend_from_slice(b"z");
                bytes
            };
            for bad_hex in [
                "zz".to_owned(),
                "0".to_owned(),
                hirsel_core_ids::hex::encode(&valid_certs_bytes[..valid_certs_bytes.len() - 1]),
                hirsel_core_ids::hex::encode(&bad_certs_trailing),
                hirsel_core_ids::hex::encode(&bad_certs_tag),
                hirsel_core_ids::hex::encode(&bad_certs_utf8),
            ] {
                assert!(
                    readers.decode_certs(&bad_hex).is_err(),
                    "certs Hirsel reader must refuse {bad_hex}"
                );
                assert!(
                    readers.decode_fleet(&bad_hex).is_err(),
                    "fleet Hirsel reader must refuse {bad_hex}"
                );
                if let Some(binary) = control_bin.as_deref() {
                    let (code, stderr) =
                        run_fleet_control_dns_check(binary, &control_cwd, &bad_hex, None);
                    assert_eq!(
                        code,
                        Some(64),
                        "fleet_control must refuse {bad_hex}: {stderr}"
                    );
                    assert!(
                        stderr.contains("invalid STATE/identity/dns.hcfg steering"),
                        "fleet_control stderr for {bad_hex}: {stderr}"
                    );
                }
            }
        },
    );
}
