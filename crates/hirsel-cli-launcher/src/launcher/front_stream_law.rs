use super::*;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};

const LOCAL: &str = "127.0.0.1:0";
const PROXY_DATA: &[u8] = b"\r\n\r\n\0\r\nQUIT\n\x21\x11\0\x0c\xc0\0\x02\x01\xc0\0\x02\x02\x09\x29\x01\xbb\0\x01\0\0\x21\x12\xa4\x42abcdefghijkl";

fn stream_serve(candidate: Option<u64>) -> Serve {
    let mut fields = serve(0, candidate);
    fields.room = ServingRoom::Required(ResolvedRoom::Process);
    fields
}

fn bind_pair(rig: &mut Rig, http: &str) -> (String, SocketAddr) {
    let bind = Request::Bind(group(), http.into(), LOCAL.into());
    let bound = rig.ask(bind.clone());
    let [Event::Bound(owner, address, stream)] = bound.as_slice() else {
        panic!("{bound:?}");
    };
    assert_eq!(owner, &group());
    assert_eq!(address.is_empty(), http.is_empty());
    assert_ne!(address, stream);
    let stream: SocketAddr = stream.parse().unwrap();
    assert!(stream.ip().is_loopback() && stream.port() != 0);
    assert_eq!(rig.ask(bind), bound);
    (address.clone(), stream)
}

#[test]
fn binding_is_atomic_loopback_only_and_owned_by_one_incarnation() {
    let mut rig = rig(&[SINGLE]);
    let probe = TcpListener::bind(LOCAL).unwrap();
    let address = probe.local_addr().unwrap().to_string();
    drop(probe);
    for stream in [
        "0.0.0.0:0",
        "[::]:0",
        "192.0.2.1:1",
        "localhost:0",
        &address,
    ] {
        assert!(matches!(
            rig.ask(Request::Bind(group(), address.clone(), stream.into()))
                .as_slice(),
            [Event::BindFailed(..)]
        ));
        drop(TcpListener::bind(&address).unwrap());
    }
    let (_, stream) = bind_pair(&mut rig, "");
    let stale = Group {
        incarnation: 2,
        ..group()
    };
    for request in [
        Request::Bind(stale.clone(), String::new(), LOCAL.into()),
        Request::Bind(group(), stream.to_string(), String::new()),
        Request::Bind(group(), String::new(), "[::1]:0".into()),
    ] {
        assert!(matches!(
            rig.ask(request).as_slice(),
            [Event::BindFailed(..)]
        ));
    }
    let Request::Start(mut wrong) = launch(0, Mode::Serving(1, stream_serve(None))) else {
        unreachable!()
    };
    wrong.group = stale.clone();
    assert_eq!(
        rig.ask(Request::Start(wrong.clone())),
        [Event::Refused(wrong.child(), Refusal::UnknownGroup)]
    );
    rig.ask(Request::Close(stale));
    let _waiting = TcpStream::connect(stream).unwrap();
    assert_eq!(rig.until(|ev| !ev.is_empty()), [Event::Arrived(group())]);
    assert_eq!(rig.inventory().1, [group()]);
    assert_eq!(rig.ask(Request::Retire(group())), [Event::Retired(group())]);
    assert!(rig.inventory().1.is_empty());
    assert_eq!(
        rig.ask(launch(0, Mode::Serving(1, stream_serve(None)))),
        [Event::Refused(serving(1), Refusal::Retiring)]
    );
    assert_eq!(rig.ask(Request::Close(group())), [Event::Closed(group())]);
    assert!(TcpStream::connect(stream).is_err());
}

fn stream_client(stream: SocketAddr) -> TcpStream {
    let mut client = TcpStream::connect(stream).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    client.write_all(PROXY_DATA).unwrap();
    client
}

fn frame(socket: &mut UnixStream) -> Vec<u8> {
    let mut len = [0; 4];
    socket.read_exact(&mut len).unwrap();
    let mut body = vec![0; u32::from_le_bytes(len) as usize];
    socket.read_exact(&mut body).unwrap();
    body
}

fn serve_http(front: &mut UnixStream) {
    loop {
        let body = frame(front);
        let mut reader = Reader::new(&body);
        if reader.u32().unwrap() != 0 {
            continue;
        }
        let session = reader.u64().unwrap();
        let response = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nhttp";
        let mut reply = Writer(vec![]);
        reply.u32(3);
        reply.u32(1);
        reply.u64(session);
        reply.u64(response.len() as u64);
        reply.bytes(response);
        front
            .write_all(&(reply.0.len() as u32).to_le_bytes())
            .unwrap();
        front.write_all(&reply.0).unwrap();
        return;
    }
}

fn serving_process(mode: &str) {
    use hirsel_rt_host::{entry::*, host_file::Files, net::*};
    use hirsel_rt_kernel::{context, process::View, provider::IoError};
    let address = fs::read_to_string("stream")
        .unwrap()
        .parse::<SocketAddr>()
        .unwrap();
    let rule = if mode == "wrong" {
        "Listen 127.0.0.2/32 0-65535"
    } else {
        "Listen 127.0.0.1/32 0-65535"
    };
    let rules = [hirsel_core_net::RuleView::address(
        hirsel_core_net::Rule::parse(rule).unwrap(),
    )];
    let view = |text: &'static str| View {
        data: text.as_ptr(),
        len: text.len(),
    };
    let args = [view("--hirsel-wake"), view("--hirsel-generation=1")];
    let config = OsConfig {
        root_limit: 1 << 20,
        place: 1,
        args: args.as_ptr(),
        args_len: args.len(),
        grant_mask: if mode == "absent" {
            0
        } else {
            GrantKind::Net.bit()
        },
        net_rules: rules.as_ptr(),
        net_rules_len: rules.len(),
        stdout_fd: 1,
        stderr_fd: 2,
        target: view("test-target"),
        ..OsConfig::default()
    };
    // SAFETY: this dedicated child owns its startup descriptors and pins the run,
    // rule table and socket registry through the last call.
    unsafe {
        let owner = hirsel_core_os_process_new(&config);
        if mode != "serve" {
            assert!(owner.process.is_null());
            assert_eq!(
                owner.error,
                IoError::from_errno(if mode == "stale" {
                    libc::EINVAL
                } else {
                    libc::EACCES
                })
            );
            fs::write(mode, b"refused").unwrap();
            return;
        }
        assert!(!owner.process.is_null(), "{:?}", owner.error);
        assert!(std::env::var_os("HIRSEL_STREAM_LISTENER").is_none());
        let startup = (*owner.process).host_launch().unwrap();
        let mut control = UnixStream::from(startup.take_control().unwrap().unwrap());
        let mut front = UnixStream::from(startup.front.lock().unwrap().take().unwrap());
        for socket in [&front, &control] {
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
        }
        let run = hirsel_core_os_process_config(owner.process);
        let mut context = context::new(1 << 20);
        let mut files = Files::default();
        context.host_files = files.handle().into();
        context.run = run;
        let net = hirsel_core_entry_grant(run, GrantKind::Net as u8, 0);
        let listener = hirsel_core_host_listen(&mut context, net, 0, 0, 0x7f000001, 0, 16, 1);
        assert_eq!(listener.error, IoError::OK);
        assert_eq!(listener.port, address.port());
        write_frame(
            &mut control,
            &HostReply::Opened(PlaceReady {
                version: 0,
                store_hi: 0,
                store_lo: 0,
                release: vec![4; 32],
                ready_ns: 1,
                ingress_sockets: 8,
                read: vec![],
                describe: vec![],
            }),
        )
        .unwrap();
        front
            .write_all(&[8, 0, 0, 0, 23, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        assert_eq!(
            HostCommand::decode(&frame(&mut control)).unwrap(),
            HostCommand::StoreAccepted
        );
        let conn = hirsel_core_host_accept(&mut context, listener.value, 0, 0, 0, 2);
        assert_eq!(conn.error, IoError::OK);
        let mut client = TcpStream::from(duplicate(files.sockets.fd(conn.value)).unwrap());
        client.set_nonblocking(false).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut payload = vec![0; PROXY_DATA.len()];
        client.read_exact(&mut payload).unwrap();
        client.write_all(&payload).unwrap();
        if !Path::new("second").exists() {
            serve_http(&mut front);
        }
        assert_eq!(
            HostCommand::decode(&frame(&mut control)).unwrap(),
            HostCommand::Drain
        );
        hirsel_core_socket_drop(&mut context, listener.value);
        client.write_all(b"drained").unwrap();
        hirsel_core_socket_drop(&mut context, conn.value);
        hirsel_core_os_process_free(owner.process);
    }
}

#[test]
fn http_and_stream_share_a_place_and_preserve_backlog_across_drain() {
    const LAW: &str = "launcher::laws::front_stream::http_and_stream_share_a_place_and_preserve_backlog_across_drain";
    if let Ok(mode) = std::env::var("HIRSEL_LAW_STREAM") {
        return serving_process(&mode);
    }
    let script = format!(
        r#"export HIRSEL_LAW_STREAM="$(cat mode)"
if [ "$HIRSEL_LAW_STREAM" = stale ]; then export HIRSEL_STREAM_LISTENER=0:19; fi
exec "{}" --test-threads=1 --nocapture --exact {LAW}"#,
        std::env::current_exe().unwrap().display()
    );
    let mut rig = rig(&[&script]);
    let work = rig.work();
    fs::create_dir_all(work.join("catalog")).unwrap();
    let host = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_HOST").unwrap())
        .join("platform_main")
        .canonicalize()
        .unwrap();
    rig.launcher
        .supervise_ingress(
            host,
            work.clone(),
            None,
            vec![],
            super::super::ingress::WAKE_WAITERS,
        )
        .unwrap();
    let (http, stream) = bind_pair(&mut rig, LOCAL);
    fs::write(work.join("stream"), stream.to_string()).unwrap();
    for (generation, mode) in [(7, "wrong"), (8, "absent"), (9, "stale")] {
        fs::write(work.join("mode"), mode).unwrap();
        let child = serving(generation);
        rig.ask(launch(0, Mode::Serving(generation, stream_serve(None))));
        let events = rig.until(|e| ended(e, &child));
        assert_eq!(
            fs::read(work.join(mode)).unwrap_or_default(),
            b"refused",
            "{events:?}"
        );
        assert!(!events.iter().any(|e| matches!(e, Event::Placed(..))));
        rig.ask(Request::Acknowledge(child));
    }
    fs::write(work.join("mode"), "serve").unwrap();
    let mut first = stream_client(stream);
    assert_eq!(rig.until(|e| !e.is_empty()), [Event::Arrived(group())]);
    let mut web = TcpStream::connect(&http).unwrap();
    web.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    web.write_all(b"GET /held HTTP/1.1\r\nHost: local\r\n\r\n")
        .unwrap();
    assert!(rig.idle(Duration::from_millis(50)).is_empty());
    let start = |rig: &mut Rig, generation| {
        let child = serving(generation);
        let opened = |ev: &[Event]| {
            ev.iter()
                .any(|e| matches!(e, Event::Placed(c, HostReply::Opened(_)) if *c == child))
        };
        let initial = rig.ask(launch(0, Mode::Serving(generation, stream_serve(None))));
        if !opened(&initial) {
            rig.until(|ev| {
                assert!(!ended(ev, &child), "{ev:?}");
                opened(ev)
            });
        }
        rig.ask(Request::SelectServing(child.clone(), generation));
        rig.ask(Request::Command(child, HostCommand::StoreAccepted));
    };
    start(&mut rig, 1);
    let mut payload = vec![0; PROXY_DATA.len()];
    first.read_exact(&mut payload).unwrap();
    assert_eq!(payload, PROXY_DATA);
    web.set_nonblocking(true).unwrap();
    rig.until(|events| {
        assert!(!ended(events, &serving(1)), "{events:?}");
        web.peek(&mut [0]).is_ok()
    });
    web.set_nonblocking(false).unwrap();
    let expected = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nhttp";
    let mut response = vec![0; expected.len()];
    web.read_exact(&mut response).unwrap();
    assert_eq!(response, expected);
    assert_eq!(
        rig.ask(launch(0, Mode::Serving(2, stream_serve(Some(1))))),
        [Event::Refused(serving(2), Refusal::Held)]
    );
    let mut queued = stream_client(stream);
    rig.ask(Request::Command(serving(1), HostCommand::Drain));
    let mut done = [0; 7];
    first.read_exact(&mut done).unwrap();
    assert_eq!(&done, b"drained");
    let events = rig.until(|e| ended(e, &serving(1)));
    assert!(events.iter().any(|e| matches!(e, Event::Ended(c, End{status:Status::Code(0), readable:true, ..}) if c == &serving(1))), "{events:?}");
    rig.ask(Request::Acknowledge(serving(1)));
    fs::write(work.join("second"), []).unwrap();
    start(&mut rig, 2);
    queued.read_exact(&mut payload).unwrap();
    assert_eq!(payload, PROXY_DATA);
    rig.ask(Request::Stop(serving(2)));
    rig.until(|e| ended(e, &serving(2)));
    let _next = stream_client(stream);
    assert_eq!(rig.until(|e| !e.is_empty()), [Event::Arrived(group())]);
}
