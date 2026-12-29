use bytes::{Buf, BufMut, Bytes, BytesMut};
use http_body_util::StreamBody;
use std::{convert::Infallible, fs, hint::black_box, io::Write, pin::Pin, task::{Context, Poll, RawWaker, RawWakerVTable, Waker}, time::Duration};
use std::fs::OpenOptions;
use std::io::Read;
use tonic::{Code, Request, Status};
use tonic::codec::{DecodeBuf, Decoder, EncodeBody, EncodeBuf, Encoder, Streaming};
use http_body::{Body, Frame};
use tokio_stream::Stream;
use sha2::Digest;

const SEED: u64 = 0x47525043;
const SMALL_COUNT: usize = 100_000;
const LARGE_COUNT: usize = 1_024;
const METADATA_BATCHES: usize = 131_072;
const NEGATIVE_COUNT: usize = 256;

fn perf_ctl(fifo: Option<(&str, &str)>, command: &[u8]) {
    let Some((ctl_path, ack_path)) = fifo else { return };
    OpenOptions::new().write(true).open(ctl_path).unwrap().write_all(command).unwrap();
    let mut ack = [0u8; 5];
    fs::File::open(ack_path).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn timed<T>(fifo: Option<(&str, &str)>, f: impl FnOnce() -> T) -> (T, u128) {
    perf_ctl(fifo, b"enable\n");
    let start = std::time::Instant::now();
    let value = f();
    let elapsed = start.elapsed().as_nanos();
    perf_ctl(fifo, b"disable\n");
    (value, elapsed)
}

fn next(x: &mut u64) -> u64 {
    *x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *x
}

fn frame(body: &[u8]) -> Vec<u8> {
    let n = body.len() as u32;
    let mut x = Vec::with_capacity(5 + body.len());
    x.push(0);
    x.extend(n.to_be_bytes());
    x.extend(body);
    x
}

fn messages(count: usize, large: bool) -> Vec<Vec<u8>> {
    let mut state = SEED;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let n = if large {
            4096 + (next(&mut state) % 61441) as usize
        } else {
            16 + (next(&mut state) % 241) as usize
        };
        let mut m = vec![0u8; n];
        for b in &mut m {
            *b = next(&mut state) as u8;
        }
        out.push(m);
    }
    out
}

fn write_items(dir: &str, name: &str, items: &[Vec<u8>]) -> std::io::Result<()> {
    let mut out = Vec::new();
    out.extend((items.len() as u32).to_le_bytes());
    for item in items {
        out.extend((item.len() as u32).to_le_bytes());
        out.extend(item);
    }
    fs::File::create(format!("{dir}/{name}"))?.write_all(&out)
}

fn generate(dir: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let small = messages(SMALL_COUNT, false);
    let large = messages(LARGE_COUNT, true);
    let small_frames: Vec<Vec<u8>> = small.iter().map(|m| frame(m)).collect();
    let large_frames: Vec<Vec<u8>> = large.iter().map(|m| frame(m)).collect();
    write_items(dir, "small_messages.bin", &small)?;
    write_items(dir, "large_messages.bin", &large)?;
    write_items(dir, "small.bin", &small_frames)?;
    write_items(dir, "large.bin", &large_frames)?;
    Ok(())
}

fn read_items(path: &str) -> Vec<Bytes> {
    let b = fs::read(path).unwrap();
    let mut p = 4;
    let mut out = Vec::new();
    while p < b.len() {
        let n = u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as usize;
        p += 4;
        out.push(Bytes::copy_from_slice(&b[p..p + n]));
        p += n;
    }
    out
}

fn pack_16k(frames: &[Bytes]) -> Vec<Bytes> {
    let mut out = Vec::new();
    let mut current = BytesMut::with_capacity(16 * 1024);
    for frame in frames {
        if !current.is_empty() && current.len() + frame.len() > 16 * 1024 {
            out.push(current.split().freeze());
        }
        current.extend_from_slice(frame);
    }
    if !current.is_empty() {
        out.push(current.freeze());
    }
    out
}

fn split_chunks(chunks: &[Bytes]) -> Vec<Bytes> {
    let mut out = Vec::new();
    let mut step = 3usize;
    for chunk in chunks {
        let mut p = 0;
        while p < chunk.len() {
            let n = std::cmp::min(chunk.len() - p, step);
            out.push(chunk.slice(p..p + n));
            p += n;
            step = 3 + (step * 17) % 509;
        }
    }
    out
}

fn noop_raw(_: *const ()) {}
fn clone_raw(_: *const ()) -> RawWaker { RawWaker::new(std::ptr::null(), &VTABLE) }
static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_raw, noop_raw, noop_raw, noop_raw);

struct HashDecoder { owned: bool }
impl Decoder for HashDecoder {
    type Item = u64;
    type Error = Status;
    fn decode(&mut self, src: &mut DecodeBuf<'_>) -> Result<Option<u64>, Status> {
        let mut h = 1469598103934665603u64;
        if self.owned {
            let b = src.copy_to_bytes(src.remaining());
            for x in b { h = (h ^ x as u64).wrapping_mul(1099511628211); }
        } else {
            while src.has_remaining() {
                for x in src.chunk() { h = (h ^ *x as u64).wrapping_mul(1099511628211); }
                let n = src.chunk().len();
                src.advance(n);
            }
        }
        Ok(Some(h))
    }
}

struct BytesEncoder;
impl Encoder for BytesEncoder {
    type Item = Bytes;
    type Error = Status;
    fn encode(&mut self, item: Bytes, dst: &mut EncodeBuf<'_>) -> Result<(), Status> {
        dst.put_slice(&item);
        Ok(())
    }
}

fn body(chunks: Vec<Bytes>) -> StreamBody<impl Stream<Item = Result<Frame<Bytes>, Infallible>>> {
    StreamBody::new(tokio_stream::iter(chunks.into_iter().map(|b| Ok(Frame::data(b)))))
}

fn tonic_decode_all(chunks: Vec<Bytes>, owned: bool) -> Vec<u64> {
    let mut s = Streaming::new_request(HashDecoder { owned }, body(chunks), None, Some(4 * 1024 * 1024));
    let w = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut c = Context::from_waker(&w);
    let mut out = Vec::new();
    loop {
        match Pin::new(&mut s).poll_next(&mut c) {
            Poll::Ready(Some(Ok(v))) => out.push(v),
            Poll::Ready(None) => break,
            Poll::Pending => continue,
            Poll::Ready(Some(Err(e))) => panic!("decode {e}"),
        }
    }
    out
}

fn tonic_encode(msgs: Vec<Bytes>) -> Bytes {
    let mut b = EncodeBody::new_client(BytesEncoder, tokio_stream::iter(msgs.into_iter().map(Ok::<_, Status>)), None, None);
    let w = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut c = Context::from_waker(&w);
    let mut out = BytesMut::new();
    loop {
        match Pin::new(&mut b).poll_frame(&mut c) {
            Poll::Ready(Some(Ok(f))) => out.extend(f.into_data().unwrap()),
            Poll::Ready(None) => break,
            Poll::Pending => continue,
            Poll::Ready(Some(Err(e))) => panic!("encode {e}"),
        }
    }
    out.freeze()
}

fn digest(b: Bytes) -> String {
    let mut h = sha256::Sha256::new();
    h.update(&b);
    format!("{:x}", h.finalize())
}

fn protocol_timeout(ns: u64) -> String {
    let mut r = Request::new(());
    r.set_timeout(Duration::from_nanos(ns));
    r.metadata().get("grpc-timeout").unwrap().to_str().unwrap().to_owned()
}

fn timeout_ns(v: &str) -> Option<u64> {
    if v.len() < 2 || v.len() > 9 { return None; }
    let (n, u) = v.split_at(v.len() - 1);
    if n.len() > 8 || !n.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let n: u64 = n.parse().ok()?;
    Some(n.saturating_mul(match u {
        "n" => 1,
        "u" => 1_000,
        "m" => 1_000_000,
        "S" => 1_000_000_000,
        "M" => 60_000_000_000,
        "H" => 3_600_000_000_000,
        _ => return None,
    }))
}

fn tonic_refused(frame: &Bytes) -> bool {
    let mut s = Streaming::new_request(HashDecoder { owned: false }, body(vec![frame.clone()]), None, Some(4 * 1024 * 1024));
    let w = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut c = Context::from_waker(&w);
    match Pin::new(&mut s).poll_next(&mut c) {
        Poll::Ready(Some(Err(_))) | Poll::Ready(None) => true,
        Poll::Ready(Some(Ok(_))) | Poll::Pending => false,
    }
}

fn negative_answer() -> Bytes {
    let bad_frames = [
        Bytes::from(vec![0x01, 0x00, 0x00, 0x00, 0x00]),
        Bytes::from(vec![0x02, 0x00, 0x00, 0x00, 0x00]),
        Bytes::from(vec![0x00, 0xff, 0xff, 0xff, 0xff]),
        Bytes::from(vec![0x00, 0x00]),
        Bytes::from(vec![0x00, 0x00, 0x00, 0x00, 0x01]),
    ];
    let invalid_bin = Bytes::from(vec![b'Z', b'!', b'8']);
    let pseudo = String::from(":path");
    let mut out = Vec::with_capacity(NEGATIVE_COUNT);
    for i in 0..NEGATIVE_COUNT {
        let refused = match i % 8 {
            0 => tonic_refused(black_box(&bad_frames[0])),
            1 => tonic_refused(black_box(&bad_frames[1])),
            2 => tonic_refused(black_box(&bad_frames[2])),
            3 => tonic_refused(black_box(&bad_frames[3])),
            4 => tonic_refused(black_box(&bad_frames[4])),
            5 => unsafe {
                tonic::metadata::MetadataValue::<tonic::metadata::Binary>::from_shared_unchecked(black_box(invalid_bin.clone()))
            }.to_bytes().is_err(),
            6 => black_box(pseudo.as_str()).parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>().is_err(),
            _ => black_box(pseudo.as_str()).parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>().is_err(),
        };
        out.push(refused as u8);
    }
    Bytes::from(out)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 2 { panic!("operation"); }
    let op = &a[1];
    if op == "generate" {
        generate(a.get(2).map(String::as_str).unwrap_or(".")).unwrap();
        return;
    }
    let dir = a.get(2).map(String::as_str).unwrap_or(".");
    let fifo = match (a.get(3), a.get(4), a.get(5)) {
        (Some(flag), Some(ctl), Some(ack)) if flag == "--perf-fifo" => Some((ctl.as_str(), ack.as_str())),
        (None, None, None) => None,
        _ => panic!("invalid perf fifo arguments"),
    };
    let (units, ans, elapsed) = match op.as_str() {
        "small-16k" | "small-frag" | "decode-owned" => {
            let frames = read_items(&format!("{dir}/small.bin"));
            let chunks = pack_16k(&frames);
            let chunks = if op == "small-frag" { split_chunks(&chunks) } else { chunks };
            let owned = op == "decode-owned";
            let (xs, elapsed) = timed(fifo, || tonic_decode_all(chunks, owned));
            let mut out = Vec::with_capacity(xs.len() * 8);
            for x in xs { out.extend(x.to_le_bytes()); }
            (SMALL_COUNT as u64, Bytes::from(out), elapsed)
        },
        "large" => {
            let frames = read_items(&format!("{dir}/large.bin"));
            let (xs, elapsed) = timed(fifo, || tonic_decode_all(frames, false));
            let mut out = Vec::with_capacity(xs.len() * 8);
            for x in xs { out.extend(x.to_le_bytes()); }
            (LARGE_COUNT as u64, Bytes::from(out), elapsed)
        },
        "frame-small" => {
            let xs = read_items(&format!("{dir}/small_messages.bin"));
            let (ans, elapsed) = timed(fifo, || tonic_encode(xs));
            (SMALL_COUNT as u64, ans, elapsed)
        },
        "frame-large" => {
            let xs = read_items(&format!("{dir}/large_messages.bin"));
            let (ans, elapsed) = timed(fifo, || tonic_encode(xs));
            (LARGE_COUNT as u64, ans, elapsed)
        },
        "timeouts" => {
            let xs = vec![
                String::from("1n"),
                String::from("10u"),
                String::from("1234S"),
                String::from("00000001M"),
                String::from("99999999M"),
                String::from("0S"),
            ];
            let (out, elapsed) = timed(fifo, || {
                let mut out = Vec::with_capacity(METADATA_BATCHES * xs.len() * 8);
                for _ in 0..METADATA_BATCHES {
                    for v in black_box(&xs) {
                        let n = timeout_ns(black_box(v.as_str())).unwrap_or(0);
                        let _ = protocol_timeout(n);
                        out.extend(n.to_le_bytes());
                    }
                }
                out
            });
            (METADATA_BATCHES as u64, Bytes::from(out), elapsed)
        },
        "status" => {
            let codes = vec![400u64, 401, 403, 404, 429, 502, 503, 504, 200];
            let message = String::from("Hello ?");
            let (out, elapsed) = timed(fifo, || {
                let mut out = Vec::with_capacity(METADATA_BATCHES * codes.len() * 10);
                for _ in 0..METADATA_BATCHES {
                    for &n in black_box(&codes) {
                        let c = match n { 400 => Code::Internal, 401 => Code::Unauthenticated, 403 => Code::PermissionDenied, 404 => Code::Unimplemented, 429 | 502 | 503 | 504 => Code::Unavailable, _ => Code::Unknown };
                        let st = Status::new(c, black_box(message.as_str()));
                        let mut h = http::HeaderMap::new();
                        st.add_header(&mut h).unwrap();
                        let parsed = Status::from_header_map(&h).unwrap();
                        out.push(c as i32 as u8);
                        out.extend(parsed.message().as_bytes());
                        out.push(0);
                    }
                }
                out
            });
            (METADATA_BATCHES as u64, Bytes::from(out), elapsed)
        },
        "bin" => {
            let xs = vec![
                Bytes::from(vec![b'f']),
                Bytes::from(vec![b'f', b'o']),
                Bytes::from(vec![b'f', b'o', b'o']),
                Bytes::from(vec![0, 0xff]),
            ];
            let (out, elapsed) = timed(fifo, || {
                let mut out = Vec::with_capacity(METADATA_BATCHES * 32);
                for _ in 0..METADATA_BATCHES {
                    for x in black_box(&xs) {
                        let v = tonic::metadata::MetadataValue::<tonic::metadata::Binary>::from_bytes(black_box(x.as_ref()));
                        out.extend(v.as_encoded_bytes());
                        out.push(0);
                        out.extend(v.to_bytes().unwrap());
                        out.push(0);
                    }
                }
                out
            });
            (METADATA_BATCHES as u64, Bytes::from(out), elapsed)
        },
        "metadata" => {
            let good_key = String::from("x-a_b.9");
            let good_value = b"v ~".to_vec();
            let binary_key = String::from("trace-bin");
            let binary_value = vec![0, 0xff];
            let reserved_key = String::from(":path");
            let bad_value = b"a\nb".to_vec();
            let (out, elapsed) = timed(fifo, || {
                let mut out = Vec::with_capacity(METADATA_BATCHES * 3);
                for _ in 0..METADATA_BATCHES {
                    let key: tonic::metadata::MetadataKey<tonic::metadata::Ascii> = black_box(good_key.as_str()).parse().unwrap();
                    let val: tonic::metadata::MetadataValue<tonic::metadata::Ascii> = tonic::metadata::MetadataValue::try_from(black_box(good_value.as_slice())).unwrap();
                    let binary_key: tonic::metadata::MetadataKey<tonic::metadata::Binary> = black_box(binary_key.as_str()).parse().unwrap();
                    let binary_value = tonic::metadata::MetadataValue::<tonic::metadata::Binary>::from_bytes(black_box(binary_value.as_slice()));
                    out.push((key.as_str() == "x-a_b.9"
                        && val.as_encoded_bytes() == b"v ~"
                        && binary_key.as_str() == "trace-bin"
                        && binary_value.to_bytes().unwrap().as_ref() == b"\0\xff") as u8);
                    out.push(black_box(reserved_key.as_str()).parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>().is_err() as u8);
                    out.push(tonic::metadata::MetadataValue::<tonic::metadata::Ascii>::try_from(black_box(bad_value.as_slice())).is_err() as u8);
                }
                out
            });
            (METADATA_BATCHES as u64, Bytes::from(out), elapsed)
        },
        "negative" => {
            let (ans, elapsed) = timed(fifo, negative_answer);
            (NEGATIVE_COUNT as u64, ans, elapsed)
        },
        _ => panic!("unknown {op}"),
    };
    println!("{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{}\",\"kernel_ns\":{} }}", digest(ans), elapsed);
}

mod sha256 { pub use sha2::*; }
