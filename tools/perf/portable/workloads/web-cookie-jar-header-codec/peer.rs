use cookie::{Cookie, SameSite};
use cookie_store::{CookieStore, StoreAction};
use std::{
    env,
    fmt::Write as FmtWrite,
    fs,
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
fn opt_text(mut h: u64, x: Option<&str>) -> u64 {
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
    h = word(h, c.max_age().is_some() as u64);
    word(h, c.expires_datetime().is_some() as u64)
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
fn fold_opt(mut h: u64, x: Option<&str>) -> u64 {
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
fn repeats(row: &str) -> u64 {
    match row {
        "set-short" | "set-full" | "set-long-4k" | "owned-parse" => 20_000,
        "cookie-1" | "cookie-8" | "cookie-32" => 50_000,
        "write-set-noexpires" | "write-set-expires" | "write-cookie-8" => 50_000,
        _ => 1,
    }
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
fn header_digest(row: &str, rows: &[Vec<u8>]) -> u64 {
    let mut h = FNV_OFFSET;
    for raw in rows {
        let s = std::str::from_utf8(raw).unwrap();
        if matches!(row, "set-short" | "set-full" | "set-long-4k") {
            match Cookie::parse(s) {
                Ok(c) => {
                    h = cookie_digest(h, &c);
                    h = word(h, 1);
                }
                Err(_) => h = word(h, 0),
            }
        } else if row == "owned-parse" {
            match Cookie::parse(s) {
                Ok(c) => {
                    let c = c.into_owned();
                    h = feed(feed(h, c.name().as_bytes()), c.value().as_bytes());
                    h = word(h, 1);
                }
                Err(_) => h = word(h, 0),
            }
        } else {
            let mut n = 0;
            for c in Cookie::split_parse(s) {
                match c {
                    Ok(c) => {
                        n += 1;
                        h = feed(feed(h, c.name().as_bytes()), c.value().as_bytes());
                    }
                    Err(_) => h = word(h, 0),
                }
            }
            h = word(h, n);
        }
    }
    h
}
fn header_timed(row: &str, rows: &[Vec<u8>]) -> (u64, u64, u64) {
    let mut fold = FNV_OFFSET;
    let mut ops = 0;
    let mut total = 0;
    for _ in 0..repeats(row) {
        for raw in rows {
            total += raw.len() as u64;
            let s = std::str::from_utf8(raw).unwrap();
            if matches!(row, "set-short" | "set-full" | "set-long-4k") {
                match Cookie::parse(s) {
                    Ok(c) => {
                        fold = fold_cookie(fold, &c);
                        fold = word(fold, 1);
                    }
                    Err(_) => fold = word(fold, 0),
                }
            } else if row == "owned-parse" {
                match Cookie::parse(s) {
                    Ok(c) => {
                        let c = c.into_owned();
                        fold = fold_bytes(fold, c.name().as_bytes());
                        fold = fold_bytes(fold, c.value().as_bytes());
                        fold = word(fold, 1);
                    }
                    Err(_) => fold = word(fold, 0),
                }
            } else {
                let mut n = 0;
                for c in Cookie::split_parse(s) {
                    match c {
                        Ok(c) => {
                            n += 1;
                            fold = fold_bytes(fold, c.name().as_bytes());
                            fold = fold_bytes(fold, c.value().as_bytes());
                        }
                        Err(_) => fold = word(fold, 0),
                    }
                }
                fold = word(fold, n);
            }
            ops += 1;
        }
    }
    (fold, ops, total)
}
fn writer_once(row: &str) -> String {
    let mut out = String::with_capacity(512);
    if row == "write-cookie-8" {
        for (i, name) in ["a", "b", "c", "d", "e", "f", "g", "h"]
            .into_iter()
            .enumerate()
        {
            if i > 0 {
                out.push_str("; ");
            }
            let c = Cookie::new(name, "value-0123456789");
            write!(&mut out, "{}", c.stripped()).unwrap();
        }
    } else {
        let mut c = Cookie::new("session", "alpha-0123456789");
        if row == "write-set-expires" {
            c.set_expires(cookie::time::OffsetDateTime::from_unix_timestamp(2064832496).unwrap());
        }
        write!(&mut out, "{c}").unwrap();
    }
    out
}
fn writer_digest(row: &str) -> u64 {
    feed(FNV_OFFSET, writer_once(row).as_bytes())
}
fn writer_timed(row: &str) -> (u64, u64, u64) {
    let mut fold = FNV_OFFSET;
    let mut ops = 0;
    let mut out = String::with_capacity(512);
    for _ in 0..repeats(row) {
        out.clear();
        if row == "write-cookie-8" {
            for (i, name) in ["a", "b", "c", "d", "e", "f", "g", "h"]
                .into_iter()
                .enumerate()
            {
                if i > 0 {
                    out.push_str("; ");
                }
                let c = Cookie::new(name, "value-0123456789");
                write!(&mut out, "{}", c.stripped()).unwrap();
            }
        } else {
            let mut c = Cookie::new("session", "alpha-0123456789");
            if row == "write-set-expires" {
                c.set_expires(
                    cookie::time::OffsetDateTime::from_unix_timestamp(2064832496).unwrap(),
                );
            }
            write!(&mut out, "{c}").unwrap();
        }
        fold = fold_bytes(fold, out.as_bytes());
        ops += 1;
    }
    (fold, ops, out.len() as u64)
}
fn store_all(store: &mut CookieStore, rows: &[Vec<u8>], url: &Url, mut h: u64) -> (u64, u64) {
    for raw in rows {
        let s = std::str::from_utf8(raw).unwrap();
        let stored = match store.parse(s, url) {
            Ok(StoreAction::Inserted | StoreAction::UpdatedExisting) => 1,
            Ok(StoreAction::ExpiredExisting) | Err(_) => 0,
        };
        h = word(h, stored);
    }
    (h, rows.iter().map(|x| x.len() as u64).sum())
}
fn jar_digest(row: &str, rows: &[Vec<u8>]) -> u64 {
    let url = Url::parse("https://site42.example.test/app/index").unwrap();
    let mut store = CookieStore::new();
    let (mut h, _) = store_all(&mut store, rows, &url, FNV_OFFSET);
    let vals: Vec<_> = store.get_request_values(&url).collect();
    h = word(h, vals.len() as u64);
    for (name, value) in vals {
        h = feed(feed(h, name.as_bytes()), value.as_bytes());
    }
    if row == "jar-header-3000" {
        let mut s = String::new();
        for (i, (name, value)) in store.get_request_values(&url).enumerate() {
            if i > 0 {
                s.push_str("; ");
            }
            s.push_str(name);
            s.push('=');
            s.push_str(value);
        }
        h = feed(h, s.as_bytes());
    }
    h
}
fn harness_timed(row: &str, rows: &[Vec<u8>]) -> (u64, u64, u64) {
    let mut fold = FNV_OFFSET;
    let mut ops = 0;
    let mut total = 0;
    if row.starts_with("write-") {
        let out = writer_once(row);
        for _ in 0..repeats(row) {
            fold = fold_bytes(fold, out.as_bytes());
            ops += 1;
        }
        total = out.len() as u64;
    } else {
        for _ in 0..repeats(row) {
            for raw in rows {
                total += raw.len() as u64;
                fold = fold_bytes(fold, raw);
                ops += 1;
            }
        }
        if row.starts_with("jar-") {
            let rounds = if row == "jar-50" { 1000 } else { 30 };
            for _ in 0..rounds {
                fold = word(fold, 0);
                ops += 1;
            }
        }
    }
    (fold, ops, total)
}
fn jar_timed(row: &str, rows: &[Vec<u8>]) -> (u64, u64, u64) {
    let url = Url::parse("https://site42.example.test/app/index").unwrap();
    let mut store = CookieStore::new();
    let (mut fold, total) = store_all(&mut store, rows, &url, FNV_OFFSET);
    let rounds = if row == "jar-50" { 1000 } else { 30 };
    let mut ops = rows.len() as u64;
    for _ in 0..rounds {
        let mut count = 0u64;
        let mut first_name = "";
        let mut first_value = "";
        let mut last_name = "";
        let mut last_value = "";
        for (name, value) in store.get_request_values(&url) {
            if count == 0 {
                first_name = name;
                first_value = value;
            }
            last_name = name;
            last_value = value;
            count += 1;
        }
        fold = word(fold, count);
        if count > 0 {
            fold = fold_bytes(fold, first_name.as_bytes());
            fold = fold_bytes(fold, last_name.as_bytes());
            fold = fold_bytes(fold, first_value.as_bytes());
            fold = fold_bytes(fold, last_value.as_bytes());
        }
        if row == "jar-header-3000" {
            let mut s = String::new();
            for (i, (name, value)) in store.get_request_values(&url).enumerate() {
                if i > 0 {
                    s.push_str("; ");
                }
                s.push_str(name);
                s.push('=');
                s.push_str(value);
            }
            fold = fold_bytes(fold, s.as_bytes());
        }
        ops += 1;
    }
    (fold, ops, total)
}
fn main() {
    let row = env::args().nth(1).unwrap();
    let root = env::args().nth(2).unwrap();
    let sample = env::args().nth(3).unwrap();
    let actual = row.strip_prefix("harness-").unwrap_or(&row);
    let rows = read_lines(&root, actual);
    if row.starts_with("harness-") {
        fifo(&sample, "enable\n");
        let start = Instant::now();
        let (fold, ops, total) = harness_timed(actual, &rows);
        let ns = start.elapsed().as_nanos();
        fifo(&sample, "disable\n");
        println!(
            r#"{{"row":"{}","digest":"{}","fold":"{}","ops":{},"bytes":{},"kernel_ns":{}}}"#,
            row, FNV_OFFSET, fold, ops, total, ns
        );
        return;
    }
    let digest = if row.starts_with("write-") {
        writer_digest(&row)
    } else if row.starts_with("jar-") {
        jar_digest(&row, &rows)
    } else {
        header_digest(&row, &rows)
    };
    fifo(&sample, "enable\n");
    let start = Instant::now();
    let (fold, ops, total) = if row.starts_with("write-") {
        writer_timed(&row)
    } else if row.starts_with("jar-") {
        jar_timed(&row, &rows)
    } else {
        header_timed(&row, &rows)
    };
    let ns = start.elapsed().as_nanos();
    fifo(&sample, "disable\n");
    println!(
        r#"{{"row":"{}","digest":"{}","fold":"{}","ops":{},"bytes":{},"kernel_ns":{}}}"#,
        row, digest, fold, ops, total, ns
    );
}
