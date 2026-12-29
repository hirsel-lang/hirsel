// The header module is copied from rust-yamux 0.14.1 (MIT/Apache-2.0).
// rust-yamux keeps frame::header private at its crate root, so this workload
// uses the pinned module as the direct header benchmark shim.
mod rust_header {
    include!("third_party/rust-yamux/header.rs");
}

use futures::io::{AsyncRead, AsyncWrite};
use futures::task::noop_waker_ref;
use std::sync::Mutex;
use std::{
    collections::VecDeque,
    env,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Instant,
};

struct Carrier {
    input: Arc<Mutex<VecDeque<u8>>>,
    output: Option<Arc<Mutex<VecDeque<u8>>>>,
}

impl AsyncRead for Carrier {
    fn poll_read(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        out: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let mut input = self.input.lock().unwrap();
        let n = out.len().min(input.len());
        for byte in &mut out[..n] {
            *byte = input.pop_front().unwrap();
        }
        if n == 0 {
            Poll::Pending
        } else {
            Poll::Ready(Ok(n))
        }
    }
}

impl AsyncWrite for Carrier {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if let Some(output) = &self.output {
            output.lock().unwrap().extend(bytes.iter().copied());
        }
        Poll::Ready(Ok(bytes.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_close(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

fn touch_pinned_yamux() {
    let mut cfg = yamux::Config::default();
    cfg.set_max_num_streams(1024);
    let input = Arc::new(Mutex::new(VecDeque::new()));
    let mut conn = yamux::Connection::new(
        Carrier {
            input,
            output: None,
        },
        cfg,
        yamux::Mode::Client,
    );
    let mut cx = Context::from_waker(noop_waker_ref());
    let stream = match conn.poll_new_outbound(&mut cx) {
        Poll::Ready(Ok(stream)) => stream,
        other => panic!("pinned yamux did not open a stream: {other:?}"),
    };
    assert_eq!(stream.id().val(), 1);
}

fn set_flags<T>(mut h: rust_header::Header<T>, flags: u16) -> rust_header::Header<T>
where
    T: rust_header::HasSyn + rust_header::HasAck + rust_header::HasFin + rust_header::HasRst,
{
    if flags & 1 != 0 {
        h.syn();
    }
    if flags & 2 != 0 {
        h.ack();
    }
    if flags & 4 != 0 {
        h.fin();
    }
    if flags & 8 != 0 {
        h.rst();
    }
    h
}

fn encode_header(kind: u8, flags: u16, id: u32, value: u32) -> [u8; 12] {
    match kind {
        0 => rust_header::encode(&set_flags(
            rust_header::Header::data(rust_header::StreamId::new(id), value),
            flags,
        )),
        1 => rust_header::encode(&set_flags(
            rust_header::Header::window_update(rust_header::StreamId::new(id), value),
            flags,
        )),
        2 => {
            let mut h = rust_header::Header::ping(value);
            if flags & 1 != 0 {
                h.syn();
            }
            if flags & 2 != 0 {
                h.ack();
            }
            rust_header::encode(&h)
        }
        3 => rust_header::encode(&rust_header::Header::term()),
        _ => unreachable!(),
    }
}

fn decode_header(bytes: &[u8]) -> (u8, u16, u32, u32) {
    let raw: &[u8; 12] = bytes.try_into().expect("header length");
    let h = rust_header::decode(raw).expect("valid header");
    (
        h.tag() as u8,
        h.flags().val(),
        h.stream_id().val(),
        h.len().val(),
    )
}

fn mix(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc = acc.wrapping_mul(31).wrapping_add(b as u64);
    }
    acc
}

fn load(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path)
}

fn run_headers(path: &Path, passes: u64) -> io::Result<(u64, u64)> {
    let data = load(path)?;
    let mut digest = 0u64;
    let count = data.len() / 12;
    for _ in 0..passes {
        for chunk in data.chunks_exact(12) {
            let (kind, flags, id, value) = decode_header(chunk);
            digest = mix(digest, &encode_header(kind, flags, id, value));
        }
    }
    Ok((count as u64 * passes, digest))
}

fn run_receive_connection(data: &[u8], passes: u64) -> io::Result<(u64, u64)> {
    let waker = noop_waker_ref();
    let mut digest = 0u64;
    let mut frames = 0u64;
    for _ in 0..passes {
        let input = Arc::new(Mutex::new(VecDeque::new()));
        let mut cfg = yamux::Config::default();
        cfg.set_max_num_streams(1024);
        let mut conn = yamux::Connection::new(
            Carrier {
                input: input.clone(),
                output: None,
            },
            cfg,
            yamux::Mode::Server,
        );
        let mut streams: std::collections::HashMap<u32, yamux::Stream> =
            std::collections::HashMap::new();
        let mut cx = Context::from_waker(waker);
        let mut at = 0usize;
        while at < data.len() {
            let n = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            at += 4;
            let frame = &data[at..at + n];
            at += n;
            let (_, flags, id, len) = decode_header(&frame[..12]);
            input.lock().unwrap().extend(frame.iter().copied());
            loop {
                match conn.poll_next_inbound(&mut cx) {
                    Poll::Ready(Some(Ok(stream))) => {
                        streams.insert(stream.id().val(), stream);
                    }
                    Poll::Ready(Some(Err(error))) => {
                        return Err(io::Error::other(format!("yamux receive: {error}")))
                    }
                    Poll::Ready(None) | Poll::Pending => break,
                }
            }
            if let Some(stream) = streams.get_mut(&id) {
                let mut body = vec![0u8; len as usize];
                let mut got = 0usize;
                while got < body.len() {
                    match Pin::new(&mut *stream).poll_read(&mut cx, &mut body[got..]) {
                        Poll::Ready(Ok(0)) => {
                            return Err(io::Error::new(
                                io::ErrorKind::UnexpectedEof,
                                "yamux body ended",
                            ))
                        }
                        Poll::Ready(Ok(n)) => got += n,
                        Poll::Ready(Err(error)) => return Err(error),
                        Poll::Pending => {
                            return Err(io::Error::new(
                                io::ErrorKind::WouldBlock,
                                "yamux body pending",
                            ))
                        }
                    }
                }
                if body.as_slice() != &frame[12..] {
                    return Err(io::Error::other("yamux body changed"));
                }
                if flags & 4 != 0 {
                    let mut eof = [0u8; 1];
                    match Pin::new(&mut *stream).poll_read(&mut cx, &mut eof) {
                        Poll::Ready(Ok(0)) => {}
                        other => {
                            return Err(io::Error::other(format!("yamux FIN mismatch: {other:?}")))
                        }
                    }
                }
            } else if len != 0 {
                return Err(io::Error::other(format!(
                    "yamux data before SYN id={id} flags={flags} streams={}",
                    streams.len()
                )));
            }
            digest = digest.wrapping_add(id as u64).rotate_left(5) ^ len as u64;
            digest = mix(digest, &frame[12..]);
            frames += 1;
        }
    }
    Ok((frames, digest))
}

fn drain_connection(
    conn: &mut yamux::Connection<Carrier>,
    cx: &mut Context<'_>,
    streams: &mut std::collections::HashMap<u32, yamux::Stream>,
) -> io::Result<()> {
    loop {
        match conn.poll_next_inbound(cx) {
            Poll::Ready(Some(Ok(stream))) => {
                streams.insert(stream.id().val(), stream);
            }
            Poll::Ready(Some(Err(error))) => {
                return Err(io::Error::other(format!("yamux send receive: {error}")))
            }
            Poll::Ready(None) | Poll::Pending => return Ok(()),
        }
    }
}

fn write_stream(
    conn: &mut yamux::Connection<Carrier>,
    stream: &mut yamux::Stream,
    body: &[u8],
    cx: &mut Context<'_>,
    streams: &mut std::collections::HashMap<u32, yamux::Stream>,
) -> io::Result<()> {
    let mut at = 0usize;
    while at < body.len() {
        match Pin::new(&mut *stream).poll_write(cx, &body[at..]) {
            Poll::Ready(Ok(0)) => {
                return Err(io::Error::new(io::ErrorKind::WriteZero, "yamux write stopped"))
            }
            Poll::Ready(Ok(n)) => at += n,
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => drain_connection(conn, cx, streams)?,
        }
    }
    drain_connection(conn, cx, streams)
}

fn close_stream(
    conn: &mut yamux::Connection<Carrier>,
    stream: &mut yamux::Stream,
    cx: &mut Context<'_>,
    streams: &mut std::collections::HashMap<u32, yamux::Stream>,
) -> io::Result<()> {
    loop {
        match Pin::new(&mut *stream).poll_close(cx) {
            Poll::Ready(Ok(())) => return drain_connection(conn, cx, streams),
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => drain_connection(conn, cx, streams)?,
        }
    }
}

fn read_stream(
    conn: &mut yamux::Connection<Carrier>,
    stream: &mut yamux::Stream,
    body: &mut [u8],
    cx: &mut Context<'_>,
    streams: &mut std::collections::HashMap<u32, yamux::Stream>,
) -> io::Result<()> {
    let mut at = 0usize;
    while at < body.len() {
        match Pin::new(&mut *stream).poll_read(cx, &mut body[at..]) {
            Poll::Ready(Ok(0)) => {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "yamux read stopped"))
            }
            Poll::Ready(Ok(n)) => at += n,
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => drain_connection(conn, cx, streams)?,
        }
    }
    Ok(())
}

fn run_send_connection(data: &[u8], passes: u64) -> io::Result<(u64, u64)> {
    #[derive(Clone, Copy)]
    struct Record {
        start: usize,
        n: usize,
        flags: u16,
        id: u32,
        len: u32,
    }

    let mut records = Vec::new();
    let mut groups = Vec::<Vec<usize>>::new();
    let mut group_by_id = std::collections::HashMap::new();
    let mut at = 0usize;
    while at < data.len() {
        let n = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let start = at;
        let (_, flags, id, len) = decode_header(&data[start..start + n][..12]);
        let index = records.len();
        records.push(Record {
            start,
            n,
            flags,
            id,
            len,
        });
        if flags & 1 != 0 {
            let group = groups.len();
            groups.push(vec![index]);
            group_by_id.insert(id, group);
        } else {
            groups[*group_by_id
                .get(&id)
                .ok_or_else(|| io::Error::other(format!("yamux source stream missing {id}")))?]
                .push(index);
        }
        at += n;
    }

    let waker = noop_waker_ref();
    let mut digest = 0u64;
    let mut frames = 0u64;
    for _ in 0..passes {
        let a_to_b = Arc::new(Mutex::new(VecDeque::new()));
        let b_to_a = Arc::new(Mutex::new(VecDeque::new()));
        let mut cfg_a = yamux::Config::default();
        cfg_a.set_max_num_streams(1024);
        let mut cfg_b = yamux::Config::default();
        cfg_b.set_max_num_streams(1024);
        let mut sender = yamux::Connection::new(
            Carrier {
                input: b_to_a.clone(),
                output: Some(a_to_b.clone()),
            },
            cfg_a,
            yamux::Mode::Client,
        );
        let mut receiver = yamux::Connection::new(
            Carrier {
                input: a_to_b,
                output: Some(b_to_a),
            },
            cfg_b,
            yamux::Mode::Server,
        );
        let mut inbound = std::collections::HashMap::new();
        let mut sender_inbound = std::collections::HashMap::new();
        let mut cx = Context::from_waker(waker);

        for group in &groups {
            let first = records[group[0]];
            let stream = match sender.poll_new_outbound(&mut cx) {
                Poll::Ready(Ok(stream)) => stream,
                Poll::Ready(Err(error)) => return Err(io::Error::other(format!("yamux open: {error}"))),
                Poll::Pending => return Err(io::Error::other("yamux open backlog")),
            };
            if stream.id().val() != first.id {
                return Err(io::Error::other("yamux opened stream id changed"));
            }
            let mut sender_stream = stream;
            match Pin::new(&mut sender_stream).poll_write(&mut cx, &[]) {
                Poll::Ready(Ok(0)) => {}
                other => return Err(io::Error::other(format!("yamux open write: {other:?}"))),
            }
            drain_connection(&mut sender, &mut cx, &mut sender_inbound)?;
            drain_connection(&mut receiver, &mut cx, &mut inbound)?;
            let mut receiver_stream = inbound
                .remove(&first.id)
                .ok_or_else(|| io::Error::other("yamux inbound stream missing"))?;

            for &index in &group[1..] {
                let record = records[index];
                let frame = &data[record.start..record.start + record.n];
                let body = &frame[12..];
                write_stream(
                    &mut sender,
                    &mut sender_stream,
                    body,
                    &mut cx,
                    &mut sender_inbound,
                )?;
                drain_connection(&mut receiver, &mut cx, &mut inbound)?;
                let mut got = vec![0u8; record.len as usize];
                read_stream(
                    &mut receiver,
                    &mut receiver_stream,
                    &mut got,
                    &mut cx,
                    &mut inbound,
                )?;
                if got != body {
                    return Err(io::Error::other("yamux sent body changed"));
                }
                if record.flags & 4 != 0 {
                    close_stream(&mut sender, &mut sender_stream, &mut cx, &mut sender_inbound)?;
                    drain_connection(&mut receiver, &mut cx, &mut inbound)?;
                    let mut eof = [0u8; 1];
                    match Pin::new(&mut receiver_stream).poll_read(&mut cx, &mut eof) {
                        Poll::Ready(Ok(0)) => {}
                        other => {
                            return Err(io::Error::other(format!("yamux sent FIN mismatch: {other:?}")))
                        }
                    }
                    close_stream(&mut receiver, &mut receiver_stream, &mut cx, &mut inbound)?;
                    drain_connection(&mut sender, &mut cx, &mut sender_inbound)?;
                    break;
                }
            }
        }

        for record in &records {
            let frame = &data[record.start..record.start + record.n];
            digest = digest.wrapping_add(record.id as u64).rotate_left(5) ^ record.len as u64;
            digest = mix(digest, &frame[12..]);
            frames += 1;
        }
    }
    Ok((frames, digest))
}

fn row_path(row: &str) -> &'static str {
    match row {
        "headers" => "headers.bin",
        "receive-16" | "send-16" => "frames-16.bin",
        "receive-1024" | "send-1024" => "frames-1024.bin",
        "receive-64k" | "send-64k" => "frames-64k.bin",
        "receive-large" | "send-large" => "frames-large.bin",
        "receive-short" | "send-short" => "frames-short.bin",
        _ => panic!("unknown row {row}"),
    }
}

fn toggle(path: Option<&Path>, on: bool) -> io::Result<()> {
    let Some(dir) = path else {
        return Ok(());
    };
    let ctl = dir.join("perf.ctl");
    let ack = dir.join("perf.ack");
    let mut out = OpenOptions::new().write(true).open(ctl)?;
    out.write_all(if on { b"enable\n" } else { b"disable\n" })?;
    out.flush()?;
    let mut input = OpenOptions::new().read(true).open(ack)?;
    let mut got = [0u8; 4];
    input.read_exact(&mut got)?;
    if &got != b"ack\n" {
        return Err(io::Error::other("bad perf acknowledgement"));
    }
    Ok(())
}

fn parse_perf(args: &[String]) -> Option<&Path> {
    if args.len() >= 4 && args[2] == "--perf-fifo" {
        Some(Path::new(&args[3]))
    } else {
        None
    }
}

fn main() -> io::Result<()> {
    touch_pinned_yamux();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("check") {
        let dir = Path::new(args.get(1).map(String::as_str).unwrap_or("."));
        for row in [
            "headers",
            "receive-16",
            "receive-1024",
            "receive-64k",
            "receive-large",
            "receive-short",
            "send-16",
            "send-1024",
            "send-large",
            "send-short",
        ] {
        let (units, digest) = if row == "headers" {
                run_headers(&dir.join(row_path(row)), 1)?
            } else if row.starts_with("receive-") {
                run_receive_connection(&load(&dir.join(row_path(row)))?, 1)?
            } else {
                run_send_connection(&load(&dir.join(row_path(row)))?, 1)?
            };
            println!("{row} {units} {digest:016x}");
        }
        return Ok(());
    }
    if args.first().map(String::as_str) != Some("run") || args.len() < 3 {
        eprintln!("usage: peer run ROW PASSES [--perf-fifo DIR]");
        std::process::exit(2);
    }
    let row = &args[1];
    let passes: u64 = args[2].parse().expect("passes");
    let dir = Path::new(".");
    let perf = parse_perf(&args);
    toggle(perf, true)?;
    let start = Instant::now();
    let (units, digest) = if row == "headers" {
        run_headers(&dir.join(row_path(row)), passes)?
    } else if row.starts_with("receive-") {
        run_receive_connection(&load(&dir.join(row_path(row)))?, passes)?
    } else {
        run_send_connection(&load(&dir.join(row_path(row)))?, passes)?
    };
    let elapsed = start.elapsed().as_nanos();
    toggle(perf, false)?;
    println!("{{\"row\":\"{row}\",\"units\":{units},\"digest\":\"{digest:016x}\",\"kernel_ns\":{elapsed}}}");
    Ok(())
}
