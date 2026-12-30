use prometheus_client::{
    encoding::{prometheus_text, text},
    metrics::{counter::Counter, family::Family, gauge::Gauge, histogram::Histogram},
    registry::Registry,
};
use std::io::{Read, Write};
use std::sync::atomic::AtomicU64;
use std::{env, fs, thread, time::Instant};

const SCRAPES: usize = 100;

type Labels = Vec<(String, String)>;
enum Metric {
    Count(Family<Labels, Counter<f64, AtomicU64>>),
    Level(Family<Labels, Gauge<f64, AtomicU64>>),
    Latency(Family<Labels, Histogram>),
}

enum Held {
    Count(Counter<f64, AtomicU64>),
    Level(Gauge<f64, AtomicU64>),
    Latency(Histogram),
}

fn register(registry: &mut Registry, i: usize) -> Metric {
    let name = format!("http_{}", i + 100);
    let help = "HTTP telemetry";
    match i % 3 {
        0 => {
            let f = Family::default();
            registry.register(name, help, f.clone());
            Metric::Count(f)
        }
        1 => {
            let f = Family::default();
            registry.register(name, help, f.clone());
            Metric::Level(f)
        }
        _ => {
            let f = Family::<Labels, Histogram>::new_with_constructor(|| {
                Histogram::new([0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1., 2.5, 5., 10.])
            });
            registry.register(name, help, f.clone());
            Metric::Latency(f)
        }
    }
}

fn update(batch: &[u8], metrics: &[Metric], labels: &[Labels]) {
    for chunk in batch.chunks_exact(4) {
        let id = u16::from_le_bytes([chunk[0], chunk[1]]) as usize;
        let x = u16::from_le_bytes([chunk[2], chunk[3]]) as f64;
        match &metrics[id / 32] {
            Metric::Count(f) => {
                f.get_or_create(&labels[id]).inc_by(x);
            }
            Metric::Level(f) => {
                f.get_or_create(&labels[id]).inc_by(x - 8.);
            }
            Metric::Latency(f) => f.get_or_create(&labels[id]).observe(x / 1024.),
        }
    }
}

fn hold(metrics: &[Metric], labels: &[Labels]) -> Vec<Held> {
    labels
        .iter()
        .enumerate()
        .map(|(id, set)| match &metrics[id / 32] {
            Metric::Count(f) => Held::Count(f.get_or_create_owned(set)),
            Metric::Level(f) => Held::Level(f.get_or_create_owned(set)),
            Metric::Latency(f) => Held::Latency(f.get_or_create_owned(set)),
        })
        .collect()
}

fn update_held(batch: &[u8], series: &[Held]) {
    for chunk in batch.chunks_exact(4) {
        let id = u16::from_le_bytes([chunk[0], chunk[1]]) as usize;
        let x = u16::from_le_bytes([chunk[2], chunk[3]]) as f64;
        match &series[id] {
            Held::Count(c) => {
                c.inc_by(x);
            }
            Held::Level(g) => {
                g.inc_by(x - 8.);
            }
            Held::Latency(h) => h.observe(x / 1024.),
        }
    }
}

fn next(s: &mut u64) -> u64 {
    *s = s.wrapping_add(0x9e3779b97f4a7c15);
    let z = (*s ^ (*s >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn generate() {
    let mut s = 0x4f4d4554;
    let mut events = Vec::with_capacity(8_000_000);
    for _ in 0..2_000_000 {
        let bits = next(&mut s);
        let id = (bits & 2047) as u16;
        let k = ((bits >> 11) & 15) as usize;
        let x = if id / 32 % 3 == 2 {
            [
                0u16, 5, 10, 25, 51, 102, 256, 512, 1024, 2560, 5120, 10240, 10241, 500, 300, 127,
            ][k]
        } else {
            k as u16 + 1
        };
        events.extend(id.to_le_bytes());
        events.extend(x.to_le_bytes());
    }
    fs::write("events.bin", events).unwrap();
    for doc in 0..4 {
        let open = doc < 2;
        let eof = if open { "# EOF\n" } else { "" };
        let mut wire = String::from("# HELP duration Request duration\n# TYPE duration histogram\nduration_bucket{le=\"0.5\"} 1\nduration_bucket{le=\"+Inf\"} 2\nduration_sum 2.5\nduration_count 2\n");
        let mut id = 0;
        while wire.len() + 300 < 1 << 20 {
            let family = 100 + id / 128;
            if id % 128 == 0 {
                wire += &format!("# HELP load_{family} Server load\n# TYPE load_{family} gauge\n");
            }
            let bits = next(&mut s);
            let value = match bits % 16 {
                0 => "+Inf".to_string(),
                1 => "NaN".to_string(),
                2 => "-Inf".to_string(),
                _ => format!("{}.125", bits % 10000),
            };
            let time = if open {
                "1700000000.125"
            } else {
                "1700000000125"
            };
            wire += &format!("load_{family}{{zone=\"z{doc}\\nβ\",route=\"/v1/\\\"requests\\\"\\\\{id}\",host=\"node-{bits:016x}\"}} {value} {time}\n");
            id += 1;
        }
        let end = format!("\"}} 0\n{eof}");
        wire += "# TYPE tail gauge\ntail{pad=\"";
        wire += &"x".repeat((1 << 20) - wire.len() - end.len());
        wire += &end;
        fs::write(format!("scrape-{doc}"), wire).unwrap();
    }
}

fn toggle(paths: &[String], cmd: &[u8]) {
    if paths.is_empty() {
        return;
    }
    let mut ctl = fs::OpenOptions::new().write(true).open(&paths[0]).unwrap();
    ctl.write_all(cmd).unwrap();
    let mut ack = [0; 5];
    fs::File::open(&paths[1])
        .unwrap()
        .read_exact(&mut ack)
        .unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let row = args[0].as_str();
    if row == "generate" {
        return generate();
    }
    let events = fs::read("events.bin").unwrap();
    assert_eq!(events.len(), 8_000_000);
    let mut registry = Registry::default();
    let metrics: Vec<_> = (0..64).map(|i| register(&mut registry, i)).collect();
    let labels: Vec<Labels> = (0..2048)
        .map(|i| {
            vec![
                ("route".into(), format!("r{}", 10000 + i)),
                ("zone".into(), format!("z{}", i % 5)),
            ]
        })
        .collect();
    let workers = match row {
        "record-1" => 1,
        "record-4" => 4,
        "record-8" => 8,
        "record-held" | "record-scrape" | "scrape-open" | "scrape-prom" => 0,
        _ => panic!("unknown row"),
    };
    let mut wire = String::new();
    let series = if row == "record-held" {
        hold(&metrics, &labels)
    } else {
        Vec::new()
    };
    if row.starts_with("scrape-") {
        update(&events, &metrics, &labels);
    }
    let encode = || {
        let mut out = String::new();
        if row == "scrape-prom" {
            prometheus_text::encode(&mut out, &registry)
        } else {
            text::encode(&mut out, &registry)
        }
        .unwrap();
        out
    };
    let measure = args[1] == "time";
    let paths = &args[2..];
    let begin = || {
        if measure {
            toggle(paths, b"enable\n");
        }
        measure.then(Instant::now)
    };
    let start = if workers == 0 {
        let start = begin();
        match row {
            "record-held" => update_held(&events, &series),
            "record-scrape" => {
                for batch in events.chunks_exact(events.len() / SCRAPES) {
                    update(batch, &metrics, &labels);
                    wire = encode();
                }
            }
            _ => {
                for _ in 0..SCRAPES {
                    wire = encode();
                }
            }
        }
        start
    } else {
        let ready = std::sync::Barrier::new(workers);
        let go = std::sync::Barrier::new(workers);
        thread::scope(|scope| {
            let mut chunks = events.chunks_exact(events.len() / workers);
            let first = chunks.next().unwrap();
            let (families, names, ready, go) = (&metrics, &labels, &ready, &go);
            for batch in chunks {
                scope.spawn(move || {
                    ready.wait();
                    go.wait();
                    update(batch, families, names);
                });
            }
            ready.wait();
            let start = begin();
            go.wait();
            update(first, &metrics, &labels);
            start
        })
    };
    let ns = start.map_or(0, |t| t.elapsed().as_nanos());
    if measure {
        toggle(paths, b"disable\n");
    }
    if workers != 0 || row == "record-held" {
        wire = encode();
    }
    print!("{ns}\n{wire}");
}
