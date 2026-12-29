// The header module is copied from rust-yamux 0.14.1 (MIT/Apache-2.0).
// rust-yamux keeps frame::header private at its crate root, so this workload
// uses the pinned module as the direct header benchmark shim.
mod rust_header {
    include!("third_party/rust-yamux/header.rs");
}

use futures::io::{AsyncRead, AsyncWrite};
use futures::task::noop_waker_ref;
use std::{
    cell::RefCell,
    env,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::Instant,
};

const HEADER_LEN: usize = 12;
const BATCH_LIMIT: usize = 16;

struct Pipe {
    bytes: Vec<u8>,
    at: usize,
    max_read: usize,
    record_wire: bool,
    recorded: Vec<u8>,
}

impl Pipe {
    fn new(max_read: usize, record_wire: bool) -> Self {
        Self {
            bytes: Vec::with_capacity(max_read.max(65536)),
            at: 0,
            max_read,
            record_wire,
            recorded: Vec::new(),
        }
    }

    #[inline]
    fn append(&mut self, data: &[u8]) {
        self.bytes.extend_from_slice(data);
        if self.record_wire {
            self.recorded.extend_from_slice(data);
        }
    }

    #[inline]
    fn unread(&self) -> usize {
        self.bytes.len() - self.at
    }

    #[inline]
    fn clear_buf(&mut self) {
        self.bytes.clear();
        self.at = 0;
    }

    #[inline]
    fn read_into(&mut self, out: &mut [u8]) -> usize {
        let avail = self.bytes.len() - self.at;
        let n = out.len().min(self.max_read).min(avail);
        if n > 0 {
            out[..n].copy_from_slice(&self.bytes[self.at..self.at + n]);
            self.at += n;
            if self.at == self.bytes.len() {
                self.bytes.clear();
                self.at = 0;
            }
        }
        n
    }
}

struct SliceReader<'a> {
    raw: &'a [u8],
    at: usize,
    end: usize,
    max_read: usize,
}

impl<'a> SliceReader<'a> {
    fn new(raw: &'a [u8], max_read: usize) -> Self {
        Self {
            raw,
            at: 0,
            end: 0,
            max_read,
        }
    }

    #[inline]
    fn expose(&mut self, new_end: usize) {
        self.end = new_end;
    }

    #[inline]
    fn read_into(&mut self, out: &mut [u8]) -> usize {
        let avail = self.end - self.at;
        let n = out.len().min(self.max_read).min(avail);
        if n > 0 {
            out[..n].copy_from_slice(&self.raw[self.at..self.at + n]);
            self.at += n;
        }
        n
    }
}

struct ReceiveCarrier<'a> {
    input: Rc<RefCell<SliceReader<'a>>>,
    output: Rc<RefCell<Pipe>>,
}

impl AsyncRead for ReceiveCarrier<'_> {
    #[inline]
    fn poll_read(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        out: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let n = self.input.borrow_mut().read_into(out);
        if n == 0 {
            Poll::Pending
        } else {
            Poll::Ready(Ok(n))
        }
    }
}

impl AsyncWrite for ReceiveCarrier<'_> {
    #[inline]
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.output.borrow_mut().append(bytes);
        Poll::Ready(Ok(bytes.len()))
    }

    #[inline]
    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    #[inline]
    fn poll_close(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

struct Carrier {
    input: Rc<RefCell<Pipe>>,
    output: Rc<RefCell<Pipe>>,
}

impl AsyncRead for Carrier {
    #[inline]
    fn poll_read(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        out: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let n = self.input.borrow_mut().read_into(out);
        if n == 0 {
            Poll::Pending
        } else {
            Poll::Ready(Ok(n))
        }
    }
}

impl AsyncWrite for Carrier {
    #[inline]
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.output.borrow_mut().append(bytes);
        Poll::Ready(Ok(bytes.len()))
    }

    #[inline]
    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    #[inline]
    fn poll_close(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[derive(Clone, Copy)]
struct RowSpec {
    file: &'static str,
    stream_count: usize,
    max_streams: usize,
    chunk_size: usize,
    varying_chunks: bool,
    drain_bytes: usize,
    is_send: bool,
    is_headers: bool,
}

fn row_spec(row: &str) -> RowSpec {
    match row {
        "headers" => RowSpec {
            file: "headers.bin",
            stream_count: 0,
            max_streams: 0,
            chunk_size: 12,
            varying_chunks: false,
            drain_bytes: 0,
            is_send: false,
            is_headers: true,
        },
        "receive-16" => RowSpec {
            file: "frames-16.bin",
            stream_count: 16,
            max_streams: 16,
            chunk_size: 1460,
            varying_chunks: false,
            drain_bytes: 65536,
            is_send: false,
            is_headers: false,
        },
        "receive-1024" => RowSpec {
            file: "frames-1024.bin",
            stream_count: 1024,
            max_streams: 1024,
            chunk_size: 4096,
            varying_chunks: true,
            drain_bytes: 524288,
            is_send: false,
            is_headers: false,
        },
        "receive-64k" => RowSpec {
            file: "frames-1024.bin",
            stream_count: 1024,
            max_streams: 1024,
            chunk_size: 65536,
            varying_chunks: false,
            drain_bytes: 524288,
            is_send: false,
            is_headers: false,
        },
        "receive-mtu" => RowSpec {
            file: "frames-1024.bin",
            stream_count: 1024,
            max_streams: 1024,
            chunk_size: 1460,
            varying_chunks: false,
            drain_bytes: 524288,
            is_send: false,
            is_headers: false,
        },
        "receive-large" => RowSpec {
            file: "frames-large.bin",
            stream_count: 1,
            max_streams: 1,
            chunk_size: 65536,
            varying_chunks: false,
            drain_bytes: 65536,
            is_send: false,
            is_headers: false,
        },
        "receive-short" => RowSpec {
            file: "frames-short.bin",
            stream_count: 1024,
            max_streams: 256,
            chunk_size: 4096,
            varying_chunks: false,
            drain_bytes: 4096,
            is_send: false,
            is_headers: false,
        },
        "send-16" => RowSpec {
            file: "frames-16.bin",
            stream_count: 16,
            max_streams: 16,
            chunk_size: 65536,
            varying_chunks: false,
            drain_bytes: 0,
            is_send: true,
            is_headers: false,
        },
        "send-1024" => RowSpec {
            file: "frames-1024.bin",
            stream_count: 1024,
            max_streams: 1024,
            chunk_size: 65536,
            varying_chunks: false,
            drain_bytes: 0,
            is_send: true,
            is_headers: false,
        },
        "send-mtu" => RowSpec {
            file: "frames-1024.bin",
            stream_count: 1024,
            max_streams: 1024,
            chunk_size: 1460,
            varying_chunks: false,
            drain_bytes: 0,
            is_send: true,
            is_headers: false,
        },
        "send-large" => RowSpec {
            file: "frames-large.bin",
            stream_count: 1,
            max_streams: 1,
            chunk_size: 65536,
            varying_chunks: false,
            drain_bytes: 0,
            is_send: true,
            is_headers: false,
        },
        "send-short" => RowSpec {
            file: "frames-short.bin",
            stream_count: 1024,
            max_streams: 256,
            chunk_size: 65536,
            varying_chunks: false,
            drain_bytes: 0,
            is_send: true,
            is_headers: false,
        },
        _ => panic!("unknown row {row}"),
    }
}

fn touch_pinned_yamux() {
    let mut cfg = yamux::Config::default();
    cfg.set_max_num_streams(1024);
    let input = Rc::new(RefCell::new(Pipe::new(65536, false)));
    let output = Rc::new(RefCell::new(Pipe::new(65536, false)));
    let mut conn = yamux::Connection::new(Carrier { input, output }, cfg, yamux::Mode::Client);
    let mut cx = Context::from_waker(noop_waker_ref());
    let stream = match conn.poll_new_outbound(&mut cx) {
        Poll::Ready(Ok(stream)) => stream,
        other => panic!("pinned yamux did not open a stream: {other:?}"),
    };
    assert_eq!(stream.id().val(), 1);
}

#[inline]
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

#[inline]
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

#[inline]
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

#[inline]
fn fold_header_output(digest: u64, encoded: &[u8; 12]) -> u64 {
    let lo = u64::from_le_bytes(encoded[0..8].try_into().unwrap());
    let hi = u32::from_le_bytes(encoded[8..12].try_into().unwrap()) as u64;
    (digest ^ lo).wrapping_add(hi)
}

#[derive(Clone, Copy, Default)]
struct StreamDigest {
    bytes: u64,
    first: u8,
    last: u8,
    sample: u64,
}

impl StreamDigest {
    #[inline]
    fn observe(&mut self, buf: &[u8]) {
        let n = buf.len() as u64;
        if n == 0 {
            return;
        }
        if self.bytes == 0 {
            self.first = buf[0];
        }
        self.last = buf[buf.len() - 1];
        let end = self.bytes + n;
        let mut pos = ((self.bytes + 4095) >> 12) << 12;
        while pos < end {
            let idx = (pos - self.bytes) as usize;
            self.sample = self.sample.wrapping_add(buf[idx] as u64).rotate_left(5);
            pos += 4096;
        }
        self.bytes = end;
    }
}

fn finish_pass_digest(mut digest: u64, stats: &[StreamDigest]) -> u64 {
    for (slot, st) in stats.iter().enumerate() {
        let id = (slot as u64) * 2 + 1;
        digest = digest.wrapping_add(id).rotate_left(5);
        digest = digest.wrapping_mul(31).wrapping_add(st.bytes);
        digest = digest.wrapping_mul(31).wrapping_add(st.first as u64);
        digest = digest.wrapping_mul(31).wrapping_add(st.last as u64);
        digest = (digest ^ st.sample).rotate_left(5);
    }
    digest
}

#[inline]
fn next_varying_chunk(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    17 + (((*state >> 32) % 4080) as usize)
}

#[derive(Clone, Copy)]
enum SendOp {
    Open(u32),
    Data {
        id: u32,
        offset: usize,
        len: usize,
        fin: bool,
    },
}

struct ParsedTrace {
    frame_count: u64,
    ops: Vec<SendOp>,
    expected_bodies: Vec<Vec<u8>>,
}

fn parse_trace(raw: &[u8], stream_count: usize) -> io::Result<ParsedTrace> {
    let mut ops = Vec::new();
    let mut expected_bodies = vec![Vec::new(); stream_count];
    let mut at = 0usize;
    let mut frame_count = 0u64;
    while at < raw.len() {
        if raw.len() - at < HEADER_LEN {
            return Err(io::Error::other("trace header is truncated"));
        }
        let (kind, flags, id, val) = decode_header(&raw[at..at + HEADER_LEN]);
        at += HEADER_LEN;
        frame_count += 1;
        if id == 0 || id % 2 == 0 {
            return Err(io::Error::other("trace stream id parity invalid"));
        }
        let slot = ((id - 1) / 2) as usize;
        if slot >= stream_count {
            return Err(io::Error::other("trace stream id out of range"));
        }
        if kind == 1 && (flags & 1) != 0 {
            ops.push(SendOp::Open(id));
        } else if kind == 0 {
            let len = val as usize;
            if raw.len() - at < len {
                return Err(io::Error::other("trace body is truncated"));
            }
            expected_bodies[slot].extend_from_slice(&raw[at..at + len]);
            ops.push(SendOp::Data {
                id,
                offset: at,
                len,
                fin: (flags & 4) != 0,
            });
            at += len;
        } else {
            return Err(io::Error::other("unexpected frame kind in trace"));
        }
    }
    Ok(ParsedTrace {
        frame_count,
        ops,
        expected_bodies,
    })
}

fn count_wire_frames(wire: &[u8]) -> io::Result<u64> {
    let mut at = 0usize;
    let mut frames = 0u64;
    while at < wire.len() {
        if wire.len() - at < HEADER_LEN {
            return Err(io::Error::other("emitted wire truncated at header"));
        }
        let (kind, _flags, _id, val) = decode_header(&wire[at..at + HEADER_LEN]);
        at += HEADER_LEN;
        frames += 1;
        if kind == 0 {
            let len = val as usize;
            if wire.len() - at < len {
                return Err(io::Error::other("emitted wire truncated at body"));
            }
            at += len;
        }
    }
    Ok(frames)
}

fn validate_headers(raw: &[u8]) -> io::Result<(u64, u64, u64)> {
    if raw.len() % HEADER_LEN != 0 {
        return Err(io::Error::other("header corpus is truncated"));
    }
    let count = (raw.len() / HEADER_LEN) as u64;
    let mut digest = 0u64;
    for (i, chunk) in raw.chunks_exact(HEADER_LEN).enumerate() {
        let (kind, flags, id, value) = decode_header(chunk);
        let encoded = encode_header(kind, flags, id, value);
        if encoded != chunk {
            return Err(io::Error::other("header round trip changed bytes"));
        }
        if (i & 63) == 0 {
            digest = fold_header_output(digest, &encoded);
        }
    }
    Ok((count, count, digest))
}

fn run_headers(raw: &[u8], passes: u64) -> io::Result<(u64, u64)> {
    let count = (raw.len() / HEADER_LEN) as u64;
    let mut digest = 0u64;
    for _ in 0..passes {
        for (i, chunk) in raw.chunks_exact(HEADER_LEN).enumerate() {
            let (kind, flags, id, value) = decode_header(chunk);
            let encoded = encode_header(kind, flags, id, value);
            let lo = u64::from_le_bytes(encoded[0..8].try_into().unwrap());
            let hi = u32::from_le_bytes(encoded[8..12].try_into().unwrap());
            let (lo, hi) = std::hint::black_box((lo, hi));
            if (i & 63) == 0 {
                digest = (digest ^ lo).wrapping_add(hi as u64);
            }
        }
    }
    Ok((count * passes, digest))
}

fn carrier_headers(raw: &[u8], passes: u64) -> io::Result<(u64, u64)> {
    let count = (raw.len() / HEADER_LEN) as u64;
    let mut digest = 0u64;
    for _ in 0..passes {
        for (i, chunk) in raw.chunks_exact(HEADER_LEN).enumerate() {
            if (i & 63) == 0 {
                let arr: &[u8; 12] = chunk.try_into().unwrap();
                digest = fold_header_output(digest, arr);
            }
        }
    }
    Ok((count * passes, digest))
}

fn drain_inbound_accept<T: AsyncRead + AsyncWrite + Unpin>(
    conn: &mut yamux::Connection<T>,
    cx: &mut Context<'_>,
    streams: &mut [Option<yamux::Stream>],
    open_slots: &mut Vec<usize>,
    send_ack: bool,
) -> io::Result<()> {
    loop {
        match conn.poll_next_inbound(cx) {
            Poll::Ready(Some(Ok(mut stream))) => {
                let id = stream.id().val();
                let slot = ((id - 1) / 2) as usize;
                if send_ack {
                    match Pin::new(&mut stream).poll_write(cx, &[]) {
                        Poll::Ready(Ok(0)) => {}
                        other => {
                            return Err(io::Error::other(format!("yamux ack write: {other:?}")))
                        }
                    }
                }
                streams[slot] = Some(stream);
                open_slots.push(slot);
            }
            Poll::Ready(Some(Err(error))) => {
                return Err(io::Error::other(format!("yamux inbound: {error}")))
            }
            Poll::Ready(None) | Poll::Pending => return Ok(()),
        }
    }
}

fn drain_connection_only(
    conn: &mut yamux::Connection<Carrier>,
    cx: &mut Context<'_>,
) -> io::Result<()> {
    loop {
        match conn.poll_next_inbound(cx) {
            Poll::Ready(Some(Ok(_))) => {
                return Err(io::Error::other("unexpected inbound stream on sender"))
            }
            Poll::Ready(Some(Err(error))) => {
                return Err(io::Error::other(format!("yamux sender poll: {error}")))
            }
            Poll::Ready(None) | Poll::Pending => return Ok(()),
        }
    }
}

fn read_stream_available(
    stream: &mut yamux::Stream,
    cx: &mut Context<'_>,
    read_buf: &mut [u8; 16384],
    st: &mut StreamDigest,
    mut verify_buf: Option<&mut Vec<u8>>,
) -> io::Result<bool> {
    loop {
        match Pin::new(&mut *stream).poll_read(cx, read_buf) {
            Poll::Ready(Ok(0)) => return Ok(true),
            Poll::Ready(Ok(n)) => {
                let slice = &read_buf[..n];
                st.observe(slice);
                if let Some(ref mut vb) = verify_buf {
                    vb.extend_from_slice(slice);
                }
            }
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => return Ok(false),
        }
    }
}

fn close_stream_now<T: AsyncRead + AsyncWrite + Unpin>(
    conn: &mut yamux::Connection<T>,
    stream: &mut yamux::Stream,
    cx: &mut Context<'_>,
    streams: &mut [Option<yamux::Stream>],
    open_slots: &mut Vec<usize>,
    send_ack: bool,
) -> io::Result<()> {
    loop {
        match Pin::new(&mut *stream).poll_close(cx) {
            Poll::Ready(Ok(())) => return Ok(()),
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => {
                drain_inbound_accept(conn, cx, streams, open_slots, send_ack)?;
            }
        }
    }
}

fn run_receive_pass(
    raw: &[u8],
    spec: RowSpec,
    read_buf: &mut [u8; 16384],
    expected: Option<&[Vec<u8>]>,
) -> io::Result<(u64, u64)> {
    let waker = noop_waker_ref();
    let mut cx = Context::from_waker(waker);
    let verify = expected.is_some();

    let input = Rc::new(RefCell::new(SliceReader::new(raw, spec.chunk_size)));
    let output = Rc::new(RefCell::new(Pipe::new(65536, verify)));
    let mut cfg = yamux::Config::default();
    cfg.set_max_num_streams(spec.max_streams);
    let mut conn = yamux::Connection::new(
        ReceiveCarrier {
            input: input.clone(),
            output: output.clone(),
        },
        cfg,
        yamux::Mode::Server,
    );

    let mut streams: Vec<Option<yamux::Stream>> = (0..spec.stream_count).map(|_| None).collect();
    let mut open_slots: Vec<usize> = Vec::with_capacity(spec.max_streams.min(spec.stream_count));
    let mut stats = vec![StreamDigest::default(); spec.stream_count];
    let mut got_bodies: Vec<Vec<u8>> = if verify {
        (0..spec.stream_count).map(|_| Vec::new()).collect()
    } else {
        Vec::new()
    };

    let mut chunk_state = 0x59414d58_1024u64;
    let mut at = 0usize;
    let mut fed_since_drain = 0usize;
    let mut closed_count = 0usize;

    while at < raw.len() {
        let step = if spec.varying_chunks {
            next_varying_chunk(&mut chunk_state)
        } else {
            spec.chunk_size
        };
        let end = (at + step).min(raw.len());
        input.borrow_mut().expose(end);
        fed_since_drain += end - at;
        at = end;

        drain_inbound_accept(&mut conn, &mut cx, &mut streams, &mut open_slots, false)?;
        output.borrow_mut().clear_buf();

        if fed_since_drain >= spec.drain_bytes || at == raw.len() {
            fed_since_drain = 0;
            let mut idx = 0usize;
            while idx < open_slots.len() {
                let slot = open_slots[idx];
                let mut stream = streams[slot].take().unwrap();
                let vb = if verify {
                    Some(&mut got_bodies[slot])
                } else {
                    None
                };
                let eof = read_stream_available(&mut stream, &mut cx, read_buf, &mut stats[slot], vb)?;
                if eof {
                    close_stream_now(
                        &mut conn,
                        &mut stream,
                        &mut cx,
                        &mut streams,
                        &mut open_slots,
                        false,
                    )?;
                    drop(stream);
                    closed_count += 1;
                    open_slots.swap_remove(idx);
                } else {
                    streams[slot] = Some(stream);
                    idx += 1;
                }
            }
            drain_inbound_accept(&mut conn, &mut cx, &mut streams, &mut open_slots, false)?;
            output.borrow_mut().clear_buf();
        }
    }

    // Final drain to guarantee every stream hit EOF and flushed its close frame.
    while !open_slots.is_empty() {
        drain_inbound_accept(&mut conn, &mut cx, &mut streams, &mut open_slots, false)?;
        let mut idx = 0usize;
        let mut progress = false;
        while idx < open_slots.len() {
            let slot = open_slots[idx];
            let mut stream = streams[slot].take().unwrap();
            let vb = if verify {
                Some(&mut got_bodies[slot])
            } else {
                None
            };
            let eof = read_stream_available(&mut stream, &mut cx, read_buf, &mut stats[slot], vb)?;
            if eof {
                close_stream_now(
                    &mut conn,
                    &mut stream,
                    &mut cx,
                    &mut streams,
                    &mut open_slots,
                    false,
                )?;
                drop(stream);
                closed_count += 1;
                open_slots.swap_remove(idx);
                progress = true;
            } else {
                streams[slot] = Some(stream);
                idx += 1;
            }
        }
        drain_inbound_accept(&mut conn, &mut cx, &mut streams, &mut open_slots, false)?;
        output.borrow_mut().clear_buf();
        if !progress {
            return Err(io::Error::other("receive stalled before all streams ended"));
        }
    }

    if closed_count != spec.stream_count {
        return Err(io::Error::other(format!(
            "receive closed {closed_count} streams, expected {}",
            spec.stream_count
        )));
    }
    if let Some(exp) = expected {
        for slot in 0..spec.stream_count {
            if got_bodies[slot] != exp[slot] {
                return Err(io::Error::other(format!(
                    "receive body mismatch on stream {}",
                    slot * 2 + 1
                )));
            }
        }
    }

    let frames_sent = if verify {
        count_wire_frames(&output.borrow().recorded)?
    } else {
        0
    };
    let digest = finish_pass_digest(0, &stats);
    Ok((frames_sent, digest))
}

fn run_receive(raw: &[u8], spec: RowSpec, passes: u64, trace_frames: u64) -> io::Result<(u64, u64)> {
    let mut read_buf = [0u8; 16384];
    let mut digest = 0u64;
    for _ in 0..passes {
        let (_sent, pass_digest) = run_receive_pass(raw, spec, &mut read_buf, None)?;
        digest = digest.rotate_left(7) ^ pass_digest;
    }
    Ok((trace_frames * passes, digest))
}

fn carrier_receive(
    raw: &[u8],
    spec: RowSpec,
    passes: u64,
    trace_frames: u64,
) -> io::Result<(u64, u64)> {
    let mut read_buf = [0u8; 16384];
    let mut digest = 0u64;
    for _ in 0..passes {
        let mut reader = SliceReader::new(raw, spec.chunk_size);
        let mut chunk_state = 0x59414d58_1024u64;
        let mut at = 0usize;
        let mut st = StreamDigest::default();
        while at < raw.len() {
            let step = if spec.varying_chunks {
                next_varying_chunk(&mut chunk_state)
            } else {
                spec.chunk_size
            };
            let end = (at + step).min(raw.len());
            reader.expose(end);
            at = end;
            loop {
                let n = reader.read_into(&mut read_buf);
                if n == 0 {
                    break;
                }
                st.observe(&read_buf[..n]);
            }
        }
        digest = digest.rotate_left(7) ^ st.sample ^ st.bytes;
    }
    Ok((trace_frames * passes, digest))
}

fn write_all_stream(
    sender: &mut yamux::Connection<Carrier>,
    stream: &mut yamux::Stream,
    body: &[u8],
    cx: &mut Context<'_>,
) -> io::Result<()> {
    let mut at = 0usize;
    while at < body.len() {
        match Pin::new(&mut *stream).poll_write(cx, &body[at..]) {
            Poll::Ready(Ok(0)) => {
                return Err(io::Error::new(io::ErrorKind::WriteZero, "yamux write zero"))
            }
            Poll::Ready(Ok(n)) => at += n,
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => drain_connection_only(sender, cx)?,
        }
    }
    Ok(())
}

fn close_sender_stream(
    sender: &mut yamux::Connection<Carrier>,
    stream: &mut yamux::Stream,
    cx: &mut Context<'_>,
) -> io::Result<()> {
    loop {
        match Pin::new(&mut *stream).poll_close(cx) {
            Poll::Ready(Ok(())) => return Ok(()),
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => drain_connection_only(sender, cx)?,
        }
    }
}

fn run_send_pass(
    raw: &[u8],
    ops: &[SendOp],
    spec: RowSpec,
    read_buf: &mut [u8; 16384],
    expected: Option<&[Vec<u8>]>,
) -> io::Result<(u64, u64, u64)> {
    let waker = noop_waker_ref();
    let mut cx = Context::from_waker(waker);
    let verify = expected.is_some();

    let a_to_b = Rc::new(RefCell::new(Pipe::new(spec.chunk_size, verify)));
    let b_to_a = Rc::new(RefCell::new(Pipe::new(spec.chunk_size, verify)));
    let mut cfg_a = yamux::Config::default();
    cfg_a.set_max_num_streams(spec.max_streams);
    let mut cfg_b = yamux::Config::default();
    cfg_b.set_max_num_streams(spec.max_streams);

    let mut sender = yamux::Connection::new(
        Carrier {
            input: b_to_a.clone(),
            output: a_to_b.clone(),
        },
        cfg_a,
        yamux::Mode::Client,
    );
    let mut receiver = yamux::Connection::new(
        Carrier {
            input: a_to_b.clone(),
            output: b_to_a.clone(),
        },
        cfg_b,
        yamux::Mode::Server,
    );

    let mut sender_streams: Vec<Option<yamux::Stream>> =
        (0..spec.stream_count).map(|_| None).collect();
    let mut receiver_streams: Vec<Option<yamux::Stream>> =
        (0..spec.stream_count).map(|_| None).collect();
    let mut open_slots: Vec<usize> = Vec::with_capacity(spec.max_streams.min(spec.stream_count));
    let mut dirty_slots: Vec<usize> = Vec::with_capacity(BATCH_LIMIT);
    let mut closing_slots: Vec<usize> = Vec::with_capacity(BATCH_LIMIT);
    let mut stats = vec![StreamDigest::default(); spec.stream_count];
    let mut got_bodies: Vec<Vec<u8>> = if verify {
        (0..spec.stream_count).map(|_| Vec::new()).collect()
    } else {
        Vec::new()
    };
    let mut closed_count = 0usize;

    let pump_both = |sender: &mut yamux::Connection<Carrier>,
                     receiver: &mut yamux::Connection<Carrier>,
                     receiver_streams: &mut [Option<yamux::Stream>],
                     open_slots: &mut Vec<usize>,
                     cx: &mut Context<'_>|
     -> io::Result<()> {
        loop {
            drain_connection_only(sender, cx)?;
            drain_inbound_accept(receiver, cx, receiver_streams, open_slots, true)?;
            if a_to_b.borrow().unread() == 0 && b_to_a.borrow().unread() == 0 {
                break;
            }
        }
        Ok(())
    };

    let mut flush_batch = |sender: &mut yamux::Connection<Carrier>,
                           receiver: &mut yamux::Connection<Carrier>,
                           sender_streams: &mut [Option<yamux::Stream>],
                           receiver_streams: &mut [Option<yamux::Stream>],
                           open_slots: &mut Vec<usize>,
                           dirty_slots: &mut Vec<usize>,
                           closing_slots: &mut Vec<usize>,
                           stats: &mut [StreamDigest],
                           got_bodies: &mut [Vec<u8>],
                           closed_count: &mut usize,
                           cx: &mut Context<'_>|
     -> io::Result<()> {
        if dirty_slots.is_empty() {
            return Ok(());
        }
        pump_both(sender, receiver, receiver_streams, open_slots, cx)?;
        for &slot in dirty_slots.iter() {
            let mut stream = receiver_streams[slot]
                .take()
                .ok_or_else(|| io::Error::other("receiver stream missing"))?;
            let vb = if verify {
                Some(&mut got_bodies[slot])
            } else {
                None
            };
            let eof = read_stream_available(&mut stream, cx, read_buf, &mut stats[slot], vb)?;
            if eof {
                close_stream_now(receiver, &mut stream, cx, receiver_streams, open_slots, true)?;
                drop(stream);
                *closed_count += 1;
            } else {
                receiver_streams[slot] = Some(stream);
            }
        }
        dirty_slots.clear();
        if !closing_slots.is_empty() {
            pump_both(sender, receiver, receiver_streams, open_slots, cx)?;
            for &slot in closing_slots.iter() {
                // Drop sender stream only after receiver's FIN arrived so no RST is sent.
                let _ = sender_streams[slot].take();
            }
            closing_slots.clear();
            pump_both(sender, receiver, receiver_streams, open_slots, cx)?;
        }
        Ok(())
    };

    let mut op_idx = 0usize;
    while op_idx < ops.len() {
        match ops[op_idx] {
            SendOp::Open(_) => {
                flush_batch(
                    &mut sender,
                    &mut receiver,
                    &mut sender_streams,
                    &mut receiver_streams,
                    &mut open_slots,
                    &mut dirty_slots,
                    &mut closing_slots,
                    &mut stats,
                    &mut got_bodies,
                    &mut closed_count,
                    &mut cx,
                )?;
                while op_idx < ops.len() {
                    let SendOp::Open(id) = ops[op_idx] else {
                        break;
                    };
                    let mut stream = match sender.poll_new_outbound(&mut cx) {
                        Poll::Ready(Ok(s)) => s,
                        Poll::Ready(Err(e)) => {
                            return Err(io::Error::other(format!("yamux open: {e}")))
                        }
                        Poll::Pending => return Err(io::Error::other("yamux open backlog")),
                    };
                    if stream.id().val() != id {
                        return Err(io::Error::other("yamux opened stream id mismatch"));
                    }
                    match Pin::new(&mut stream).poll_write(&mut cx, &[]) {
                        Poll::Ready(Ok(0)) => {}
                        other => {
                            return Err(io::Error::other(format!("yamux syn write: {other:?}")))
                        }
                    }
                    let slot = ((id - 1) / 2) as usize;
                    sender_streams[slot] = Some(stream);
                    op_idx += 1;
                }
                pump_both(
                    &mut sender,
                    &mut receiver,
                    &mut receiver_streams,
                    &mut open_slots,
                    &mut cx,
                )?;
            }
            SendOp::Data {
                id,
                offset,
                len,
                fin,
            } => {
                let slot = ((id - 1) / 2) as usize;
                if dirty_slots.len() == BATCH_LIMIT || dirty_slots.contains(&slot) {
                    flush_batch(
                        &mut sender,
                        &mut receiver,
                        &mut sender_streams,
                        &mut receiver_streams,
                        &mut open_slots,
                        &mut dirty_slots,
                        &mut closing_slots,
                        &mut stats,
                        &mut got_bodies,
                        &mut closed_count,
                        &mut cx,
                    )?;
                }
                let stream = sender_streams[slot]
                    .as_mut()
                    .ok_or_else(|| io::Error::other("sender stream missing"))?;
                write_all_stream(&mut sender, stream, &raw[offset..offset + len], &mut cx)?;
                if fin {
                    close_sender_stream(&mut sender, stream, &mut cx)?;
                    closing_slots.push(slot);
                }
                dirty_slots.push(slot);
                op_idx += 1;
            }
        }
    }

    flush_batch(
        &mut sender,
        &mut receiver,
        &mut sender_streams,
        &mut receiver_streams,
        &mut open_slots,
        &mut dirty_slots,
        &mut closing_slots,
        &mut stats,
        &mut got_bodies,
        &mut closed_count,
        &mut cx,
    )?;

    if closed_count != spec.stream_count {
        return Err(io::Error::other(format!(
            "send closed {closed_count} streams, expected {}",
            spec.stream_count
        )));
    }
    if let Some(exp) = expected {
        for slot in 0..spec.stream_count {
            if got_bodies[slot] != exp[slot] {
                return Err(io::Error::other(format!(
                    "send body mismatch on stream {}",
                    slot * 2 + 1
                )));
            }
        }
    }

    let (frames_sent, frames_recv) = if verify {
        (
            count_wire_frames(&a_to_b.borrow().recorded)?,
            count_wire_frames(&b_to_a.borrow().recorded)?,
        )
    } else {
        (0, 0)
    };
    let digest = finish_pass_digest(0, &stats);
    Ok((frames_sent, frames_recv, digest))
}

fn run_send(
    raw: &[u8],
    ops: &[SendOp],
    spec: RowSpec,
    passes: u64,
    trace_frames: u64,
) -> io::Result<(u64, u64)> {
    let mut read_buf = [0u8; 16384];
    let mut digest = 0u64;
    for _ in 0..passes {
        let (_s, _r, pass_digest) = run_send_pass(raw, ops, spec, &mut read_buf, None)?;
        digest = digest.rotate_left(7) ^ pass_digest;
    }
    Ok((trace_frames * passes, digest))
}

fn carrier_send(
    raw: &[u8],
    ops: &[SendOp],
    spec: RowSpec,
    passes: u64,
    trace_frames: u64,
) -> io::Result<(u64, u64)> {
    let mut a_to_b = Pipe::new(spec.chunk_size, false);
    let mut read_buf = [0u8; 16384];
    let mut digest = 0u64;
    for _ in 0..passes {
        let mut st = StreamDigest::default();
        for op in ops {
            if let SendOp::Data { offset, len, .. } = *op {
                a_to_b.append(&raw[offset..offset + len]);
                loop {
                    let n = a_to_b.read_into(&mut read_buf);
                    if n == 0 {
                        break;
                    }
                    st.observe(&read_buf[..n]);
                }
            }
        }
        digest = digest.rotate_left(7) ^ st.sample ^ st.bytes;
    }
    Ok((trace_frames * passes, digest))
}

fn toggle_fifo(fifo: Option<(&Path, &Path)>, cmd: &[u8]) -> io::Result<()> {
    let Some((ctl, ack)) = fifo else {
        return Ok(());
    };
    if !ctl.exists() || !ack.exists() {
        return Ok(());
    }
    {
        let mut out = OpenOptions::new().write(true).open(ctl)?;
        out.write_all(cmd)?;
        out.flush()?;
    }
    let mut input = OpenOptions::new().read(true).open(ack)?;
    let mut got = [0u8; 5];
    input.read_exact(&mut got)?;
    if &got != b"ack\n\x00" {
        return Err(io::Error::other("bad perf acknowledgement"));
    }
    Ok(())
}

fn parse_perf_args<'a>(args: &'a [String]) -> Option<(&'a Path, &'a Path)> {
    for i in 0..args.len() {
        if args[i] == "--perf-fifo" && i + 2 < args.len() {
            return Some((Path::new(&args[i + 1]), Path::new(&args[i + 2])));
        }
    }
    None
}

fn data_dir_arg(args: &[String]) -> &Path {
    if args.len() >= 4 && args[3] != "--perf-fifo" {
        Path::new(&args[3])
    } else {
        Path::new(".")
    }
}

fn all_rows() -> &'static [&'static str] {
    &[
        "headers",
        "receive-16",
        "receive-1024",
        "receive-64k",
        "receive-mtu",
        "receive-large",
        "receive-short",
        "send-16",
        "send-1024",
        "send-mtu",
        "send-large",
        "send-short",
    ]
}

fn main() -> io::Result<()> {
    touch_pinned_yamux();
    let args: Vec<String> = env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");

    if mode == "check" {
        let dir = Path::new(args.get(1).map(String::as_str).unwrap_or("."));
        let mut read_buf = [0u8; 16384];
        for &row in all_rows() {
            let spec = row_spec(row);
            let raw = fs::read(dir.join(spec.file))?;
            let bytes = raw.len() as u64;
            let (units, frames_sent, frames_recv, digest) = if spec.is_headers {
                let (sent, recv, d) = validate_headers(&raw)?;
                (sent, sent, recv, d)
            } else {
                let parsed = parse_trace(&raw, spec.stream_count)?;
                if spec.is_send {
                    let (sent, recv, d) = run_send_pass(
                        &raw,
                        &parsed.ops,
                        spec,
                        &mut read_buf,
                        Some(&parsed.expected_bodies),
                    )?;
                    (parsed.frame_count, sent, recv, d)
                } else {
                    let (sent, d) =
                        run_receive_pass(&raw, spec, &mut read_buf, Some(&parsed.expected_bodies))?;
                    (parsed.frame_count, sent, parsed.frame_count, d)
                }
            };
            println!("{row} {units} {bytes} {frames_sent} {frames_recv} {digest:016x}");
        }
        return Ok(());
    }

    if (mode != "run" && mode != "carrier") || args.len() < 3 {
        eprintln!("usage: peer run|carrier ROW PASSES [DATA_DIR] [--perf-fifo CTL ACK]");
        std::process::exit(2);
    }
    let row = &args[1];
    let passes: u64 = args[2].parse().expect("passes");
    let dir = data_dir_arg(&args);
    let perf = parse_perf_args(&args);
    let spec = row_spec(row);
    let raw = fs::read(dir.join(spec.file))?;
    let total_bytes = (raw.len() as u64) * passes;

    // Pre-window full validation and exact frame counting outside the timed window.
    let mut read_buf = [0u8; 16384];
    let (parsed_opt, frames_sent_one, frames_recv_one, trace_frames) = if spec.is_headers {
        let (sent, recv, _d) = validate_headers(&raw)?;
        (None, sent, recv, sent)
    } else {
        let parsed = parse_trace(&raw, spec.stream_count)?;
        let (sent, recv) = if spec.is_send {
            let (s, r, _d) = run_send_pass(
                &raw,
                &parsed.ops,
                spec,
                &mut read_buf,
                Some(&parsed.expected_bodies),
            )?;
            (s, r)
        } else {
            let (s, _d) =
                run_receive_pass(&raw, spec, &mut read_buf, Some(&parsed.expected_bodies))?;
            (s, parsed.frame_count)
        };
        let fc = parsed.frame_count;
        (Some(parsed), sent, recv, fc)
    };

    toggle_fifo(perf, b"enable\n")?;
    let start = Instant::now();
    let (units, digest) = if mode == "carrier" {
        if spec.is_headers {
            carrier_headers(&raw, passes)?
        } else if spec.is_send {
            carrier_send(&raw, &parsed_opt.as_ref().unwrap().ops, spec, passes, trace_frames)?
        } else {
            carrier_receive(&raw, spec, passes, trace_frames)?
        }
    } else if spec.is_headers {
        run_headers(&raw, passes)?
    } else if spec.is_send {
        run_send(&raw, &parsed_opt.as_ref().unwrap().ops, spec, passes, trace_frames)?
    } else {
        run_receive(&raw, spec, passes, trace_frames)?
    };
    let elapsed = start.elapsed().as_nanos();
    toggle_fifo(perf, b"disable\n")?;

    println!(
        "{{\"row\":\"{row}\",\"units\":{units},\"bytes\":{total_bytes},\"frames_sent\":{},\"frames_recv\":{},\"digest\":\"{digest:016x}\",\"kernel_ns\":{elapsed}}}",
        frames_sent_one * passes,
        frames_recv_one * passes
    );
    Ok(())
}
