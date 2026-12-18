use super::super::{Identity, Peer, tests::identity};
use super::*;
use rustls::{
    DigitallySignedStruct, DistinguishedName, PeerIncompatible, PeerMisbehaved,
    client::danger::HandshakeSignatureValid,
    pki_types::{CertificateDer, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
};
use rustls::{ServerConfig, quic::ServerConnection, server::AlwaysResolvesServerRawPublicKeys};
use std::net::Shutdown;
use std::time::Duration;

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}
fn grant() -> SecretPolicy {
    SecretPolicy::parse("mtls_client_id(operator.hirsel)").unwrap()
}
fn destination(host: &Identity) -> Destination {
    Destination {
        name: NAME,
        pin: host.public_key,
        profile: OwnedKex::Hybrid,
        alpn: ALPN,
    }
}

fn credential(policy: SecretPolicy) -> Granted {
    let material = hirsel_core_ids::hex::decode("302e020100300506032b6570042204204ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb").unwrap();
    Granted::embedded_material(policy, 0, zeroize::Zeroizing::new(material)).unwrap()
}
fn client_key() -> [u8; 32] {
    hirsel_core_ids::hex::decode("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
        .unwrap()
        .try_into()
        .unwrap()
}

fn pair(dest: Destination) -> (AuthorizedOperatorRoute, QuicCryptoPort, UnixStream) {
    let (a, b) = UnixStream::pair().unwrap();
    b.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let (route, port) = issue(credential(grant()), dest, dest, a).unwrap();
    (route, port, b)
}

fn send(pipe: &mut UnixStream, data: &[u8]) {
    pipe.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
    pipe.write_all(data).unwrap();
}
fn read(pipe: &mut UnixStream) -> Vec<u8> {
    let mut size = [0; 4];
    pipe.read_exact(&mut size).unwrap();
    let mut response = vec![0; u32::from_le_bytes(size) as usize];
    pipe.read_exact(&mut response).unwrap();
    response
}

#[test]
fn rejects_unusable_route_before_dial() {
    let approved = destination(&identity());
    let wrong = destination(&identity());
    for candidate in [
        wrong,
        Destination {
            name: "other.hirsel",
            ..approved
        },
        Destination {
            alpn: PAIR,
            ..approved
        },
        Destination {
            profile: OwnedKex::Level5,
            ..approved
        },
        Destination {
            pin: [0; 32],
            ..approved
        },
        Destination {
            alpn: b"wrong",
            ..approved
        },
    ] {
        let (a, mut b) = UnixStream::pair().unwrap();
        let err = issue(credential(grant()), approved, candidate, a)
            .err()
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(b.read(&mut [0]).unwrap(), 0);
    }
    for invalid in [
        Destination {
            pin: [0; 32],
            ..approved
        },
        Destination {
            alpn: b"wrong",
            ..approved
        },
    ] {
        let (a, mut b) = UnixStream::pair().unwrap();
        let err = issue(credential(grant()), invalid, invalid, a)
            .err()
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(b.read(&mut [0]).unwrap(), 0);
    }
    for policy in [
        SecretPolicy::default(),
        SecretPolicy::parse("mtls_client_id(other.hirsel)").unwrap(),
        SecretPolicy::parse("sign(ed25519)").unwrap(),
        SecretPolicy::parse("sign(ed25519) mtls_client_id(operator.hirsel)").unwrap(),
    ] {
        let (a, mut b) = UnixStream::pair().unwrap();
        let err = issue(credential(policy), approved, approved, a)
            .err()
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(b.read(&mut [0]).unwrap(), 0);
    }
    let mut missing = credential(grant());
    missing.secret.bytes = None;
    let (a, mut b) = UnixStream::pair().unwrap();
    let err = issue(missing, approved, approved, a).err().unwrap();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(b.read(&mut [0]).unwrap(), 0);

    let (route, _, _) = pair(approved);
    let (_, port, mut b) = pair(approved);
    assert_eq!(
        operator_quic_client(route, port, deadline())
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(read(&mut b), [1]);
}

#[test]
fn refuses_signing_export_and_bad_framing() {
    let d = destination(&identity());
    let mut fabricated = vec![32; 64];
    fabricated.extend_from_slice(b"TLS 1.3, client CertificateVerify\0");
    fabricated.extend_from_slice(&[0; 48]);
    for data in [
        vec![5],
        vec![6],
        vec![7],
        vec![0; 32],
        vec![0; 48],
        fabricated,
        vec![1, 0, 15, 0, 0, 0],
        vec![1, 2, 20, 0, 0, 0],
        vec![0; PARAMETER_LIMIT + 2],
        vec![1, 0, 2, 0, 0, 1],
    ] {
        let (route, port, mut b) = pair(d);
        send(&mut b, &[0, 1]);
        send(&mut b, &data);
        assert!(operator_quic_client(route, port, deadline()).is_err());
        assert_eq!(read(&mut b)[..2], [0, 0]);
        assert_eq!(read(&mut b), [1]);
        assert_eq!(b.read(&mut [0]).unwrap(), 0);
    }
    for size in [0u32, FRAME_LIMIT as u32 + 1, u32::MAX] {
        let (route, port, mut b) = pair(d);
        b.write_all(&size.to_le_bytes()).unwrap();
        assert_eq!(
            operator_quic_client(route, port, deadline())
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(read(&mut b), [1]);
    }
    let (route, port, mut peer) = pair(d);
    send(&mut peer, &[0; PARAMETER_LIMIT + 2]);
    assert_eq!(
        operator_quic_client(route, port, deadline())
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(read(&mut peer), [1]);
    let (route, port, mut peer) = pair(d);
    peer.write_all(&[2, 0, 0, 0, 0]).unwrap();
    peer.shutdown(Shutdown::Write).unwrap();
    assert_eq!(
        operator_quic_client(route, port, deadline())
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::UnexpectedEof
    );
    assert_eq!(read(&mut peer), [1]);
    let (route, port, _) = pair(d);
    assert_eq!(
        operator_quic_client(route, port, Instant::now())
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::TimedOut
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Case {
    Valid,
    NoRequest,
    WrongPin,
    WrongGroup,
    Classical,
    WrongAlpn,
    BadSignature,
    BadFinished,
    Early,
    Resumption,
}

#[derive(Debug)]
struct NoRequest;

impl ClientCertVerifier for NoRequest {
    fn offer_client_auth(&self) -> bool {
        false
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        unreachable!()
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        unreachable!()
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        unreachable!()
    }
}

fn server(host: Identity, dest: Destination, case: Case) -> ServerConnection {
    let provider = match case {
        Case::WrongGroup => match dest.profile {
            OwnedKex::Hybrid => OwnedKex::Level5.provider(),
            OwnedKex::Level5 => OwnedKex::Hybrid.provider(),
        },
        Case::Classical => rustls::crypto::ring::default_provider().into(),
        _ => dest.profile.provider(),
    };
    let builder = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap();
    let builder = if case == Case::NoRequest {
        builder.with_client_cert_verifier(Arc::new(NoRequest))
    } else {
        builder.with_client_cert_verifier(Arc::new(Peer))
    };
    let mut config = builder.with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(
        host.signer,
    )));
    config.send_tls13_tickets = 0;
    config.alpn_protocols = vec![if case == Case::WrongAlpn {
        PAIR.to_vec()
    } else {
        dest.alpn.to_vec()
    }];
    ServerConnection::new(Arc::new(config), Version::V1, vec![1, 1, 1]).unwrap()
}

fn extension(message: &mut Vec<u8>, ext: &[u8]) {
    let offset = if message[0] == 2 {
        39 + message[38] as usize + 3
    } else {
        4
    };
    let n = message.len() - offset - 2 + ext.len();
    message[offset..offset + 2].copy_from_slice(&(n as u16).to_be_bytes());
    message.extend_from_slice(ext);
    let len = message.len() - 4;
    message[1..4].copy_from_slice(&(len as u32).to_be_bytes()[1..]);
}

fn tls_error(err: &io::Error) -> Option<&Error> {
    err.get_ref()?.downcast_ref()
}

fn exchange(case: Case, profile: OwnedKex, alpn: &'static [u8]) -> Vec<u8> {
    let host = identity();
    let mut dest = Destination {
        profile,
        alpn,
        ..destination(&host)
    };
    if case == Case::WrongPin {
        dest.pin = identity().public_key
    }
    let mut server = server(host, dest, case);
    let public = client_key();
    let (route, port, mut pipe) = pair(dest);
    let task = std::thread::spawn(move || {
        let session = operator_quic_client(route, port, deadline())?;
        assert_eq!(session.evidence.name.as_deref(), Some(NAME));
        assert_eq!(session.evidence.group, Some(profile.named_group()));
        assert_eq!(
            session.evidence.profile,
            hirsel_tls::TlsProfile::from(profile)
        );
        assert_eq!(session.evidence.version, rustls::ProtocolVersion::TLSv1_3);
        assert_eq!(
            session.evidence.cipher,
            rustls::CipherSuite::TLS13_AES_256_GCM_SHA384
        );
        assert!(!session.evidence.resumed && !session.evidence.early_data);
        assert_eq!(session.evidence.auth, PeerAuth::PinnedEd25519(dest.pin));
        assert_eq!(session.evidence.alpn.as_deref(), Some(alpn));
        session.serve(deadline())
    });
    send(&mut pipe, &[0, 1, 1, 1]);
    let first = read(&mut pipe);
    assert_eq!(first[..2], [0, 0]);
    let client_hello = &first[6..first.len() - 4];
    let opened = server.read_hs(client_hello);
    if matches!(case, Case::Classical | Case::WrongGroup | Case::WrongAlpn) {
        let err = opened.unwrap_err();
        if case == Case::WrongAlpn {
            assert!(matches!(err, Error::NoApplicationProtocol), "{err:?}")
        } else {
            assert!(
                matches!(
                    err,
                    Error::PeerIncompatible(PeerIncompatible::NoKxGroupsInCommon)
                ),
                "{err:?}"
            )
        }
        pipe.shutdown(Shutdown::Write).unwrap();
        assert_eq!(read(&mut pipe), [1]);
        assert!(task.join().unwrap().is_err());
        return first;
    }
    opened.unwrap();
    let mut initial = vec![];
    assert!(matches!(
        server.write_hs(&mut initial),
        Some(KeyChange::Handshake { .. })
    ));
    if case == Case::Resumption {
        extension(&mut initial, &[0, 41, 0, 2, 0, 0])
    }
    send(&mut pipe, &[&[1, 0][..], &initial].concat());
    let reply = read(&mut pipe);
    if case == Case::Resumption {
        assert_eq!(reply, [1]);
        let error = task.join().unwrap().unwrap_err();
        assert!(
            matches!(
                tls_error(&error),
                Some(Error::PeerMisbehaved(
                    PeerMisbehaved::UnsolicitedServerHelloExtension
                        | PeerMisbehaved::SelectedUnofferedPsk
                ))
            ),
            "{error:?}"
        );
        return first;
    }
    assert_eq!(reply[..2], [0, 1]);
    let mut flight = vec![];
    let app = server.write_hs(&mut flight);
    let mut rest = flight.as_slice();
    while !rest.is_empty() {
        let len = 4 + u32::from_be_bytes([0, rest[1], rest[2], rest[3]]) as usize;
        let mut message = rest[..len].to_vec();
        rest = &rest[len..];
        if matches!(
            (case, message[0]),
            (Case::BadFinished, 20) | (Case::BadSignature, 15)
        ) {
            *message.last_mut().unwrap() ^= 1
        }
        if case == Case::Early && message[0] == 8 {
            extension(&mut message, &[0, 42, 0, 0])
        }
        send(&mut pipe, &[&[1, 1][..], &message].concat());
        let reply = read(&mut pipe);
        if reply == [1] {
            let at = match case {
                Case::WrongPin | Case::BadSignature => 15,
                Case::Early => 8,
                Case::NoRequest | Case::BadFinished => 20,
                _ => panic!("{case:?}"),
            };
            assert_eq!(message[0], at, "{case:?}");
            let err = task.join().unwrap().unwrap_err();
            if case == Case::WrongPin {
                assert!(
                    matches!(
                        tls_error(&err),
                        Some(Error::InvalidCertificate(
                            rustls::CertificateError::UnknownIssuer
                        ))
                    ),
                    "{err:?}"
                );
            }
            if case == Case::BadSignature {
                assert!(
                    matches!(
                        tls_error(&err),
                        Some(Error::InvalidCertificate(
                            rustls::CertificateError::BadSignature
                        ))
                    ),
                    "{err:?}"
                );
            }
            if case == Case::Early {
                assert!(
                    matches!(
                        tls_error(&err),
                        Some(Error::PeerMisbehaved(
                            PeerMisbehaved::UnsolicitedEncryptedExtension
                                | PeerMisbehaved::EarlyDataExtensionWithoutResumption
                        ))
                    ),
                    "{err:?}"
                );
            }
            if case == Case::BadFinished {
                assert!(
                    matches!(tls_error(&err), Some(Error::DecryptError)),
                    "{err:?}"
                );
            }
            if case == Case::NoRequest {
                assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
            }
            return first;
        }
        if !rest.is_empty() {
            assert_eq!(reply, [0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
            continue;
        }
        assert_eq!(case, Case::Valid);
        assert_eq!(reply[..6], [0, 3, 0, 0, 0, 0]);
        let len = u32::from_le_bytes(reply[6..10].try_into().unwrap()) as usize;
        server.read_hs(&reply[10..10 + len]).unwrap();
        assert!(!server.is_handshaking());
        assert_eq!(
            raw_key(&server.peer_certificates().unwrap()[0]).unwrap(),
            public
        );
        assert_eq!(
            server.negotiated_key_exchange_group().unwrap().name(),
            profile.named_group()
        );
        assert_eq!(reply[11 + len..43 + len], dest.pin);
    }
    assert_eq!(case, Case::Valid);
    let Some(KeyChange::OneRtt { keys, .. }) = app else {
        panic!("missing server keys")
    };
    let mut limits = Space::new(keys);
    assert!(limits.mask(2, &[0; 16]).is_err());
    assert!(limits.mask(0, &[0; 15]).is_err());
    assert_eq!(limits.mask(1, &[0; 16]).unwrap().len(), 6);
    let packet = |op, number: u64, body: &[u8]| {
        let mut data = vec![op, 2];
        data.extend_from_slice(&number.to_le_bytes());
        blob(&mut data, b"header");
        data.extend_from_slice(body);
        data
    };
    for oversized in [
        packet(3, 1 << 62, b""),
        packet(3, 0, &[0; PACKET_LIMIT - 6 - 16 + 1]),
        packet(4, 0, &[0; 15]),
        packet(4, 0, &[0; PACKET_LIMIT - 6 + 1]),
    ] {
        assert_eq!(
            limits
                .packet(oversized[0] == 3, &oversized[2..])
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
    assert_eq!(limits.last, None);
    let mut installed = Protection {
        handshake: None,
        application: Some(limits),
    };
    for operation in [0, 1, 5, 6, 7, 255] {
        let mut data = vec![operation, 2];
        data.extend_from_slice(&[0; 48]);
        assert_eq!(
            installed.apply(&data).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    let keys = installed.application.unwrap().keys;
    let mut incoming = b"reply".to_vec();
    let tag = keys
        .local
        .packet
        .encrypt_in_place(1, b"header", &mut incoming)
        .unwrap();
    incoming.extend_from_slice(tag.as_ref());
    send(&mut pipe, &packet(4, 2, &incoming));
    assert_eq!(read(&mut pipe), [2]);
    send(&mut pipe, &packet(4, 1, &incoming));
    assert_eq!(read(&mut pipe), b"\0reply");
    let seal = packet(3, 0, b"request");
    send(&mut pipe, &seal);
    let mut encrypted = read(&mut pipe);
    assert_eq!(encrypted[0], 0);
    assert_eq!(
        keys.remote
            .packet
            .decrypt_in_place(0, b"header", &mut encrypted[1..])
            .unwrap(),
        b"request"
    );
    send(&mut pipe, &seal);
    assert_eq!(read(&mut pipe), [1]);
    assert_eq!(
        task.join().unwrap().unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    first
}

fn offered_share(flight: &[u8], profile: OwnedKex) -> &[u8] {
    let hello = &flight[6..flight.len() - 4];
    assert_eq!(hello[0], 1);
    let suites = 39 + hello[38] as usize;
    let compression =
        suites + 2 + u16::from_be_bytes(hello[suites..suites + 2].try_into().unwrap()) as usize;
    let mut extensions = &hello[compression + 1 + hello[compression] as usize + 2..];
    let mut share = None;
    while !extensions.is_empty() {
        let kind = u16::from_be_bytes(extensions[..2].try_into().unwrap());
        let len = u16::from_be_bytes(extensions[2..4].try_into().unwrap()) as usize;
        let payload = &extensions[4..4 + len];
        match kind {
            0 | 41 | 42 => panic!("unexpected SNI, PSK or early data"),
            51 => {
                assert_eq!(
                    u16::from_be_bytes(payload[2..4].try_into().unwrap()),
                    u16::from(profile.named_group())
                );
                assert_eq!(
                    u16::from_be_bytes(payload[4..6].try_into().unwrap()) as usize,
                    len - 6
                );
                assert!(share.replace(&payload[6..]).is_none());
            }
            _ => {}
        }
        extensions = &extensions[4 + len..];
    }
    share.unwrap()
}

#[test]
fn both_groups_and_protocols() {
    for profile in [OwnedKex::Hybrid, OwnedKex::Level5] {
        for alpn in [ALPN, PAIR] {
            let a = exchange(Case::Valid, profile, alpn);
            let b = exchange(Case::Valid, profile, alpn);
            assert_ne!(a[12..44], b[12..44]);
            assert_ne!(offered_share(&a, profile), offered_share(&b, profile));
        }
    }
}

#[test]
fn requires_client_certificate_request() {
    for profile in [OwnedKex::Hybrid, OwnedKex::Level5] {
        exchange(Case::NoRequest, profile, ALPN);
    }
}

#[test]
fn refuses_wrong_peer_group_protocol_and_transcript() {
    for case in [
        Case::WrongPin,
        Case::WrongGroup,
        Case::Classical,
        Case::WrongAlpn,
        Case::BadSignature,
        Case::BadFinished,
        Case::Early,
        Case::Resumption,
    ] {
        for profile in [OwnedKex::Hybrid, OwnedKex::Level5] {
            exchange(case, profile, ALPN);
        }
    }
}

#[test]
fn bounds_are_checked_before_use() {
    let dest = destination(&identity());
    let (route, mut port, mut peer) = pair(dest);
    assert_eq!(port.remaining, REQUEST_LIMIT);
    port.remaining = 1;
    send(&mut peer, &[0, 1]);
    peer.write_all(&1u32.to_le_bytes()).unwrap();
    assert_eq!(port.next(deadline()).unwrap(), Some(vec![0, 1]));
    assert_eq!(
        port.next(deadline()).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let mut handshake = Handshake::start(route, &[1; PARAMETER_LIMIT]).unwrap();
    let keys = Protection::default();
    let mut data = vec![0; INPUT_LIMIT + 1];
    let len = data.len() - 4;
    data[1..4].copy_from_slice(&(len as u32).to_be_bytes()[1..]);
    assert_eq!(
        handshake.input(0, &data, &keys).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    handshake.messages = MESSAGE_LIMIT;
    assert_eq!(
        handshake.input(0, &[2, 0, 0, 0], &keys).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    handshake.messages = 0;
    handshake.bytes = FRAME_LIMIT;
    assert_eq!(
        handshake.input(0, &[2, 0, 0, 0], &keys).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(!handshake.signed.load(Ordering::Relaxed));
}
