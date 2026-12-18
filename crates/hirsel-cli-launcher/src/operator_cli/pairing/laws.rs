use super::*;
use hirsel_tls::OwnedKex;
use ring::signature::Ed25519KeyPair;
use std::os::unix::fs::PermissionsExt;

fn transport_key() -> tls::Identity {
    let key = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    tls::Identity::from_pkcs8(key.as_ref().to_vec()).unwrap()
}

fn identity() -> sign_key::Generated {
    sign_key::generate_host(SignAlg::MlDsa65).unwrap()
}

struct Endpoints {
    listener: quinn::Endpoint,
    founder: sign_key::Generated,
    workstation: sign_key::Generated,
    host: tls::Identity,
    operator: tls::Identity,
    pending: Mutex<Invitations>,
    enrolled: Mutex<Vec<[u8; 32]>>,
}

impl Endpoints {
    async fn new() -> Self {
        let host = transport_key();
        let profile = OwnedKex::provisioned().unwrap();
        Self {
            listener: quinn::Endpoint::server(
                tls::server(&host, profile).unwrap(),
                "127.0.0.1:0".parse().unwrap(),
            )
            .unwrap(),
            founder: identity(),
            workstation: identity(),
            host,
            operator: transport_key(),
            pending: Mutex::default(),
            enrolled: Mutex::default(),
        }
    }

    fn invite(&self) -> Invitation {
        self.pending
            .lock()
            .unwrap()
            .issue(&self.founder.public, self.host.public_key, 42)
            .unwrap()
    }

    async fn incoming(&self) -> io::Result<(quinn::Connection, [u8; 32])> {
        let conn = self
            .listener
            .accept()
            .await
            .unwrap()
            .await
            .map_err(io::Error::other)?;
        let evidence = tls::peer(&conn, OwnedKex::provisioned()?)?;
        assert_eq!(evidence.alpn.as_deref(), Some(tls::PAIR));
        assert!(!evidence.resumed && !evidence.early_data);
        let hirsel_tls::PeerAuth::PresentedEd25519(key) = evidence.auth else {
            panic!()
        };
        Ok((conn, key))
    }

    async fn redeem(&self, invitation: &Invitation) -> io::Result<Paired> {
        dial(
            &self.listener.local_addr()?.to_string(),
            invitation,
            &self.workstation,
            &self.operator,
        )
        .await
    }

    async fn accept(&self) -> io::Result<()> {
        self.accept_at(42).await
    }

    async fn accept_at(&self, catalog: u128) -> io::Result<()> {
        let (conn, key) = self.incoming().await?;
        serve(
            &conn,
            key,
            &self.pending,
            &self.founder,
            &self.host,
            async || Ok(catalog),
            async |enrollment| {
                self.enrolled.lock().unwrap().push(enrollment.key);
                Ok(())
            },
        )
        .await
    }
}

#[tokio::test]
async fn pairing_redeems_once_across_competing_connections_and_refuses_replay() {
    let endpoints = Endpoints::new().await;
    let invite = endpoints.invite();
    let (a, b, c, d) = tokio::join!(
        endpoints.redeem(&invite),
        endpoints.redeem(&invite),
        endpoints.accept(),
        endpoints.accept()
    );
    assert_ne!(a.is_ok(), b.is_ok());
    assert_ne!(c.is_ok(), d.is_ok());
    let paired = a.or(b).unwrap();
    assert_eq!(paired.host_key, endpoints.host.public_key);
    assert_eq!(paired.catalog, 42);
    let (client, host) = tokio::join!(endpoints.redeem(&invite), endpoints.accept());
    assert!(client.is_err() && host.is_err());
    assert_eq!(
        endpoints.enrolled.lock().unwrap().as_slice(),
        &[endpoints.operator.public_key]
    );
}

#[tokio::test]
async fn pairing_refuses_expiry_before_sending_the_founder_challenge() {
    let endpoints = Endpoints::new().await;
    let expired = endpoints
        .pending
        .lock()
        .unwrap()
        .issue_at(
            &endpoints.founder.public,
            endpoints.host.public_key,
            42,
            Instant::now(),
            now_seconds().unwrap() - 120,
        )
        .unwrap();
    let attempt = async {
        let (_endpoint, _conn, send, recv, _) = super::super::transport::open(
            &endpoints.listener.local_addr().unwrap().to_string(),
            expired.host_key,
            &endpoints.operator,
            tls::PAIR,
        )
        .await
        .unwrap();
        let mut socket = tokio::io::join(recv, send);
        let hello = [
            &expired.slot[..],
            &[1; 32],
            &endpoints.operator.public_key,
            &endpoints.workstation.public,
        ]
        .concat();
        write(&mut socket, &hello).await.unwrap();
        assert_eq!(read(&mut socket, 1).await.unwrap(), FAILURE);
    };
    let (_, host) = tokio::join!(attempt, endpoints.accept());
    assert!(host.is_err());
    assert!(endpoints.enrolled.lock().unwrap().is_empty());
}

#[tokio::test]
async fn pairing_withholds_proofs_from_a_different_founder() {
    let endpoints = Endpoints::new().await;
    let invite = endpoints.invite();
    let wrong = identity();
    let challenge = async {
        let (conn, _) = endpoints.incoming().await.unwrap();
        let (send, recv) = conn.accept_bi().await.unwrap();
        let mut socket = tokio::io::join(recv, send);
        let hello = read(&mut socket, HELLO).await.unwrap();
        let host = [
            &[5u8; 32][..],
            &endpoints.host.public_key,
            &42u128.to_le_bytes(),
        ]
        .concat();
        let message = transcript(b'H', invite.expires, &invite.founder, &hello, &host);
        write(&mut socket, &host).await.unwrap();
        write(&mut socket, &sign(&wrong, &message).unwrap())
            .await
            .unwrap();
        let ed = transcript(b'h', invite.expires, &invite.founder, &hello, &host);
        let _ = write(&mut socket, &endpoints.host.sign_pairing(&ed).unwrap()).await;
        match socket.read(&mut [0u8]).await {
            Ok(0) => (),
            Err(e)
                if conn.close_reason().is_some() || e.kind() == io::ErrorKind::ConnectionReset =>
            {
                ()
            }
            result => panic!("expected closure before any workstation proof, got {result:?}"),
        }
    };
    let (result, _) = tokio::join!(endpoints.redeem(&invite), challenge);
    assert!(result.is_err());
}

#[tokio::test]
async fn pairing_refuses_a_workstation_proof_for_a_different_endpoint() {
    let mut endpoints = Endpoints::new().await;
    let invite = endpoints.invite();
    endpoints.workstation.public = identity().public;
    let (client, host) = tokio::join!(endpoints.redeem(&invite), endpoints.accept());
    assert!(client.is_err() && host.is_err());
    assert!(endpoints.enrolled.lock().unwrap().is_empty());
}

#[tokio::test]
async fn pairing_refuses_modified_file_fields_and_protects_the_file() {
    let endpoints = Endpoints::new().await;
    let dir = crate::operator_cli::test_root::operator_test_root();
    let path = dir.path().join("invite");
    for offset in [
        0,
        8,
        24,
        32,
        32 + mldsa65::KEY_LEN,
        64 + mldsa65::KEY_LEN,
        80 + mldsa65::KEY_LEN,
    ] {
        let invite = endpoints.invite();
        invite.save(&path).unwrap();
        assert!(invite.save(&path).is_err());
        let meta = path.metadata().unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o644)).unwrap();
        assert!(Invitation::open(&path).is_err());
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o600)).unwrap();
        let mut bytes = invite.encode();
        bytes[offset] ^= 1;
        std::fs::write(&path, &*bytes).unwrap();
        match Invitation::open(&path) {
            Err(_) => assert_eq!(offset, 0),
            Ok((invite, _)) => {
                let (client, host) = tokio::join!(endpoints.redeem(&invite), endpoints.accept());
                assert!(client.is_err() && host.is_err());
            }
        }
        assert!(endpoints.enrolled.lock().unwrap().is_empty());
        std::fs::remove_file(&path).unwrap();
    }
}

#[tokio::test]
async fn pairing_requires_catalog_commit_and_a_distinct_signed_acknowledgment() {
    let endpoints = Endpoints::new().await;
    let invite = endpoints.invite();
    let catalog_refuses = async {
        let (conn, key) = endpoints.incoming().await.unwrap();
        serve(
            &conn,
            key,
            &endpoints.pending,
            &endpoints.founder,
            &endpoints.host,
            async || Ok(42),
            async |_| Err(io::Error::other("enrollment refused")),
        )
        .await
    };
    let (client, host) = tokio::join!(endpoints.redeem(&invite), catalog_refuses);
    assert!(client.is_err() && host.is_err());

    let invite = endpoints.invite();
    let repeat_challenge = async {
        let (conn, _) = endpoints.incoming().await.unwrap();
        let (send, recv) = conn.accept_bi().await.unwrap();
        let mut socket = tokio::io::join(recv, send);
        let hello = read(&mut socket, HELLO).await.unwrap();
        let host = [
            &[5u8; 32][..],
            &endpoints.host.public_key,
            &42u128.to_le_bytes(),
        ]
        .concat();
        let message = transcript(b'H', invite.expires, &invite.founder, &hello, &host);
        let challenge = sign(&endpoints.founder, &message).unwrap();
        write(&mut socket, &host).await.unwrap();
        write(&mut socket, &challenge).await.unwrap();
        let ed = transcript(b'h', invite.expires, &invite.founder, &hello, &host);
        write(&mut socket, &endpoints.host.sign_pairing(&ed).unwrap())
            .await
            .unwrap();
        read(&mut socket, 32).await.unwrap();
        read(&mut socket, mldsa65::SIG_LEN).await.unwrap();
        read(&mut socket, 64).await.unwrap();
        write(&mut socket, &challenge).await.unwrap();
        let (_, mut send) = socket.into_inner();
        send.finish().unwrap();
        let _ = send.stopped().await;
    };
    let (client, _) = tokio::join!(endpoints.redeem(&invite), repeat_challenge);
    assert!(client.is_err());
}

#[tokio::test]
async fn pairing_requires_both_advertised_transport_keys_to_sign() {
    for founder in [true, false] {
        let mut endpoints = Endpoints::new().await;
        let invite = endpoints.invite();
        let advertised = transport_key().public_key;
        if founder {
            endpoints.host.public_key = advertised;
        } else {
            endpoints.operator.public_key = advertised;
        }
        let (client, host) = tokio::join!(endpoints.redeem(&invite), endpoints.accept());
        assert!(client.is_err() && host.is_err());
        assert!(endpoints.enrolled.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn consumed_file_removal_preserves_a_replacement() {
    let endpoints = Endpoints::new().await;
    let dir = crate::operator_cli::test_root::operator_test_root();
    let path = dir.path().join("invite");
    let first = endpoints.invite();
    first.save(&path).unwrap();
    let (_, original) = Invitation::open(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let replacement = endpoints.invite();
    replacement.save(&path).unwrap();
    remove_consumed_file(&path, original).unwrap();
    let (observed, file) = Invitation::open(&path).unwrap();
    assert_eq!(observed.slot, replacement.slot);
    remove_consumed_file(&path, file).unwrap();
    assert!(!path.exists());
}

#[tokio::test]
async fn pairing_refuses_a_second_catalog_under_the_same_founder() {
    let endpoints = Endpoints::new().await;
    let invite = endpoints.invite();
    let (client, host) = tokio::join!(endpoints.redeem(&invite), endpoints.accept_at(43));
    assert!(endpoints.enrolled.lock().unwrap().is_empty());
    assert!(client.is_err() && host.is_err());
}

#[tokio::test]
async fn pairing_refuses_previous_invitation() {
    let endpoints = Endpoints::new().await;
    let mut old = endpoints.invite().encode();
    old[..8].copy_from_slice(b"HOPAIR02");
    old.truncate(32 + mldsa65::KEY_LEN + 32);
    assert!(Invitation::read(&old[..]).is_err());
}
