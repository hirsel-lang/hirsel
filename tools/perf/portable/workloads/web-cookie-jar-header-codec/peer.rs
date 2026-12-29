use cookie::{Cookie, SameSite};
use cookie_store::{CookieStore, StoreAction};
use std::{
    env,
    fmt::Write as FmtWrite,
    fs,
    hint::black_box,
    io::{Read, Write},
    time::Instant,
};
use url::Url;

const FNV_OFFSET: u64 = 1469598103934665603;
const FNV_PRIME: u64 = 1099511628211;
fn word(h: u64, x: u64) -> u64 {
    h.wrapping_mul(FNV_PRIME).wrapping_add(x)
}
fn feed(mut h: u64, b: &[u8]) -> u64 {
    h = word(h, b.len() as u64);
    for &x in b {
        h = word(h, x as u64);
    }
    h
}
fn opt_text(h: u64, x: Option<&str>) -> u64 {
    match x {
        Some(s) => feed(word(h, 1), s.as_bytes()),
        None => word(h, 0),
    }
}
fn cookie_digest(mut h: u64, c: &Cookie<'_>) -> u64 {
    h = feed(feed(h, c.name().as_bytes()), c.value().as_bytes());
    h = opt_text(h, c.domain());
    h = opt_text(h, c.path());
    h = word(h, c.secure().unwrap_or(false) as u64);
    h = word(h, c.http_only().unwrap_or(false) as u64);
    h = word(h, c.partitioned().unwrap_or(false) as u64);
    h = word(
        h,
        match c.same_site() {
            Some(SameSite::Lax) => 1,
            Some(SameSite::Strict) => 2,
            Some(SameSite::None) => 3,
            None => 0,
        },
    );
    h = match c.max_age() {
        Some(x) => word(word(h, 1), x.whole_seconds() as u64),
        None => word(h, 0),
    };
    match c.expires_datetime() {
        Some(x) => word(word(h, 1), x.unix_timestamp() as u64),
        None => word(h, 0),
    }
}
fn fold_bytes(mut h: u64, b: &[u8]) -> u64 {
    h = word(h, b.len() as u64);
    if let Some((&first, &last)) = b.first().zip(b.last()) {
        h = word(h, first as u64);
        h = word(h, last as u64);
    } else {
        h = word(h, 0);
    }
    h
}
fn fold_opt(h: u64, x: Option<&str>) -> u64 {
    match x {
        Some(s) => fold_bytes(word(h, 1), s.as_bytes()),
        None => word(h, 0),
    }
}
fn fold_cookie(mut h: u64, c: &Cookie<'_>) -> u64 {
    h = fold_bytes(h, c.name().as_bytes());
    h = fold_bytes(h, c.value().as_bytes());
    h = fold_opt(h, c.domain());
    h = fold_opt(h, c.path());
    h = word(h, c.secure().unwrap_or(false) as u64);
    h = word(h, c.http_only().unwrap_or(false) as u64);
    h = word(h, c.partitioned().unwrap_or(false) as u64);
    h = word(
        h,
        match c.same_site() {
            Some(SameSite::Lax) => 1,
            Some(SameSite::Strict) => 2,
            Some(SameSite::None) => 3,
            None => 0,
        },
    );
    h = word(h, c.max_age().is_some() as u64);
    word(h, c.expires_datetime().is_some() as u64)
}
fn lines(data: &[u8]) -> Vec<Vec<u8>> {
    data.split(|&x| x == b'\n')
        .filter(|x| !x.is_empty())
        .map(|x| x.to_vec())
        .collect()
}
fn read_lines(root: &str, row: &str) -> Vec<Vec<u8>> {
    lines(&fs::read(format!("{root}/corpus/{row}.txt")).unwrap())
}
fn fifo(path: &str, command: &str) {
    let ctl = format!("{path}/perf.ctl");
    let ack = format!("{path}/perf.ack");
    if fs::metadata(&ctl).is_err() {
        return;
    }
    let mut f = fs::OpenOptions::new().write(true).open(ctl).unwrap();
    f.write_all(command.as_bytes()).unwrap();
    drop(f);
    let mut f = fs::File::open(ack).unwrap();
    let mut b = [0; 5];
    f.read_exact(&mut b).unwrap();
    assert_eq!(&b, b"ack\n\0");
}
struct Sample {
    fold: u64,
    ops: u64,
    bytes: u64,
    /// Cookies a jar row's request gets, 0 for the other rows.
    matched: u64,
    ns: u128,
}

/// The timed window: perf's counters and the clock are on between `open` and `close`.
struct Window<'a> {
    dir: &'a str,
    start: Instant,
}
impl<'a> Window<'a> {
    fn open(dir: &'a str) -> Self {
        fifo(dir, "enable\n");
        Window {
            dir,
            start: Instant::now(),
        }
    }
    fn close(self) -> u128 {
        let ns = self.start.elapsed().as_nanos();
        fifo(self.dir, "disable\n");
        ns
    }
}

fn repeats(row: &str) -> u64 {
    match row {
        "set-short" => 800_000,
        "set-full" => 300_000,
        "set-long-4k" => 150_000,
        "owned-parse" => 400_000,
        "cookie-1" => 2_000_000,
        "cookie-8" => 300_000,
        "cookie-32" => 60_000,
        "write-set-noexpires" | "write-cookie-8" => 1_500_000,
        "write-set-expires" => 600_000,
        "jar-50" => 80,
        "jar-3000" | "jar-header-3000" => 150,
        "jar-replace" => 1_500,
        _ => 25_000,
    }
}
fn lookup_rounds(row: &str) -> u64 {
    if row == "jar-50" {
        1_000
    } else {
        30
    }
}
fn text(raw: &[u8]) -> &str {
    std::str::from_utf8(raw).unwrap()
}
fn total(rows: &[Vec<u8>]) -> u64 {
    rows.iter().map(|x| x.len() as u64).sum()
}

fn set_row(row: &str, rows: &[Vec<u8>], codec: bool, dir: &str) -> (u64, Sample) {
    let ready: Vec<Cookie> = rows.iter().map(|x| Cookie::parse(text(x)).unwrap()).collect();
    let digest = ready.iter().fold(FNV_OFFSET, cookie_digest);
    let repeats = repeats(row);
    let mut fold = FNV_OFFSET;
    let w = Window::open(dir);
    if codec {
        for _ in 0..repeats {
            for raw in rows {
                fold = match Cookie::parse(text(raw)) {
                    Ok(c) => word(fold_cookie(fold, &c), 1),
                    Err(_) => word(fold, 0),
                };
            }
        }
    } else {
        for _ in 0..repeats {
            for c in &ready {
                fold = word(fold_cookie(fold, c), 1);
            }
        }
    }
    let ns = w.close();
    let ops = repeats * rows.len() as u64;
    (digest, Sample { fold, ops, bytes: repeats * total(rows), matched: 0, ns })
}

fn fold_owned(h: u64, c: &Cookie<'_>) -> u64 {
    fold_bytes(fold_bytes(h, c.name().as_bytes()), c.value().as_bytes())
}
fn owned_row(row: &str, rows: &[Vec<u8>], codec: bool, dir: &str) -> (u64, Sample) {
    let ready: Vec<Cookie<'static>> = rows
        .iter()
        .map(|x| Cookie::parse(text(x)).unwrap().into_owned())
        .collect();
    let mut digest = FNV_OFFSET;
    for c in &ready {
        digest = feed(feed(digest, c.name().as_bytes()), c.value().as_bytes());
        digest = opt_text(digest, c.domain());
        digest = opt_text(digest, c.path());
        digest = word(digest, c.http_only().unwrap_or(false) as u64);
    }
    let repeats = repeats(row);
    let mut fold = FNV_OFFSET;
    let w = Window::open(dir);
    if codec {
        for _ in 0..repeats {
            for raw in rows {
                fold = match Cookie::parse(text(raw)) {
                    Ok(c) => word(fold_owned(fold, &c.into_owned()), 1),
                    Err(_) => word(fold, 0),
                };
            }
        }
    } else {
        for _ in 0..repeats {
            for c in &ready {
                fold = word(fold_owned(fold, c), 1);
            }
        }
    }
    let ns = w.close();
    let ops = repeats * rows.len() as u64;
    (digest, Sample { fold, ops, bytes: repeats * total(rows), matched: 0, ns })
}

fn cookie_row(row: &str, rows: &[Vec<u8>], codec: bool, dir: &str) -> (u64, Sample) {
    let ready: Vec<Vec<Cookie>> = rows
        .iter()
        .map(|x| Cookie::split_parse(text(x)).map(|c| c.unwrap()).collect())
        .collect();
    let mut digest = FNV_OFFSET;
    for cookies in &ready {
        for c in cookies {
            digest = feed(feed(digest, c.name().as_bytes()), c.value().as_bytes());
        }
        digest = word(digest, cookies.len() as u64);
    }
    let repeats = repeats(row);
    let mut fold = FNV_OFFSET;
    let w = Window::open(dir);
    if codec {
        for _ in 0..repeats {
            for raw in rows {
                let mut n = 0;
                for c in Cookie::split_parse(text(raw)) {
                    match c {
                        Ok(c) => {
                            n += 1;
                            fold = fold_owned(fold, &c);
                        }
                        Err(_) => fold = word(fold, 0),
                    }
                }
                fold = word(fold, n);
            }
        }
    } else {
        for _ in 0..repeats {
            for cookies in &ready {
                for c in cookies {
                    fold = fold_owned(fold, c);
                }
                fold = word(fold, cookies.len() as u64);
            }
        }
    }
    let ns = w.close();
    let ops = repeats * rows.len() as u64;
    (digest, Sample { fold, ops, bytes: repeats * total(rows), matched: 0, ns })
}

/// cookie-rs's own display of a pair, into the caller's buffer.
fn write_display(out: &mut String, cookies: &[Cookie<'_>]) {
    for (i, c) in cookies.iter().enumerate() {
        if i > 0 {
            out.push_str("; ");
        }
        write!(out, "{}", c.stripped()).unwrap();
    }
}
/// Plain pushes of the names and values cookie-rs holds, without its writer.
fn write_push(out: &mut String, cookies: &[Cookie<'_>]) {
    for (i, c) in cookies.iter().enumerate() {
        if i > 0 {
            out.push_str("; ");
        }
        out.push_str(c.name());
        out.push('=');
        out.push_str(c.value());
    }
}
fn write_session(out: &mut String, name: &str, value: &str, expires: Option<i64>) {
    let mut c = Cookie::new(name, value);
    if let Some(at) = expires {
        c.set_expires(cookie::time::OffsetDateTime::from_unix_timestamp(at).unwrap());
    }
    write!(out, "{c}").unwrap();
}
fn writer_row(row: &str, rows: &[Vec<u8>], push: bool, codec: bool, dir: &str) -> (u64, Sample) {
    let pairs: Vec<(&str, &str)> = rows.iter().map(|x| text(x).split_once('=').unwrap()).collect();
    let cookies: Vec<Cookie> = pairs.iter().map(|&(n, v)| Cookie::new(n, v)).collect();
    let (name, value) = pairs[0];
    let expires = black_box((row == "write-set-expires").then_some(2_064_832_496));
    let mut out = String::with_capacity(512);
    match (row == "write-cookie-8", push) {
        (true, false) => write_display(&mut out, &cookies),
        (true, true) => write_push(&mut out, &cookies),
        _ => write_session(&mut out, name, value, expires),
    }
    let digest = feed(FNV_OFFSET, out.as_bytes());
    let repeats = repeats(row);
    let mut fold = FNV_OFFSET;
    let w = Window::open(dir);
    if !codec {
        for _ in 0..repeats {
            fold = fold_bytes(fold, black_box(&out).as_bytes());
        }
    } else if row != "write-cookie-8" {
        for _ in 0..repeats {
            out.clear();
            write_session(&mut out, name, value, expires);
            fold = fold_bytes(fold, out.as_bytes());
        }
    } else if push {
        for _ in 0..repeats {
            out.clear();
            write_push(&mut out, &cookies);
            fold = fold_bytes(fold, out.as_bytes());
        }
    } else {
        for _ in 0..repeats {
            out.clear();
            write_display(&mut out, &cookies);
            fold = fold_bytes(fold, out.as_bytes());
        }
    }
    let ns = w.close();
    (digest, Sample { fold, ops: repeats, bytes: repeats * out.len() as u64, matched: 0, ns })
}

fn store(store: &mut CookieStore, raw: &[u8], url: &Url) -> u64 {
    match store.parse(text(raw), url) {
        Ok(StoreAction::Inserted | StoreAction::UpdatedExisting) => 1,
        Ok(StoreAction::ExpiredExisting) | Err(_) => 0,
    }
}
fn header(store: &CookieStore, url: &Url) -> String {
    let mut s = String::new();
    for (i, (name, value)) in store.get_request_values(url).enumerate() {
        if i > 0 {
            s.push_str("; ");
        }
        s.push_str(name);
        s.push('=');
        s.push_str(value);
    }
    s
}
fn fold_matches<'a>(h: u64, pairs: impl Iterator<Item = (&'a str, &'a str)>) -> u64 {
    let mut count = 0;
    let mut first = ("", "");
    let mut last = ("", "");
    for pair in pairs {
        if count == 0 {
            first = pair;
        }
        last = pair;
        count += 1;
    }
    let mut h = word(h, count);
    if count > 0 {
        h = fold_bytes(h, first.0.as_bytes());
        h = fold_bytes(h, last.0.as_bytes());
        h = fold_bytes(h, first.1.as_bytes());
        h = fold_bytes(h, last.1.as_bytes());
    }
    h
}
/// The page that sets a jar row's cookie, on the host its Domain attribute names.
fn setter(raw: &[u8]) -> Url {
    let host = text(raw).split("Domain=").nth(1).unwrap().split(';').next().unwrap();
    Url::parse(&format!("https://{host}/app/index")).unwrap()
}
fn jar_row(row: &str, rows: &[Vec<u8>], codec: bool, dir: &str) -> (u64, Sample) {
    let at: Vec<Url> = rows.iter().map(|raw| setter(raw)).collect();
    let lookup = Url::parse("https://site42.example.test/app/index/detail").unwrap();
    let mut ready = CookieStore::new();
    let stored: Vec<u64> = rows.iter().zip(&at).map(|(raw, at)| store(&mut ready, raw, at)).collect();
    let matched: Vec<(&str, &str)> = ready.get_request_values(&lookup).collect();
    let line = header(&ready, &lookup);
    let mut digest = stored.iter().fold(FNV_OFFSET, |h, &x| word(h, x));
    digest = word(digest, matched.len() as u64);
    for (name, value) in &matched {
        digest = feed(feed(digest, name.as_bytes()), value.as_bytes());
    }
    let with_header = row == "jar-header-3000";
    if with_header {
        digest = feed(digest, line.as_bytes());
    }
    let repeats = repeats(row);
    let rounds = lookup_rounds(row);
    let mut fold = FNV_OFFSET;
    let w = Window::open(dir);
    if codec {
        for _ in 0..repeats {
            let mut jar = CookieStore::new();
            for (raw, at) in rows.iter().zip(&at) {
                fold = word(fold, store(&mut jar, raw, at));
            }
            for _ in 0..rounds {
                fold = fold_matches(fold, jar.get_request_values(&lookup));
                if with_header {
                    fold = fold_bytes(fold, header(&jar, &lookup).as_bytes());
                }
            }
        }
    } else {
        let ends: Vec<(&str, &str)> = matched.first().into_iter().chain(matched.last()).copied().collect();
        for _ in 0..repeats {
            for &x in &stored {
                fold = word(fold, x);
            }
            for _ in 0..rounds {
                fold = word(fold, matched.len() as u64);
                if let [first, last] = black_box(&ends)[..] {
                    fold = fold_bytes(fold, first.0.as_bytes());
                    fold = fold_bytes(fold, last.0.as_bytes());
                    fold = fold_bytes(fold, first.1.as_bytes());
                    fold = fold_bytes(fold, last.1.as_bytes());
                }
                if with_header {
                    fold = fold_bytes(fold, line.as_bytes());
                }
            }
        }
    }
    let ns = w.close();
    let ops = repeats * (rows.len() as u64 + rounds);
    (digest, Sample { fold, ops, bytes: repeats * total(rows), matched: matched.len() as u64, ns })
}

/// `harness-ROW` runs the loop and the fold of ROW over results prepared before the window.
fn main() {
    let args: Vec<String> = env::args().collect();
    let (name, root) = (&args[1], &args[2]);
    // The runner names a sample's folder relative to the setup folder.
    let dir = &format!("{root}/{}", args[3]);
    let push = args.get(4).is_some_and(|x| x == "push_str");
    let (row, codec) = match name.strip_prefix("harness-") {
        Some(row) => (row, false),
        None => (name.as_str(), true),
    };
    let rows = read_lines(root, row);
    let (digest, s) = if row.starts_with("write-") {
        writer_row(row, &rows, push, codec, dir)
    } else if row.starts_with("jar-") {
        jar_row(row, &rows, codec, dir)
    } else if row.starts_with("cookie-") {
        cookie_row(row, &rows, codec, dir)
    } else if row == "owned-parse" {
        owned_row(row, &rows, codec, dir)
    } else {
        set_row(row, &rows, codec, dir)
    };
    println!(
        r#"{{"row":"{}","digest":"{}","fold":"{}","ops":{},"bytes":{},"matched":{},"kernel_ns":{}}}"#,
        name, digest, s.fold, s.ops, s.bytes, s.matched, s.ns
    );
}
