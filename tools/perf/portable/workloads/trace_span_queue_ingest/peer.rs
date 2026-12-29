mod corpus;
use corpus::{generate, headers};
use opentelemetry::propagation::{Extractor, Injector, TextMapPropagator};
use opentelemetry::trace::{
    Span as _, SpanContext, SpanId, SpanKind, Status, TraceContextExt, TraceFlags, TraceId,
    Tracer as _, TracerProvider as _,
};
use opentelemetry::{Context, InstrumentationScope, KeyValue, Value};
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::{
    BatchConfigBuilder, BatchSpanProcessor, IdGenerator, Sampler, SdkTracerProvider, Span,
    SpanData, SpanExporter, SpanProcessor,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const EVENTS: usize = 500_000;
const WAVE: usize = 2000;
const FRAME: usize = 57;

struct Window<'a>(&'a [String]);
impl Window<'_> {
    fn signal(&self, command: &[u8]) {
        if let [ctl, ack] = self.0 {
            fs::OpenOptions::new()
                .write(true)
                .open(ctl)
                .unwrap()
                .write_all(command)
                .unwrap();
            let mut answer = [0; 5];
            fs::File::open(ack)
                .unwrap()
                .read_exact(&mut answer)
                .unwrap();
            assert_eq!(&answer, b"ack\n\0");
        }
    }
    fn run<T>(&self, f: impl FnOnce() -> T) -> (u128, T) {
        self.signal(b"enable\n");
        let start = (!self.0.is_empty()).then(Instant::now);
        let result = f();
        let ns = start.map_or(0, |t| t.elapsed().as_nanos());
        self.signal(b"disable\n");
        (ns, result)
    }
}

#[derive(Debug, Default)]
struct Ids {
    trace: AtomicU64,
    span: AtomicU64,
}
impl IdGenerator for Ids {
    fn new_trace_id(&self) -> TraceId {
        TraceId::from((self.trace.fetch_add(1, Ordering::Relaxed) + 1) as u128)
    }
    fn new_span_id(&self) -> SpanId {
        SpanId::from(self.span.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

fn stamp(time: SystemTime) -> u128 {
    let n = time.duration_since(UNIX_EPOCH).unwrap().as_nanos();
    assert!(n < 1_000_000_000);
    n
}

#[derive(Clone, Debug)]
struct Output(Arc<Mutex<Vec<u8>>>);
impl Output {
    fn new(cap: usize) -> Self {
        Self(Arc::new(Mutex::new(Vec::with_capacity(cap))))
    }
    fn take(self) -> Vec<u8> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl SpanProcessor for Output {
    fn on_start(&self, _: &mut Span, _: &Context) {}
    fn on_end(&self, data: SpanData) {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let mut out = self.0.lock().unwrap();
        let sc = &data.span_context;
        write!(
            out,
            "{{\"name\":\"{}\",\"trace_id\":\"{}\",\"span_id\":\"{}\"",
            data.name,
            sc.trace_id(),
            sc.span_id()
        )
        .unwrap();
        if data.parent_span_id != SpanId::INVALID {
            write!(out, ",\"parent_id\":\"{}\"", data.parent_span_id).unwrap();
        }
        let status = match data.status {
            Status::Ok => "OK",
            _ => panic!("missing status"),
        };
        write!(out, ",\"flags\":{},\"start\":\"1970-01-01T00:00:00.{:09}Z\",\"end\":\"1970-01-01T00:00:00.{:09}Z\",\"status\":\"{status}\",\"events\":[", sc.trace_flags().to_u8(), stamp(data.start_time), stamp(data.end_time)).unwrap();
        let [event] = data.events.events.as_slice() else {
            panic!("missing event")
        };
        write!(
            out,
            "{{\"time\":\"1970-01-01T00:00:00.{:09}Z\",\"name\":\"{}\",\"attributes\":{{",
            stamp(event.timestamp),
            event.name
        )
        .unwrap();
        for (i, attr) in event.attributes.iter().enumerate() {
            if i > 0 {
                out.push(b',');
            }
            write!(out, "\"{}\":", attr.key).unwrap();
            match &attr.value {
                Value::String(s) => write!(out, "\"{s}\"").unwrap(),
                Value::I64(n) if attr.key.as_str() == "blob" => {
                    let mut encoded = [0; 4];
                    STANDARD
                        .encode_slice((*n as u16).to_le_bytes(), &mut encoded)
                        .unwrap();
                    out.push(b'"');
                    out.extend_from_slice(&encoded);
                    out.push(b'"');
                }
                Value::Bool(v) => write!(out, "{v}").unwrap(),
                Value::I64(n) => write!(out, "{n}").unwrap(),
                Value::F64(x) => write!(out, "{x}").unwrap(),
                _ => panic!("unknown attribute"),
            }
        }
        out.extend_from_slice(b"}}]}\n");
    }
    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }
    fn shutdown_with_timeout(&self, _: Duration) -> OTelSdkResult {
        Ok(())
    }
}

fn spans(w: &Window) -> (u128, Vec<u8>) {
    let words = fs::read("spans").unwrap();
    let mut batch: Vec<_> = words
        .chunks_exact(8)
        .map(|b| {
            vec![
                KeyValue::new("blob", u16::from_le_bytes([b[0], b[1]]) as i64),
                KeyValue::new(
                    "count",
                    i32::from_le_bytes(b[2..6].try_into().unwrap()) as i64,
                ),
                KeyValue::new("hit", b[6] & 1 != 0),
                KeyValue::new("ratio", (b[6] >> 1) as f64 + 0.5),
                KeyValue::new("route", if b[7] < 128 { "get" } else { "set" }),
            ]
        })
        .collect();
    assert_eq!(batch.len(), EVENTS);
    let output = Output::new(EVENTS * 560);
    let provider = SdkTracerProvider::builder()
        .with_id_generator(Ids::default())
        .with_sampler(Sampler::AlwaysOn)
        .with_span_processor(output.clone())
        .build();
    let tracer = provider.tracer("ingest");
    let empty = Context::new();
    let (ns, ()) = w.run(|| {
        for (i, pair) in batch.chunks_exact_mut(2).enumerate() {
            let at = |offset| UNIX_EPOCH + Duration::from_nanos(i as u64 * 10 + offset);
            let mut root = tracer.build_with_context(tracer.span_builder("root").with_start_time(at(0)), &empty);
            root.add_event_with_timestamp("step", at(1), std::mem::take(&mut pair[0]));
            let parent = empty.with_span(root);
            let mut child = tracer.build_with_context(tracer.span_builder("child").with_start_time(at(2)), &parent);
            child.add_event_with_timestamp("step", at(3), std::mem::take(&mut pair[1]));
            let sc = child.span_context();
            writeln!(output.0.lock().unwrap(), "{{\"time\":\"1970-01-01T00:00:00.{:09}Z\",\"level\":\"INFO\",\"msg\":\"ready\",\"trace_id\":\"{}\",\"span_id\":\"{}\"}}", stamp(at(4)), sc.trace_id(), sc.span_id()).unwrap();
            child.set_status(Status::Ok);
            child.end_with_timestamp(at(5));
            parent.span().set_status(Status::Ok);
            parent.span().end_with_timestamp(at(6));
        }
    });
    (ns, output.take())
}

impl SpanExporter for Output {
    async fn export(&self, batch: Vec<SpanData>) -> OTelSdkResult {
        let mut out = self.0.lock().unwrap();
        for data in batch {
            out.extend_from_slice(data.name.as_bytes());
        }
        Ok(())
    }
}

fn queued(id: usize, frame: &'static [u8], scope: &InstrumentationScope) -> SpanData {
    SpanData {
        span_context: SpanContext::new(
            TraceId::from((id as u128).div_ceil(2)),
            SpanId::from(id as u64),
            TraceFlags::SAMPLED,
            false,
            Default::default(),
        ),
        parent_span_id: if id % 2 == 0 {
            SpanId::from(id as u64 - 1)
        } else {
            SpanId::INVALID
        },
        parent_span_is_remote: false,
        span_kind: SpanKind::Internal,
        name: std::str::from_utf8(frame).unwrap().into(),
        start_time: UNIX_EPOCH,
        end_time: UNIX_EPOCH,
        attributes: Vec::new(),
        dropped_attributes_count: 0,
        events: Default::default(),
        links: Default::default(),
        status: Status::Ok,
        instrumentation_scope: scope.clone(),
    }
}

fn queue(w: &Window, n: usize) -> (u128, Vec<u8>) {
    static FRAMES: OnceLock<Vec<u8>> = OnceLock::new();
    let frames = FRAMES.get_or_init(|| fs::read("frames").unwrap());
    assert_eq!(frames.len(), FRAME * EVENTS);
    let scope = InstrumentationScope::builder("ingest").build();
    let mut jobs: Vec<Vec<_>> = (0..n).map(|_| Vec::with_capacity(EVENTS / n)).collect();
    for (i, frame) in frames.chunks_exact(FRAME).enumerate() {
        jobs[i % n].push(queued(i + 1, frame, &scope));
    }
    let output = Output::new(frames.len());
    let processor = BatchSpanProcessor::new(
        output.clone(),
        BatchConfigBuilder::default()
            .with_max_queue_size(2048)
            .with_max_export_batch_size(512)
            .with_scheduled_delay(Duration::from_secs(60))
            .build(),
    );
    let gate = Barrier::new(n + 1);
    let (ns, offered) = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for job in jobs {
            let (gate, processor) = (&gate, &processor);
            handles.push(s.spawn(move || {
                let mut count = 0;
                let mut data = job.into_iter();
                gate.wait();
                for _ in 0..EVENTS / WAVE {
                    gate.wait();
                    for span in data.by_ref().take(WAVE / n) {
                        processor.on_end(span);
                        count += 1;
                    }
                    gate.wait();
                }
                count
            }));
        }
        gate.wait();
        w.run(|| {
            for _ in 0..EVENTS / WAVE {
                gate.wait();
                gate.wait();
                processor.force_flush().unwrap();
            }
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .sum::<usize>()
        })
    });
    processor.shutdown().unwrap();
    let bytes = output.take();
    assert_eq!(offered, EVENTS);
    assert_eq!(bytes.len(), offered * FRAME);
    let mut next: Vec<_> = (0..n).collect();
    let mut canonical = vec![0; frames.len()];
    for frame in bytes.chunks_exact(FRAME) {
        let id =
            usize::from_str_radix(std::str::from_utf8(&frame[12..28]).unwrap(), 16).unwrap() - 1;
        assert_eq!(next[id % n], id);
        next[id % n] += n;
        canonical[id * FRAME..(id + 1) * FRAME].copy_from_slice(frame);
    }
    assert_eq!(canonical.as_slice(), frames.as_slice(), "damaged export");
    (ns, canonical)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args[0] == "generate" {
        return generate();
    }
    let row = &args[0];
    let timing = args.get(1).is_some_and(|s| s == "time");
    let w = Window(if timing && args.len() == 5 && args[2] == "--perf-fifo" {
        &args[3..]
    } else if timing {
        &args[1..2]
    } else {
        &[]
    });
    let (ns, bytes) = match row.as_str() {
        "vectors" if !timing => headers(&w, true),
        "headers" => headers(&w, false),
        "spans" => spans(&w),
        "queue-1" => queue(&w, 1),
        "queue-4" => queue(&w, 4),
        "queue-8" => queue(&w, 8),
        _ => panic!("unknown row"),
    };
    if timing {
        println!(
            "{{\"row\":\"{row}\",\"kernel_ns\":{ns},\"sha256\":\"{:x}\"}}",
            Sha256::digest(&bytes)
        );
    } else if args.get(1).is_some_and(|s| s == "check") {
        std::io::stdout().write_all(&bytes).unwrap();
    } else {
        println!("{:x}", Sha256::digest(&bytes));
    }
}
