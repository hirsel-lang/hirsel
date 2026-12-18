mod invitation;
#[cfg(test)]
mod laws;

use super::transport::{CONNECT_TIMEOUT, tls};
use hirsel_core_net::{
    key_wrap::{self, SignAlg, SigningRandom},
    mldsa65, sign_key,
};
pub(crate) use invitation::{Invitation, Invitations, remove_consumed_file};
use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    io,
    sync::Mutex,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
type Socket = tokio::io::Join<quinn::RecvStream, quinn::SendStream>;

pub(crate) const LOCAL_SOCKET: &str = "launcher-pair.sock";
const DOMAIN: &[u8] = b"hirsel-operator-pair-transcript/3\0";
const HELLO: usize = 16 + 32 + 32 + mldsa65::KEY_LEN;
const HOST: usize = 32 + 32 + 16;
const FAILURE: &[u8] = &[0];

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "pairing refused")
}

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("pairing entropy unavailable"))?;
    Ok(bytes)
}

fn now_seconds() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(io::Error::other)
}

async fn read(socket: &mut Socket, size: usize) -> io::Result<Vec<u8>> {
    if socket.read_u32_le().await? as usize != size {
        return Err(refused());
    }
    let mut bytes = vec![0; size];
    socket.read_exact(&mut bytes).await?;
    Ok(bytes)
}

async fn write(socket: &mut Socket, bytes: &[u8]) -> io::Result<()> {
    socket.write_u32_le(bytes.len() as u32).await?;
    socket.write_all(bytes).await
}

fn transcript(role: u8, expires: u64, founder: &[u8], hello: &[u8], host: &[u8]) -> Vec<u8> {
    [
        DOMAIN,
        tls::PAIR,
        &[role],
        &expires.to_le_bytes(),
        founder,
        hello,
        host,
    ]
    .concat()
}

fn sign(key: &sign_key::Generated, message: &[u8]) -> io::Result<Vec<u8>> {
    key_wrap::sign(
        SignAlg::MlDsa65,
        &key.document,
        message,
        SigningRandom::Host,
        None,
    )
    .map_err(|_| io::Error::other("pairing signature unavailable"))
}

fn verify_transport(public: &[u8; 32], message: &[u8], signature: &[u8]) -> io::Result<()> {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public)
        .verify(message, signature)
        .map_err(|_| refused())
}

fn verify(public: &[u8], message: &[u8], signature: &[u8]) -> io::Result<()> {
    if !mldsa65::verify_mldsa65(public, message, signature) {
        return Err(refused());
    }
    Ok(())
}

pub(crate) struct Paired {
    pub(crate) host_key: [u8; 32],
    pub catalog: u128,
}

pub fn connect(
    addr: &str,
    invitation: Invitation,
    identity: &sign_key::Generated,
    key: &tls::Identity,
) -> io::Result<Paired> {
    require_live()?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            tokio::time::timeout(CONNECT_TIMEOUT, dial(addr, &invitation, identity, key))
                .await
                .map_err(|_| io::ErrorKind::TimedOut)?
        })
}

pub(crate) fn require_live() -> io::Result<()> {
    if super::store_process::is_recording_or_replaying() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "operator pairing is unavailable during recording or replay",
        ));
    }
    Ok(())
}

async fn dial(
    addr: &str,
    invitation: &Invitation,
    identity: &sign_key::Generated,
    key: &tls::Identity,
) -> io::Result<Paired> {
    let (_endpoint, _connection, send, recv, _) =
        super::transport::open(addr, invitation.host_key, key, tls::PAIR).await?;
    client(&mut tokio::io::join(recv, send), invitation, identity, key).await
}

async fn client(
    socket: &mut Socket,
    invitation: &Invitation,
    identity: &sign_key::Generated,
    key: &tls::Identity,
) -> io::Result<Paired> {
    let hello = [
        &invitation.slot[..],
        &random::<32>()?,
        &key.public_key,
        &identity.public,
    ]
    .concat();
    write(socket, &hello).await?;
    confirm(socket, invitation, identity, key, &hello).await.map_err(|_| io::Error::new(
        io::ErrorKind::PermissionDenied,
        "pairing did not complete; the invitation may have been claimed by another party. Check hirsel host operators on the founder.",
    ))
}

async fn confirm(
    socket: &mut Socket,
    invitation: &Invitation,
    identity: &sign_key::Generated,
    key: &tls::Identity,
    hello: &[u8],
) -> io::Result<Paired> {
    let host = read(socket, HOST).await?;
    let host_key = invitation.host_key;
    if host[32..64] != host_key || host[64..] != invitation.catalog.to_le_bytes() {
        return Err(refused());
    }
    let message = |role| transcript(role, invitation.expires, &invitation.founder, hello, &host);
    verify(
        &invitation.founder,
        &message(b'H'),
        &read(socket, mldsa65::SIG_LEN).await?,
    )?;
    verify_transport(&host_key, &message(b'h'), &read(socket, 64).await?)?;
    let redeem = message(b'C');
    let proof = hmac::sign(&invitation.mac_key(), &redeem);
    write(socket, proof.as_ref()).await?;
    write(socket, &sign(identity, &redeem)?).await?;
    write(socket, &key.sign_pairing(&message(b'c'))?).await?;
    verify(
        &invitation.founder,
        &message(b'A'),
        &read(socket, mldsa65::SIG_LEN).await?,
    )?;
    Ok(Paired {
        host_key,
        catalog: invitation.catalog,
    })
}

struct ClaimReport<'a> {
    slot: &'a [u8; 16],
    peer: std::net::SocketAddr,
    outcome: &'static str,
    fingerprint: Option<String>,
}

impl Drop for ClaimReport<'_> {
    fn drop(&mut self) {
        use std::io::Write;
        let _ = writeln!(
            hirsel_guard::output::stderr().lock(),
            "operator pairing slot={} peer={} outcome={} fingerprint={}",
            hirsel_core_ids::hex::encode(self.slot),
            self.peer,
            self.outcome,
            self.fingerprint.as_deref().unwrap_or("-")
        );
    }
}

pub(crate) struct Enrollment {
    pub(crate) key: [u8; 32],
    pub(crate) catalog: u128,
    pub(crate) slot: [u8; 16],
    pub(crate) expires: u64,
}

pub async fn serve(
    conn: &quinn::Connection,
    peer_key: [u8; 32],
    invitations: &Mutex<Invitations>,
    founder: &sign_key::Generated,
    host_key: &tls::Identity,
    catalog: impl AsyncFnOnce() -> io::Result<u128>,
    enroll: impl AsyncFnOnce(Enrollment) -> io::Result<()>,
) -> io::Result<()> {
    let (send, recv) = tokio::time::timeout(CONNECT_TIMEOUT, conn.accept_bi())
        .await
        .map_err(|_| io::ErrorKind::TimedOut)?
        .map_err(io::Error::other)?;
    let mut socket = tokio::io::join(recv, send);
    let result = async {
        let hello = tokio::time::timeout(CONNECT_TIMEOUT, read(&mut socket, HELLO))
            .await
            .map_err(|_| refused())??;
        let slot: &[u8; 16] = hello[..16].try_into().unwrap();
        let mut report = ClaimReport {
            slot,
            peer: conn.remote_address(),
            outcome: "refused",
            fingerprint: None,
        };
        if hello[48..80] != peer_key {
            return Err(refused());
        }
        let mut claim = invitations.lock().unwrap().claim(slot)?;
        let verifier = claim.take_verifier();
        let deadline = (Instant::now() + CONNECT_TIMEOUT).min(claim.deadline);
        tokio::time::timeout_at(deadline.into(), async {
            if catalog().await? != claim.catalog {
                return Err(refused());
            }
            let host = [
                &random::<32>()?[..],
                &host_key.public_key,
                &claim.catalog.to_le_bytes(),
            ]
            .concat();
            let message = |role| transcript(role, claim.expires, &founder.public, &hello, &host);
            write(&mut socket, &host).await?;
            write(&mut socket, &sign(founder, &message(b'H'))?).await?;
            write(&mut socket, &host_key.sign_pairing(&message(b'h'))?).await?;
            let redeem = message(b'C');
            hmac::verify(&verifier, &redeem, &read(&mut socket, 32).await?)
                .map_err(|_| refused())?;
            verify(
                &hello[80..],
                &redeem,
                &read(&mut socket, mldsa65::SIG_LEN).await?,
            )?;
            verify_transport(&peer_key, &message(b'c'), &read(&mut socket, 64).await?)?;
            claim.check_live()?;
            report.fingerprint = Some(super::operators::fingerprint(&peer_key));
            report.outcome = "enrollment-unconfirmed";
            enroll(Enrollment {
                key: peer_key,
                catalog: claim.catalog,
                slot: *slot,
                expires: claim.expires,
            })
            .await?;
            report.outcome = "enrolled";
            write(&mut socket, &sign(founder, &message(b'A'))?).await
        })
        .await
        .map_err(|_| refused())?
    }
    .await;
    if result.is_err() {
        let _ = tokio::time::timeout(CONNECT_TIMEOUT, write(&mut socket, FAILURE)).await;
    }
    let (_, mut send) = socket.into_inner();
    if send.finish().is_ok() {
        let _ = tokio::time::timeout(CONNECT_TIMEOUT, send.stopped()).await;
    }
    result
}
