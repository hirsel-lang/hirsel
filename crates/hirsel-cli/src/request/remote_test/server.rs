use super::{CUSTODY_REMAINING_MS, Error, snapshot};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub(super) mod build;
mod custody;
mod results;
mod signing;
use custody::{Custody, Role};

struct Server {
    tls: Arc<rustls::ServerConfig>,
    profile: hirsel_tls::OwnedKex,
    principals: HashSet<[u8; 32]>,
    builder: Option<Arc<build::Builder>>,
    custody: Mutex<Custody>,
    changed: Condvar,
}

type Reply = Result<(u16, Vec<u8>), u16>;
type Key = [u8; 32];
type Connection = BufReader<rustls::StreamOwned<rustls::ServerConnection, Deadline>>;

struct Response {
    status: u16,
    body: Vec<u8>,
    expires: Option<Instant>,
}

impl Response {
    fn new((status, body): (u16, Vec<u8>), expires: Option<Instant>) -> Self {
        Self {
            status,
            body,
            expires,
        }
    }

    fn head(&self, now: Instant) -> Result<String, u16> {
        if self.expires.is_some_and(|expires| expires <= now) {
            return Err(503);
        }
        let custody = if self.status == 202 {
            let ms = u64::try_from(self.expires.ok_or(503u16)?.duration_since(now).as_millis())
                .ok()
                .filter(|ms| *ms != 0)
                .ok_or(503u16)?;
            format!("{CUSTODY_REMAINING_MS}: {ms}\r\n")
        } else {
            String::new()
        };
        Ok(format!(
            "HTTP/1.1 {} Result\r\nConnection: close\r\nContent-Length: {}\r\n{custody}\r\n",
            self.status,
            self.body.len()
        ))
    }
}

fn hex(text: &str, digits: usize) -> bool {
    text.len() == digits
        && text
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn principal(token: &str) -> Option<Key> {
    hex(token.strip_prefix("ht1_")?, 64).then(|| Sha256::digest(token.as_bytes()).into())
}

pub(in crate::request) fn serve(
    compiler: hirsel_core_ids::CompilerIdentity,
    installed: &Path,
) -> Result<(), Error> {
    let credentials = PathBuf::from(
        std::env::var_os("CREDENTIALS_DIRECTORY").ok_or("runner service credentials required")?,
    );
    let certificates = CertificateDer::pem_file_iter(credentials.join("tls.pem"))?
        .collect::<Result<Vec<_>, _>>()?;
    let key = PrivateKeyDer::from_pem_file(credentials.join("tls.key"))?;
    let profile = hirsel_tls::OwnedKex::provisioned()?;
    let tls = hirsel_tls::owned_server(profile, certificates, key)?;
    let tokens = fs::read_to_string(credentials.join("tokens"))?;
    let principals = tokens
        .lines()
        .map(|t| {
            principal(t).ok_or("invalid runner token (expected ht1_ and 64 lowercase hex digits)")
        })
        .collect::<Result<HashSet<_>, _>>()?;
    if principals.is_empty() || principals.len() > 1024 {
        return Err("configure between 1 and 1024 runner principals".into());
    }
    let builder = build::Builder::open(compiler, &credentials)?.map(Arc::new);
    let role = match &builder {
        Some(builder) => {
            let builder = builder.clone();
            Role::Build(Arc::new(move |request: &[u8], result: &[u8]| {
                builder.publish(request, result)
            }))
        }
        None => Role::Test(signing::Signer::open(compiler, &credentials)?),
    };
    let server = Arc::new(Server {
        tls: Arc::new(tls),
        profile,
        principals,
        builder,
        custody: Mutex::new(Custody::recover(
            role,
            &hirsel_cli_launcher::launcher::up::load_profile(installed)?,
        )?),
        changed: Condvar::new(),
    });
    let listen = std::env::var("HIRSEL_TEST_LISTEN").unwrap_or_else(|_| "[::]:8443".into());
    let listener = Arc::new(TcpListener::bind(listen)?);
    let notify = UnixDatagram::unbound()?;
    notify.send_to(
        b"READY=1",
        std::env::var_os("NOTIFY_SOCKET").ok_or("system manager notification socket required")?,
    )?;
    for _ in 0..8 {
        let server = server.clone();
        let listener = listener.clone();
        std::thread::Builder::new().spawn(move || {
            for socket in listener.incoming().flatten() {
                let _ = server.connection(socket);
            }
        })?;
    }
    let mut custody = server.custody.lock().unwrap();
    loop {
        if let Err(error) = custody.refresh() {
            eprintln!("runner custody: {error}");
        }
        let delay = custody.refresh_in();
        custody = server.changed.wait_timeout(custody, delay).unwrap().0;
    }
}

struct Deadline(TcpStream, Instant);

impl Deadline {
    fn left(&self) -> io::Result<Duration> {
        self.1
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(io::ErrorKind::TimedOut.into())
    }
}
impl Read for Deadline {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.set_read_timeout(Some(self.left()?))?;
        self.0.read(buf)
    }
}
impl Write for Deadline {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.set_write_timeout(Some(self.left()?))?;
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

enum Request {
    Put(Key, u64),
    Get(Key, String),
    Delete(Key),
    Reply(Response),
}

fn redact_auth(raw: &[u8]) -> Vec<u8> {
    let mut out = raw.to_vec();
    for line in out.split_inclusive_mut(|&b| b == b'\n').skip(1) {
        if let Some(c) = line.iter().position(|&b| b == b':')
            && line[..c]
                .trim_ascii()
                .eq_ignore_ascii_case(b"authorization")
        {
            line[c + 1..]
                .iter_mut()
                .filter(|b| **b >= 33 && **b != 127)
                .for_each(|b| *b = b'x');
        }
    }
    out
}

fn read_request(
    reader: &mut impl BufRead,
    principals: &HashSet<Key>,
    builder: Option<&build::Builder>,
) -> Result<Request, u16> {
    let mut raw = Vec::new();
    let mut input = reader.by_ref().take(16384);
    loop {
        let at = raw.len();
        if input.read_until(b'\n', &mut raw).map_err(|_| 400u16)? == 0 {
            return Err(400);
        }
        if &raw[at..] == b"\r\n" {
            break;
        }
    }
    let max = if builder.is_some() {
        build::REQUEST_BYTES
    } else {
        snapshot::WIRE_BYTES
    } as u64;
    let (auth_span, after_auth) =
        crate::app_dev::proxy::parse_remote_head(builder.is_some(), max, &redact_auth(&raw))?;
    let auth = auth_span
        .map(|(s, e)| {
            let (s, e) = (usize::try_from(s).ok()?, usize::try_from(e).ok()?);
            std::str::from_utf8(raw.get(s..e)?).ok()
        })
        .map(|v| v.ok_or(400u16))
        .transpose()?;
    let principal = auth
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(principal)
        .filter(|p| principals.contains(p))
        .ok_or(401u16)?;
    let (id, resource, claim, action) = after_auth?;
    let mut hash = Sha256::new();
    hash.update(principal);
    hash.update(id.as_bytes());
    let key: Key = hash.finalize().into();
    if let (Some(builder), Some((compiler, target, builder_key))) = (builder, &claim)
        && let Err((status, body)) = builder.admit(&build::Claim {
            compiler: compiler.as_deref(),
            target: target.as_deref(),
            builder: builder_key.as_deref(),
        })
    {
        return Ok(Request::Reply(Response::new((status, body.to_vec()), None)));
    }
    match action? {
        (0, _) => Ok(Request::Reply(Response::new((204, Vec::new()), None))),
        (1, length) => Ok(Request::Put(key, length)),
        (2, _) => Ok(Request::Get(key, resource)),
        (3, _) => Ok(Request::Delete(key)),
        _ => Err(400),
    }
}

impl Server {
    fn connection(&self, socket: TcpStream) -> Result<(), Error> {
        let mut socket = Deadline(socket, Instant::now() + Duration::from_secs(15));
        let mut tls = rustls::ServerConnection::new(self.tls.clone())?;
        tls.complete_io(&mut socket)?;
        let peer = hirsel_tls::PeerEvidence::from_tls(
            &tls,
            self.profile,
            hirsel_tls::PeerAuth::NoClientCertificate,
            None,
        )?;
        peer.trace();
        let mut reader = BufReader::new(rustls::StreamOwned::new(tls, socket));
        let mut response = self
            .request(&mut reader)
            .unwrap_or_else(|status| Response::new((status, Vec::new()), None));
        let mut stream = reader.into_inner();
        let now = Instant::now();
        let head = response.head(now).unwrap_or_else(|status| {
            response = Response::new((status, Vec::new()), None);
            response.head(now).unwrap()
        });
        if let Some(expires) = response.expires {
            stream.sock.1 = stream.sock.1.min(expires);
        }
        stream.write_all(head.as_bytes())?;
        stream.write_all(&response.body)?;
        stream.conn.send_close_notify();
        stream.flush()?;
        // Closing with unread PUT bytes resets TCP and can truncate even a
        // small refusal. Deliver EOF, then drain within this request's deadline.
        stream.sock.0.shutdown(std::net::Shutdown::Write)?;
        if response.status >= 400 {
            io::copy(
                &mut stream.sock.take((snapshot::WIRE_BYTES + 65536) as u64),
                &mut io::sink(),
            )?;
        }
        Ok(())
    }

    fn request(&self, reader: &mut Connection) -> Result<Response, u16> {
        match read_request(reader, &self.principals, self.builder.as_deref())? {
            Request::Reply(response) => Ok(response),
            Request::Put(key, length) => {
                let (mut file, expires) =
                    self.custody.lock().unwrap().reserve(key, Instant::now())?;
                self.changed.notify_one();
                let request_deadline = reader.get_ref().sock.1;
                reader.get_mut().sock.1 = request_deadline.min(expires);
                let complete =
                    io::copy(&mut reader.by_ref().take(length), &mut file).ok() == Some(length);
                reader.get_mut().sock.1 = request_deadline;
                let mut refusal = Vec::new();
                let upload = match (&self.builder, complete) {
                    (_, false) => Err(400),
                    (None, true) => Ok(()),
                    (Some(builder), true) => {
                        let mut request = vec![0; length as usize];
                        match file.as_file().read_exact_at(&mut request, 0) {
                            Err(_) => Err(503),
                            Ok(()) => builder.validate(&request).map_err(|error| {
                                refusal = build::bounded(error.to_string());
                                422
                            }),
                        }
                    }
                };
                let started = self.custody.lock().unwrap().uploaded(key, file, upload);
                self.changed.notify_one();
                match started {
                    Ok(expires) => Ok(Response::new((202, vec![]), Some(expires))),
                    Err(422) => Ok(Response::new((422, refusal), None)),
                    Err(status) => Err(status),
                }
            }
            Request::Get(key, path) => {
                let (reply, expires) = self.custody.lock().unwrap().read(key, &path);
                Ok(Response::new(reply?, expires))
            }
            Request::Delete(key) => {
                self.custody.lock().unwrap().cancel(key)?;
                Ok(Response::new((204, vec![]), None))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ROUTE;
    use super::*;
    use hirsel_core_driver::host::HOST_TARGET;

    #[test]
    fn read_request_preserves_limits_redaction_and_refusal_order_on_both_roles() {
        let tok = format!("ht1_{}", "ab".repeat(32));
        let principals = HashSet::from([principal(&tok).unwrap()]);
        let id = "0123456789abcdef".repeat(2);
        let builder = build::tests::builder("").unwrap();
        let comp = hirsel_core_ids::ContentHash::of_bytes(b"runner compiler").to_string();
        let host = HOST_TARGET.triple();
        let (tr, tct) = (ROUTE, "application/vnd.hirsel.test-workspace.v1");
        let (br, bk, bct) = (build::ROUTE, &builder.key, build::CONTENT_TYPE);
        let auth = format!("Authorization: Bearer {tok}\r\n");
        let bh =
            format!("Hirsel-Compiler: {comp}\r\nHirsel-Target: {host}\r\nHirsel-Builder: {bk}\r\n");
        let run = |raw: &[u8], b| read_request(&mut io::Cursor::new(raw), &principals, b);
        let call =
            |b, line: &str, hdrs: &str| run(format!("{line} HTTP/1.1\r\n{hdrs}\r\n").as_bytes(), b);

        for hdr in ["Authorization", "authorization", "Authorization "] {
            let s = format!("GET {tr}/{id} HTTP/1.1\r\n{hdr}: Bearer {tok}\r\n\r\n");
            let m = redact_auth(s.as_bytes());
            assert_eq!(m.len(), s.len());
            assert!(!m.windows(16).any(|w| w == &tok.as_bytes()[..16]));
        }

        let (tp, tg, td) = (
            format!("PUT {tr}/{id}"),
            format!("GET {tr}/{id}/status"),
            format!("DELETE {tr}/{id}"),
        );
        let (ba, bp, bg, bd) = (
            format!("GET {br}/{id}/admission"),
            format!("PUT {br}/{id}"),
            format!("GET {br}/{id}/result"),
            format!("DELETE {br}/{id}"),
        );
        let t_ok = format!("{auth}Content-Type: {tct}\r\nContent-Length: 4\r\n");
        let b_ok = format!("{auth}{bh}Content-Type: {bct}\r\nContent-Length: 1\r\n");
        let b_412 = format!(
            "{auth}Hirsel-Compiler: {comp}\r\nHirsel-Target: {host}\r\nHirsel-Builder: {}\r\n",
            "0".repeat(64)
        );
        assert!(matches!(call(None, &tp, &t_ok), Ok(Request::Put(_, 4))));
        assert!(matches!(call(None, &tg, &auth), Ok(Request::Get(_, ref p)) if p == "status"));
        assert!(matches!(call(None, &td, &auth), Ok(Request::Delete(_))));
        assert!(matches!(
            call(Some(&builder), &ba, &format!("{auth}{bh}")),
            Ok(Request::Reply(Response { status: 204, .. }))
        ));
        assert!(matches!(
            call(Some(&builder), &bp, &b_ok),
            Ok(Request::Put(_, 1))
        ));
        assert!(
            matches!(call(Some(&builder), &bg, &auth), Ok(Request::Get(_, ref p)) if p == "result")
        );
        assert!(matches!(
            call(Some(&builder), &bd, &auth),
            Ok(Request::Delete(_))
        ));
        assert!(
            matches!(call(Some(&builder), &ba, &b_412), Ok(Request::Reply(Response { status: 412, body, .. })) if body == b"builder")
        );
        assert!(matches!(
            call(
                Some(&builder),
                &ba,
                &format!("{auth}Hirsel-Compiler: {comp}\r\n")
            ),
            Ok(Request::Reply(Response { status: 400, .. }))
        ));

        let x63: String = (0..63).map(|i| format!("X-H-{i}: 1\r\n")).collect();
        let g = format!("GET {tr}/{id}");
        assert!(matches!(
            call(None, &g, &format!("{auth}{x63}")),
            Ok(Request::Get(_, _))
        ));
        assert_eq!(
            call(None, &g, &format!("{auth}{x63}X-H-63: 1\r\n")).err(),
            Some(400)
        );

        let pre = format!("{g} HTTP/1.1\r\n{auth}X-Pad: ");
        let pad = 16384 - pre.len() - 4;
        assert!(matches!(
            run(format!("{pre}{}\r\n\r\n", "a".repeat(pad)).as_bytes(), None),
            Ok(Request::Get(_, _))
        ));
        assert_eq!(
            run(
                format!("{pre}{}\r\n\r\n", "a".repeat(pad + 1)).as_bytes(),
                None
            )
            .err(),
            Some(400)
        );
        assert_eq!(
            run(format!("{g} HTTP/1.0\r\n{auth}\r\n").as_bytes(), None).err(),
            Some(400)
        );
        assert_eq!(
            run(format!("{g} HTTP/1.1\r\n{auth}").as_bytes(), None).err(),
            Some(400)
        );

        let mut bad_utf8 = format!("{g} HTTP/1.1\r\nAuthorization: Bearer \r\n\r\n").into_bytes();
        bad_utf8.insert(bad_utf8.len() - 4, 0xff);
        assert_eq!(run(&bad_utf8, None).err(), Some(400));

        let bad_hex = format!("GET {tr}/nothex");
        let dup_cl =
            format!("{auth}Content-Type: wrong\r\nContent-Length: 4\r\nContent-Length: 4\r\n");
        let b_big = format!(
            "{auth}{bh}Content-Type: {bct}\r\nContent-Length: {}\r\n",
            build::REQUEST_BYTES + 1
        );
        for (b, line, hdrs, want) in [
            (None, g.as_str(), format!("{auth}NoColon\r\n"), 400),
            (None, g.as_str(), format!("{auth}{auth}"), 400),
            (
                None,
                "GET /bad",
                "Transfer-Encoding: chunked\r\n".into(),
                401,
            ),
            (
                None,
                "GET /bad",
                format!("{auth}Transfer-Encoding: chunked\r\n"),
                400,
            ),
            (
                None,
                bad_hex.as_str(),
                format!("{auth}Content-Length: nope\r\n"),
                404,
            ),
            (None, tp.as_str(), dup_cl, 400),
            (
                None,
                tp.as_str(),
                format!("{auth}Content-Type: wrong\r\nContent-Length: 1\r\n"),
                415,
            ),
            (
                None,
                tp.as_str(),
                format!("{auth}Content-Type: {tct}\r\nContent-Length: 3\r\n"),
                413,
            ),
            (
                None,
                tg.as_str(),
                format!("{auth}Content-Length: 1\r\n"),
                404,
            ),
            (
                Some(&builder),
                ba.as_str(),
                format!("{auth}Hirsel-Target: {host}\r\nHirsel-Target: {host}\r\n"),
                400,
            ),
            (
                Some(&builder),
                bp.as_str(),
                format!("{auth}{bh}Content-Type: wrong\r\nContent-Length: 0\r\n"),
                415,
            ),
            (
                Some(&builder),
                bp.as_str(),
                format!("{auth}{bh}Content-Type: {bct}\r\nContent-Length: 0\r\n"),
                400,
            ),
            (Some(&builder), bp.as_str(), b_big, 413),
            (Some(&builder), tg.as_str(), auth.clone(), 404),
        ] {
            assert_eq!(call(b, line, &hdrs).err(), Some(want), "{line} {hdrs:?}");
        }
    }
}
