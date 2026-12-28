//! A loopback S3 endpoint that checks every request it answers.

use aws_lc_rs::{digest, hmac};
use base64::prelude::{BASE64_STANDARD, Engine};
use bytes::Bytes;
use s3_client_peer::{ACCESS_KEY, BUCKET, PART, REGION, SECRET_KEY, SPAN, pattern, window};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Result, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const HEAD_MAX: usize = 16 << 10;

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

#[derive(Default)]
struct Counts {
    epoch: AtomicU64,
    requests: AtomicU64,
    opened: AtomicU64,
    used: AtomicU64,
    head_in: AtomicU64,
    body_in: AtomicU64,
    body_out: AtomicU64,
    served_ns: AtomicU64,
}

struct Server {
    counts: Counts,
    since: Mutex<(Instant, u64)>,
    objects: HashMap<usize, Bytes>,
    files: HashMap<usize, File>,
    sums: HashMap<(usize, usize), [String; 2]>,
    keys: Mutex<HashMap<String, hmac::Key>>,
    uploads: Mutex<HashMap<String, Vec<Option<String>>>>,
    next: AtomicU64,
    listing: String,
    show: bool,
    shown: Mutex<Vec<String>>,
}

struct Request<'a> {
    method: &'a str,
    path: &'a str,
    query: &'a str,
    fields: Vec<(String, &'a str)>,
}

impl Request<'_> {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| *v)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn mac(key: &hmac::Key, data: &str) -> hmac::Tag {
    hmac::sign(key, data.as_bytes())
}

fn derive(date: &str) -> hmac::Key {
    let mut key = hmac::Key::new(hmac::HMAC_SHA256, format!("AWS4{SECRET_KEY}").as_bytes());
    for step in [date, REGION, "s3", "aws4_request"] {
        key = hmac::Key::new(hmac::HMAC_SHA256, mac(&key, step).as_ref());
    }
    key
}

fn unescape(s: &str) -> Vec<u8> {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

fn escape(raw: &[u8]) -> String {
    let mut out = String::new();
    for &b in raw {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Recomputes the SigV4 signature from what arrived on the wire.
fn signed(r: &Request, keys: &Mutex<HashMap<String, hmac::Key>>) -> Option<()> {
    let auth = r.field("authorization")?.strip_prefix("AWS4-HMAC-SHA256 ")?;
    let parts: HashMap<&str, &str> =
        auth.split(',').filter_map(|p| p.trim().split_once('=')).collect();
    let stamp = r.field("x-amz-date")?;
    let date = stamp.get(..8)?;
    let scope = format!("{date}/{REGION}/s3/aws4_request");
    if *parts.get("Credential")? != format!("{ACCESS_KEY}/{scope}") {
        return None;
    }
    let mut query: Vec<String> = r
        .query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            format!("{}={}", escape(&unescape(k)), escape(&unescape(v)))
        })
        .collect();
    query.sort();
    let names = *parts.get("SignedHeaders")?;
    let listed: Vec<&str> = names.split(';').collect();
    let must = r.fields.iter().filter(|(k, _)| k == "host" || k.starts_with("x-amz-"));
    if must.into_iter().any(|(k, _)| !listed.contains(&k.as_str())) {
        return None;
    }
    let mut canonical = format!("{}\n{}\n{}\n", r.method, r.path, query.join("&"));
    for name in &listed {
        canonical.push_str(&format!("{name}:{}\n", r.field(name)?.trim()));
    }
    canonical.push_str(&format!("\n{names}\n{}", r.field("x-amz-content-sha256")?));
    let sum = hex(digest::digest(&digest::SHA256, canonical.as_bytes()).as_ref());
    let text = format!("AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{sum}");
    let mut keys = keys.lock().unwrap();
    let key = keys.entry(date.to_owned()).or_insert_with(|| derive(date));
    (hex(mac(key, &text).as_ref()) == *parts.get("Signature")?).then_some(())
}

fn sums(body: &[u8]) -> [String; 2] {
    use crc_fast::{CrcAlgorithm::Crc32Iscsi, CrcAlgorithm::Crc64Nvme, checksum};
    let short = checksum(Crc32Iscsi, body) as u32;
    let long = checksum(Crc64Nvme, body);
    [BASE64_STANDARD.encode(short.to_be_bytes()), BASE64_STANDARD.encode(long.to_be_bytes())]
}

fn etag(size: usize, i: usize) -> String {
    format!("\"{:032x}\"", (size as u128) << 64 | i as u128)
}

fn listing() -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListBucketResult \
         xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{BUCKET}</Name>\
         <Prefix>list/</Prefix><KeyCount>1000</KeyCount><MaxKeys>1000</MaxKeys>\
         <IsTruncated>false</IsTruncated>"
    );
    for i in 0..1000usize {
        out.push_str(&format!(
            "<Contents><Key>list/2026/12/{:02}/segment-{i:08}.data</Key>\
             <LastModified>2026-12-01T08:{:02}:{:02}.000Z</LastModified>\
             <ETag>&quot;{:032x}&quot;</ETag><ChecksumAlgorithm>CRC64NVME</ChecksumAlgorithm>\
             <ChecksumType>FULL_OBJECT</ChecksumType><Size>{}</Size>\
             <StorageClass>STANDARD</StorageClass></Contents>",
            i / 40 + 1,
            i / 60,
            i % 60,
            (i as u128 + 1) * 0x9e3779b97f4a7c15f39cc0605cedc835 % (1 << 127),
            i * 7919 + 1
        ));
    }
    out + "</ListBucketResult>"
}

/// The current time as an HTTP date.
fn now() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let days = t / 86400;
    let z = days + 719468;
    let era = z / 146097;
    let doe = z % 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 2 } else { mp - 10 } as usize;
    let year = yoe + era * 400 + i64::from(month < 2);
    let names = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let months = "JanFebMarAprMayJunJulAugSepOctNovDec";
    format!(
        "{}, {:02} {} {year} {:02}:{:02}:{:02} GMT",
        names[(days % 7) as usize],
        doy - (153 * mp + 2) / 5 + 1,
        &months[month * 3..month * 3 + 3],
        t / 3600 % 24,
        t / 60 % 60,
        t % 60
    )
}

/// Puts an object in a memory file, so that a plain reply is sent without a copy here.
fn memory_file(bytes: &[u8]) -> File {
    let mut file = unsafe {
        let fd = libc::memfd_create(c"object".as_ptr(), 0);
        assert!(fd >= 0);
        File::from_raw_fd(fd)
    };
    file.write_all(bytes).unwrap();
    file
}

fn send_object(to: &TcpStream, head: &[u8], file: &File, range: std::ops::Range<usize>) -> Result<()> {
    let to = to.as_raw_fd();
    let sent = unsafe { libc::send(to, head.as_ptr().cast(), head.len(), libc::MSG_MORE) };
    assert_eq!(sent, head.len() as isize);
    let mut at = range.start as i64;
    while (at as usize) < range.end {
        let left = range.end - at as usize;
        if unsafe { libc::sendfile(to, file.as_raw_fd(), &mut at, left) } <= 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

fn cpu_ns() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

struct Connection<'a> {
    server: &'a Server,
    io: Box<dyn Stream>,
    plain: Option<TcpStream>,
    buffer: Vec<u8>,
    have: usize,
    epoch: u64,
}

enum Reply {
    Head(u16, String, Bytes),
    Object(u16, String, usize, std::ops::Range<usize>),
    Refuse(&'static str),
}

impl Connection<'_> {
    fn fill(&mut self) -> Result<usize> {
        let n = self.io.read(&mut self.buffer[self.have..])?;
        self.have += n;
        Ok(n)
    }

    /// Reads `size` body bytes after the head and compares each with `want`.
    fn body(&mut self, head: usize, want: Option<&[u8]>, size: usize) -> Result<Option<Vec<u8>>> {
        let mut kept = Vec::new();
        let (mut at, mut from, mut good) = (0, head, true);
        loop {
            let got = &self.buffer[from..self.have.min(from + size - at)];
            match want {
                Some(w) => good &= w.len() == size && got == &w[at..at + got.len()],
                None => kept.extend_from_slice(got),
            }
            at += got.len();
            if at == size {
                break;
            }
            (self.have, from) = (0, 0);
            if self.fill()? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
        }
        Ok(good.then_some(kept))
    }

    fn serve(&mut self) -> Result<()> {
        loop {
            let head = loop {
                let seen = &self.buffer[..self.have];
                if let Some(at) = seen.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                if self.have >= HEAD_MAX || self.fill()? == 0 {
                    return Ok(());
                }
            };
            let start = Instant::now();
            let text = String::from_utf8(self.buffer[..head].to_vec()).unwrap();
            let mut lines = text.trim_end().split("\r\n");
            let mut first = lines.next().unwrap().split(' ');
            let method = first.next().unwrap();
            let target = first.next().unwrap();
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            let fields = lines
                .map(|l| l.split_once(':').unwrap())
                .map(|(k, v)| (k.to_ascii_lowercase(), v.trim()))
                .collect();
            let request = Request { method, path, query, fields };
            if self.server.show {
                let area = path.split('/').nth(2).unwrap_or("");
                let names: Vec<&str> =
                    query.split('&').map(|p| p.split('=').next().unwrap()).collect();
                let kind = format!("{method} {area} {}", names.join("&"));
                let mut shown = self.server.shown.lock().unwrap();
                if !shown.contains(&kind) {
                    eprintln!("{text}");
                    shown.push(kind);
                }
            }
            if request.field("expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")) {
                self.io.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            }
            let size = request.field("content-length").map_or(0, |v| v.parse().unwrap());
            let reply = self.answer(&request, head, size)?;
            let used = if path.ends_with("/stats") { 0 } else { 1 };
            let counts = &self.server.counts;
            counts.requests.fetch_add(used, Relaxed);
            let epoch = counts.epoch.load(Relaxed);
            if used == 1 && self.epoch != epoch {
                counts.used.fetch_add(1, Relaxed);
                self.epoch = epoch;
            }
            counts.head_in.fetch_add(used * head as u64, Relaxed);
            counts.body_in.fetch_add(used * size as u64, Relaxed);
            let close = path.split('/').nth(2) == Some("new");
            let mut file = None;
            let (status, extra, body) = match reply {
                Reply::Head(status, extra, body) => (status, extra, body),
                Reply::Object(status, extra, size, range) => {
                    let body = self.server.objects[&size].slice(range.clone());
                    file = Some((&self.server.files[&size], range));
                    (status, extra, body)
                }
                Reply::Refuse(why) => {
                    eprintln!("refused {why}: {text}");
                    let body = format!("<Error><Code>{why}</Code><Message>{why}</Message></Error>");
                    (400, "Content-Type: application/xml\r\n".into(), Bytes::from(body))
                }
            };
            counts.body_out.fetch_add(used * body.len() as u64, Relaxed);
            let reason = match status {
                200 => "OK",
                204 => "No Content",
                206 => "Partial Content",
                _ => "Bad Request",
            };
            let mut out = format!(
                "HTTP/1.1 {status} {reason}\r\n\
                 x-amz-id-2: Uuag1LuByRx9e6j5Onimru9pO4ZVKnJ2Qz7/C1NPcfTWAtRPfTaOFg==\r\n\
                 x-amz-request-id: 656C76696E672SAM\r\n\
                 Date: {}\r\n{extra}{}\
                 Content-Length: {}\r\nServer: AmazonS3\r\n\r\n",
                now(),
                if close { "Connection: close\r\n" } else { "" },
                body.len()
            )
            .into_bytes();
            match (&self.plain, file) {
                (Some(to), Some((file, range))) if body.len() >= SPAN => {
                    send_object(to, &out, file, range)?;
                }
                _ => {
                    out.extend_from_slice(&body);
                    self.io.write_all(&out)?;
                    self.io.flush()?;
                }
            }
            counts.served_ns.fetch_add(used * start.elapsed().as_nanos() as u64, Relaxed);
            if close {
                return Ok(());
            }
        }
    }

    fn answer(&mut self, r: &Request, head: usize, size: usize) -> Result<Reply> {
        let server = self.server;
        let good = signed(r, &server.keys).is_some();
        let path = String::from_utf8(unescape(r.path)).unwrap();
        let parts: Vec<&str> = path.split('/').skip(1).collect();
        let query: HashMap<&str, &str> =
            r.query.split('&').map(|p| p.split_once('=').unwrap_or((p, ""))).collect();
        let number = |at: usize| parts.get(at).and_then(|p| p.parse::<usize>().ok());
        let object = number(2).zip(number(3));
        let mut want = None;
        if r.method == "PUT" {
            let of = match query.get("partNumber") {
                Some(n) => (PART, n.parse::<usize>().unwrap() - 1),
                None => object.unwrap(),
            };
            let Some(all) = server.objects.get(&of.0) else {
                return Ok(Reply::Refuse("NoSuchSize"));
            };
            want = Some((of, &all[window(of.0, of.1)]));
        }
        let body = self.body(head, want.map(|w| w.1), size)?;
        self.have = 0;
        if !good {
            return Ok(Reply::Refuse("SignatureDoesNotMatch"));
        }
        let Some(body) = body else {
            return Ok(Reply::Refuse("BadBody"));
        };
        if parts[0] != BUCKET {
            return Ok(Reply::Refuse("NoSuchBucket"));
        }
        let xml = "Content-Type: application/xml\r\n";
        if let Some(((size, i), _)) = want {
            let [short, long] = &server.sums[&(size, i % 64)];
            let sent = [
                (r.field("x-amz-checksum-crc32c"), "crc32c", short),
                (r.field("x-amz-checksum-crc64nvme"), "crc64nvme", long),
            ];
            let mut given = sent.iter().filter_map(|(got, name, want)| Some(((*got)?, name, want)));
            let (Some((got, name, right)), None) = (given.next(), given.next()) else {
                return Ok(Reply::Refuse("OneChecksumExpected"));
            };
            if got != right.as_str() {
                return Ok(Reply::Refuse("BadDigest"));
            }
            let tag = etag(size, i);
            if let Some(id) = query.get("uploadId") {
                let mut uploads = server.uploads.lock().unwrap();
                let Some(parts) = uploads.get_mut(*id) else {
                    return Ok(Reply::Refuse("NoSuchUpload"));
                };
                parts[i] = Some(tag.clone());
            }
            let fields = format!("ETag: {tag}\r\nx-amz-checksum-{name}: {got}\r\n");
            return Ok(Reply::Head(200, fields, Bytes::new()));
        }
        if r.method == "POST" && query.contains_key("uploads") {
            let id = format!("{:0100x}", server.next.fetch_add(1, Relaxed));
            if parts[1] == "up" {
                server.uploads.lock().unwrap().insert(id.clone(), vec![None; 8]);
            }
            let reply = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<InitiateMultipartUploadResult \
                 xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Bucket>{BUCKET}</Bucket>\
                 <Key>{}</Key><UploadId>{id}</UploadId></InitiateMultipartUploadResult>",
                parts[1..].join("/")
            );
            return Ok(Reply::Head(200, xml.into(), reply.into()));
        }
        if r.method == "POST" {
            let done = query.get("uploadId").and_then(|id| server.uploads.lock().unwrap().remove(*id));
            let Some(done) = done else {
                return Ok(Reply::Refuse("NoSuchUpload"));
            };
            let text = String::from_utf8(body).unwrap().replace("&quot;", "\"");
            let cut = |name: &str| -> Vec<String> {
                text.split(&format!("<{name}>"))
                    .skip(1)
                    .map(|p| p.split('<').next().unwrap().to_owned())
                    .collect()
            };
            let numbers: Vec<String> = (1..=8).map(|n| n.to_string()).collect();
            let tags: Vec<Option<String>> = cut("ETag").into_iter().map(Some).collect();
            if done != tags || cut("PartNumber") != numbers {
                return Ok(Reply::Refuse("InvalidPart"));
            }
            let key = parts[1..].join("/");
            let reply = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CompleteMultipartUploadResult \
                 xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Location>http://{BUCKET}/{key}\
                 </Location><Bucket>{BUCKET}</Bucket><Key>{key}</Key>\
                 <ETag>&quot;{:032x}-8&quot;</ETag></CompleteMultipartUploadResult>",
                1
            );
            return Ok(Reply::Head(200, xml.into(), reply.into()));
        }
        if r.method != "GET" {
            return Ok(Reply::Refuse("MethodNotAllowed"));
        }
        if parts.get(1) == Some(&"stats") {
            let fields = format!("{}ETag: {}\r\n", dated(), etag(0, 0));
            return Ok(Reply::Head(200, fields, server.stats().into()));
        }
        if query.get("list-type") == Some(&"2") {
            if query.get("prefix").map(|p| unescape(p)) != Some(b"list/".to_vec()) {
                return Ok(Reply::Refuse("UnexpectedPrefix"));
            }
            return Ok(Reply::Head(200, xml.into(), server.listing.clone().into()));
        }
        let Some((size, i)) = object else {
            return Ok(Reply::Refuse("NoSuchKey"));
        };
        if !server.objects.contains_key(&size) {
            return Ok(Reply::Refuse("NoSuchSize"));
        }
        let all = window(size, i);
        let mut fields = format!(
            "{}ETag: {}\r\nAccept-Ranges: bytes\r\nContent-Type: binary/octet-stream\r\n",
            dated(),
            etag(size, i)
        );
        let Some(range) = r.field("range") else {
            return Ok(Reply::Object(200, fields, size, all));
        };
        let (lo, hi) = range.strip_prefix("bytes=").and_then(|v| v.split_once('-')).unwrap();
        let (lo, hi): (usize, usize) = (lo.parse().unwrap(), hi.parse().unwrap());
        fields.push_str(&format!("Content-Range: bytes {lo}-{hi}/{size}\r\n"));
        Ok(Reply::Object(206, fields, size, all.start + lo..all.start + hi + 1))
    }
}

fn dated() -> &'static str {
    "Last-Modified: Tue, 01 Dec 2026 07:00:00 GMT\r\n"
}

impl Server {
    /// The counts since the last call, which starts them again.
    fn stats(&self) -> String {
        let c = &self.counts;
        let mut since = self.since.lock().unwrap();
        let (wall, cpu) = (since.0.elapsed().as_nanos(), cpu_ns() - since.1);
        *since = (Instant::now(), cpu_ns());
        c.epoch.fetch_add(1, Relaxed);
        format!(
            "{{\"requests\":{},\"opened\":{},\"used\":{},\"head_in\":{},\"body_in\":{},\
             \"body_out\":{},\"served_ns\":{},\"cpu_ns\":{cpu},\"wall_ns\":{wall}}}",
            c.requests.swap(0, Relaxed),
            c.opened.swap(0, Relaxed),
            c.used.swap(0, Relaxed),
            c.head_in.swap(0, Relaxed),
            c.body_in.swap(0, Relaxed),
            c.body_out.swap(0, Relaxed),
            c.served_ns.swap(0, Relaxed),
        )
    }
}

fn numbers(list: &str) -> Vec<usize> {
    list.trim()
        .split(',')
        .flat_map(|r| {
            let (a, b) = r.split_once('-').unwrap_or((r, r));
            a.parse::<usize>().unwrap()..=b.parse().unwrap()
        })
        .collect()
}

/// Leaves the first allowed core, where the client runs, to the client.
fn step_aside() {
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        let size = size_of::<libc::cpu_set_t>();
        assert_eq!(libc::sched_getaffinity(0, size, &mut set), 0);
        let mut cpus: Vec<usize> = (0..1024).filter(|&c| libc::CPU_ISSET(c, &set)).collect();
        let first = cpus[0];
        let core = format!("/sys/devices/system/cpu/cpu{first}/topology/thread_siblings_list");
        let taken = numbers(&std::fs::read_to_string(core).unwrap());
        if let Ok(fast) = std::fs::read_to_string("/sys/devices/cpu_core/cpus") {
            let fast = numbers(&fast);
            cpus.retain(|c| fast.contains(c));
        }
        cpus.retain(|c| !taken.contains(c));
        assert!(!cpus.is_empty(), "the server needs a core of its own");
        libc::CPU_ZERO(&mut set);
        for c in cpus {
            libc::CPU_SET(c, &mut set);
        }
        assert_eq!(libc::sched_setaffinity(0, size, &set), 0);
    }
}

fn tls(dir: &str) -> Arc<rustls::ServerConfig> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
    let chain = CertificateDer::pem_file_iter(format!("{dir}/leaf.pem"));
    let chain = chain.unwrap().collect::<std::result::Result<Vec<_>, _>>().unwrap();
    let key = PrivateKeyDer::from_pem_file(format!("{dir}/leaf.key")).unwrap();
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.cipher_suites = vec![rustls::crypto::aws_lc_rs::cipher_suite::TLS13_AES_128_GCM_SHA256];
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519];
    let mut config = rustls::ServerConfig::builder_with_provider(provider.into())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .unwrap();
    config.send_tls13_tickets = 0;
    Arc::new(config)
}

fn hello(server: &Server, stream: &TcpStream) {
    let mut seen = [0u8; 4096];
    let n = stream.peek(&mut seen).unwrap();
    let mut acceptor = rustls::server::Acceptor::default();
    acceptor.read_tls(&mut &seen[..n]).unwrap();
    if let Ok(Some(accepted)) = acceptor.accept() {
        let hello = accepted.client_hello();
        let kind = format!("TLS {n}");
        let mut shown = server.shown.lock().unwrap();
        if shown.contains(&kind) {
            return;
        }
        shown.push(kind);
        eprintln!(
            "TLS hello {n} bytes, groups {:?}, suites {:?}, signatures {:?}, alpn {:?}",
            hello.named_groups(),
            hello.cipher_suites(),
            hello.signature_schemes(),
            hello.alpn().map(|a| a.map(|p| String::from_utf8_lossy(p).into_owned()).collect::<Vec<_>>())
        );
    }
}

/// Checks the signature a client printed for `GET /bench/get/4096/0`.
fn verify(file: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    let (_, signed_fields) = text.trim_end().rsplit_once("\"server\":{").unwrap();
    let words: Vec<&str> = signed_fields.split('"').collect();
    let mut fields: Vec<(String, &str)> =
        words.chunks_exact(4).map(|w| (w[1].to_owned(), w[3])).collect();
    fields.retain(|(k, _)| k != "host");
    fields.push(("host".into(), "127.0.0.1:9000"));
    let path = format!("/{BUCKET}/get/4096/0");
    let request = Request { method: "GET", path: &path, query: "", fields };
    if signed(&request, &Mutex::default()).is_none() {
        eprintln!("the signature is wrong: {signed_fields}");
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "verify" {
        return verify(&args[1]);
    }
    step_aside();
    let config = tls(&args[0]);
    let objects: HashMap<usize, Bytes> =
        [4 << 10, SPAN, 4 << 20, PART].map(|size| (size, pattern(size))).into();
    let used = objects.iter().flat_map(|(size, all)| {
        (0..8).map(|i| ((*size, i), sums(&all[window(*size, i)])))
    });
    let server: &'static Server = Box::leak(Box::new(Server {
        counts: Counts { epoch: AtomicU64::new(1), ..Default::default() },
        since: Mutex::new((Instant::now(), 0)),
        sums: used.collect(),
        files: objects.iter().map(|(size, all)| (*size, memory_file(all))).collect(),
        objects,
        keys: Mutex::default(),
        uploads: Mutex::default(),
        next: AtomicU64::new(1),
        listing: listing(),
        show: args.get(1).is_some_and(|a| a == "show"),
        shown: Mutex::default(),
    }));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    println!("listening on {}", listener.local_addr().unwrap().port());
    std::io::stdout().flush().unwrap();
    for stream in listener.incoming() {
        let stream = stream.unwrap();
        stream.set_nodelay(true).unwrap();
        server.counts.opened.fetch_add(1, Relaxed);
        let config = config.clone();
        std::thread::spawn(move || {
            let mut first = [0u8; 1];
            if !matches!(stream.peek(&mut first), Ok(1)) {
                return;
            }
            let secure = first[0] == 0x16;
            if secure && server.show {
                hello(server, &stream);
            }
            let io: Box<dyn Stream> = if secure {
                let session = rustls::ServerConnection::new(config).unwrap();
                Box::new(rustls::StreamOwned::new(session, stream.try_clone().unwrap()))
            } else {
                Box::new(stream.try_clone().unwrap())
            };
            let plain = (!secure).then(|| stream.try_clone().unwrap());
            let buffer = vec![0; 256 << 10];
            let mut c = Connection { server, io, plain, buffer, have: 0, epoch: 0 };
            let _ = c.serve();
            drop(c);
            let _ = stream.shutdown(std::net::Shutdown::Write);
        });
    }
}
