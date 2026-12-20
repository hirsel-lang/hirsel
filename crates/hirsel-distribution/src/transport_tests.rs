use super::*;
use crate::{Channel, Status, Tag};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

const TARGET: &str = "x86_64-unknown-linux-gnu";
const ARTIFACT: &[u8] = b"synthetic compressed bytes";

const TRUSTED_CA: &[u8] = include_bytes!("../testdata/native_roots/ca.pem");
const TRUSTED_CERT: &[u8] = include_bytes!("../testdata/native_roots/good.pem");
const TRUSTED_KEY: &[u8] = include_bytes!("../testdata/native_roots/leaf.key");
const STRANGER_CERT: &[u8] = include_bytes!("../testdata/native_roots/untrusted.pem");
const STRANGER_KEY: &[u8] = include_bytes!("../testdata/native_roots/untrusted.key");
const EXPIRED_CERT: &[u8] = include_bytes!("../testdata/native_roots/expired.pem");
const WRONG_NAME_CERT: &[u8] = include_bytes!("../testdata/native_roots/wrong_name.pem");

#[derive(Clone, Copy)]
enum Scenario {
    Redirect(usize),
    Downgrade,
    Http404,
    Chunked,
    Truncated,
    Stall,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RequestRecord {
    listener: &'static str,
    path: String,
    authorization: Option<String>,
}

type Reply = dyn Fn(&str, Option<&str>) -> Vec<u8> + Send + Sync;

pub(crate) fn mirror(
    reply: impl Fn(&str, Option<&str>) -> Vec<u8> + Send + Sync + 'static,
) -> ReleaseSource {
    let mut state = ServerState::new(String::new());
    state.reply = Some(Box::new(reply));
    let port = serve_tls("trusted", TRUSTED_CERT, TRUSTED_KEY, Arc::new(state));
    ReleaseSource::pinned_https_with_roots(
        &format!("https://localhost:{port}"),
        trust_only(TRUSTED_CA),
    )
    .unwrap()
}

struct ServerState {
    reply: Option<Box<Reply>>,
    asset_path: String,
    plain_port: Mutex<u16>,
    trusted_port: Mutex<u16>,
    scenario: Mutex<Scenario>,
    requests: Mutex<Vec<RequestRecord>>,
    stall_release: (Mutex<bool>, Condvar),
}

impl ServerState {
    fn new(asset_path: String) -> Self {
        Self {
            reply: None,
            asset_path,
            plain_port: Mutex::new(0),
            trusted_port: Mutex::new(0),
            scenario: Mutex::new(Scenario::Redirect(1)),
            requests: Mutex::new(Vec::new()),
            stall_release: (Mutex::new(false), Condvar::new()),
        }
    }

    fn set_scenario(&self, scenario: Scenario) {
        self.requests.lock().unwrap().clear();
        *self.scenario.lock().unwrap() = scenario;
        *self.stall_release.0.lock().unwrap() = false;
    }

    fn take_requests(&self) -> Vec<RequestRecord> {
        std::mem::take(&mut *self.requests.lock().unwrap())
    }

    fn release_stall(&self) {
        *self.stall_release.0.lock().unwrap() = true;
        self.stall_release.1.notify_all();
    }
}

fn trust_only(ca_pem: &[u8]) -> ureq::tls::TlsConfig {
    let certs: Vec<_> = CertificateDer::pem_slice_iter(ca_pem)
        .map(|cert| ureq::tls::Certificate::from_der(cert.unwrap().as_ref()).to_owned())
        .collect();
    assert!(!certs.is_empty());
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::from(certs))
        .unversioned_rustls_crypto_provider(rustls::crypto::aws_lc_rs::default_provider().into())
        .build()
}

fn server_tls(chain: &[u8], key: &[u8]) -> Arc<rustls::ServerConfig> {
    let certs: Vec<_> = CertificateDer::pem_slice_iter(chain)
        .collect::<std::result::Result<_, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_slice(key).unwrap();
    Arc::new(
        rustls::ServerConfig::builder_with_provider(
            rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap(),
    )
}

fn serve_tls(label: &'static str, chain: &[u8], key: &[u8], state: Arc<ServerState>) -> u16 {
    let config = server_tls(chain, key);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            let config = config.clone();
            let state = state.clone();
            thread::spawn(move || {
                let _ = socket.set_read_timeout(Some(Duration::from_secs(30)));
                let tls = rustls::ServerConnection::new(config).unwrap();
                let stream = rustls::StreamOwned::new(tls, socket);
                handle_connection(label, stream, &state);
            });
        }
    });
    port
}

fn serve_plain(label: &'static str, state: Arc<ServerState>) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            let state = state.clone();
            thread::spawn(move || {
                let _ = socket.set_read_timeout(Some(Duration::from_secs(30)));
                handle_connection(label, socket, &state);
            });
        }
    });
    port
}

fn handle_connection<S: Read + Write>(label: &'static str, stream: S, state: &ServerState) {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() || request_line.is_empty() {
        return;
    }
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("")
        .to_owned();
    let mut authorization = None;
    let mut range = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) if line == "\r\n" => break,
            Ok(_) => {
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("authorization") {
                        authorization = Some(value.trim().to_owned());
                    }
                    if name.eq_ignore_ascii_case("range") {
                        range = Some(value.trim().to_owned());
                    }
                }
            }
        }
    }
    let scenario = {
        let mut requests = state.requests.lock().unwrap();
        requests.push(RequestRecord {
            listener: label,
            path: path.clone(),
            authorization,
        });
        *state.scenario.lock().unwrap()
    };
    let mut stream = reader.into_inner();

    if let Some(reply) = &state.reply {
        let _ = stream.write_all(&reply(&path, range.as_deref()));
        let _ = stream.flush();
        return;
    }
    if label != "trusted" {
        send_bytes(&mut stream, "200 OK", "application/octet-stream", ARTIFACT);
        return;
    }

    let trusted_port = *state.trusted_port.lock().unwrap();
    let plain_port = *state.plain_port.lock().unwrap();

    if path == state.asset_path {
        match scenario {
            Scenario::Redirect(n) => send_redirect(
                &mut stream,
                &format!("https://localhost:{trusted_port}/hop/{n}"),
            ),
            Scenario::Downgrade => {
                send_redirect(&mut stream, &format!("http://localhost:{plain_port}/hop/1"));
            }
            Scenario::Http404 => {
                send_bytes(
                    &mut stream,
                    "404 Not Found",
                    "text/html",
                    b"<!DOCTYPE html><html><body>Not Found</body></html>\n",
                );
            }
            Scenario::Chunked => {
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
                    ARTIFACT.len()
                );
                let _ = stream.write_all(ARTIFACT);
                let _ = stream.write_all(b"\r\n0\r\n\r\n");
                let _ = stream.flush();
            }
            Scenario::Truncated => {
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    ARTIFACT.len()
                );
                let _ = stream.write_all(&ARTIFACT[..ARTIFACT.len() / 2]);
                let _ = stream.flush();
            }
            Scenario::Stall => {
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    ARTIFACT.len()
                );
                let _ = stream.write_all(&ARTIFACT[..8]);
                let _ = stream.flush();
                let (lock, cvar) = &state.stall_release;
                let mut released = lock.lock().unwrap();
                while !*released {
                    let (guard, timeout) =
                        cvar.wait_timeout(released, Duration::from_secs(5)).unwrap();
                    released = guard;
                    if timeout.timed_out() {
                        break;
                    }
                }
            }
        }
        return;
    }

    if let Some(rest) = path.strip_prefix("/hop/")
        && let Ok(hops) = rest.parse::<usize>()
        && hops > 0
    {
        let left = hops - 1;
        if left > 0 {
            send_redirect(
                &mut stream,
                &format!("https://localhost:{trusted_port}/hop/{left}"),
            );
        } else {
            send_bytes(&mut stream, "200 OK", "application/octet-stream", ARTIFACT);
        }
        return;
    }

    send_bytes(
        &mut stream,
        "404 Not Found",
        "text/plain",
        b"unexpected request\n",
    );
}

fn send_redirect<S: Write>(stream: &mut S, location: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let _ = stream.flush();
}

fn send_bytes<S: Write>(stream: &mut S, status: &str, kind: &str, body: &[u8]) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

struct InterruptAfterFirstChunk {
    inner: Box<dyn Read>,
    saw_chunk: bool,
}

impl Read for InterruptAfterFirstChunk {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.saw_chunk {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "cancelled mid-download",
            ));
        }
        let n = self.inner.read(buf)?;
        assert!(n > 0, "expected initial bytes before stall");
        self.saw_chunk = true;
        Ok(n)
    }
}

#[test]
fn asset_mirror_refuses_https_redirect() {
    let tag: Tag = "1.1.0-rc.10".parse().unwrap();
    let path = "/mirror/v1.1.0-rc.10/hirsel-launcher-x86_64-unknown-linux-gnu";
    let state = Arc::new(ServerState::new(path.into()));
    let port = serve_tls("trusted", TRUSTED_CERT, TRUSTED_KEY, state.clone());
    *state.trusted_port.lock().unwrap() = port;
    let source = ReleaseSource::pinned_https_with_roots(
        &format!("https://localhost:{port}/mirror"),
        trust_only(TRUSTED_CA),
    )
    .unwrap();
    let result = source.asset(&tag, "hirsel-launcher-x86_64-unknown-linux-gnu");
    let seen = state.take_requests();
    assert_eq!(
        seen,
        [RequestRecord {
            listener: "trusted",
            path: path.into(),
            authorization: None,
        }]
    );
    let Err(failure) = result else {
        panic!("HTTPS mirror followed a redirect");
    };
    assert_eq!(failure.code, Code::Unavailable);
    assert!(failure.detail.contains("mirror refused HTTP redirect 302"));
}

#[test]
fn release_transport() {
    let rc2: Tag = "1.1.0-rc.2".parse().unwrap();
    let rc10: Tag = "1.1.0-rc.10".parse().unwrap();
    let build2: Tag = "1.1.0-rc.10+2".parse().unwrap();
    let build10: Tag = "1.1.0-rc.10+10".parse().unwrap();
    assert!(build2.cmp_precedence(&build10).is_eq());
    let release = Release {
        tag: rc10,
        host: TARGET.into(),
        archive: Digest::of(ARTIFACT),
        size: ARTIFACT.len() as u64,
        commit: String::new(),
        targets: vec![TARGET.into()],
        root: PathBuf::new(),
        record: Digest::of(b"record"),
        envelope: Vec::new(),
        launcher_asset: None,
    };
    let status = |current| {
        release
            .status(&Channel::Default, current, Digest::of(b"old"), false)
            .unwrap()
    };
    assert_eq!(status(&rc2), Status::Available);
    assert_eq!(status(&build2), Status::Ahead);
    let asset = release.asset();
    let asset_path = format!("/{}/{}", release.tag.canonical(), asset);
    let state = Arc::new(ServerState::new(asset_path.clone()));
    let plain_port = serve_plain("plain", state.clone());
    let trusted_port = serve_tls("trusted", TRUSTED_CERT, TRUSTED_KEY, state.clone());
    let stranger_port = serve_tls("stranger", STRANGER_CERT, STRANGER_KEY, state.clone());
    let expired_port = serve_tls("expired", EXPIRED_CERT, TRUSTED_KEY, state.clone());
    let wrong_name_port = serve_tls("wrong-name", WRONG_NAME_CERT, TRUSTED_KEY, state.clone());
    *state.plain_port.lock().unwrap() = plain_port;
    *state.trusted_port.lock().unwrap() = trusted_port;

    let trusted = ReleaseSource::published();
    use ureq::{SendBody, http::Request, middleware::MiddlewareNext};
    trusted.set_test_agent(
        Agent::config_builder()
            .proxy(None)
            .tls_config(trust_only(TRUSTED_CA))
            .middleware(
                move |mut request: Request<SendBody>, next: MiddlewareNext<'_>| {
                    if request.uri().host() == Some("github.com") {
                        let path = request
                            .uri()
                            .path()
                            .strip_prefix("/hirsel-lang/hirsel/releases/download")
                            .unwrap();
                        *request.uri_mut() = format!("https://localhost:{trusted_port}{path}")
                            .parse()
                            .unwrap();
                    }
                    next.handle(request)
                },
            )
            .build()
            .new_agent(),
    );

    let download = |source: &ReleaseSource, release: &Release| {
        let mut file = tempfile::tempfile().unwrap();
        let result = source.download_to(release, &mut file, &mut false);
        file.rewind().unwrap();
        let mut bytes = vec![];
        file.read_to_end(&mut bytes).unwrap();
        (result, bytes)
    };
    let seen = |expected: &[&str]| {
        let requests = state.take_requests();
        assert_eq!(
            requests.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            expected
        );
        assert!(
            requests
                .iter()
                .all(|r| r.listener == "trusted" && r.authorization.is_none())
        );
    };
    for (scenario, hops) in [
        (Scenario::Chunked, &[][..]),
        (Scenario::Redirect(1), &["/hop/1"]),
        (
            Scenario::Redirect(5),
            &["/hop/5", "/hop/4", "/hop/3", "/hop/2", "/hop/1"],
        ),
    ] {
        state.set_scenario(scenario);
        let (result, bytes) = download(&trusted, &release);
        result.unwrap();
        assert_eq!(bytes, ARTIFACT);
        seen(&[&[asset_path.as_str()][..], hops].concat());
    }
    state.set_scenario(Scenario::Chunked);
    let small = Release { size: 4, ..release };
    let (result, bytes) = download(&trusted, &small);
    assert_eq!(result.unwrap_err().code, Code::IntegrityFailure);
    assert!(bytes.len() <= 4);
    let release = Release {
        size: ARTIFACT.len() as u64,
        ..small
    };
    state.set_scenario(Scenario::Redirect(1));
    let (body, length) = trusted
        .request(
            &format!("https://localhost:{trusted_port}{asset_path}"),
            &asset,
            Some("secret-token"),
        )
        .unwrap();
    let got = metadata(body, length, 1024, &asset).unwrap();
    assert_eq!(got, ARTIFACT);
    let requests = state.take_requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].authorization.as_deref(),
        Some("Bearer secret-token")
    );
    assert_eq!(requests[1].authorization, None);

    for (label, port) in [
        ("stranger", stranger_port),
        ("expired", expired_port),
        ("wrong-name", wrong_name_port),
    ] {
        state.set_scenario(Scenario::Redirect(1));
        let source = ReleaseSource::pinned_https_with_roots(
            &format!("https://localhost:{port}"),
            trust_only(TRUSTED_CA),
        )
        .unwrap();
        let (result, bytes) = download(&source, &release);
        let failure = result.unwrap_err();
        assert_eq!(failure.code, Code::Unavailable, "{label}: {failure}");
        assert!(
            failure
                .detail
                .contains("TLS verification or handshake failed"),
            "{label}: {failure}"
        );
        assert!(bytes.is_empty(), "{label}: wrote partial bytes");
        seen(&[]);
    }

    let redirects = [
        asset_path.as_str(),
        "/hop/6",
        "/hop/5",
        "/hop/4",
        "/hop/3",
        "/hop/2",
    ];
    for (scenario, code, reason, paths) in [
        (
            Scenario::Redirect(6),
            Code::Unavailable,
            "exceeded five redirects",
            &redirects[..],
        ),
        (
            Scenario::Downgrade,
            Code::Unavailable,
            "refused a redirect outside HTTPS",
            &redirects[..1],
        ),
        (
            Scenario::Http404,
            Code::ReleaseMissing,
            "returned HTTP 404",
            &redirects[..1],
        ),
        (
            Scenario::Truncated,
            Code::IntegrityFailure,
            "truncated",
            &redirects[..1],
        ),
    ] {
        state.set_scenario(scenario);
        let (result, bytes) = download(&trusted, &release);
        let failure = result.unwrap_err();
        assert_eq!(failure.code, code);
        assert!(
            failure.detail.contains(reason) && !failure.detail.contains("checksum mismatch"),
            "{failure}"
        );
        if matches!(scenario, Scenario::Truncated) {
            assert!(bytes.len() < ARTIFACT.len());
        } else {
            assert!(bytes.is_empty());
        }
        seen(paths);
    }

    state.set_scenario(Scenario::Stall);
    let (body, length) = trusted.asset(&release.tag, &asset).unwrap();
    let mut reader = InterruptAfterFirstChunk {
        inner: body,
        saw_chunk: false,
    };
    let mut scratch = Vec::new();
    let failure = stream(
        &mut reader,
        length,
        ArchiveLimits::default().compressed,
        &asset,
        &mut scratch,
    )
    .unwrap_err();
    state.release_stall();
    assert_eq!(failure.code, Code::Interrupted);
    assert!(
        failure.detail.contains("transfer interrupted"),
        "unexpected detail: {}",
        failure.detail
    );
    assert!(reader.saw_chunk);
    assert!(scratch.len() <= 8 && ARTIFACT.starts_with(&scratch));
}
