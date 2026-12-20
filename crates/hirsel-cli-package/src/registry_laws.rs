use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use hirsel_pkg::package_content::{Content, Id, Root, Source};
use hirsel_pkg::package_manifest::name::Version;
use hirsel_pkg::package_store::Transport;
use hirsel_pkg_registry::registry_fetch::Client;
use hirsel_pkg_registry::registry_route::Routes;
use hirsel_pkg_registry::registry_verify::Hash;
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

const ALPHA: &str = "alpha.test";
const TARGET: &str = "fixture.test/tenant/wrap";
const NOW: u64 = 400_000;
const TLS_CA: &[u8] = include_bytes!("../../hirsel-core-rt/testdata/tls/ca.pem");

fn signer(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn b64(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

fn c2sp_key(name: &str, seed: u8) -> (String, [u8; 4]) {
    let mut bytes = vec![1];
    bytes.extend_from_slice(signer(seed).public_key().as_ref());
    let digest = Sha256::new()
        .chain_update(name)
        .chain_update(b"\n")
        .chain_update(&bytes)
        .finalize();
    let id = digest[..4].try_into().unwrap();
    (format!("{name}+{}+{}", hex(&digest[..4]), b64(&bytes)), id)
}

mod publication;
pub use publication::publication_dependency;

fn routes() -> Routes {
    let config = format!(
        r#"user_v1.Config(routes: [Route(prefix: Global, url: "https://{ALPHA}", release_key: {:?}, status_key: {:?}, legal_key: {:?}, quorum: Preview),])"#,
        c2sp_key(&format!("{ALPHA}/log"), 1).0,
        c2sp_key(&format!("{ALPHA}/status"), 2).0,
        b64(signer(3).public_key().as_ref())
    );
    Routes::from_config(
        Some(hirsel_config_schema::user_config::decode(config.as_bytes()).unwrap()),
        Default::default(),
    )
    .unwrap()
}

fn checkpoint(size: u64, root: Hash) -> Vec<u8> {
    let origin = format!("{ALPHA}/status");
    let text = format!("{origin}\n{size}\n{}\n", b64(&root));
    let mut bytes = c2sp_key(&origin, 2).1.to_vec();
    bytes.extend_from_slice(signer(2).sign(text.as_bytes()).as_ref());
    format!("{text}\n— {origin} {}\n", b64(&bytes)).into_bytes()
}

fn hex(bytes: &[u8]) -> String {
    hirsel_core_ids::hex::encode(bytes)
}

fn signed_takedown(
    authority: &str,
    scope: &str,
    root: [u8; 32],
    previous: serde_json::Value,
    message: &str,
    seed: u8,
) -> (serde_json::Value, Vec<u8>) {
    let key = signer(seed);
    let intent = serde_json::to_vec(&json!([
        "hirsel-intent-v1",
        format!("https://{authority}"),
        "takedown",
        scope,
        "0",
        hex(&root),
        [previous, ["legal", message]]
    ]))
    .unwrap();
    let auth = json!([
        ["ed25519", b64(key.public_key().as_ref())],
        hex(&Sha256::digest(&intent)),
        null,
        b64(key.sign(&intent).as_ref())
    ]);
    (
        json!([
            "takedown",
            hex(&root),
            previous,
            "legal",
            message,
            "30",
            auth
        ]),
        intent,
    )
}

fn content() -> (Id, Root, Vec<u8>) {
    let id = Id {
        name: TARGET.into(),
        major: 1,
    };
    let file = Source {
        module: vec!["library".into()],
        bytes: "pub fn value() -> u64 { 7u64 }\n".into(),
    };
    let value = Content {
        assets: Default::default(),
        comptime: Default::default(),
        id: id.clone(),
        version: Version::parse("1.2.3").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 5, 0),
        bindings: BTreeMap::new(),
        files: [("lib.hirsel".into(), file)].into(),
        foreign: BTreeMap::new(),
        extension: Default::default(),
    };
    let (root, bytes) = value.inventory().unwrap().encode().unwrap();
    (id, root, bytes)
}

fn compress(bytes: &[u8], level: i32, checksum: bool) -> Vec<u8> {
    let mut context = zstd_safe::CCtx::create();
    context
        .set_parameter(zstd_safe::CParameter::CompressionLevel(level))
        .unwrap();
    context
        .set_parameter(zstd_safe::CParameter::ChecksumFlag(checksum))
        .unwrap();
    let mut frame = Vec::with_capacity(zstd_safe::compress_bound(bytes.len()));
    context.compress2(&mut frame, bytes).unwrap();
    frame
}

fn frame_path(root: Root) -> String {
    format!("/c/{}.zst", hex(&root.0))
}

#[derive(Default)]
struct Wire {
    objects: BTreeMap<String, Vec<u8>>,
    requests: Vec<String>,
}

struct Server {
    state: Arc<Mutex<Wire>>,
    proxy: String,
    stop: Option<std::sync::mpsc::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Server {
    fn start() -> Self {
        let config = tls_config(
            include_bytes!("../../hirsel-core-rt/testdata/tls/alpha.pem"),
            include_bytes!("../../hirsel-core-rt/testdata/tls/alpha.key.pem"),
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let (stop, stopped) = std::sync::mpsc::channel();
        let state = Arc::new(Mutex::new(Wire::default()));
        let wire = state.clone();
        let worker = thread::spawn(move || {
            let mut clients = Vec::new();
            loop {
                match listener.accept() {
                    Ok((socket, _)) => {
                        let wire = wire.clone();
                        let config = config.clone();
                        clients.push(thread::spawn(move || handle(socket, config, &wire)));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if stopped.recv_timeout(Duration::from_millis(2))
                            != Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                        {
                            break;
                        }
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            for client in clients {
                client.join().unwrap();
            }
        });
        Self {
            state,
            proxy,
            stop: Some(stop),
            worker: Some(worker),
        }
    }

    fn serve(&self, path: &str, bytes: Vec<u8>) {
        self.state
            .lock()
            .unwrap()
            .objects
            .insert(path.to_owned(), bytes);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.state.lock().unwrap().requests)
    }

    fn transport(&self) -> Transport {
        use ureq::tls::{Certificate, RootCerts, TlsConfig};
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::from([Certificate::from_pem(TLS_CA).unwrap()]))
            .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .proxy(Some(ureq::Proxy::new(&self.proxy).unwrap()))
            .build()
            .new_agent();
        Transport::with_agent(agent)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stop.take());
        self.worker.take().unwrap().join().unwrap();
    }
}

fn tls_config(cert: &[u8], key: &[u8]) -> Arc<rustls::ServerConfig> {
    Arc::new(
        rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(cert).unwrap()],
            PrivateKeyDer::from_pem_slice(key).unwrap(),
        )
        .unwrap(),
    )
}

fn request_line(reader: &mut impl BufRead) -> std::io::Result<String> {
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut line = String::new();
    while !first.is_empty() && reader.read_line(&mut line)? != 0 && line != "\r\n" {
        line.clear();
    }
    Ok(first)
}

fn handle(socket: TcpStream, config: Arc<rustls::ServerConfig>, state: &Mutex<Wire>) {
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut proxy = BufReader::new(socket);
    let Ok(connect) = request_line(&mut proxy) else {
        return;
    };
    let Some(host) = connect
        .strip_prefix("CONNECT ")
        .and_then(|line| line.split_once(":443 "))
        .map(|(host, _)| host)
    else {
        return;
    };
    if host != ALPHA {
        return;
    }
    let mut socket = proxy.into_inner();
    if socket
        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
        .is_err()
    {
        return;
    }
    let connection = rustls::ServerConnection::new(config).unwrap();
    let mut tls = BufReader::new(rustls::StreamOwned::new(connection, socket));
    while let Ok(line) = request_line(&mut tls) {
        let Some(path) = line
            .strip_prefix("GET ")
            .and_then(|line| line.split_once(' '))
            .map(|(path, _)| path)
        else {
            break;
        };
        let response = {
            let mut state = state.lock().unwrap();
            state.requests.push(path.to_owned());
            state.objects.get(path).cloned()
        };
        let tls = tls.get_mut();
        let sent = match response {
            Some(bytes) => write!(
                tls,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                bytes.len()
            )
            .and_then(|_| tls.write_all(&bytes)),
            None => tls.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"),
        };
        if sent.and_then(|()| tls.flush()).is_err() {
            break;
        }
    }
}
