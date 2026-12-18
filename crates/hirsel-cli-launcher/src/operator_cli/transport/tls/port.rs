use super::{ALPN, ED25519_SPKI, PAIR, Pin, point, raw_key};
use hirsel_core_net::{SecretPolicy, key_wrap::TlsVerifyRole};
use hirsel_rt_host::secret::Granted;
use hirsel_tls::{OwnedKex, PeerAuth, PeerEvidence};
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustls::client::AlwaysResolvesClientRawPublicKeys;
use rustls::quic::{ClientConnection, KeyChange, Keys, Version};
use rustls::sign::{CertifiedKey, Signer, SigningKey};
use rustls::{ClientConfig, Error, SignatureAlgorithm, SignatureScheme};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

mod tests;

const NAME: &str = "operator.hirsel";
const FRAME_LIMIT: usize = 65536;
const INPUT_LIMIT: usize = 16384;
const PARAMETER_LIMIT: usize = 4096;
const REQUEST_LIMIT: usize = 4096;
const MESSAGE_LIMIT: usize = 32;
const PACKET_LIMIT: usize = 2048;

fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Destination {
    name: &'static str,
    pin: [u8; 32],
    profile: OwnedKex,
    alpn: &'static [u8],
}

struct AuthorizedOperatorRoute {
    destination: Destination,
    credential: Arc<Ed25519KeyPair>,
    binding: Arc<()>,
}

struct QuicCryptoPort {
    socket: UnixStream,
    binding: Arc<()>,
    remaining: usize,
}

fn issue(
    credential: Granted,
    authorized: Destination,
    requested: Destination,
    socket: UnixStream,
) -> io::Result<(AuthorizedOperatorRoute, QuicCryptoPort)> {
    let policy = &credential.secret.policy;
    let name =
        hirsel_core_net::tls::verification_name(authorized.name.as_bytes()).ok_or_else(denied)?;
    if authorized != requested
        || authorized.name != NAME
        || !point(authorized.pin)
        || !matches!(authorized.alpn, ALPN | PAIR)
        || !policy.client().iter().any(|pattern| pattern.covers(&name))
        || policy != &SecretPolicy::parse("mtls_client_id(operator.hirsel)").ok_or_else(denied)?
    {
        return Err(denied());
    }
    let material = credential.secret.bytes.as_deref().ok_or_else(denied)?;
    let pair = Ed25519KeyPair::from_pkcs8_maybe_unchecked(material).map_err(|_| denied())?;
    let binding = Arc::new(());
    Ok((
        AuthorizedOperatorRoute {
            destination: authorized,
            credential: Arc::new(pair),
            binding: binding.clone(),
        },
        QuicCryptoPort {
            socket,
            binding,
            remaining: REQUEST_LIMIT,
        },
    ))
}

#[derive(Debug, Clone)]
struct ClientProof {
    key: Arc<Ed25519KeyPair>,
    signed: Arc<AtomicBool>,
}

impl SigningKey for ClientProof {
    fn choose_scheme(&self, offered: &[SignatureScheme]) -> Option<Box<dyn Signer>> {
        offered
            .contains(&SignatureScheme::ED25519)
            .then(|| Box::new(self.clone()) as Box<dyn Signer>)
    }
    fn algorithm(&self) -> SignatureAlgorithm {
        SignatureAlgorithm::ED25519
    }
}

impl Signer for ClientProof {
    fn scheme(&self) -> SignatureScheme {
        SignatureScheme::ED25519
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, Error> {
        if TlsVerifyRole::Client
            .transcript_hash(message)
            .map(<[u8]>::len)
            != Some(48)
            || self.signed.swap(true, Ordering::Relaxed)
        {
            return Err(Error::General("invalid operator CertificateVerify".into()));
        }
        Ok(self.key.sign(message).as_ref().to_vec())
    }
}

struct Handshake {
    tls: ClientConnection,
    destination: Destination,
    signed: Arc<AtomicBool>,
    messages: usize,
    bytes: usize,
}

impl Handshake {
    fn start(route: AuthorizedOperatorRoute, parameters: &[u8]) -> io::Result<Self> {
        if !(1..=PARAMETER_LIMIT).contains(&parameters.len()) {
            return Err(invalid());
        }
        let destination = route.destination;
        let signed = Arc::new(AtomicBool::new(false));
        let spki = [ED25519_SPKI, route.credential.public_key().as_ref()].concat();
        raw_key(&spki).map_err(io::Error::other)?;
        let client = CertifiedKey::new(
            vec![spki.into()],
            Arc::new(ClientProof {
                key: route.credential,
                signed: signed.clone(),
            }),
        );
        let mut config = ClientConfig::builder_with_provider(destination.profile.provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pin(destination.pin)))
            .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(Arc::new(
                client,
            ))));
        config.alpn_protocols = vec![destination.alpn.to_vec()];
        config.enable_early_data = false;
        config.resumption = rustls::client::Resumption::disabled();
        config.enable_sni = false;
        let tls = ClientConnection::new(
            Arc::new(config),
            Version::V1,
            destination.name.try_into().map_err(|_| denied())?,
            parameters.to_vec(),
        )
        .map_err(io::Error::other)?;
        Ok(Self {
            tls,
            destination,
            signed,
            messages: 0,
            bytes: 0,
        })
    }

    fn input(&mut self, level: u8, message: &[u8], keys: &Protection) -> io::Result<()> {
        if level != u8::from(keys.handshake.is_some())
            || keys.application.is_some()
            || !(4..=INPUT_LIMIT).contains(&message.len())
            || u32::from_be_bytes([0, message[1], message[2], message[3]]) as usize
                != message.len() - 4
            || self.messages >= MESSAGE_LIMIT
            || self.bytes + message.len() > FRAME_LIMIT
        {
            return Err(invalid());
        }
        self.messages += 1;
        self.bytes += message.len();
        self.tls.read_hs(message).map_err(io::Error::other)
    }

    fn evidence(&self) -> io::Result<PeerEvidence> {
        let [spki] = self.tls.peer_certificates().ok_or_else(denied)? else {
            return Err(denied());
        };
        let key = raw_key(spki.as_ref()).map_err(io::Error::other)?;
        if !self.signed.load(Ordering::Relaxed)
            || key != self.destination.pin
            || self.tls.alpn_protocol() != Some(self.destination.alpn)
            || self.tls.is_early_data_accepted()
            || self.tls.zero_rtt_keys().is_some()
        {
            return Err(denied());
        }
        PeerEvidence::from_tls(
            &self.tls,
            self.destination.profile,
            PeerAuth::PinnedEd25519(key),
            Some(self.destination.name.into()),
        )
    }

    fn flight(&mut self, keys: &mut Protection) -> io::Result<(Vec<u8>, Option<PeerEvidence>)> {
        let mut initial = Vec::new();
        let mut encrypted = Vec::new();
        let mut proof = None;
        loop {
            let out = if keys.handshake.is_none() {
                &mut initial
            } else {
                &mut encrypted
            };
            match self.tls.write_hs(out) {
                Some(KeyChange::Handshake { keys: new }) if keys.handshake.is_none() => {
                    keys.handshake = Some(Space::new(new));
                }
                Some(KeyChange::OneRtt { keys: new, .. })
                    if keys.handshake.is_some() && keys.application.is_none() =>
                {
                    proof = Some(self.evidence()?);
                    keys.application = Some(Space::new(new));
                    break;
                }
                None => break,
                _ => return Err(invalid()),
            }
        }
        let mut response = vec![
            0,
            u8::from(keys.handshake.is_some()) | (u8::from(proof.is_some()) << 1),
        ];
        blob(&mut response, &initial);
        blob(&mut response, &encrypted);
        if proof.is_some() {
            let params = self.tls.quic_transport_parameters().ok_or_else(invalid)?;
            if !(1..=PARAMETER_LIMIT).contains(&params.len()) {
                return Err(invalid());
            }
            response.push(match self.destination.profile {
                OwnedKex::Hybrid => 1,
                OwnedKex::Level5 => 2,
            });
            response.extend_from_slice(&self.destination.pin);
            blob(&mut response, self.destination.alpn);
            blob(&mut response, params);
        }
        Ok((response, proof))
    }
}

fn blob(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

struct Space {
    keys: Keys,
    last: Option<u64>,
}

impl Space {
    fn new(keys: Keys) -> Self {
        Self { keys, last: None }
    }

    fn mask(&self, direction: u8, sample: &[u8]) -> io::Result<Vec<u8>> {
        let header = match direction {
            0 => &self.keys.remote.header,
            1 => &self.keys.local.header,
            _ => return Err(invalid()),
        };
        if sample.len() != 16 {
            return Err(invalid());
        }
        // A four-byte PN and short header expose all five useful bits of mask[0].
        let mut first = 3;
        let mut pn = [0; 4];
        header
            .encrypt_in_place(sample, &mut first, &mut pn)
            .map_err(io::Error::other)?;
        let mut response = vec![0, first ^ 3];
        response.extend_from_slice(&pn);
        Ok(response)
    }

    fn packet(&mut self, seal: bool, input: &[u8]) -> io::Result<Vec<u8>> {
        let Some((number, rest)) = input.split_first_chunk::<8>() else {
            return Err(invalid());
        };
        let Some((size, rest)) = rest.split_first_chunk::<4>() else {
            return Err(invalid());
        };
        let number = u64::from_le_bytes(*number);
        let size = u32::from_le_bytes(*size) as usize;
        if number >= 1 << 62
            || !(1..=256).contains(&size)
            || rest.len() + if seal { 16 } else { 0 } > PACKET_LIMIT
            || rest.len() < size + if seal { 0 } else { 16 }
        {
            return Err(invalid());
        }
        let (header, bytes) = rest.split_at(size);
        let mut response = Vec::with_capacity(1 + bytes.len() + 16);
        response.push(0);
        response.extend_from_slice(bytes);
        if seal {
            if self.last.is_some_and(|last| number <= last) {
                return Err(denied());
            }
            self.last = Some(number);
            let tag = self
                .keys
                .local
                .packet
                .encrypt_in_place(number, header, &mut response[1..])
                .map_err(io::Error::other)?;
            response.extend_from_slice(tag.as_ref());
        } else {
            let Ok(plain) =
                self.keys
                    .remote
                    .packet
                    .decrypt_in_place(number, header, &mut response[1..])
            else {
                return Ok(vec![2]);
            };
            let len = plain.len();
            response.truncate(1 + len);
        }
        Ok(response)
    }
}

#[derive(Default)]
struct Protection {
    handshake: Option<Space>,
    application: Option<Space>,
}

impl Protection {
    fn apply(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        let [op, level, input @ ..] = request else {
            return Err(invalid());
        };
        let space = match level {
            1 => self.handshake.as_mut(),
            2 => self.application.as_mut(),
            _ => None,
        }
        .ok_or_else(denied)?;
        match (*op, input) {
            (2, [direction, sample @ ..]) => space.mask(*direction, sample),
            (3 | 4, _) => space.packet(*op == 3, input),
            _ => Err(denied()),
        }
    }
}

fn remaining(until: Instant) -> io::Result<std::time::Duration> {
    until
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

impl QuicCryptoPort {
    fn read(&mut self, mut bytes: &mut [u8], until: Instant) -> io::Result<bool> {
        let mut started = false;
        while !bytes.is_empty() {
            self.socket.set_read_timeout(Some(remaining(until)?))?;
            let n = self.socket.read(bytes)?;
            if n == 0 {
                return if started {
                    Err(io::ErrorKind::UnexpectedEof.into())
                } else {
                    Ok(false)
                };
            }
            started = true;
            bytes = &mut bytes[n..];
        }
        Ok(true)
    }

    fn next(&mut self, until: Instant) -> io::Result<Option<Vec<u8>>> {
        let mut length = [0; 4];
        if !self.read(&mut length, until)? {
            return Ok(None);
        }
        let length = u32::from_le_bytes(length) as usize;
        if !(1..=FRAME_LIMIT).contains(&length) || self.remaining == 0 {
            return Err(invalid());
        }
        self.remaining -= 1;
        let mut request = vec![0; length];
        if !self.read(&mut request, until)? {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(Some(request))
    }

    fn send(&mut self, data: &[u8], until: Instant) -> io::Result<()> {
        if !(1..=FRAME_LIMIT).contains(&data.len()) {
            return Err(invalid());
        }
        for mut bytes in [&(data.len() as u32).to_le_bytes()[..], data] {
            while !bytes.is_empty() {
                self.socket.set_write_timeout(Some(remaining(until)?))?;
                let n = self.socket.write(bytes)?;
                if n == 0 {
                    return Err(io::ErrorKind::WriteZero.into());
                }
                bytes = &bytes[n..];
            }
        }
        Ok(())
    }
}

struct OperatorQuicSession {
    evidence: PeerEvidence,
    keys: Protection,
    port: QuicCryptoPort,
}

impl OperatorQuicSession {
    fn serve(mut self, until: Instant) -> io::Result<()> {
        loop {
            let response = match self.port.next(until) {
                Ok(None) => return Ok(()),
                Ok(Some(request)) => self.keys.apply(&request),
                Err(e) => Err(e),
            };
            match response {
                Ok(data) => self.port.send(&data, until)?,
                Err(e) => {
                    let _ = self.port.send(&[1], until);
                    return Err(e);
                }
            }
        }
    }
}

fn operator_quic_client(
    route: AuthorizedOperatorRoute,
    mut crypto: QuicCryptoPort,
    until: Instant,
) -> io::Result<OperatorQuicSession> {
    match negotiate(route, &mut crypto, until) {
        Ok((evidence, keys)) => Ok(OperatorQuicSession {
            evidence,
            keys,
            port: crypto,
        }),
        Err(e) => {
            let _ = crypto.send(&[1], until);
            Err(e)
        }
    }
}

fn negotiate(
    route: AuthorizedOperatorRoute,
    crypto: &mut QuicCryptoPort,
    until: Instant,
) -> io::Result<(PeerEvidence, Protection)> {
    if !Arc::ptr_eq(&route.binding, &crypto.binding) {
        return Err(denied());
    }
    let first = crypto.next(until)?.ok_or_else(invalid)?;
    let [0, parameters @ ..] = first.as_slice() else {
        return Err(denied());
    };
    let mut handshake = Handshake::start(route, parameters)?;
    let mut keys = Protection::default();
    loop {
        let (flight, proof) = handshake.flight(&mut keys)?;
        crypto.send(&flight, until)?;
        if let Some(evidence) = proof {
            return Ok((evidence, keys));
        }
        loop {
            let request = crypto.next(until)?.ok_or_else(invalid)?;
            if let [1, level, message @ ..] = request.as_slice() {
                handshake.input(*level, message, &keys)?;
                break;
            }
            let data = keys.apply(&request)?;
            crypto.send(&data, until)?;
        }
    }
}
