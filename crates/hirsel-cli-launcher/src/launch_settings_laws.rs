use super::*;

use std::io::ErrorKind;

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

    let bin = std::env::var_os("HIRSEL_FLEET_TEST_CONTROL").map(|d| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(d)
            .join("fleet_control")
            .canonicalize()
            .unwrap()
    });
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
