//! APP-6/APP-7 dev Front for `app.route_tool`: one stable loopback origin that serves each
//! route-tool site path from its tool's current ready upstream, across tool restarts.
//!
//! Request parsing, authority normalization, canonical path checks, reserved `/place` and
//! private-path refusals, longest-prefix routing, framing, forwarded head rewriting,
//! response 101 status checks and chunk-size validation run in the sealed Hirsel
//! `hirsel.dev-front.v1` program. Rust retains only OS socket/thread custody and byte relay.
use super::ready::{Announcement, ReadyGate};
use hirsel_core_driver::app::{CheckedPlan, Kind, Protocol};
use hirsel_rt_kernel::Joined as _;
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Live client connections one origin serves at once.
pub const MAX_LIVE: usize = 64;
const MAX_HEAD: usize = 64 * 1024;
const CLIENT_READ: Duration = Duration::from_secs(30);
const CONNECT: Duration = Duration::from_secs(2);

const OP_ROUTE: u8 = 0;
const OP_REQUEST: u8 = 1;
const OP_RESPONSE_STATUS: u8 = 2;
const OP_CHUNK_SIZE: u8 = 3;
const OP_READY_PARSE: u8 = 4;

type FrontProgram = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

static DEV_FRONT: LazyLock<Box<FrontProgram>> = LazyLock::new(|| {
    Box::new(
        hirsel_core_eval::validate::prepare_program(
            "hirsel.dev-front.v1",
            include_bytes!(concat!("../../dev-front.", "ir")),
            include_bytes!(concat!("../../dev-front.", "digest")),
        )
        .expect("sealed dev front program"),
    )
});

/// One `app.route_tool` site path and the ready input its tool announces on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// Normalized (lowercase) host.
    pub host: String,
    pub prefix: String,
    pub input: String,
}

struct Table {
    routes: Vec<Route>,
    table_wire: Vec<u8>,
    upstreams: Mutex<BTreeMap<String, SocketAddr>>,
}

/// The session's route-tool Front. Clones share one route table and one upstream view.
#[derive(Clone)]
pub struct Front {
    table: Arc<Table>,
}

impl Front {
    pub fn new(routes: Vec<Route>, private: Vec<(String, String)>) -> Self {
        let mut table_wire = Vec::new();
        put_u64(&mut table_wire, routes.len() as u64);
        for r in &routes {
            put_bytes(&mut table_wire, r.host.as_bytes());
            put_bytes(&mut table_wire, r.prefix.as_bytes());
        }
        put_u64(&mut table_wire, private.len() as u64);
        for (host, path) in &private {
            put_bytes(&mut table_wire, host.as_bytes());
            put_bytes(&mut table_wire, path.as_bytes());
        }
        Self {
            table: Arc::new(Table {
                routes,
                table_wire,
                upstreams: Mutex::new(BTreeMap::new()),
            }),
        }
    }

    /// The route tools and private paths of a checked plan.
    pub fn from_checked(plan: &CheckedPlan) -> Self {
        let routes = plan
            .own
            .tools
            .iter()
            .filter(|f| f.kind == Kind::RouteTool)
            .map(|f| Route {
                host: f.slot.to_ascii_lowercase(),
                prefix: f.value.clone(),
                input: super::session::route_input(&f.slot, &f.value),
            })
            .collect();
        let private = plan
            .provenance
            .iter()
            .map(|(f, _)| f)
            .filter(|f| f.kind == Kind::Publish && f.protocol == Protocol::Http && f.required)
            .map(|f| (f.slot.to_ascii_lowercase(), f.value.clone()))
            .collect();
        Self::new(routes, private)
    }

    pub fn is_empty(&self) -> bool {
        self.table.routes.is_empty()
    }

    /// Serve from the gate's current upstream for every route: a generation that restarted
    /// and has not announced again leaves service.
    pub fn sync(&self, gate: &ReadyGate) {
        let mut upstreams = self.table.upstreams.lock().unwrap();
        for r in &self.table.routes {
            match gate.upstream(&r.input).and_then(endpoint_address) {
                Some(address) => upstreams.insert(r.input.clone(), address),
                None => upstreams.remove(&r.input),
            };
        }
    }

    /// Accept on `listener` until `stop`, one owned thread per admitted client connection.
    /// Returns once every admitted connection is closed and its thread joined.
    pub fn serve(&self, listener: TcpListener, stop: &dyn Fn() -> bool) -> io::Result<()> {
        self.serve_with(listener, stop, MAX_LIVE)
    }

    fn serve_with(
        &self,
        listener: TcpListener,
        stop: &dyn Fn() -> bool,
        max: usize,
    ) -> io::Result<()> {
        listener.set_nonblocking(true)?;
        let mut live = Live(Vec::new());
        while !stop() {
            live.reap();
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false)?;
                    live.reap();
                    if live.0.len() >= max {
                        // Read what the client already sent so the close carries the answer.
                        stream.set_nonblocking(true)?;
                        let _ = stream.read(&mut [0u8; 4096]);
                        stream.set_nonblocking(false)?;
                        let _ = refuse(&mut stream, 503);
                        continue;
                    }
                    let held = Arc::new(Held::default());
                    held.hold(&stream)?;
                    let (front, owned) = (self.clone(), held.clone());
                    let thread = std::thread::Builder::new()
                        .name("hirsel-dev-front".into())
                        .spawn(move || {
                            let _ = front.exchange(stream, &owned);
                        })?;
                    live.0.push((thread, held));
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::ConnectionAborted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// The route for one request, or the status that refuses it.
    pub(super) fn route(&self, host: &str, target: &str) -> Result<&Route, u16> {
        let mut input =
            Vec::with_capacity(1 + self.table.table_wire.len() + 16 + host.len() + target.len());
        input.push(OP_ROUTE);
        input.extend_from_slice(&self.table.table_wire);
        put_bytes(&mut input, host.as_bytes());
        put_bytes(&mut input, target.as_bytes());
        let reply = DEV_FRONT(input).map_err(|_| 503u16)?;
        decode_route_reply(&reply).and_then(|idx| self.table.routes.get(idx).ok_or(503u16))
    }

    fn decide_request(&self, head: &[u8]) -> Result<RequestDecision, u16> {
        let mut input = Vec::with_capacity(1 + self.table.table_wire.len() + 8 + head.len());
        input.push(OP_REQUEST);
        input.extend_from_slice(&self.table.table_wire);
        put_bytes(&mut input, head);
        let reply = DEV_FRONT(input).map_err(|_| 503u16)?;
        decode_request_reply(&reply)
    }

    fn exchange(&self, mut client: TcpStream, held: &Held) -> io::Result<()> {
        client.set_read_timeout(Some(CLIENT_READ))?;
        let (buf, head) = match read_head(&mut client)? {
            Head::Complete(buf, head) => (buf, head),
            Head::TooLarge => return refuse(&mut client, 431),
            Head::Closed => return Ok(()),
        };
        let decision = match self.decide_request(&buf[..head]) {
            Ok(decision) => decision,
            Err(code) => return refuse(&mut client, code),
        };
        let Some(route) = self.table.routes.get(decision.route_index) else {
            return refuse(&mut client, 503);
        };
        let upstream = self
            .table
            .upstreams
            .lock()
            .unwrap()
            .get(&route.input)
            .copied();
        let Some(mut up) = upstream.and_then(|a| TcpStream::connect_timeout(&a, CONNECT).ok())
        else {
            return refuse(&mut client, 503);
        };
        held.hold(&up)?;
        if decision.upgrade {
            client.set_read_timeout(None)?;
            // Only the checked head goes ahead of the answer: bytes the client sent after it
            // are tunnel data after a 101 and are never sent at all otherwise.
            up.write_all(&buf[..head])?;
            let (answer, at) = match read_head(&mut up)? {
                Head::Complete(answer, at) => (answer, at),
                _ => return refuse(&mut client, 503),
            };
            client.write_all(&answer)?;
            if response_status(&answer[..at]) == Some(101) {
                up.write_all(&buf[head..])?;
                return splice(client, up);
            }
        } else {
            up.write_all(&decision.sent_head)?;
            let mut body = BufReader::new(io::Cursor::new(&buf[head..]).chain(client.try_clone()?));
            match decision.framing {
                Framing::Length(n) => {
                    if io::copy(&mut (&mut body).take(n), &mut up)? != n {
                        return Ok(());
                    }
                }
                Framing::Chunked => relay_chunked(&mut body, &mut up)?,
            }
        }
        // Nothing more from this client reaches the upstream, which closes after its answer.
        // The upstream's write side stays open: a server may read a half-close as a cancel.
        io::copy(&mut up, &mut client)?;
        let _ = client.shutdown(Shutdown::Both);
        Ok(())
    }
}

pub(super) fn parse_ready_announcement(line: &[u8]) -> Result<Announcement, String> {
    let mut input = Vec::with_capacity(9 + line.len());
    input.push(OP_READY_PARSE);
    put_bytes(&mut input, line);
    let reply = DEV_FRONT(input).map_err(|e| format!("ready parser failed: {e}"))?;
    decode_ready_reply(&reply).unwrap_or_else(|| Err("malformed ready parser reply".into()))
}

struct RequestDecision {
    route_index: usize,
    upgrade: bool,
    framing: Framing,
    sent_head: Vec<u8>,
}

/// The sockets of one admitted connection, closed when the origin stops.
#[derive(Default)]
struct Held(Mutex<Sockets>);

#[derive(Default)]
struct Sockets {
    closed: bool,
    streams: Vec<TcpStream>,
}

impl Held {
    /// Own `stream` until [`Held::close`]; one that arrives after the close is closed at once.
    fn hold(&self, stream: &TcpStream) -> io::Result<()> {
        let mut sockets = self.0.lock().unwrap();
        if sockets.closed {
            let _ = stream.shutdown(Shutdown::Both);
            return Err(io::Error::other("the dev front stopped"));
        }
        sockets.streams.push(stream.try_clone()?);
        Ok(())
    }

    /// Close every held socket, which ends any read or write blocked on it.
    fn close(&self) {
        let mut sockets = self.0.lock().unwrap();
        sockets.closed = true;
        for stream in sockets.streams.drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

/// The origin's admitted connections. Dropping it closes and joins every one.
struct Live(Vec<(JoinHandle<()>, Arc<Held>)>);

impl Live {
    fn reap(&mut self) {
        let (done, live) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|(thread, _)| thread.is_finished());
        self.0 = live;
        for (thread, _) in done {
            thread.joined();
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        for (_, held) in &self.0 {
            held.close();
        }
        for (thread, _) in self.0.drain(..) {
            #[expect(
                clippy::disallowed_methods,
                reason = "joined in drop: resuming the panic mid-unwind would abort, and the panic hook already reported it"
            )]
            let _ = thread.join();
        }
    }
}

enum Framing {
    Length(u64),
    Chunked,
}

enum Head {
    /// The bytes read and the length of the head, through its blank line.
    Complete(Vec<u8>, usize),
    TooLarge,
    Closed,
}

fn read_head(stream: &mut TcpStream) -> io::Result<Head> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = i + 4;
            if head > MAX_HEAD {
                return Ok(Head::TooLarge);
            }
            return Ok(Head::Complete(buf, head));
        }
        if buf.len() > MAX_HEAD {
            return Ok(Head::TooLarge);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(Head::Closed),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

fn response_status(head: &[u8]) -> Option<u16> {
    let mut input = Vec::with_capacity(9 + head.len());
    input.push(OP_RESPONSE_STATUS);
    put_bytes(&mut input, head);
    let reply = DEV_FRONT(input).ok()?;
    match reply.as_slice() {
        [0] => None,
        [1, lo, hi] => Some(u16::from_le_bytes([*lo, *hi])),
        _ => None,
    }
}

fn parse_chunk_size(line: &[u8]) -> Option<u64> {
    let mut input = Vec::with_capacity(9 + line.len());
    input.push(OP_CHUNK_SIZE);
    put_bytes(&mut input, line);
    let reply = DEV_FRONT(input).ok()?;
    if reply.len() == 9 && reply[0] == 0 {
        Some(u64::from_le_bytes(reply[1..9].try_into().ok()?))
    } else {
        None
    }
}

/// Copy one chunked body, chunk sizes and trailers included, and nothing after it.
fn relay_chunked(body: &mut impl BufRead, up: &mut impl Write) -> io::Result<()> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "malformed chunked body");
    let mut line = Vec::new();
    loop {
        line.clear();
        body.by_ref().take(1024).read_until(b'\n', &mut line)?;
        let size = parse_chunk_size(&line).ok_or_else(bad)?;
        up.write_all(&line)?;
        if size == 0 {
            loop {
                line.clear();
                body.by_ref().take(1024).read_until(b'\n', &mut line)?;
                if !line.ends_with(b"\n") {
                    return Err(bad());
                }
                up.write_all(&line)?;
                if line == b"\r\n" || line == b"\n" {
                    return Ok(());
                }
            }
        }
        if io::copy(&mut body.by_ref().take(size), up)? != size {
            return Err(bad());
        }
        let mut crlf = [0u8; 2];
        body.read_exact(&mut crlf).map_err(|_| bad())?;
        if crlf != *b"\r\n" {
            return Err(bad());
        }
        up.write_all(&crlf)?;
    }
}

/// Tunnel an upgraded connection both ways until the upstream ends it, then close both, so a
/// tool restart closes the client's WebSocket. Closing both also ends the inbound copy.
fn splice(client: TcpStream, up: TcpStream) -> io::Result<()> {
    let (mut client_in, mut up_out) = (client.try_clone()?, up.try_clone()?);
    let inbound = std::thread::Builder::new()
        .name("hirsel-dev-front-in".into())
        .spawn(move || {
            let _ = io::copy(&mut client_in, &mut up_out);
            let _ = up_out.shutdown(Shutdown::Write);
        })?;
    let (mut up_in, mut client_out) = (up, client);
    let _ = io::copy(&mut up_in, &mut client_out);
    let _ = client_out.shutdown(Shutdown::Both);
    let _ = up_in.shutdown(Shutdown::Both);
    inbound.joined();
    Ok(())
}

fn refuse(client: &mut TcpStream, code: u16) -> io::Result<()> {
    let reason = match code {
        400 => "Bad Request",
        404 => "Not Found",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    };
    let retry = if code == 503 {
        "Retry-After: 1\r\n"
    } else {
        ""
    };
    write!(
        client,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n{retry}Connection: close\r\n\r\n{reason}\n",
        reason.len() + 1
    )?;
    let _ = client.shutdown(Shutdown::Both);
    Ok(())
}

/// A ready endpoint's socket address (`http://` or `tcp://`, loopback by the gate).
fn endpoint_address(endpoint: &str) -> Option<SocketAddr> {
    endpoint.split_once("://")?.1.parse().ok()
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u64(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn take_u8(data: &[u8], at: &mut usize) -> Option<u8> {
    let v = *data.get(*at)?;
    *at += 1;
    Some(v)
}

fn take_u16(data: &[u8], at: &mut usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(*at..*at + 2)?.try_into().ok()?;
    *at += 2;
    Some(u16::from_le_bytes(bytes))
}

fn take_u64(data: &[u8], at: &mut usize) -> Option<u64> {
    let bytes: [u8; 8] = data.get(*at..*at + 8)?.try_into().ok()?;
    *at += 8;
    Some(u64::from_le_bytes(bytes))
}

fn take_bytes<'a>(data: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let len = usize::try_from(take_u64(data, at)?).ok()?;
    let slice = data.get(*at..*at + len)?;
    *at += len;
    Some(slice)
}

fn take_string(data: &[u8], at: &mut usize) -> Option<String> {
    std::str::from_utf8(take_bytes(data, at)?)
        .ok()
        .map(str::to_owned)
}

fn decode_route_reply(reply: &[u8]) -> Result<usize, u16> {
    let mut at = 0;
    match take_u8(reply, &mut at) {
        Some(0) => {
            let idx = take_u64(reply, &mut at).and_then(|v| usize::try_from(v).ok());
            match idx {
                Some(idx) if at == reply.len() => Ok(idx),
                _ => Err(503),
            }
        }
        Some(1) => match take_u16(reply, &mut at) {
            Some(code) if at == reply.len() => Err(code),
            _ => Err(503),
        },
        _ => Err(503),
    }
}

fn decode_request_reply(reply: &[u8]) -> Result<RequestDecision, u16> {
    let mut at = 0;
    match take_u8(reply, &mut at) {
        Some(0) => {
            let Some(route_index) = take_u64(reply, &mut at).and_then(|v| usize::try_from(v).ok())
            else {
                return Err(503);
            };
            let upgrade = match take_u8(reply, &mut at) {
                Some(0) => false,
                Some(1) => true,
                _ => return Err(503),
            };
            let framing_tag = take_u8(reply, &mut at);
            let length = take_u64(reply, &mut at);
            let framing = match (framing_tag, length) {
                (Some(0), Some(n)) => Framing::Length(n),
                (Some(1), Some(0)) => Framing::Chunked,
                _ => return Err(503),
            };
            let Some(sent_head) = take_bytes(reply, &mut at) else {
                return Err(503);
            };
            if at != reply.len() {
                return Err(503);
            }
            Ok(RequestDecision {
                route_index,
                upgrade,
                framing,
                sent_head: sent_head.to_vec(),
            })
        }
        Some(1) => match take_u16(reply, &mut at) {
            Some(code) if at == reply.len() => Err(code),
            _ => Err(503),
        },
        _ => Err(503),
    }
}

fn decode_ready_reply(reply: &[u8]) -> Option<Result<Announcement, String>> {
    let mut at = 0;
    match take_u8(reply, &mut at)? {
        0 => {
            let channel = take_string(reply, &mut at)?;
            let session = take_string(reply, &mut at)?;
            let generation = take_u64(reply, &mut at)?;
            let input = take_string(reply, &mut at)?;
            let endpoint = take_string(reply, &mut at)?;
            (at == reply.len()).then_some(Ok(Announcement {
                channel,
                session,
                generation,
                input,
                endpoint,
            }))
        }
        1 => {
            let msg = take_string(reply, &mut at)?;
            (at == reply.len()).then_some(Err(msg))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
