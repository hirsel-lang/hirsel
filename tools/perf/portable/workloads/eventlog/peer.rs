use std::env;
use std::fmt::Write;
use std::time::Instant;

#[cfg(fxhash)]
mod fast_map {
    use std::collections::HashMap as StdHashMap;
    use std::hash::{BuildHasher, Hasher};
    #[derive(Default, Clone, Copy)]
    pub struct FxHasher { hash: u64 }
    const K: u64 = 0x517cc1b727220a95;
    impl FxHasher {
        #[inline]
        fn add(&mut self, i: u64) { self.hash = (self.hash.rotate_left(5) ^ i).wrapping_mul(K); }
    }
    impl Hasher for FxHasher {
        #[inline]
        fn write(&mut self, mut b: &[u8]) {
            while b.len() >= 8 { self.add(u64::from_ne_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]])); b = &b[8..]; }
            if b.len() >= 4 { self.add(u32::from_ne_bytes([b[0],b[1],b[2],b[3]]) as u64); b = &b[4..]; }
            if b.len() >= 2 { self.add(u16::from_ne_bytes([b[0],b[1]]) as u64); b = &b[2..]; }
            if !b.is_empty() { self.add(b[0] as u64); }
        }
        #[inline] fn write_u8(&mut self, i: u8) { self.add(i as u64); }
        #[inline] fn write_u16(&mut self, i: u16) { self.add(i as u64); }
        #[inline] fn write_u32(&mut self, i: u32) { self.add(i as u64); }
        #[inline] fn write_u64(&mut self, i: u64) { self.add(i); }
        #[inline] fn write_usize(&mut self, i: usize) { self.add(i as u64); }
        #[inline] fn finish(&self) -> u64 { self.hash }
    }
    #[derive(Default, Clone, Copy)]
    pub struct FxBuildHasher;
    impl BuildHasher for FxBuildHasher {
        type Hasher = FxHasher;
        #[inline] fn build_hasher(&self) -> FxHasher { FxHasher::default() }
    }
    pub type Map<K, V> = StdHashMap<K, V, FxBuildHasher>;
    #[inline] pub fn new_map<K, V>() -> Map<K, V> { StdHashMap::with_hasher(FxBuildHasher) }
}

#[cfg(not(fxhash))]
mod fast_map {
    use std::collections::HashMap as StdHashMap;
    pub type Map<K, V> = StdHashMap<K, V>;
    #[inline] pub fn new_map<K, V>() -> Map<K, V> { StdHashMap::new() }
}

use fast_map::{new_map, Map};

#[allow(dead_code)]
struct Event {
    id: u64,
    ts: u64,
    service: String,
    region: String,
    user: String,
    kind: String,
    latency_us: u64,
    status: u32,
    payload_bytes: u64,
}

#[derive(Clone)]
struct ServiceMeta {
    service: String,
    owner: String,
    tier: u32,
    sla_us: u64,
}

struct GroupAgg {
    service: String,
    #[allow(dead_code)]
    region: String,
    count: u64,
    errors: u64,
    total_latency: u64,
    max_latency: u64,
    total_bytes: u64,
    latencies: Vec<u64>,
}

struct ReportRow {
    key: String,
    owner: String,
    tier: u32,
    count: u64,
    err_bp: u64,
    p95_us: u64,
    avg_us: u64,
    breaches: u64,
    total_bytes: u64,
}

#[inline]
fn next(s: &mut u64) -> u64 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *s >> 33
}

fn fnv1a(s: &str) -> u64 {
    let b = s.as_bytes();
    let mut h = 14695981039346656037u64;
    for &byte in b {
        h = (h ^ byte as u64).wrapping_mul(1099511628211u64);
    }
    h ^ (b.len() as u64)
}

fn gen_events_text(n: u64) -> String {
    let mut s = 20270102u64;
    let regions = ["us-e", "us-w", "eu-c", "ap-s"];
    let kinds = ["read", "write", "query", "auth"];
    let mut out = String::new();
    for i in 0..n {
        let r1 = next(&mut s);
        let r2 = next(&mut s);
        let r3 = next(&mut s);
        let svc = r1 % 48;
        let reg = regions[(r2 % 4) as usize];
        let usr = r3 % 800;
        let kind = kinds[((r1 >> 6) % 4) as usize];
        let base_lat = (r2 % 2400) + 120;
        let spike = if r3 % 19 == 0 { (r1 % 9000) + 2000 } else { 0 };
        let lat = base_lat + spike;
        let status = if r2 % 25 == 0 { 503 } else if r2 % 17 == 0 { 429 } else { 200 };
        let bytes = ((r1 % 64) + 1) * 128 + (r3 % 512);
        let ts = 1700000000u64 + i * 3;
        let _ = writeln!(out, "{} {} svc-{} {} u{} {} {} {} {}", i, ts, svc, reg, usr, kind, lat, status, bytes);
    }
    out
}

fn gen_services() -> Vec<ServiceMeta> {
    let owners = ["core", "edge", "data", "billing", "search", "auth"];
    let mut out = Vec::new();
    for i in 0u64..48 {
        let tier = ((i % 3) + 1) as u32;
        let sla = if i % 3 == 0 { 1800 } else if i % 3 == 1 { 2600 } else { 4000 };
        out.push(ServiceMeta {
            service: format!("svc-{}", i),
            owner: owners[(i % 6) as usize].to_string(),
            tier,
            sla_us: sla,
        });
    }
    out
}

fn parse_event(line: &str) -> Option<Event> {
    let parts: Vec<&str> = line.split(' ').collect();
    if parts.len() != 9 {
        return None;
    }
    let id: u64 = parts[0].parse().ok()?;
    let ts: u64 = parts[1].parse().ok()?;
    let latency_us: u64 = parts[6].parse().ok()?;
    let status: u32 = parts[7].parse().ok()?;
    let payload_bytes: u64 = parts[8].parse().ok()?;
    Some(Event {
        id,
        ts,
        service: parts[2].to_string(),
        region: parts[3].to_string(),
        user: parts[4].to_string(),
        kind: parts[5].to_string(),
        latency_us,
        status,
        payload_bytes,
    })
}

fn run_pipeline(raw_text: &str, services: &[ServiceMeta]) -> u64 {
    let events: Vec<Event> = raw_text.lines().filter_map(parse_event).collect();

    let mut meta_map: Map<String, ServiceMeta> = new_map();
    for m in services {
        meta_map.insert(m.service.clone(), m.clone());
    }

    let mut groups: Map<String, GroupAgg> = new_map();
    let mut by_user: Map<String, u64> = new_map();
    let mut total_bytes_all = 0u64;

    for ev in &events {
        total_bytes_all += ev.payload_bytes;
        let key = format!("{}|{}", ev.service, ev.region);
        let err = if ev.status >= 500 { 1u64 } else { 0u64 };
        if let Some(g) = groups.get_mut(&key) {
            g.count += 1;
            g.errors += err;
            g.total_latency += ev.latency_us;
            if ev.latency_us > g.max_latency {
                g.max_latency = ev.latency_us;
            }
            g.total_bytes += ev.payload_bytes;
            g.latencies.push(ev.latency_us);
        } else {
            groups.insert(
                key,
                GroupAgg {
                    service: ev.service.clone(),
                    region: ev.region.clone(),
                    count: 1,
                    errors: err,
                    total_latency: ev.latency_us,
                    max_latency: ev.latency_us,
                    total_bytes: ev.payload_bytes,
                    latencies: vec![ev.latency_us],
                },
            );
        }
        if let Some(b) = by_user.get_mut(&ev.user) {
            *b += ev.payload_bytes;
        } else {
            by_user.insert(ev.user.clone(), ev.payload_bytes);
        }
    }

    let mut rows: Vec<ReportRow> = Vec::new();
    for (k, mut g) in groups {
        g.latencies.sort_unstable();
        let n = g.latencies.len();
        let p95_idx = (n * 95) / 100;
        let p95 = if n > 0 { g.latencies[p95_idx.min(n - 1)] } else { 0 };
        let (owner, tier, sla) = match meta_map.get(&g.service) {
            Some(m) => (m.owner.clone(), m.tier, m.sla_us),
            None => ("unknown".to_string(), 9u32, 3000u64),
        };
        let mut breaches = 0u64;
        for &lat in &g.latencies {
            if lat > sla {
                breaches += 1;
            }
        }
        let avg = if g.count > 0 { g.total_latency / g.count } else { 0 };
        let err_bp = if g.count > 0 { (g.errors * 10000) / g.count } else { 0 };
        rows.push(ReportRow {
            key: k,
            owner,
            tier,
            count: g.count,
            err_bp,
            p95_us: p95,
            avg_us: avg,
            breaches,
            total_bytes: g.total_bytes,
        });
    }

    rows.sort_by(|a, b| {
        b.breaches
            .cmp(&a.breaches)
            .then_with(|| b.total_bytes.cmp(&a.total_bytes))
            .then_with(|| a.key.cmp(&b.key))
    });

    let mut users: Vec<(String, u64)> = by_user.into_iter().collect();
    users.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut report = String::new();
    let _ = writeln!(report, "EVENTS={} BYTES={}", events.len(), total_bytes_all);
    for r in &rows {
        let _ = writeln!(
            report,
            "{} owner={} t={} n={} err={} p95={} avg={} br={} b={}",
            r.key, r.owner, r.tier, r.count, r.err_bp, r.p95_us, r.avg_us, r.breaches, r.total_bytes
        );
    }
    for (u, b) in users.iter().take(20) {
        let _ = writeln!(report, "TOP {} {}", u, b);
    }
    fnv1a(&report).wrapping_add(total_bytes_all)
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "default".to_string());
    let reps = if mode == "single" { 1u64 } else { 5u64 };
    let raw = gen_events_text(200000);
    let services = gen_services();
    let start = Instant::now();
    let mut digest = 0u64;
    for _ in 0..reps {
        digest = digest.wrapping_add(run_pipeline(&raw, &services));
    }
    let ns = start.elapsed().as_nanos();
    println!("{{\"mode\":\"{}\",\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, digest, ns);
}
