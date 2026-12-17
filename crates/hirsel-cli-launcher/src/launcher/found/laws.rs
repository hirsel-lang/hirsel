use super::{Controller, Readiness};
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::sign::CertifiedKey;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;

#[test]
fn first_boot_publishes_and_preserves_a_matching_fleet_identity() {
    let state = tempfile::tempdir().unwrap();
    let poll = Readiness::new().unwrap();
    let _occupied = UnixListener::bind(state.path().join("fleet.sock")).unwrap();
    let start = || {
        let Err(error) = Controller::start(&poll, state.path(), "127.0.0.1:7443", true, None, false)
        else {
            panic!("a second controller started");
        };
        assert_eq!(
            error.to_string(),
            format!(
                "another controller owns {}",
                state.path().join("fleet.sock").display()
            )
        );
    };
    start();
    let identity = state.path().join("identity");
    let names = ["key.der", "cert.der", "assign.der", "assign.pub"];
    let snapshot = || {
        names.map(|name| {
            let file = identity.join(name);
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
            fs::read(file).unwrap()
        })
    };
    let first = snapshot();
    let [key, cert, assignment, assignment_public] = &first;
    let provider = rustls::crypto::ring::default_provider();
    let certified = CertifiedKey::from_der(
        vec![cert.clone().into()],
        PrivatePkcs8KeyDer::from(key.clone()).into(),
        &provider,
    )
    .unwrap();
    certified.keys_match().unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(assignment).unwrap();
    assert_eq!(pair.public_key().as_ref(), assignment_public);

    start();
    assert_eq!(snapshot(), first);
}

#[test]
fn move_limits_travel_in_both_controller_bootstraps() {
    use crate::fleet_settings::parse_move_limit;
    use crate::operator_cli::control_bucket::Bootstrap;
    use crate::sealed_store::{self, FLEET_CONTROL, FLEET_WORKER, Vault};
    let local_state = tempfile::tempdir().unwrap();
    let helper = local_state.path().join("local_bucket");
    fs::write(
        &helper,
        "#!/bin/sh\nwhile IFS= read -r line; do\n[ \"$line\" != START ] || echo 'READY 12345 http://127.0.0.1:12345'\ndone\n",
    )
    .unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
    let poll = Readiness::new().unwrap();
    let (bucket, _) = super::super::loopback::Bucket::start_with(
        &poll,
        local_state.path(),
        &crate::fleet_dev::LocalFleetProfile::default(),
        &helper,
    )
    .unwrap();

    let shared_state = tempfile::tempdir().unwrap();
    let state = shared_state.path();
    let vault = Vault::at(state);
    vault
        .init(hirsel_core_net::host_envelope::public(&[7; 32]).unwrap())
        .unwrap();
    for (name, access) in [(FLEET_WORKER, "AKIAWORKER"), (FLEET_CONTROL, "AKIACONTROL")] {
        let credential = format!(
            r#"{{"AccessKeyId":"{access}","SecretAccessKey":"test","Token":"","Expiration":"never"}}"#
        );
        let sealed =
            sealed_store::encrypt(name, 1, &vault.recipient().unwrap(), credential.as_bytes())
                .unwrap();
        vault.install(name, &sealed, false).unwrap();
    }
    fs::write(state.join("store"), br#"{"fleet":{"endpoint":"https://s3.example","region":"auto","bucket":"places","prefix":""},"control_prefix":"control/0123456789abcdef0123456789abcdef/","store":[17,29]}"#).unwrap();
    let bootstrap = Bootstrap::read(state).unwrap().unwrap();

    for (state, shared, local, argc, marker) in [
        (local_state.path(), None, Some(&bucket), 16, "single"),
        (state, Some((&bootstrap, false)), None, 19, "0"),
    ] {
        for (limits, suffix) in [([Some(3), Some(0)], ["3", "0"]), ([None, None], ["", ""])] {
            let (command, _) = super::command_with_move_limits(
                &helper,
                state,
                "127.0.0.1:0",
                shared,
                local,
                &mut Default::default(),
                limits,
            )
            .unwrap();
            let args: Vec<_> = command.get_args().collect();
            assert_eq!(args.len(), argc);
            assert_eq!(args[10], marker);
            assert_eq!(args[argc - 2..], suffix);
        }
    }
    assert_eq!(parse_move_limit(1, "0").unwrap(), 0);
    for text in ["", "-1", "4294967296", "garbage"] {
        let error = parse_move_limit(1, text).unwrap_err();
        assert!(error.to_string().contains("place.move.max_history"));
    }
    let error = parse_move_limit(0, "1").unwrap_err();
    assert!(error.to_string().contains("place.move.max_outbox"));
}

#[test]
fn dev_controller_restarts_storage_exits_but_stops_on_configuration_refusals() {
    for code in [2, 64, 65, 66, 78, 103] {
        assert!(super::permanent(Some(code)), "{code}");
    }
    for code in [None, Some(1), Some(74), Some(75)] {
        assert!(!super::permanent(code), "{code:?}");
    }
}

#[test]
fn dev_restart_refuses_another_owner_and_bounds_stale_socket_readiness() {
    use std::{
        io::ErrorKind,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let _owner = super::controller_lock(state).unwrap();
    let poll = Readiness::new().unwrap();
    let Err(locked) = Controller::start(&poll, state, "127.0.0.1:7443", true, None, false) else {
        panic!("a second controller started");
    };
    assert!(locked.to_string().contains("another controller owns"));
    let socket = state.join("placement.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let pid = std::process::id() as libc::pid_t;
    assert!(super::placement_ready(state, pid, deadline).unwrap());
    assert_eq!(
        super::placement_ready(state, pid + 1, deadline)
            .unwrap_err()
            .kind(),
        ErrorKind::AddrInUse
    );
    assert_eq!(
        super::prepare_sockets(state).unwrap_err().kind(),
        ErrorKind::AddrInUse
    );
    assert!(socket.exists());
    drop(listener);
    assert!(!super::placement_ready(state, pid, deadline).unwrap());
    assert_eq!(
        super::placement_ready(state, pid, Instant::now())
            .unwrap_err()
            .kind(),
        ErrorKind::TimedOut
    );
    super::prepare_sockets(state).unwrap();
    assert!(!socket.exists());
}
