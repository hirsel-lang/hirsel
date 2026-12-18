use super::*;
use hirsel_client::protocol as wire;

#[test]
fn call_wrong_typed_flags_refuse_before_any_connection() {
    let dir = tempfile::tempdir().unwrap();
    let mut args = vec![3u8, 1, 0, 0, 0, 1, 0, 0, 0, b'R', 0, 0, 0, 0, 0, 2, 0, 0, 0];
    args.extend([0, 1, 0, 0, 0, b'n', 6]);
    args.extend([0, 5, 0, 0, 0]);
    args.extend(b"label");
    args.extend([13, 19, 0, 0, 0, 0]);
    let identity = b"\x03app@1/m/record(take app@1/m/R)->u64";
    let mut describe = Vec::new();
    let blob = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(b);
    };
    describe.extend(u32::MAX.to_le_bytes());
    describe.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
    blob(&mut describe, &[]);
    blob(&mut describe, b"t");
    describe.extend(17u64.to_le_bytes());
    blob(&mut describe, &[]);
    describe.extend(1u32.to_le_bytes());
    describe.extend(0u32.to_le_bytes());
    blob(&mut describe, identity);
    blob(&mut describe, &args);
    let result = [3, 0, 0, 0, 0, 6];
    blob(&mut describe, &result);
    describe.extend(0u32.to_le_bytes());
    describe.extend(48u64.to_le_bytes());
    describe.extend(0u32.to_le_bytes());
    describe.extend(hirsel_sdk::codec_fingerprint(&args).to_le_bytes());
    describe.extend(hirsel_sdk::codec_fingerprint(&result).to_le_bytes());
    blob(&mut describe, &[]);
    describe.extend(0u32.to_le_bytes());
    describe.extend(0u32.to_le_bytes());
    describe.extend(0u32.to_le_bytes());
    describe.extend(0u32.to_le_bytes());
    describe.extend(0u32.to_le_bytes());
    let server = dir.path().join("server");
    std::fs::write(&server, []).unwrap();
    let attempt = |flags: &[&str]| {
        let mut call = vec!["m/record".to_owned()];
        call.extend(flags.iter().map(|f| (*f).to_owned()));
        let options = Options {
            server: Some(server.clone()),
            url: Some("ws://127.0.0.1:1/".into()),
            n_place: 17,
            place_timeout: Duration::from_secs(1),
            timeout: Duration::from_secs(1),
            stream: None,
            each: None,
            credential: None,
            follow: false,
            list: false,
            call,
        };
        run_with(options, |_, _, _| Ok(describe.clone()))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        attempt(&["--n", "seven", "--label", "x"]),
        "--n expects u64: `seven` is not a decimal integer"
    );
    assert_eq!(
        attempt(&["--n", "18446744073709551616", "--label", "x"]),
        "--n expects u64: 18446744073709551616 is outside 0..=18446744073709551615"
    );
    assert_eq!(attempt(&["--label", "x"]), "missing --n u64");
}

#[test]
fn call_malformed_tags_refuse_as_wrong_typed_arguments() {
    let choice = Schema::read(
        b"\x03\x01\x00\x00\x00\x06\x00\x00\x00Choice\x00\x00\x00\x00\
          \x01\x01\x00\x00\x00\x00\x04\x00\x00\x00Pick\x01\x00\x00\x00\x03\
          \x13\x00\x00\x00\x00",
    )
    .unwrap();
    let option = Schema::read(&[3, 0, 0, 0, 0, 16, 3]).unwrap();
    let result = Schema::read(&[3, 0, 0, 0, 0, 17, 3, 3]).unwrap();
    for (schema, name) in [
        (choice, "Choice"),
        (option, "Option[u8]"),
        (result, "Result[u8, u8]"),
    ] {
        for malformed in [
            "null",
            r#""Pick""#,
            "0",
            "false",
            "[]",
            "{}",
            r#"{"tag":null}"#,
            r#"{"tag":7}"#,
            r#"{"tag":"Unknown"}"#,
        ] {
            let error = arguments(&schema, &["--arg".into(), malformed.into()]).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("value expected {name}, got {malformed}")
            );
        }
    }
}

#[derive(Default)]
struct StreamPlace {
    latest: std::collections::HashMap<(u64, u64), (u64, Vec<u8>, wire::Outcome)>,
    evicted: std::collections::HashSet<(u64, u64)>,
    rows: Vec<u64>,
    ran: Vec<u64>,
    deadlines: Vec<u32>,
    withhold: Option<std::sync::mpsc::Sender<()>>,
}

impl StreamPlace {
    fn admit(&mut self, stream: &wire::StreamId, p: u64, arg: &[u8]) -> wire::Outcome {
        use sha2::Digest as _;
        let digest = sha2::Sha256::digest(arg).to_vec();
        let key = (stream.t, stream.n);
        if self.evicted.contains(&key) {
            return wire::Outcome::Refused(wire::Refusal::HistoryUnavailable);
        }
        match self.latest.get(&key) {
            Some((q, stored, outcome)) if p == *q => {
                return if *stored == digest {
                    outcome.clone()
                } else {
                    wire::Outcome::Refused(wire::Refusal::RequestMismatch)
                };
            }
            Some((q, ..)) if p == q + 1 => {}
            None if p == 0 => {}
            _ => return wire::Outcome::Refused(wire::Refusal::HistoryUnavailable),
        }
        let v = u64::from_le_bytes(arg.try_into().unwrap());
        self.ran.push(p);
        let value = if v == 0 {
            json!({"tag": "Error", "value": "zero"})
        } else {
            self.rows.push(v);
            json!({"tag": "Ok", "value": null})
        };
        let outcome = wire::Outcome::Returned(encode(&put_result(), &value).unwrap());
        self.latest.insert(key, (p, digest, outcome.clone()));
        outcome
    }
}

fn put_result() -> Schema {
    Schema::value(json!([17, [0], [13]]), vec![])
}

fn serve_stream_place(
    place: std::sync::Arc<std::sync::Mutex<StreamPlace>>,
    tls: Option<std::sync::Arc<rustls::ServerConfig>>,
) -> (String, StreamPeer) {
    use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
    use hirsel_client::codec;
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn message(stream: &mut impl Read) -> Option<Vec<u8>> {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).ok()?;
        if head[0] & 0x0f == 0x8 {
            return None;
        }
        let len = match head[1] & 0x7f {
            126 => {
                let mut n = [0u8; 2];
                stream.read_exact(&mut n).ok()?;
                usize::from(u16::from_be_bytes(n))
            }
            127 => {
                let mut n = [0u8; 8];
                stream.read_exact(&mut n).ok()?;
                usize::try_from(u64::from_be_bytes(n)).ok()?
            }
            n => usize::from(n),
        };
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask).ok()?;
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).ok()?;
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
        Some(payload)
    }
    fn send(stream: &mut impl Write, frame: &wire::Frame) {
        let payload = codec::encode(frame).unwrap();
        let len = u16::try_from(payload.len()).unwrap();
        if len < 126 {
            stream.write_all(&[0x82, len as u8]).unwrap();
        } else {
            stream.write_all(&[0x82, 126]).unwrap();
            stream.write_all(&len.to_be_bytes()).unwrap();
        }
        stream.write_all(&payload).unwrap();
        stream.flush().unwrap();
    }

    fn serve(mut stream: impl Read + Write, place: &Arc<Mutex<StreamPlace>>) {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0u8];
            if stream.read_exact(&mut byte).is_err() {
                return;
            }
            head.push(byte[0]);
        }
        if head.starts_with(b"GET /place/manifest.json HTTP/1.1\r\n") {
            let body = json!({
                "version": 2,
                "launch": {"digest": [], "target": "", "n_place": "0"},
                "entries": [put_entry()],
            })
            .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            stream.flush().unwrap();
            return;
        }
        if head.starts_with(b"GET /place") {
            assert!(head.starts_with(b"GET /place?from=test HTTP/1.1\r\n"));
        }
        let key = head
            .split(|byte| *byte == b'\n')
            .find_map(|line| {
                line.strip_prefix(b"Sec-WebSocket-Key: ")?
                    .strip_suffix(b"\r")
            })
            .and_then(|value| std::str::from_utf8(value).ok())
            .unwrap();
        let accept = BASE64.encode(hirsel_client::live::sha1(
            format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
        ));
        write!(stream, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: hirsel.17\r\n\r\n").unwrap();
        stream.flush().unwrap();
        message(&mut stream).unwrap();
        let credit = wire::CallCredit {
            calls: 1 << 20,
            byte_count: 1 << 20,
            share_calls: 1 << 20,
            share_bytes: 1 << 20,
        };
        let caller = wire::Caller {
            issuer: 2,
            subject: vec![0xaa],
        };
        // An empty launch digest leaves the launch identity unchecked.
        let welcome = wire::Frame::Welcome(
            caller,
            1,
            credit,
            262_144,
            8,
            vec![],
            "t".into(),
            4,
            5,
            6,
            wire::StoreId { hi: 0, lo: 0 },
            0,
            wire::QueueLimits {
                item_bytes: 262144,
                positions: 64,
                retained_bytes: 65536,
            },
        );
        send(&mut stream, &welcome);
        send(&mut stream, &wire::Frame::Placed(wire::Entry::Ready(3)));
        let mut version = 7;
        let mut withheld = None;
        while let Some(payload) = message(&mut stream) {
            let mut place = place.lock().unwrap();
            let reply = match codec::decode::<wire::Frame>(&payload).unwrap() {
                wire::Frame::Latest(id) => {
                    let latest = place
                        .latest
                        .get(&(id.t, id.n))
                        .map(|(q, digest, _)| (*q, digest.clone()));
                    wire::Frame::LatestPosition(id, latest)
                }
                wire::Frame::Call(items, _) => {
                    let wire::CallStart::StreamStart(_, item) = &items[0] else {
                        panic!("expected stream call")
                    };
                    assert_eq!(items.len(), 1);
                    place.deadlines.push(item.deadline_ms);
                    let outcome = place.admit(&item.stream, item.p, &item.arg);
                    if let Some(sent) = place.withhold.take() {
                        sent.send(()).unwrap();
                        withheld = Some(sent);
                        continue;
                    }
                    version += 1;
                    let done = wire::Done {
                        stream: item.stream.clone(),
                        p: item.p,
                        outcome,
                    };
                    wire::Frame::Batch(
                        version,
                        wire::Server::Holder,
                        0,
                        vec![],
                        vec![done],
                        vec![],
                        vec![],
                        None,
                        None,
                    )
                }
                _ => continue,
            };
            send(&mut stream, &reply);
        }
        if let Some(closed) = withheld {
            closed.send(()).unwrap();
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let port = address.port();
    let url = if tls.is_some() {
        format!("wss://localhost:{port}/place?from=test")
    } else {
        format!("ws://127.0.0.1:{port}/")
    };
    let (stop, closed) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if closed.try_recv().is_ok() {
                break;
            }
            let stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            match &tls {
                Some(config) => serve(
                    rustls::StreamOwned::new(
                        rustls::ServerConnection::new(Arc::clone(config)).unwrap(),
                        stream,
                    ),
                    &place,
                ),
                None => serve(stream, &place),
            }
        }
    });
    (
        url,
        StreamPeer {
            stop,
            address,
            worker: Some(worker),
        },
    )
}

struct StreamPeer {
    stop: std::sync::mpsc::Sender<()>,
    address: std::net::SocketAddr,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for StreamPeer {
    fn drop(&mut self) {
        if self.stop.send(()).is_ok() {
            let _ = std::net::TcpStream::connect(self.address);
        }
        let joined = self.worker.take().unwrap().join();
        if !std::thread::panicking() {
            joined.unwrap();
        }
    }
}

fn put_entry() -> Value {
    json!({
        "kind": "transact", "module": ["m"], "name": "put", "identity": b"\x03app@1/m/put(take u64)->u64".to_vec(),
        "args": Schema::value(json!([6]), vec![]),
        "result": put_result(),
        "args_fp": "1", "result_fp": "2", "slots": [],
        "recovery": hirsel_sdk::Recovery::Recovered,
    })
}

#[test]
fn call_catalog_lists_and_selects_canonical_export_keys() {
    let row = |module: &[&str], name: &str, identity: &[u8]| {
        let mut value = put_entry();
        value["module"] = json!(module);
        value["name"] = json!(name);
        value["identity"] = json!(identity);
        value
    };
    let child = b"\x03app@1/a/b/c(take u64)->u64";
    let parent = b"\x03app@1/a/b(take u64)->u64";
    let literal = b"\x03app@1/a%2Eb/c%2Fd(take u64)->u64";
    let mut manifest = json!({
        "version": 2, "launch": {"digest": [], "target": "test", "n_place": "0"},
        "entries": [row(&["a", "b"], "c", child), row(&["a"], "b", parent),
                    row(&["a.b"], "c/d", literal)],
    });
    let catalog = Catalog::read(manifest.to_string().as_bytes()).unwrap();
    let listing = listing(&catalog).unwrap();
    assert_eq!(
        listing
            .lines()
            .skip(1)
            .take(3)
            .map(|line| line.split_whitespace().next().unwrap())
            .collect::<Vec<_>>(),
        ["a.b/c", "a/b", "a%2Eb/c%2Fd"],
    );
    for (key, identity) in [
        ("a.b/c", child.as_slice()),
        ("a/b", parent.as_slice()),
        ("a%2Eb/c%2Fd", literal.as_slice()),
    ] {
        assert_eq!(catalog.select(key).unwrap().identity, identity);
    }
    assert!(catalog.select("a.b/c/d").is_err());
    let alias = b"\x03elsewhere@1/a/%62(take u32)->u32";
    manifest["entries"]
        .as_array_mut()
        .unwrap()
        .push(row(&["a"], "b", alias));
    let error = Catalog::read(manifest.to_string().as_bytes())
        .err()
        .unwrap()
        .to_string();
    assert!(error.starts_with("DuplicateStubName("), "{error}");
    assert!(error.contains("app@1/a/b(take u64)->u64"), "{error}");
    assert!(
        error.contains("elsewhere@1/a/%62(take u32)->u32"),
        "{error}"
    );
}

fn call_each(url: &Url, stream: (u64, u64), lines: &str) -> Result<i32, String> {
    let entry: Entry = serde_json::from_value(put_entry()).unwrap();
    let launch = Launch {
        digest: Vec::new(),
        target: String::new(),
        n_place: "0".into(),
    };
    let frame = Schema::read(hirsel_bundled::FRAME_SCHEMA).unwrap();
    let request = session::EntryRequest {
        url,
        frame: &frame,
        launch: &launch,
        entry: &entry,
        timeout: Duration::from_secs(10),
        credential: None,
        cancel: None,
    };
    let lines = each::lines(&entry.args, lines).map_err(|e| e.to_string())?;
    each::run(request, &entry.result, stream, &lines, std::io::sink()).map_err(|e| e.to_string())
}

fn stream_place() -> (
    std::sync::Arc<std::sync::Mutex<StreamPlace>>,
    Url,
    StreamPeer,
) {
    let place = std::sync::Arc::default();
    let (url, peer) = serve_stream_place(std::sync::Arc::clone(&place), None);
    (place, Url::parse(&url).unwrap(), peer)
}

fn driver() -> PathBuf {
    std::env::var_os("HIRSEL_DEV_TEST_DRIVER").map_or_else(
        || {
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("../hirsel")
        },
        |path| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(path)
        },
    )
}

#[test]
fn call_each_rerun_applies_nothing() {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let ca = dir.path().join("ca.pem");
    std::fs::write(
        &ca,
        include_bytes!("../../../hirsel-core-rt/testdata/tls/sts-ca.pem"),
    )
    .unwrap();
    let cert = CertificateDer::from_pem_slice(include_bytes!(
        "../../../hirsel-core-rt/testdata/tls/sts.pem"
    ))
    .unwrap();
    let key = PrivateKeyDer::from_pem_slice(include_bytes!(
        "../../../hirsel-core-rt/testdata/tls/sts.key.pem"
    ))
    .unwrap();
    let tls = rustls::ServerConfig::builder_with_provider(hirsel_tls::OwnedKex::Hybrid.provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    let place = Arc::default();
    let (url, _peer) = serve_stream_place(Arc::clone(&place), Some(Arc::new(tls)));
    let file = dir.path().join("calls.jsonl");
    std::fs::write(&file, "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 3}\n").unwrap();
    let driver = driver();
    let call = |url: &str| {
        Command::new(&driver)
            .env("SSL_CERT_FILE", &ca)
            .args([
                "call",
                "--url",
                url,
                "--stream",
                "05000000000000000600000000000000",
                "--each",
            ])
            .arg(&file)
            .args(["--", "m/put"])
            .output()
            .unwrap()
    };
    let first = call(&url);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let after_first = place.lock().unwrap().rows.clone();
    assert_eq!(after_first, [1, 2, 3]);
    let second = call(&url);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(place.lock().unwrap().rows, after_first);

    let mismatch = call(&url.replace("localhost", "127.0.0.1"));
    assert!(!mismatch.status.success(), "accepted the wrong TLS name");
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("certificate"));
    assert_eq!(place.lock().unwrap().rows, after_first);

    let mut mcp = Command::new(&driver)
        .env("SSL_CERT_FILE", &ca)
        .env("HIRSEL_TEST_PLACE_CREDENTIAL", "aa")
        .args([
            "mcp",
            "--url",
            &url,
            "--credential-env",
            "HIRSEL_TEST_PLACE_CREDENTIAL",
            "--allow",
            "m/put",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = mcp.stdin.take().unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25"}})
    )
    .unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})
    )
    .unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "m.put", "arguments": {"arg": 4}}})
    )
    .unwrap();
    let mut replies = BufReader::new(mcp.stdout.take().unwrap()).lines();
    let mut tools = None;
    let mut outcome = None;
    while let Some(Ok(line)) = replies.next() {
        let reply: Value = serde_json::from_str(&line).unwrap();
        match reply["id"].as_u64() {
            Some(2) => tools = Some(reply),
            Some(3) => outcome = Some(reply),
            _ => {}
        }
        if tools.is_some() && outcome.is_some() {
            break;
        }
    }
    drop(input);
    let response = mcp.wait_with_output().unwrap();
    assert!(
        response.status.success(),
        "{}",
        String::from_utf8_lossy(&response.stderr)
    );
    assert_eq!(tools.unwrap()["result"]["tools"][0]["name"], "m.put");
    let outcome = outcome.unwrap();
    assert_eq!(outcome["result"]["isError"], false, "{outcome}");
    assert_eq!(
        outcome["result"]["structuredContent"]["tag"], "Returned",
        "{outcome}"
    );
    assert_eq!(place.lock().unwrap().rows, [1, 2, 3, 4]);
}

const RESTORE: &str = "restore the original file and resume on the same stream with the same caller; a new stream starts at the first line, so submit only work you have confirmed is still needed";

#[test]
fn call_each_resumes_past_a_spent_line_without_rerunning_it() {
    let (place, url, _peer) = stream_place();
    let file = "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 0}\n{\"arg\": 4}\n{\"arg\": 5}\n";
    assert_eq!(call_each(&url, (5, 6), file), Ok(1));
    assert_eq!(place.lock().unwrap().rows, [1, 2]);
    assert_eq!(call_each(&url, (5, 6), file), Ok(0));
    let place = place.lock().unwrap();
    assert_eq!(place.rows, [1, 2, 4, 5]);
    assert_eq!(place.ran, [0, 1, 2, 3, 4]);
}

#[test]
fn call_each_refuses_a_changed_or_short_file_and_resumes_the_restored_one() {
    let (place, url, _peer) = stream_place();
    let original = "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 3}\n";
    assert_eq!(call_each(&url, (5, 6), original), Ok(0));
    let sent = place.lock().unwrap().deadlines.len();
    assert_eq!(
        call_each(
            &url,
            (5, 6),
            "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 9}\n{\"arg\": 4}\n"
        ),
        Err(format!(
            "line 3 differs from the line that ran on this stream; {RESTORE}"
        ))
    );
    assert_eq!(place.lock().unwrap().deadlines.len(), sent + 1);
    assert_eq!(
        call_each(&url, (5, 6), "{\"arg\": 1}\n{\"arg\": 2}\n"),
        Err(format!(
            "the stream's latest position is 2, past this file's 2 lines; {RESTORE}"
        ))
    );
    assert_eq!(place.lock().unwrap().deadlines.len(), sent + 1);
    assert_eq!(place.lock().unwrap().rows, [1, 2, 3]);

    assert_eq!(
        call_each(&url, (5, 6), &format!("{original}{{\"arg\": 4}}\n")),
        Ok(0)
    );
    let place = place.lock().unwrap();
    assert_eq!(place.rows, [1, 2, 3, 4]);
    assert_eq!(place.ran, [0, 1, 2, 3]);
}

#[test]
fn call_each_on_a_new_stream_applies_the_whole_file_again() {
    let (place, url, _peer) = stream_place();
    assert_eq!(
        call_each(&url, (5, 6), "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 3}\n"),
        Ok(0)
    );
    assert_eq!(
        call_each(
            &url,
            (5, 7),
            "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 9}\n{\"arg\": 4}\n"
        ),
        Ok(0)
    );
    assert_eq!(place.lock().unwrap().rows, [1, 2, 3, 1, 2, 9, 4]);
}

#[test]
fn call_each_refuses_lost_history_without_submitting_more_work() {
    let (place, url, _peer) = stream_place();
    let file = "{\"arg\": 1}\n{\"arg\": 2}\n{\"arg\": 3}\n";
    assert_eq!(call_each(&url, (5, 6), file), Ok(0));
    let sent = {
        let mut place = place.lock().unwrap();
        place.latest.remove(&(5, 6));
        place.evicted.insert((5, 6));
        place.deadlines.len()
    };
    assert_eq!(
        call_each(&url, (5, 6), file),
        Err(
            "line 1: this stream's progress can no longer be recovered; check what committed before submitting more work"
                .into()
        )
    );
    let place = place.lock().unwrap();
    assert_eq!(place.deadlines.len(), sent + 1);
    assert_eq!(place.rows, [1, 2, 3]);
    assert_eq!(place.ran, [0, 1, 2]);
}

#[test]
fn call_and_mcp_reject_invalid_settings_before_connecting() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("ws://{}/place", listener.local_addr().unwrap());
    let stack = "build.stack.reserve_bytes=16777216";
    let build_only = "--set build.stack.reserve_bytes is fixed at build time. Pass it to `hirsel build` when building the executable.";
    for command in ["call", "mcp"] {
        let numeric = "cli.call_timeout_ms requires a u64 in milliseconds";
        let cases: &[(&[&str], &str)] = &[
            (&["cli.call_timeout_ms"], "--set requires KEY=VALUE"),
            (&[stack], build_only),
            (&["cli.timeout=10", stack], build_only),
            (
                &[stack, "a.unknown=1"],
                "unknown setting for this command: a.unknown",
            ),
            (&[stack, "cli.call_timeout_ms=-1"], numeric),
            (
                &[stack, stack],
                "build.stack.reserve_bytes: repeated setting",
            ),
            (
                &["cli.timeout=10"],
                "unknown setting for this command: cli.timeout",
            ),
            (&["cli.call_timeout_ms="], numeric),
            (&["cli.call_timeout_ms=-1"], numeric),
            (
                &["cli.call_timeout_ms=0"],
                "cli.call_timeout_ms: 0 is outside",
            ),
            (
                &["cli.call_timeout_ms=18446744073709551615"],
                "cli.call_timeout_ms: 18446744073709551615 is outside",
            ),
            (
                &["cli.call_timeout_ms=10000", "cli.call_timeout_ms=20000"],
                "cli.call_timeout_ms: repeated setting",
            ),
        ];
        for &(values, error) in cases {
            let result = std::process::Command::new(driver())
                .env("TEST_CREDENTIAL", "aa")
                .args([
                    command,
                    "--url",
                    &url,
                    "--credential-env",
                    "TEST_CREDENTIAL",
                ])
                .args(values.iter().flat_map(|&value| ["--set", value]))
                .output()
                .unwrap();
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock,
                "{command} {values:?}"
            );
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(
                !result.status.success() && stderr.contains(error),
                "{command} {values:?}: {stderr}"
            );
        }
    }
}

fn mcp_put(cmd: &mut std::process::Command) -> std::process::Child {
    use std::process::Stdio;

    let mut child = cmd
        .env("TEST_CREDENTIAL", "aa")
        .args(["--credential-env", "TEST_CREDENTIAL", "--allow", "m/put"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.as_mut().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":"m.put","arguments":{"arg":7}}})
    )
    .unwrap();
    child
}

#[test]
fn call_and_mcp_send_one_deadline_and_report_missing_replies() {
    use std::io::{BufRead, BufReader};
    use std::process::Command;
    use std::sync::{Arc, mpsc};

    for command in ["call", "mcp"] {
        for (setting, deadline) in [(None, 30_000), (Some(10_000), 10_000), (Some(500), 500)] {
            let place = Arc::default();
            let (url, peer) = serve_stream_place(Arc::clone(&place), None);
            let mut cmd = Command::new(driver());
            cmd.args([command, "--url", &format!("{url}place?from=test")]);
            if command == "call" {
                cmd.args(["--set", "build.place_timeout_ms=7500"]);
            }
            if let Some(ms) = setting {
                cmd.args(["--set", &format!("cli.call_timeout_ms={ms}")]);
            }
            let timeout = deadline == 500;
            let (tx, _rx) = mpsc::channel();
            if timeout {
                place.lock().unwrap().withhold = Some(tx);
            }
            let fate: Value = if command == "call" {
                let output = cmd.args(["--", "m/put", "--arg", "7"]).output().unwrap();
                assert_eq!(
                    output.status.code(),
                    Some(i32::from(timeout)),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                serde_json::from_slice(&output.stdout).unwrap()
            } else {
                let mut child = mcp_put(&mut cmd);
                let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
                let reply: Value = serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap();
                assert!(child.wait().unwrap().success());
                assert!(replies.next().is_none());
                assert_eq!(reply["result"]["isError"], timeout, "{reply}");
                let fate = &reply["result"]["structuredContent"];
                if timeout {
                    assert!(
                        fate["guidance"]
                            .as_str()
                            .unwrap()
                            .contains("Read the Place")
                    );
                }
                fate.clone()
            };
            drop(peer);
            let place = place.lock().unwrap();
            assert_eq!(place.deadlines, [deadline], "{command}");
            assert_eq!(place.rows, [7]);
            if timeout {
                assert_eq!(fate["tag"], "LocallyUnknown", "{fate}");
                assert_eq!(fate["reason"], "timed out waiting for the server", "{fate}");
            } else {
                assert_eq!(fate["tag"], "Returned", "{fate}");
            }
        }
    }
}

#[test]
fn mcp_cancel_closes_the_sent_call_without_a_reply_or_retry() {
    use std::process::Command;
    use std::sync::{Arc, mpsc};

    let place = Arc::default();
    let (url, peer) = serve_stream_place(Arc::clone(&place), None);
    let (tx, events) = mpsc::channel();
    place.lock().unwrap().withhold = Some(tx);
    let mut child = mcp_put(Command::new(driver()).args([
        "mcp",
        "--url",
        &format!("{url}place?from=test"),
        "--set",
        "cli.call_timeout_ms=10000",
    ]));
    let mut input = child.stdin.take().unwrap();
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}})
    )
    .unwrap();
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    writeln!(input, "{}", json!({"jsonrpc":"2.0","id":2,"method":"ping"})).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({"jsonrpc":"2.0","id":2,"result":{}})
    );
    drop(peer);
    let place = place.lock().unwrap();
    assert_eq!(place.deadlines, [10_000]);
    assert_eq!(place.rows, [7]);
}

#[test]
fn place_url_parses_and_projects_manifest_in_sealed_hirsel() {
    let url = Url::parse("wss://[2001:db8::1]:8443/place/v1/?token=abc").unwrap();
    assert!(url.secure());
    let addr = url.address();
    assert_eq!(addr.host, "[2001:db8::1]");
    assert_eq!(addr.port, 8443);
    assert_eq!(addr.path, "/place/v1/?token=abc");
    assert_eq!(
        url.manifest(),
        "https://[2001:db8::1]:8443/place/v1/manifest.json"
    );

    let ws = Url::parse("ws://localhost?x=1").unwrap();
    assert!(!ws.secure());
    assert_eq!(ws.address().port, 80);
    assert_eq!(ws.address().path, "/?x=1");
    assert_eq!(ws.manifest(), "http://localhost:80/manifest.json");

    assert_eq!(
        Url::parse("ws://user@localhost").unwrap_err().to_string(),
        "the Place URL cannot contain user information"
    );
    assert_eq!(
        Url::parse("http://localhost").unwrap_err().to_string(),
        "--url expects a ws:// or wss:// Place URL, got `http://localhost`"
    );
    assert_eq!(
        Url::parse("ws://localhost:99999").unwrap_err().to_string(),
        "--url has a bad port `99999`"
    );
    assert_eq!(
        Url::parse("ws://").unwrap_err().to_string(),
        "--url has no host: `ws://`"
    );
    assert_eq!(
        Url::parse("ws://localhost/#frag").unwrap_err().to_string(),
        "invalid Place URL"
    );
}
