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
    impl FxHasher { #[inline] fn add(&mut self, i: u64) { self.hash = (self.hash.rotate_left(5) ^ i).wrapping_mul(K); } }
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

enum JVal {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<JVal>),
    Obj(Map<String, JVal>),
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

fn gen_doc(n: u64, deep: bool) -> String {
    let mut s = 12345u64;
    let regions = ["US-EAST", "US-WEST", "EU-CENTRAL", "AP-SOUTH"];
    let tiers = ["gold", "silver", "bronze", "free"];
    let mut out = String::new();
    out.push_str("{\"version\":2,\"items\":[");
    for i in 0..n {
        if i > 0 {
            out.push(',');
        }
        let r1 = next(&mut s);
        let r2 = next(&mut s);
        let r3 = next(&mut s);
        let reg = regions[(r1 % 4) as usize];
        let tier = tiers[(r2 % 4) as usize];
        let score = (r3 % 900) as i64 - 100;
        let active = if r1 % 3 == 0 { "false" } else { "true" };
        let tmp_val = if r2 % 2 == 0 { "null" } else { "\"drop-me\"" };
        let _ = write!(
            out,
            "{{\"id\":{},\"name\":\"  item-{}  \",\"region\":\"{}\",\"active\":{},\"score\":{},\"_tmp\":{},\"empty\":null,",
            i, i, reg, active, score, tmp_val
        );
        let _ = write!(
            out,
            "\"tags\":[\"tag-{}\",null,\"tag-{}\",\"dept-{}\"],",
            r1 % 30, r2 % 30, r3 % 12
        );
        let _ = write!(
            out,
            "\"meta\":{{\"owner\":\"user{}\",\"tier\":\"{}\",\"retries\":{},\"note\":\"line1\\n\\\"ok\\\" \\\\ {}\"",
            r1 % 200, tier, r2 % 5, r3 % 97
        );
        if deep {
            let _ = write!(
                out,
                ",\"sub\":{{\"a\":{},\"b\":{},\"flags\":[{},null,\"f-{}\"]}}",
                r1 % 50, r2 % 50, active, r3 % 9
            );
        }
        out.push_str("}}");
    }
    out.push_str("]}");
    out
}

fn skip_ws(b: &[u8], at: &mut usize) {
    while *at < b.len() {
        let c = b[*at];
        if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
            *at += 1;
        } else {
            return;
        }
    }
}

fn parse_str(text: &str, b: &[u8], at: &mut usize) -> String {
    assert_eq!(b[*at], b'"', "expected quote");
    *at += 1;
    let mut out = String::new();
    let mut seg = *at;
    while *at < b.len() {
        let c = b[*at];
        if c == b'"' {
            if seg < *at {
                out.push_str(&text[seg..*at]);
            }
            *at += 1;
            return out;
        }
        if c == b'\\' {
            if seg < *at {
                out.push_str(&text[seg..*at]);
            }
            *at += 1;
            match b[*at] {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'n' => out.push('\n'),
                b't' => out.push('\t'),
                _ => out.push_str(&text[*at..*at + 1]),
            }
            *at += 1;
            seg = *at;
        } else {
            *at += 1;
        }
    }
    panic!("unterminated string");
}

fn parse_int(b: &[u8], at: &mut usize) -> i64 {
    let mut neg = false;
    if *at < b.len() && b[*at] == b'-' {
        neg = true;
        *at += 1;
    }
    let mut v = 0i64;
    while *at < b.len() && b[*at].is_ascii_digit() {
        v = v * 10 + (b[*at] - b'0') as i64;
        *at += 1;
    }
    if neg { -v } else { v }
}

fn parse_val(text: &str, b: &[u8], at: &mut usize) -> JVal {
    skip_ws(b, at);
    match b[*at] {
        b'{' => {
            *at += 1;
            let mut obj = new_map();
            skip_ws(b, at);
            if b[*at] == b'}' {
                *at += 1;
                return JVal::Obj(obj);
            }
            loop {
                skip_ws(b, at);
                let k = parse_str(text, b, at);
                skip_ws(b, at);
                *at += 1;
                let v = parse_val(text, b, at);
                obj.insert(k, v);
                skip_ws(b, at);
                if b[*at] == b',' {
                    *at += 1;
                } else {
                    *at += 1;
                    break;
                }
            }
            JVal::Obj(obj)
        }
        b'[' => {
            *at += 1;
            let mut arr = Vec::new();
            skip_ws(b, at);
            if b[*at] == b']' {
                *at += 1;
                return JVal::Arr(arr);
            }
            loop {
                let v = parse_val(text, b, at);
                arr.push(v);
                skip_ws(b, at);
                if b[*at] == b',' {
                    *at += 1;
                } else {
                    *at += 1;
                    break;
                }
            }
            JVal::Arr(arr)
        }
        b'"' => JVal::Str(parse_str(text, b, at)),
        b't' => {
            *at += 4;
            JVal::Bool(true)
        }
        b'f' => {
            *at += 5;
            JVal::Bool(false)
        }
        b'n' => {
            *at += 4;
            JVal::Null
        }
        _ => JVal::Int(parse_int(b, at)),
    }
}

fn clean_str(s: &str, lower: bool) -> String {
    let trimmed = s.trim_ascii();
    if lower {
        return trimmed.to_lowercase();
    }
    trimmed.replace('-', "_")
}

fn transform(v: JVal, depth: u64) -> JVal {
    match v {
        JVal::Null => JVal::Null,
        JVal::Bool(x) => JVal::Bool(x),
        JVal::Int(n) => JVal::Int(if n < 0 { 0 } else { n }),
        JVal::Str(s) => JVal::Str(clean_str(&s, false)),
        JVal::Arr(xs) => {
            let mut out = Vec::new();
            for item in xs {
                if !matches!(item, JVal::Null) {
                    out.push(transform(item, depth + 1));
                }
            }
            JVal::Arr(out)
        }
        JVal::Obj(m) => {
            let mut out = new_map();
            for (k, val) in m {
                if k.starts_with("_tmp") || matches!(val, JVal::Null) {
                    continue;
                }
                if k == "score" {
                    let nv = match val {
                        JVal::Int(n) => JVal::Int(n * 2 + 10),
                        other => transform(other, depth + 1),
                    };
                    out.insert("points".to_string(), nv);
                } else if k == "region" {
                    let nv = match val {
                        JVal::Str(s) => JVal::Str(clean_str(&s, true)),
                        other => transform(other, depth + 1),
                    };
                    out.insert(k, nv);
                } else {
                    out.insert(k, transform(val, depth + 1));
                }
            }
            if depth >= 2 {
                out.insert("_depth".to_string(), JVal::Int(depth as i64));
            }
            JVal::Obj(out)
        }
    }
}

fn write_escaped(s: &str, out: &mut String) {
    out.push('"');
    let b = s.as_bytes();
    let mut seg = 0usize;
    for (i, &c) in b.iter().enumerate() {
        if c == b'"' || c == b'\\' || c == b'\n' || c == b'\t' {
            if seg < i {
                out.push_str(&s[seg..i]);
            }
            match c {
                b'"' => out.push_str("\\\""),
                b'\\' => out.push_str("\\\\"),
                b'\n' => out.push_str("\\n"),
                _ => out.push_str("\\t"),
            }
            seg = i + 1;
        }
    }
    if seg < b.len() {
        out.push_str(&s[seg..]);
    }
    out.push('"');
}

fn print_val(v: &JVal, out: &mut String) {
    match v {
        JVal::Null => out.push_str("null"),
        JVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JVal::Int(n) => {
            let _ = write!(out, "{}", n);
        }
        JVal::Str(s) => write_escaped(s, out),
        JVal::Arr(xs) => {
            out.push('[');
            for (i, item) in xs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                print_val(item, out);
            }
            out.push(']');
        }
        JVal::Obj(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_escaped(k, out);
                out.push(':');
                if let Some(val) = m.get(*k) {
                    print_val(val, out);
                }
            }
            out.push('}');
        }
    }
}

fn run_once(doc: &str) -> u64 {
    let mut at = 0usize;
    let tree = parse_val(doc, doc.as_bytes(), &mut at);
    let xformed = transform(tree, 0);
    let mut out = String::new();
    print_val(&xformed, &mut out);
    fnv1a(&out)
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "default".to_string());
    let deep = mode == "deep";
    let n = if deep { 1000u64 } else { 1500u64 };
    let reps = 110u64;
    let doc = gen_doc(n, deep);
    let start = Instant::now();
    let mut digest = 0u64;
    for _ in 0..reps {
        digest = digest.wrapping_add(run_once(&doc));
    }
    let ns = start.elapsed().as_nanos();
    println!("{{\"mode\":\"{}\",\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, digest, ns);
}
