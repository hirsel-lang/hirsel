use eventsource_stream::EventStream;
use futures_core::{
    stream::Stream,
    task::{Context, Poll},
};
use sha2::{Digest, Sha256};
use sse_core::{SseDecoder, SseEvent};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    pin::Pin,
    task::{RawWaker, RawWakerVTable, Waker},
    time::Instant,
};

const TOKEN_EVENTS: usize = 4096;
const FIELD_EVENTS: usize = 2048;
const HTML_EVENTS: usize = 256;
const COMMENT_EVENTS: usize = 4096;
const LONG_EVENTS: usize = 8;
const LONG_SIZE: usize = 65536;

#[derive(Clone, Copy)]
struct Fold {
    events: u64,
    bytes: u64,
    sum: u64,
    first: u8,
    last: u8,
    retry: u64,
}

unsafe fn clone_waker(_: *const ()) -> RawWaker {
    RawWaker::new(std::ptr::null(), &WAKER_VTABLE)
}
unsafe fn wake_waker(_: *const ()) {}
unsafe fn drop_waker(_: *const ()) {}
static WAKER_VTABLE: RawWakerVTable =
    RawWakerVTable::new(clone_waker, wake_waker, wake_waker, drop_waker);
fn noop_waker() -> Waker {
    unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &WAKER_VTABLE)) }
}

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
    if kind == "crlf" || (kind != "lf" && i % 3 == 0) {
        b"\r\n"
    } else if kind == "cr" || (kind != "lf" && i % 5 == 0) {
        b"\r"
    } else {
        b"\n"
    }
}

fn append_line(out: &mut Vec<u8>, prefix: &[u8], value: &[u8], ending: &[u8]) {
    out.extend_from_slice(prefix);
    out.extend_from_slice(value);
    out.extend_from_slice(ending);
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
                append_line(
                    &mut out,
                    b"event: ",
                    if i % 2 == 0 { b"delta" } else { b"message" },
                    end,
                );
                append_line(
                    &mut out,
                    b"id: ",
                    if i % 2 == 0 { b"alpha" } else { b"beta" },
                    end,
                );
                if i % 7 == 0 {
                    append_line(&mut out, b"retry: ", b"1500", end);
                }
            }
            for j in 0..lines {
                append_line(
                    &mut out,
                    b"data: ",
                    &payload(size / (lines + 1) + 1, unicode, (i * 19 + j) as u64),
                    end,
                );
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
        f.first = first;
        f.last = *rest.last().unwrap_or(&first);
        f.sum = f.sum.wrapping_add(first as u64).wrapping_add(f.last as u64);
    }
    f.sum = f.sum.wrapping_add((name.len() * 31 + id.len()) as u64);
}

fn digest(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

struct SliceStream<'a> {
    wire: &'a [u8],
    at: usize,
    chunk: usize,
}

impl<'a> Stream for SliceStream<'a> {
    type Item = Result<&'a [u8], ()>;
    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.at >= self.wire.len() {
            Poll::Ready(None)
        } else {
            let end = (self.at + self.chunk).min(self.wire.len());
            let item = &self.wire[self.at..end];
            self.at = end;
            Poll::Ready(Some(Ok(item)))
        }
    }
}

fn decode_core(wire: &[u8], chunk: usize, keep_log: bool) -> (Fold, Vec<u8>, String) {
    let mut decoder =
        SseDecoder::with_limit(std::num::NonZeroUsize::new(2 * 1024 * 1024).unwrap());
    let mut f = Fold {
        events: 0,
        bytes: 0,
        sum: 0,
        first: 0,
        last: 0,
        retry: 0,
    };
    let mut log = Vec::new();
    let mut at = 0;
    while at < wire.len() {
        let end = (at + chunk).min(wire.len());
        let mut part = &wire[at..end];
        while let Some(item) = decoder.next(&mut part) {
            match item.unwrap() {
                SseEvent::Message(event) => {
                    let name = event.event.as_ref().as_bytes();
                    let id = event
                        .last_event_id
                        .as_deref()
                        .map(str::as_bytes)
                        .unwrap_or(&[]);
                    fold(&mut f, name, event.data.as_bytes(), id);
                    if keep_log {
                        log.extend_from_slice(name);
                        log.push(b'|');
                        log.extend_from_slice(event.data.as_bytes());
                        log.push(b'|');
                        log.extend_from_slice(id);
                        log.push(b';');
                    }
                }
                SseEvent::Retry(ms) => {
                    f.retry = ms as u64;
                }
            }
        }
        at = end;
    }
    let last_id = decoder
        .last_event_id()
        .map(|s| s.as_ref().to_string())
        .unwrap_or_default();
    (f, log, last_id)
}

fn decode_eventsource(
    wire: &[u8],
    chunk: usize,
    keep_log: bool,
) -> Result<(Fold, Vec<u8>, String), String> {
    let mut stream = EventStream::new(SliceStream {
        wire,
        at: 0,
        chunk,
    });
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let mut f = Fold {
        events: 0,
        bytes: 0,
        sum: 0,
        first: 0,
        last: 0,
        retry: 0,
    };
    let mut log = Vec::new();
    let mut last_id = String::new();
    loop {
        match Pin::new(&mut stream).poll_next(&mut cx) {
            Poll::Ready(Some(Ok(event))) => {
                let name = if event.event.is_empty() {
                    b"message"
                } else {
                    event.event.as_bytes()
                };
                fold(&mut f, name, event.data.as_bytes(), event.id.as_bytes());
                last_id.clear();
                last_id.push_str(&event.id);
                if let Some(ms) = event.retry {
                    f.retry = ms.as_millis() as u64;
                }
                if keep_log {
                    log.extend_from_slice(name);
                    log.push(b'|');
                    log.extend_from_slice(event.data.as_bytes());
                    log.push(b'|');
                    log.extend_from_slice(event.id.as_bytes());
                    log.push(b';');
                }
            }
            Poll::Ready(Some(Err(e))) => return Err(format!("{e:?}")),
            Poll::Ready(None) => break,
            Poll::Pending => panic!("always-ready stream pending"),
        }
    }
    Ok((f, log, last_id))
}

fn decode_harness(wire: &[u8], chunk: usize, events: u64, use_stream: bool) -> Fold {
    let mut f = Fold {
        events: 0,
        bytes: 0,
        sum: 0,
        first: 0,
        last: 0,
        retry: 0,
    };
    if use_stream {
        let mut s = SliceStream {
            wire,
            at: 0,
            chunk,
        };
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        while let Poll::Ready(Some(Ok(part))) = Pin::new(&mut s).poll_next(&mut cx) {
            f.sum = f
                .sum
                .wrapping_add(part.len() as u64)
                .wrapping_add(part[0] as u64);
        }
    } else {
        let mut at = 0;
        while at < wire.len() {
            let end = (at + chunk).min(wire.len());
            let part = &wire[at..end];
            f.sum = f
                .sum
                .wrapping_add(part.len() as u64)
                .wrapping_add(part[0] as u64);
            at = end;
        }
    }
    let mut pos = 0usize;
    let span = wire.len().min(8);
    for _ in 0..events {
        let data = &wire[pos..pos + span];
        fold(&mut f, b"message", data, b"");
        pos += span;
        if pos + span > wire.len() {
            pos = 0;
        }
    }
    f
}

fn decode_split_core(wire: &[u8], split: usize) -> (Vec<u8>, String, u64) {
    let mut decoder =
        SseDecoder::with_limit(std::num::NonZeroUsize::new(2 * 1024 * 1024).unwrap());
    let mut log = Vec::new();
    let mut retry = 0u64;
    for mut part in [&wire[..split], &wire[split..]] {
        while let Some(item) = decoder.next(&mut part) {
            match item.unwrap() {
                SseEvent::Message(event) => {
                    let name = event.event.as_ref().as_bytes();
                    let id = event
                        .last_event_id
                        .as_deref()
                        .map(str::as_bytes)
                        .unwrap_or(&[]);
                    log.extend_from_slice(name);
                    log.push(b'|');
                    log.extend_from_slice(event.data.as_bytes());
                    log.push(b'|');
                    log.extend_from_slice(id);
                    log.push(b';');
                }
                SseEvent::Retry(ms) => {
                    retry = ms as u64;
                }
            }
        }
    }
    let last_id = decoder
        .last_event_id()
        .map(|s| s.as_ref().to_string())
        .unwrap_or_default();
    (log, last_id, retry)
}

struct TwoSliceStream<'a> {
    parts: [&'a [u8]; 2],
    at: usize,
}

impl<'a> Stream for TwoSliceStream<'a> {
    type Item = Result<&'a [u8], ()>;
    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.at >= 2 {
            Poll::Ready(None)
        } else {
            let item = self.parts[self.at];
            self.at += 1;
            Poll::Ready(Some(Ok(item)))
        }
    }
}

fn decode_split_eventsource(wire: &[u8], split: usize) -> Result<(Vec<u8>, String, u64), String> {
    let mut stream = EventStream::new(TwoSliceStream {
        parts: [&wire[..split], &wire[split..]],
        at: 0,
    });
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let mut log = Vec::new();
    let mut last_id = String::new();
    let mut retry = 0u64;
    loop {
        match Pin::new(&mut stream).poll_next(&mut cx) {
            Poll::Ready(Some(Ok(event))) => {
                let name = if event.event.is_empty() {
                    b"message"
                } else {
                    event.event.as_bytes()
                };
                log.extend_from_slice(name);
                log.push(b'|');
                log.extend_from_slice(event.data.as_bytes());
                log.push(b'|');
                log.extend_from_slice(event.id.as_bytes());
                log.push(b';');
                last_id.clear();
                last_id.push_str(&event.id);
                if let Some(ms) = event.retry {
                    retry = ms.as_millis() as u64;
                }
            }
            Poll::Ready(Some(Err(e))) => return Err(format!("{e:?}")),
            Poll::Ready(None) => break,
            Poll::Pending => panic!("always-ready stream pending"),
        }
    }
    Ok((log, last_id, retry))
}

fn edge_cases() -> Vec<(&'static str, &'static [u8], bool)> {
    vec![
        ("bom-whole", b"\xef\xbb\xbfdata: hi\n\n", false),
        ("bom-split", b"\xef\xbb\xbfdata: hi\n\n", true),
        (
            "bom-double",
            b"\xef\xbb\xbf\xef\xbb\xbfdata: no\n\ndata: ok\n\n",
            true,
        ),
        (
            "eol-splits",
            b"data: a\r\ndata: b\rdata: c\n\r\ndata: d\r\r",
            true,
        ),
        (
            "id-nul",
            b"id: keep\ndata: 1\n\nid: bad\x00id\ndata: 2\n\n",
            true,
        ),
        (
            "id-empty",
            b"id: keep\ndata: 1\n\nid:\ndata: 2\n\nid\ndata: 3\n\n",
            true,
        ),
        ("data-empty", b"data:\n\ndata:\ndata:\n\n", true),
        ("data-no-colon", b"data\n\ndata\ndata\n\n", true),
        (
            "two-spaces",
            b"data:  two\nevent:  ev\nid:  id\n\n",
            true,
        ),
        (
            "unknown-fields",
            b"foo: bar\nDATA: loud\n:comment\njustword\ndata: ok\n\n",
            true,
        ),
        (
            "retry-invalid",
            b"retry: 250\nretry: +5\nretry: -5\nretry: 10ms\nretry: \nretry: 99999999999999999999999999\ndata: ok\n\n",
            true,
        ),
        (
            "utf8-invalid",
            b"data: \x80\xff\xc3\xe2\x82\xf0\x9f\x98\xc0\xaf\xed\xa0\x80\xf4\x90\x80\x80\n\n",
            true,
        ),
        (
            "unfinished-last",
            b"data: done\n\nid: drop\nretry: 500\ndata: half",
            true,
        ),
    ]
}

fn run_edge(engine: &str) {
    if engine == "eventsource" {
        std::panic::set_hook(Box::new(|_| {}));
    }
    for (name, wire, all_splits) in edge_cases() {
        let splits: Vec<usize> = if all_splits {
            (0..=wire.len()).collect()
        } else {
            vec![wire.len()]
        };
        let mut first_out: Option<String> = None;
        let mut split_mismatch: Option<usize> = None;
        for split in splits {
            let cur = if engine == "eventsource" {
                match std::panic::catch_unwind(|| decode_split_eventsource(wire, split)) {
                    Ok(Ok((log, last_id, retry))) => format!(
                        "ok|{}|last={}|retry={}",
                        String::from_utf8_lossy(&log),
                        last_id,
                        retry
                    ),
                    Ok(Err(_)) => "err".to_string(),
                    Err(_) => "panic".to_string(),
                }
            } else {
                let (log, last_id, retry) = decode_split_core(wire, split);
                format!(
                    "ok|{}|last={}|retry={}",
                    String::from_utf8_lossy(&log),
                    last_id,
                    retry
                )
            };
            if let Some(ref base) = first_out {
                if base != &cur && split_mismatch.is_none() {
                    split_mismatch = Some(split);
                }
            } else {
                first_out = Some(cur);
            }
        }
        let base = first_out.unwrap();
        let split_tag = match split_mismatch {
            Some(at) => format!("split_diff@{at}"),
            None => "splits_ok".to_string(),
        };
        println!("{name}\t{split_tag}\t{base}");
    }
}

fn row_kind(row: &str) -> (&str, usize, usize) {
    match row {
        "tokens-64" => ("tokens", 64, 16),
        "tokens-1460" => ("tokens", 1460, 16),
        "tokens-16384" => ("tokens", 16384, 16),
        "fields-64" => ("fields", 64, 16),
        "fields-1460" => ("fields", 1460, 16),
        "html-1024" => ("html", 1024, 32),
        "html-8192" => ("html", 8192, 32),
        "unicode-512" => ("unicode", 512, 8),
        "comments-crlf-64" => ("comments", 64, 32),
        _ => ("long", 1460, 64),
    }
}

fn perf_ctl(dir: Option<&String>, command: &str) {
    let Some(dir) = dir.filter(|d| Path::new(&format!("{d}/perf.ctl")).exists()) else {
        return;
    };
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(format!("{dir}/perf.ctl"))
        .unwrap();
    ctl.write_all(command.as_bytes()).unwrap();
    drop(ctl);
    let mut ack = fs::File::open(format!("{dir}/perf.ack")).unwrap();
    let mut got = [0u8; 5];
    ack.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn output(row: &str, wire: &[u8], total_bytes: usize, f: Fold, log: &[u8], ns: u128) {
    println!(
        "{{\"row\":\"{row}\",\"events\":{},\"bytes\":{},\"wire_sha256\":\"{}\",\"event_sha256\":\"{}\",\"retry\":{},\"sum\":{},\"first\":{},\"last\":{},\"kernel_ns\":{}}}",
        f.events,
        total_bytes,
        digest(wire),
        digest(log),
        f.retry,
        f.sum,
        f.first,
        f.last,
        ns
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("check");
    let engine = args.get(2).map(String::as_str).unwrap_or("sse-core");
    if cmd == "check" {
        for row in [
            "tokens-64",
            "tokens-1460",
            "tokens-16384",
            "fields-64",
            "fields-1460",
            "html-1024",
            "html-8192",
            "unicode-512",
            "comments-crlf-64",
            "long-1460",
        ] {
            let (kind, chunk, _) = row_kind(row);
            let wire = stream(kind);
            let (f, log, _) = if engine == "eventsource" {
                decode_eventsource(&wire, chunk, true).unwrap()
            } else {
                decode_core(&wire, chunk, true)
            };
            output(row, &wire, wire.len(), f, &log, 0);
        }
        return;
    }
    if cmd == "check-edge" {
        run_edge(engine);
        return;
    }
    let row = args.get(3).map(String::as_str).unwrap_or("tokens-64");
    let dir = args.get(4);
    let (kind, chunk, repeats) = row_kind(row);
    let wire = stream(kind);
    let (base, log, _) = if engine == "eventsource" {
        decode_eventsource(&wire, chunk, true).unwrap()
    } else {
        decode_core(&wire, chunk, true)
    };
    if cmd == "harness" {
        let use_stream = engine == "eventsource";
        perf_ctl(dir, "enable\n");
        let start = Instant::now();
        let mut f = Fold {
            events: 0,
            bytes: 0,
            sum: 0,
            first: 0,
            last: 0,
            retry: 0,
        };
        for _ in 0..repeats {
            let next = decode_harness(&wire, chunk, base.events, use_stream);
            f.events += next.events;
            f.bytes += next.bytes;
            f.sum = f.sum.wrapping_add(next.sum);
            f.first = next.first;
            f.last = next.last;
        }
        let ns = start.elapsed().as_nanos();
        perf_ctl(dir, "disable\n");
        output(
            row,
            &wire,
            wire.len() * repeats,
            Fold {
                events: base.events,
                bytes: base.bytes,
                sum: f.sum,
                first: f.first,
                last: f.last,
                retry: base.retry,
            },
            &log,
            ns,
        );
        return;
    }
    perf_ctl(dir, "enable\n");
    let start = Instant::now();
    let mut f = Fold {
        events: 0,
        bytes: 0,
        sum: 0,
        first: 0,
        last: 0,
        retry: 0,
    };
    for _ in 0..repeats {
        let (next, _, _) = if engine == "eventsource" {
            decode_eventsource(&wire, chunk, false).unwrap()
        } else {
            decode_core(&wire, chunk, false)
        };
        f.events += next.events;
        f.bytes += next.bytes;
        f.sum = f.sum.wrapping_add(next.sum);
        f.first = next.first;
        f.last = next.last;
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(dir, "disable\n");
    output(
        row,
        &wire,
        wire.len() * repeats,
        Fold {
            events: base.events,
            bytes: base.bytes,
            sum: f.sum,
            first: f.first,
            last: f.last,
            retry: base.retry,
        },
        &log,
        ns,
    );
}
