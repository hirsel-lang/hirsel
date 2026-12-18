//! Bug laws for the route-tool Front. Expected statuses come from the public Front route
//! policy (HTTP "Public Front route policy": 400/421/404, prefixes end at a segment boundary),
//! the reserved `/place` (LAUNCH) and APP-6 (a restart moves the upstream, never the origin,
//! and the dead generation leaves service until its replacement is ready).
use super::super::ready::{Announcement, CHANNEL, ReadyGate};
use super::{Front, Route};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const HOST: &str = "demo.example";
const INPUT: &str = "route:demo.example/ui";

/// A tool generation: answers HTTP with its generation, the request line and body, and
/// echoes WebSocket bytes after a 101, prefixed with its generation. Records every request it
/// receives, with any bytes that followed it on the connection.
struct Tool {
    port: u16,
    hits: Arc<Mutex<Vec<String>>>,
    tunnels: Arc<Mutex<Vec<TcpStream>>>,
    stop: Arc<AtomicBool>,
}

impl Tool {
    fn start(generation: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (hits, tunnels, stop) = Default::default();
        let tool = Self {
            port,
            hits,
            tunnels,
            stop,
        };
        let (hits, tunnels, stop) = (tool.hits.clone(), tool.tunnels.clone(), tool.stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok((mut s, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                s.set_nonblocking(false).unwrap();
                let (head, body) = read_message(&mut s);
                let first = head.lines().next().unwrap_or("").to_owned();
                if head.to_ascii_lowercase().contains("upgrade: websocket") {
                    hits.lock().unwrap().push(head);
                    s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").unwrap();
                    tunnels.lock().unwrap().push(s.try_clone().unwrap());
                    std::thread::spawn(move || {
                        let mut buf = [0u8; 1024];
                        while let Ok(n @ 1..) = s.read(&mut buf) {
                            let mut echo = format!("{generation}:").into_bytes();
                            echo.extend_from_slice(&buf[..n]);
                            if s.write_all(&echo).is_err() {
                                break;
                            }
                        }
                        let _ = s.shutdown(Shutdown::Both);
                    });
                } else {
                    let reply = format!("{generation} {first} {body}");
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}",
                        reply.len()
                    );
                    // Whatever else the connection carried is recorded with this request, before
                    // the connection closes and the client sees the end of the answer.
                    s.set_read_timeout(Some(Duration::from_millis(200)))
                        .unwrap();
                    let mut rest = Vec::new();
                    let _ = s.read_to_end(&mut rest);
                    hits.lock()
                        .unwrap()
                        .push(head + &body + &String::from_utf8_lossy(&rest));
                }
            }
        });
        tool
    }

    fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }

    /// The generation exits: its listener and every tunnel close.
    fn exit(&self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.tunnels.lock().unwrap().iter() {
            let _ = t.shutdown(Shutdown::Both);
        }
    }
}

/// One request head, and the body its Content-Length names.
fn read_message(s: &mut TcpStream) -> (String, String) {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") && s.read(&mut byte).unwrap_or(0) == 1 {
        buf.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let length = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|n| n.trim().parse().unwrap())
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    s.read_exact(&mut body).unwrap();
    (head, String::from_utf8(body).unwrap())
}

struct Origin {
    address: String,
    stop: Arc<AtomicBool>,
    serving: std::thread::JoinHandle<std::io::Result<()>>,
}

impl Origin {
    /// Stop the origin: whether `serve` returned within `bound`.
    fn stop_within(&self, bound: Duration) -> bool {
        self.stop.store(true, Ordering::Relaxed);
        let deadline = std::time::Instant::now() + bound;
        while !self.serving.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.serving.is_finished()
    }
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(front: &Front) -> Origin {
    serve_at_most(front, super::MAX_LIVE)
}

fn serve_at_most(front: &Front, max: usize) -> Origin {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let (front, flag) = (front.clone(), stop.clone());
    let serving = std::thread::spawn(move || {
        front.serve_with(listener, &|| flag.load(Ordering::Relaxed), max)
    });
    Origin {
        address,
        stop,
        serving,
    }
}

/// Send raw request bytes; the status and everything after the head.
fn exchange(origin: &Origin, raw: &str) -> (u16, String) {
    let mut s = TcpStream::connect(&origin.address).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let status = out
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (
        status,
        out.split_once("\r\n\r\n").map_or("", |(_, b)| b).to_owned(),
    )
}

fn get(origin: &Origin, host: &str, target: &str) -> (u16, String) {
    exchange(
        origin,
        &format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
    )
}

/// Open a WebSocket through the origin: the handshake status, and the tunnel on 101.
fn upgrade(origin: &Origin, host: &str, target: &str) -> (u16, Option<TcpStream>) {
    let mut s = TcpStream::connect(&origin.address).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        s,
        "GET {target} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
    .unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && s.read(&mut byte).unwrap_or(0) == 1 {
        head.push(byte[0]);
    }
    let status = String::from_utf8_lossy(&head)
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (status, (status == 101).then_some(s))
}

fn echo(tunnel: &mut TcpStream, text: &str) -> String {
    tunnel.write_all(text.as_bytes()).unwrap();
    let mut buf = [0u8; 256];
    let n = tunnel.read(&mut buf).unwrap();
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

fn announce(gate: &mut ReadyGate, generation: u64, tool: &Tool) {
    let session = gate.session().to_owned();
    gate.accept(&Announcement {
        channel: CHANNEL.into(),
        session,
        generation,
        input: INPUT.into(),
        endpoint: tool.endpoint(),
    })
    .unwrap();
}

fn front(private: &[&str]) -> Front {
    Front::new(
        vec![Route {
            host: HOST.into(),
            prefix: "/ui".into(),
            input: INPUT.into(),
        }],
        private.iter().map(|p| (HOST.into(), (*p).into())).collect(),
    )
}

#[test]
fn a_route_tool_origin_follows_the_ready_gate_across_a_tool_restart() {
    let mut gate = ReadyGate::new("ab".repeat(16), "127.0.0.1:1".into());
    let front = front(&[]);
    let origin = serve(&front);
    gate.start(INPUT);
    front.sync(&gate);
    assert_eq!(get(&origin, HOST, "/ui").0, 503, "not ready yet");

    let first = Tool::start("gen1");
    announce(&mut gate, 1, &first);
    front.sync(&gate);
    assert_eq!(
        get(&origin, HOST, "/ui/a"),
        (200, "gen1 GET /ui/a HTTP/1.1 ".into())
    );
    let post = "POST /ui/form?x=1 HTTP/1.1\r\nHost: demo.example\r\nContent-Length: 5\r\n\r\nhello";
    assert_eq!(
        exchange(&origin, post),
        (200, "gen1 POST /ui/form?x=1 HTTP/1.1 hello".into())
    );
    let (status, tunnel) = upgrade(&origin, HOST, "/ui/ws");
    let mut tunnel = tunnel.unwrap_or_else(|| panic!("gen 1 upgrade answered {status}"));
    assert_eq!(echo(&mut tunnel, "before"), "gen1:before");

    // The tool exits and its next generation starts: out of service until it announces.
    let second = Tool::start("gen2");
    gate.start(INPUT);
    front.sync(&gate);
    first.exit();
    let mut rest = [0u8; 16];
    assert_eq!(
        tunnel.read(&mut rest).unwrap_or(0),
        0,
        "the restart closes the tunnel"
    );
    assert_eq!(get(&origin, HOST, "/ui").0, 503, "restarting");
    let seen_by_first = first.hits().len();

    assert_ne!(second.port, first.port);
    announce(&mut gate, 2, &second);
    front.sync(&gate);
    assert_eq!(
        get(&origin, HOST, "/ui"),
        (200, "gen2 GET /ui HTTP/1.1 ".into())
    );
    let (status, tunnel) = upgrade(&origin, HOST, "/ui/ws");
    let mut tunnel = tunnel.unwrap_or_else(|| panic!("gen 2 upgrade answered {status}"));
    assert_eq!(echo(&mut tunnel, "after"), "gen2:after");
    assert_eq!(
        first.hits().len(),
        seen_by_first,
        "the dead generation got traffic"
    );
    first.exit();
    second.exit();
}

#[test]
fn the_route_tool_front_refuses_before_any_upstream_is_touched() {
    let mut gate = ReadyGate::new("cd".repeat(16), "127.0.0.1:1".into());
    let front = front(&["/internal", "/ui/secret"]);
    let origin = serve(&front);
    let tool = Tool::start("gen1");
    gate.start(INPUT);
    announce(&mut gate, 1, &tool);
    front.sync(&gate);

    let refused = [
        (HOST, "/uiextra", 404),
        (HOST, "/uiextra/probe", 404),
        (HOST, "/admin/probe", 404),
        (HOST, "/internal/probe", 404),
        (HOST, "/ui/secret", 404),
        (HOST, "/ui/secret/x", 404),
        (HOST, "/place/x/hirsel", 404),
        ("other.example", "/ui/probe", 421),
        ("other.example", "/place/x", 421),
        (HOST, "/ui/../internal", 400),
        (HOST, "/ui/./a", 400),
        (HOST, "/ui//a", 400),
        (HOST, "/ui%2Finternal", 400),
        (HOST, "/ui/%61", 400),
        (HOST, "/ui/%2a", 400),
        (HOST, "/ui\\a", 400),
    ];
    for (host, target, want) in refused {
        assert_eq!(get(&origin, host, target).0, want, "GET {host}{target}");
        assert_eq!(
            upgrade(&origin, host, target).0,
            want,
            "upgrade {host}{target}"
        );
    }
    for raw in [
        "GET /ui HTTP/1.1\r\n\r\n",
        "GET /ui HTTP/1.1\r\nHost: demo.example\r\nHost: demo.example\r\n\r\n",
        "GET /ui HTTP/1.1\r\nHost: demo.example:x\r\n\r\n",
        "POST /ui HTTP/1.1\r\nHost: demo.example\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    ] {
        assert_eq!(exchange(&origin, raw).0, 400, "{raw:?}");
    }
    assert_eq!(
        tool.hits(),
        Vec::<String>::new(),
        "a refused request reached the tool"
    );

    // The same origin serves the route on its segment boundary, under any Host spelling.
    assert_eq!(get(&origin, HOST, "/ui").0, 200);
    assert_eq!(get(&origin, "DEMO.example.:8080", "/ui/a?q=%2F").0, 200);
    let chunked = "POST /ui/c HTTP/1.1\r\nHost: demo.example\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n0\r\n\r\nGET /admin HTTP/1.1\r\nHost: demo.example\r\n\r\n";
    assert_eq!(exchange(&origin, chunked).0, 200);
    // An upgrade the tool declines is answered and closed; what followed it is never sent.
    let declined = "GET /ui/up HTTP/1.1\r\nHost: demo.example\r\nUpgrade: other\r\nConnection: Upgrade\r\n\r\nGET /admin HTTP/1.1\r\nHost: other.example\r\n\r\n";
    assert_eq!(exchange(&origin, declined).0, 200);
    let hits = tool.hits();
    assert_eq!(hits.len(), 4, "{hits:?}");
    assert!(
        hits.iter()
            .all(|h| !h.contains("/admin") && !h.contains("other.example")),
        "a pipelined request rode a checked one: {hits:?}"
    );
    let closing = hits.iter().filter(|h| h.contains("Connection: close\r\n"));
    assert_eq!(closing.count(), 3, "{hits:?}");
    tool.exit();
}

#[test]
fn the_origin_admits_a_bounded_number_and_closes_blocked_tunnels_when_it_stops() {
    let mut gate = ReadyGate::new("ef".repeat(16), "127.0.0.1:1".into());
    let front = front(&[]);
    let origin = serve_at_most(&front, 1);
    let tool = Tool::start("gen1");
    gate.start(INPUT);
    announce(&mut gate, 1, &tool);
    front.sync(&gate);

    // A full origin answers 503 itself.
    let (status, first) = upgrade(&origin, HOST, "/ui/ws");
    let mut first = first.unwrap_or_else(|| panic!("upgrade answered {status}"));
    assert_eq!(echo(&mut first, "a"), "gen1:a");
    assert_eq!(get(&origin, HOST, "/ui").0, 503);
    assert_eq!(
        tool.hits().len(),
        1,
        "an unadmitted request reached the tool"
    );

    // A closed tunnel frees its place.
    drop(first);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while get(&origin, HOST, "/ui").0 != 200 {
        assert!(
            std::time::Instant::now() < deadline,
            "the closed tunnel kept its place"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    // Stopping the origin closes a tunnel blocked in both directions and joins its thread.
    let (status, blocked) = upgrade(&origin, HOST, "/ui/ws");
    let mut blocked = blocked.unwrap_or_else(|| panic!("upgrade answered {status}"));
    assert!(
        origin.stop_within(Duration::from_secs(5)),
        "serve kept a blocked tunnel"
    );
    assert_eq!(blocked.read(&mut [0u8; 16]).unwrap_or(0), 0);
    tool.exit();
}

#[test]
fn head_size_and_header_count_limits_preserve_64k_and_128_headers() {
    let mut gate = ReadyGate::new("12".repeat(16), "127.0.0.1:1".into());
    let front = front(&[]);
    let origin = serve(&front);
    let tool = Tool::start("gen1");
    gate.start(INPUT);
    announce(&mut gate, 1, &tool);
    front.sync(&gate);

    let mut req_129 = format!("GET /ui HTTP/1.1\r\nHost: {HOST}\r\n");
    for i in 0..128 {
        req_129.push_str(&format!("X-H-{i}: v\r\n"));
    }
    req_129.push_str("\r\n");
    assert_eq!(exchange(&origin, &req_129).0, 400);

    let mut req_66k = format!("GET /ui HTTP/1.1\r\nHost: {HOST}\r\nX-Pad: ");
    req_66k.push_str(&"a".repeat(66 * 1024));
    req_66k.push_str("\r\n\r\n");
    assert_eq!(exchange(&origin, &req_66k).0, 431);
    assert!(
        tool.hits().is_empty(),
        "oversized or >128-header request reached tool"
    );

    let mut req_128 = format!("GET /ui/h128 HTTP/1.1\r\nHost: {HOST}\r\n");
    for i in 0..127 {
        req_128.push_str(&format!("X-H-{i}: v\r\n"));
    }
    req_128.push_str("\r\n");
    assert_eq!(exchange(&origin, &req_128).0, 200);

    let mut req_40k = format!("GET /ui/big HTTP/1.1\r\nHost: {HOST}\r\nX-Pad: ");
    req_40k.push_str(&"b".repeat(40 * 1024));
    req_40k.push_str("\r\n\r\n");
    assert_eq!(exchange(&origin, &req_40k).0, 200);
    assert_eq!(tool.hits().len(), 2);
    tool.exit();
}

#[test]
fn host_path_framing_longest_prefix_and_readiness_negatives() {
    use super::super::ready;

    let mut gate = ReadyGate::new("34".repeat(16), "127.0.0.1:1".into());
    let front = Front::new(
        vec![
            Route {
                host: HOST.into(),
                prefix: "/ui".into(),
                input: INPUT.into(),
            },
            Route {
                host: HOST.into(),
                prefix: "/ui/sub".into(),
                input: "route:demo.example/ui/sub".into(),
            },
            Route {
                host: "::1".into(),
                prefix: "/v6".into(),
                input: "route:[::1]/v6".into(),
            },
        ],
        vec![(HOST.into(), "/ui/sub/private".into())],
    );
    let origin = serve(&front);
    let ui_tool = Tool::start("ui");
    let sub_tool = Tool::start("sub");
    gate.start(INPUT);
    gate.start("route:demo.example/ui/sub");
    gate.start("route:[::1]/v6");
    announce(&mut gate, 1, &ui_tool);
    gate.accept(&Announcement {
        channel: CHANNEL.into(),
        session: gate.session().into(),
        generation: 1,
        input: "route:demo.example/ui/sub".into(),
        endpoint: sub_tool.endpoint(),
    })
    .unwrap();
    gate.accept(&Announcement {
        channel: CHANNEL.into(),
        session: gate.session().into(),
        generation: 1,
        input: "route:[::1]/v6".into(),
        endpoint: ui_tool.endpoint(),
    })
    .unwrap();
    front.sync(&gate);

    for raw in [
        "GET /ui HTTP/1.1\r\nHost: \r\n\r\n",
        "GET /ui HTTP/1.1\r\nHost: .\r\n\r\n",
        "GET /ui HTTP/1.1\r\nHost: demo.example,demo.example\r\n\r\n",
        "GET /ui HTTP/1.1\r\nHost: demo.example:99999\r\n\r\n",
        "GET /ui HTTP/1.1\r\nHost: [::1]junk\r\n\r\n",
        "GET /ui/a#frag HTTP/1.1\r\nHost: demo.example\r\n\r\n",
        "GET /ui/a?q=1#frag HTTP/1.1\r\nHost: demo.example\r\n\r\n",
        "POST /ui HTTP/1.1\r\nHost: demo.example\r\nTransfer-Encoding: gzip\r\n\r\n",
        "POST /ui HTTP/1.1\r\nHost: demo.example\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\na",
        "POST /ui HTTP/1.1\r\nHost: demo.example\r\nContent-Length: \r\n\r\n",
        "POST /ui HTTP/1.1\r\nHost: demo.example\r\nContent-Length: +5\r\n\r\nhello",
    ] {
        assert_eq!(exchange(&origin, raw).0, 400, "{raw:?}");
    }
    assert_eq!(get(&origin, HOST, "/ui/sub/private/x").0, 404);
    assert!(ui_tool.hits().is_empty() && sub_tool.hits().is_empty());

    // Longest prefix selects /ui/sub over /ui, and [::1]:8080 normalizes to ::1.
    assert_eq!(
        get(&origin, HOST, "/ui/sub/page"),
        (200, "sub GET /ui/sub/page HTTP/1.1 ".into())
    );
    assert_eq!(
        get(&origin, HOST, "/ui/other"),
        (200, "ui GET /ui/other HTTP/1.1 ".into())
    );
    assert_eq!(
        get(&origin, "[::1]:8080", "/v6/ok"),
        (200, "ui GET /v6/ok HTTP/1.1 ".into())
    );
    // Chunked with extension passes and does not leak pipelined request.
    let chunked_ext = "POST /ui/ext HTTP/1.1\r\nHost: demo.example\r\nTransfer-Encoding: chunked\r\n\r\n2;ext=1\r\nhi\r\n0\r\n\r\nGET /admin HTTP/1.1\r\nHost: demo.example\r\n\r\n";
    assert_eq!(exchange(&origin, chunked_ext).0, 200);
    // Malformed chunk-size line stops before forwarding bad chunk or pipelined request.
    let bad_chunk = "POST /ui/badchunk HTTP/1.1\r\nHost: demo.example\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nGET /admin HTTP/1.1\r\nHost: demo.example\r\n\r\n";
    let _ = exchange(&origin, bad_chunk);
    assert!(
        ui_tool
            .hits()
            .iter()
            .all(|h| !h.contains("/admin") && !h.contains("zz\r\n")),
        "malformed chunk or pipelined request leaked: {:?}",
        ui_tool.hits()
    );

    // Response status check handles extended (>64) headers up to 128 and rejects >128.
    let mut ok_101 = b"HTTP/1.1 101 Switching Protocols\r\n".to_vec();
    for i in 0..80 {
        ok_101.extend_from_slice(format!("X-R-{i}: v\r\n").as_bytes());
    }
    ok_101.extend_from_slice(b"\r\n");
    assert_eq!(super::response_status(&ok_101), Some(101));
    let mut bad_129 = b"HTTP/1.1 101 Switching Protocols\r\n".to_vec();
    for i in 0..129 {
        bad_129.extend_from_slice(format!("X-R-{i}: v\r\n").as_bytes());
    }
    bad_129.extend_from_slice(b"\r\n");
    assert_eq!(super::response_status(&bad_129), None);

    // Readiness parser accepts IPv6 loopback tcp:// and refuses malformed/extra/non-loopback frames.
    let ok_v6 = "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":3,\"input\":\"route:a/b\",\"endpoint\":\"tcp://[::1]:5000\"}\n";
    let parsed = ready::parse(ok_v6.as_bytes()).unwrap();
    assert_eq!(parsed.generation, 3);
    assert_eq!(parsed.endpoint, "tcp://[::1]:5000");

    for bad in [
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"http://127.0.0.1:1\"}",
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"http://127.0.0.1:1\",\"extra\":1}\n",
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"input\":\"y\",\"endpoint\":\"http://127.0.0.1:1\"}\n",
        "{\"channel\":\"wrong\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"http://127.0.0.1:1\"}\n",
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"127.0.0.1:1\"}\n",
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"udp://127.0.0.1:1\"}\n",
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"http://127.0.0.1:0\"}\n",
        "{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"aa\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"http://192.0.2.1:80\"}\n",
    ] {
        assert!(ready::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    let too_long = format!(
        "{{\"channel\":\"hirsel.dev.ready.v1\",\"session\":\"{}\",\"generation\":1,\"input\":\"x\",\"endpoint\":\"http://127.0.0.1:1\"}}\n",
        "a".repeat(4100)
    );
    assert!(ready::parse(too_long.as_bytes()).is_err());

    // Sealed program rejects empty, unknown-op, truncated, trailing, and oversized wire inputs.
    for bad in [
        vec![],
        vec![99],
        vec![super::OP_CHUNK_SIZE],
        vec![super::OP_CHUNK_SIZE, 2, 0, 0, 0, b'0'],
        vec![super::OP_CHUNK_SIZE, 0, 0, 0, 0, 0],
        vec![super::OP_RESPONSE_STATUS, 0xff, 0xff, 0xff, 0xff],
        vec![super::OP_READY_PARSE, 0xff, 0xff, 0xff, 0xff, 0],
    ] {
        assert!((super::DEV_FRONT)(bad.clone()).is_err(), "{bad:?}");
    }

    // Typed reply decoder rejects truncated, trailing, invalid-tag/bool, non-UTF-8, and u32::MAX lengths.
    let valid_req = hirsel_client::codec::encode::<super::RequestReply>(&Ok((
        0,
        false,
        Some(0),
        b"ok".to_vec(),
    )))
    .unwrap();
    let mut trailing_req = valid_req.clone();
    trailing_req.push(0);
    assert!(
        hirsel_client::codec::decode::<super::RequestReply>(&valid_req[..valid_req.len() - 1])
            .is_err()
    );
    assert!(hirsel_client::codec::decode::<super::RequestReply>(&trailing_req).is_err());
    assert!(hirsel_client::codec::decode::<Result<u64, u16>>(&[2, 0, 0, 0]).is_err());
    let mut bad_bool = valid_req;
    bad_bool[12] = 2;
    assert!(hirsel_client::codec::decode::<super::RequestReply>(&bad_bool).is_err());
    assert!(
        hirsel_client::codec::decode::<super::ReadyReply>(&[1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff])
            .is_err()
    );
    assert!(
        hirsel_client::codec::decode::<super::ReadyReply>(&[1, 0, 0, 0, 1, 0, 0, 0, 0xff]).is_err()
    );

    ui_tool.exit();
    sub_tool.exit();
}
