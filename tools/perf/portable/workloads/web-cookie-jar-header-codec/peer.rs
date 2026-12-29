use cookie::{Cookie, SameSite};
use cookie_store::{CookieStore, StoreAction};
use std::{env, fs, io::{Read, Write}, time::Instant};
use url::Url;

const FNV_OFFSET: u64 = 1469598103934665603;
const FNV_PRIME: u64 = 1099511628211;
fn word(h: u64, x: u64) -> u64 { h.wrapping_mul(FNV_PRIME).wrapping_add(x) }
fn feed(mut h: u64, b: &[u8]) -> u64 { h = word(h, b.len() as u64); for &x in b { h = word(h, x as u64); } h }
fn opt_text(mut h: u64, x: Option<&str>) -> u64 { match x { Some(s) => feed(word(h, 1), s.as_bytes()), None => word(h, 0) } }
fn cookie_digest(mut h: u64, c: &Cookie<'_>) -> u64 {
    h = feed(feed(h, c.name().as_bytes()), c.value().as_bytes());
    h = opt_text(h, c.domain()); h = opt_text(h, c.path());
    h = word(h, c.secure().unwrap_or(false) as u64);
    h = word(h, c.http_only().unwrap_or(false) as u64);
    h = word(h, c.partitioned().unwrap_or(false) as u64);
    h = word(h, match c.same_site() { Some(SameSite::Lax) => 1, Some(SameSite::Strict) => 2, Some(SameSite::None) => 3, None => 0 });
    h = word(h, c.max_age().is_some() as u64);
    word(h, c.expires_datetime().is_some() as u64)
}
fn lines(data: &[u8]) -> Vec<Vec<u8>> { data.split(|&x| x == b'\n').filter(|x| !x.is_empty()).map(|x| x.to_vec()).collect() }
fn read_lines(root: &str, row: &str) -> Vec<Vec<u8>> { lines(&fs::read(format!("{root}/corpus/{row}.txt")).unwrap()) }
fn repeats(row: &str) -> u64 {
    match row { "set-short" | "set-full" | "set-long-4k" | "owned-parse" => 20_000,
        "cookie-1" | "cookie-8" | "cookie-32" => 50_000,
        "write-set-noexpires" | "write-set-expires" | "write-cookie-8" => 50_000, _ => 1 }
}
fn fifo(path: &str, command: &str) {
    let ctl = format!("{path}/perf.ctl"); let ack = format!("{path}/perf.ack");
    if fs::metadata(&ctl).is_err() { return; }
    let mut f = fs::OpenOptions::new().write(true).open(ctl).unwrap(); f.write_all(command.as_bytes()).unwrap(); drop(f);
    let mut f = fs::File::open(ack).unwrap(); let mut b = [0; 5]; f.read_exact(&mut b).unwrap(); assert_eq!(&b, b"ack\n\0");
}
fn header(row: &str, rows: &[Vec<u8>]) -> (u64, u64, u64) {
    let mut h = FNV_OFFSET; let mut ops = 0; let mut total = 0;
    for _ in 0..repeats(row) { for raw in rows {
        total += raw.len() as u64; let s = std::str::from_utf8(raw).unwrap();
        if matches!(row, "set-short" | "set-full" | "set-long-4k") {
            match Cookie::parse(s) { Ok(c) => { h = cookie_digest(h, &c); h = word(h, 1); }, Err(_) => h = word(h, 0) }
        } else if row == "owned-parse" {
            match Cookie::parse(s) { Ok(c) => { let c = c.into_owned(); h = feed(feed(h, c.name().as_bytes()), c.value().as_bytes()); h = word(h, 1); }, Err(_) => h = word(h, 0) }
        } else {
            let mut n = 0; for c in Cookie::split_parse(s) { match c { Ok(c) => { n += 1; h = feed(feed(h, c.name().as_bytes()), c.value().as_bytes()); }, Err(_) => h = word(h, 0) } } h = word(h, n);
        }
        ops += 1;
    }}
    (h, ops, total)
}
fn writer(row: &str) -> (u64, u64, u64) {
    let mut h = FNV_OFFSET; let mut ops = 0; let mut out = String::with_capacity(512);
    let expires = cookie::time::OffsetDateTime::from_unix_timestamp(2064832496).unwrap();
    for _ in 0..repeats(row) {
        out.clear();
        if row == "write-cookie-8" {
            for i in 0..8 { if i > 0 { out.push_str("; "); } out.push_str(&format!("{}=value-0123456789", (b'a' + i as u8) as char)); }
        } else {
            let mut c = Cookie::new("session", "alpha-0123456789");
            if row == "write-set-expires" { c.set_expires(expires); }
            out.push_str(&c.to_string());
        }
        h = feed(h, out.as_bytes()); ops += 1;
    }
    (h, ops, out.len() as u64)
}
fn jar(row: &str, rows: &[Vec<u8>]) -> (u64, u64, u64) {
    let mut h = FNV_OFFSET; let mut ops = 0; let mut total = 0;
    let url = Url::parse("https://site42.example.test/app/index").unwrap();
    let mut store = CookieStore::new();
    for raw in rows { total += raw.len() as u64; let s = std::str::from_utf8(raw).unwrap(); let stored = match store.parse(s, &url) { Ok(StoreAction::Inserted | StoreAction::UpdatedExisting) => 1, Ok(StoreAction::ExpiredExisting) | Err(_) => 0 }; h = word(h, stored); ops += 1; }
    let rounds = if row == "jar-50" { 1000 } else { 30 };
    for _ in 0..rounds {
        let vals: Vec<_> = store.get_request_values(&url).collect(); h = word(h, vals.len() as u64);
        for (name, value) in vals { h = feed(feed(h, name.as_bytes()), value.as_bytes()); }
        if row == "jar-header-3000" { let mut s = String::new(); for (i, (name, value)) in store.get_request_values(&url).enumerate() { if i > 0 { s.push_str("; "); } s.push_str(name); s.push('='); s.push_str(value); } h = feed(h, s.as_bytes()); }
        ops += 1;
    }
    (h, ops, total)
}
fn main() {
    let row = env::args().nth(1).unwrap(); let root = env::args().nth(2).unwrap(); let sample = env::args().nth(3).unwrap();
    let rows = read_lines(&root, &row);
    fifo(&sample, "enable\n"); let start = Instant::now();
    let (h, ops, total) = if row.starts_with("write-") { writer(&row) } else if row.starts_with("jar-") { jar(&row, &rows) } else { header(&row, &rows) };
    let ns = start.elapsed().as_nanos(); fifo(&sample, "disable\n");
    println!(r#"{{"row":"{}","digest":"{}","ops":{},"bytes":{},"kernel_ns":{}}}"#, row, h, ops, total, ns);
}
