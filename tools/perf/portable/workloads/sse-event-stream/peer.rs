use bytes::Bytes;
use eventsource_stream::EventStream;
use futures_core::{stream::Stream, task::{Context, Poll}};
use sse_core::{SseDecoder, SseEvent};
use sha2::{Digest, Sha256};
use std::{env, fs::{self, OpenOptions}, io::{Read, Write}, path::Path, pin::Pin, task::{RawWaker, RawWakerVTable, Waker}, time::Instant};

const TOKEN_EVENTS: usize = 4096;
const FIELD_EVENTS: usize = 2048;
const HTML_EVENTS: usize = 256;
const COMMENT_EVENTS: usize = 4096;
const LONG_EVENTS: usize = 8;
const LONG_SIZE: usize = 65536;

#[derive(Clone, Copy)]
struct Fold { events: u64, bytes: u64, sum: u64, first: u8, last: u8, retry: u64 }

unsafe fn clone_waker(_: *const ()) -> RawWaker { RawWaker::new(std::ptr::null(), &WAKER_VTABLE) }
unsafe fn wake_waker(_: *const ()) {}
unsafe fn drop_waker(_: *const ()) {}
static WAKER_VTABLE: RawWakerVTable = RawWakerVTable::new(clone_waker, wake_waker, wake_waker, drop_waker);
fn noop_waker() -> Waker { unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &WAKER_VTABLE)) } }

fn splitmix(mut state: u64) -> u64 {
    state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn payload(n: usize, unicode: bool, seed: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(n + 8);
    let mut state = seed;
    while out.len() < n {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = splitmix(state.wrapping_sub(0x9e37_79b9_7f4a_7c15));
        if unicode {
            match z % 4 {
                0 if out.len() + 2 <= n => out.extend_from_slice("é".as_bytes()),
                1 if out.len() + 3 <= n => out.extend_from_slice("€".as_bytes()),
                2 if out.len() + 4 <= n => out.extend_from_slice("😀".as_bytes()),
                _ => out.push(b'a' + (z & 15) as u8),
            }
        } else {
            out.push(b'a' + (z & 15) as u8);
        }
    }
    out.truncate(n);
    out
}

fn eol(kind: &str, i: usize) -> &'static [u8] {
    if kind == "crlf" || (kind != "lf" && i % 3 == 0) { b"\r\n" }
    else if kind == "cr" || (kind != "lf" && i % 5 == 0) { b"\r" }
    else { b"\n" }
}

fn append_line(out: &mut Vec<u8>, prefix: &[u8], value: &[u8], ending: &[u8]) {
    out.extend_from_slice(prefix); out.extend_from_slice(value); out.extend_from_slice(ending);
}

fn stream(kind: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 * 1024 * 1024);
    let (count, size, lines, unicode, ending_kind) = match kind {
        "tokens" => (TOKEN_EVENTS, 64, 1, false, "lf"),
        "fields" => (FIELD_EVENTS, 96, 1, false, "mixed"),
        "html" => (HTML_EVENTS, 1024, 8, false, "mixed"),
        "unicode" => (FIELD_EVENTS, 80, 2, true, "lf"),
        "comments" => (COMMENT_EVENTS, 48, 0, false, "crlf"),
        _ => (LONG_EVENTS, LONG_SIZE, 1, false, "crlf"),
    };
    for i in 0..count {
        let end = eol(ending_kind, i);
        if kind == "comments" {
            append_line(&mut out, b": ", &payload(size, false, (i + 99) as u64), end);
            out.extend_from_slice(end);
        } else {
            if kind == "fields" || kind == "unicode" {
                append_line(&mut out, b"event: ", if i % 2 == 0 { b"delta" } else { b"message" }, end);
                append_line(&mut out, b"id: ", if i % 2 == 0 { b"alpha" } else { b"beta" }, end);
                if i % 7 == 0 { append_line(&mut out, b"retry: ", b"1500", end); }
            }
            for j in 0..lines {
                append_line(&mut out, b"data: ", &payload(size / (lines + 1) + 1, unicode, (i * 19 + j) as u64), end);
            }
            out.extend_from_slice(end);
        }
    }
    out
}

#[inline]
fn fold(f: &mut Fold, name: &[u8], data: &[u8], id: &[u8]) {
    f.events += 1;
    f.bytes += (data.len() + name.len() + id.len()) as u64;
    if let Some((&first, rest)) = data.split_first() {
        f.first = first; f.last = *rest.last().unwrap_or(&first);
        f.sum = f.sum.wrapping_add(first as u64).wrapping_add(f.last as u64);
    }
    f.sum = f.sum.wrapping_add((name.len() * 31 + id.len()) as u64);
}

fn digest(bytes: &[u8]) -> String {
    let mut h = Sha256::new(); h.update(bytes); format!("{:x}", h.finalize())
}

fn chunks<'a>(wire: &'a [u8], size: usize) -> Vec<&'a [u8]> {
    let mut out = Vec::new(); let mut at = 0;
    while at < wire.len() { let end = (at + size).min(wire.len()); out.push(&wire[at..end]); at = end; }
    out
}

struct ChunkStream<'a> { chunks: &'a [&'a [u8]], at: usize }
impl<'a> Stream for ChunkStream<'a> {
    type Item = Result<&'a [u8], ()>;
    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.at == self.chunks.len() { Poll::Ready(None) }
        else { let item = self.chunks[self.at]; self.at += 1; Poll::Ready(Some(Ok(item))) }
    }
}

fn decode_core(wire: &[u8], chunk: usize, keep_log: bool) -> (Fold, Vec<u8>, u64) {
    let mut decoder = SseDecoder::with_limit(std::num::NonZeroUsize::new(2 * 1024 * 1024).unwrap());
    let mut f = Fold { events: 0, bytes: 0, sum: 0, first: 0, last: 0, retry: 0 };
    let mut log = Vec::new();
    for part in chunks(wire, chunk) {
        let mut buf = Bytes::copy_from_slice(part);
        while let Some(item) = decoder.next(&mut buf) {
            match item.unwrap() {
                SseEvent::Message(event) => {
                    let name = event.event.as_ref().as_bytes();
                    fold(&mut f, name, event.data.as_bytes(), event.last_event_id.as_deref().map(str::as_bytes).unwrap_or(&[]));
                    if keep_log { log.extend_from_slice(name); log.push(b'|'); log.extend_from_slice(event.data.as_bytes()); log.push(b'|'); if let Some(id) = event.last_event_id { log.extend_from_slice(id.as_bytes()); } log.push(b';'); }
                }
                SseEvent::Retry(ms) => { f.retry = ms as u64; }
            }
        }
    }
    (f, log, 0)
}

fn decode_eventsource(wire: &[u8], chunk: usize, keep_log: bool) -> (Fold, Vec<u8>, u64) {
    let owned = chunks(wire, chunk);
    let refs: Vec<&[u8]> = owned.iter().copied().collect();
    let mut stream = EventStream::new(ChunkStream { chunks: &refs, at: 0 });
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let mut f = Fold { events: 0, bytes: 0, sum: 0, first: 0, last: 0, retry: 0 };
    let mut log = Vec::new();
    loop {
        match Pin::new(&mut stream).poll_next(&mut cx) {
            Poll::Ready(Some(Ok(event))) => {
                let name = if event.event.is_empty() { b"message" } else { event.event.as_bytes() };
                fold(&mut f, name, event.data.as_bytes(), event.id.as_bytes());
                if let Some(ms) = event.retry { f.retry = ms.as_millis() as u64; }
                if keep_log { log.extend_from_slice(name); log.push(b'|'); log.extend_from_slice(event.data.as_bytes()); log.push(b'|'); log.extend_from_slice(event.id.as_bytes()); log.push(b';'); }
            }
            Poll::Ready(Some(Err(_))) => panic!("eventsource parse error"),
            Poll::Ready(None) => break,
            Poll::Pending => panic!("always-ready stream pending"),
        }
    }
    (f, log, 0)
}

fn row_kind(row: &str) -> (&str, usize, usize) {
    match row {
        "tokens-64" => ("tokens", 64, 8), "tokens-1460" => ("tokens", 1460, 8), "tokens-16384" => ("tokens", 16384, 8),
        "fields-64" => ("fields", 64, 8), "fields-1460" => ("fields", 1460, 8),
        "html-1024" => ("html", 1024, 32), "html-8192" => ("html", 8192, 32),
        "unicode-512" => ("unicode", 512, 8), "comments-crlf-64" => ("comments", 64, 8), _ => ("long", 1460, 2),
    }
}

fn perf_ctl(dir: Option<&String>, command: &str) {
    let Some(dir) = dir.filter(|d| Path::new(&format!("{d}/perf.ctl")).exists()) else { return };
    let mut ctl = OpenOptions::new().write(true).open(format!("{dir}/perf.ctl")).unwrap(); ctl.write_all(command.as_bytes()).unwrap(); drop(ctl);
    let mut ack = fs::File::open(format!("{dir}/perf.ack")).unwrap(); let mut got = [0u8; 5]; ack.read_exact(&mut got).unwrap(); assert_eq!(&got, b"ack\n\0");
}

fn output(row: &str, wire: &[u8], f: Fold, log: &[u8], ns: u128) {
    println!("{{\"row\":\"{row}\",\"events\":{},\"bytes\":{},\"wire_sha256\":\"{}\",\"event_sha256\":\"{}\",\"retry\":{},\"sum\":{},\"first\":{},\"last\":{},\"kernel_ns\":{}}}", f.events, wire.len(), digest(wire), digest(log), f.retry, f.sum, f.first, f.last, ns);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("check");
    let engine = args.get(2).map(String::as_str).unwrap_or("sse-core");
    if cmd == "check" {
        for row in ["tokens-64", "tokens-1460", "tokens-16384", "fields-64", "fields-1460", "html-1024", "html-8192", "unicode-512", "comments-crlf-64", "long-1460"] {
            let (kind, chunk, _) = row_kind(row); let wire = stream(kind);
            let (f, log, _) = if engine == "eventsource" { decode_eventsource(&wire, chunk, true) } else { decode_core(&wire, chunk, true) };
            output(row, &wire, f, &log, 0);
        }
        return;
    }
    let row = args.get(3).map(String::as_str).unwrap_or("tokens-64");
    let dir = args.get(4);
    let (kind, chunk, repeats) = row_kind(row); let wire = stream(kind);
    let (base, log, _) = if engine == "eventsource" { decode_eventsource(&wire, chunk, true) } else { decode_core(&wire, chunk, true) };
    perf_ctl(dir, "enable\n");
    let start = Instant::now();
    let mut f = Fold { events: 0, bytes: 0, sum: 0, first: 0, last: 0, retry: 0 };
    for _ in 0..repeats { let (next, _, _) = if engine == "eventsource" { decode_eventsource(&wire, chunk, false) } else { decode_core(&wire, chunk, false) }; f.events += next.events; f.bytes += next.bytes; f.sum = f.sum.wrapping_add(next.sum); f.first = next.first; f.last = next.last; }
    let ns = start.elapsed().as_nanos(); perf_ctl(dir, "disable\n");
    output(row, &wire, Fold { events: base.events, bytes: base.bytes, sum: f.sum, first: base.first, last: base.last, retry: base.retry }, &log, ns);
}
