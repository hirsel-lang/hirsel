use std::env;
use std::fmt::Write;
use std::time::Instant;

#[cfg(fxhash)]
mod fast_map {
    use std::collections::HashMap as StdHashMap;
    use std::hash::{BuildHasher, Hasher};

    #[derive(Default, Clone, Copy)]
    pub struct FxHasher {
        hash: u64,
    }

    const K: u64 = 0x517cc1b727220a95;

    impl FxHasher {
        #[inline]
        fn add_to_hash(&mut self, i: u64) {
            self.hash = (self.hash.rotate_left(5) ^ i).wrapping_mul(K);
        }
    }

    impl Hasher for FxHasher {
        #[inline]
        fn write(&mut self, mut bytes: &[u8]) {
            while bytes.len() >= 8 {
                let n = u64::from_ne_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3],
                    bytes[4], bytes[5], bytes[6], bytes[7],
                ]);
                self.add_to_hash(n);
                bytes = &bytes[8..];
            }
            if bytes.len() >= 4 {
                let n = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
                self.add_to_hash(n);
                bytes = &bytes[4..];
            }
            if bytes.len() >= 2 {
                let n = u16::from_ne_bytes([bytes[0], bytes[1]]) as u64;
                self.add_to_hash(n);
                bytes = &bytes[2..];
            }
            if !bytes.is_empty() {
                self.add_to_hash(bytes[0] as u64);
            }
        }
        #[inline]
        fn write_u8(&mut self, i: u8) {
            self.add_to_hash(i as u64);
        }
        #[inline]
        fn write_u16(&mut self, i: u16) {
            self.add_to_hash(i as u64);
        }
        #[inline]
        fn write_u32(&mut self, i: u32) {
            self.add_to_hash(i as u64);
        }
        #[inline]
        fn write_u64(&mut self, i: u64) {
            self.add_to_hash(i);
        }
        #[inline]
        fn write_usize(&mut self, i: usize) {
            self.add_to_hash(i as u64);
        }
        #[inline]
        fn finish(&self) -> u64 {
            self.hash
        }
    }

    #[derive(Default, Clone, Copy)]
    pub struct FxBuildHasher;

    impl BuildHasher for FxBuildHasher {
        type Hasher = FxHasher;
        #[inline]
        fn build_hasher(&self) -> FxHasher {
            FxHasher::default()
        }
    }

    pub type Map<K, V> = StdHashMap<K, V, FxBuildHasher>;

    #[inline]
    pub fn new_map<K, V>() -> Map<K, V> {
        StdHashMap::with_hasher(FxBuildHasher)
    }
}

#[cfg(not(fxhash))]
mod fast_map {
    use std::collections::HashMap as StdHashMap;
    pub type Map<K, V> = StdHashMap<K, V>;

    #[inline]
    pub fn new_map<K, V>() -> Map<K, V> {
        StdHashMap::new()
    }
}

use fast_map::{new_map, Map};

#[allow(dead_code)]
struct Hit {
    ip: String,
    user: String,
    path: String,
    status: u32,
    bytes: u64,
    agent: String,
}

struct PathStats {
    hits: u64,
    bytes: u64,
    errors: u64,
}

enum Expr {
    Num(i64),
    Var(String),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
}

#[derive(PartialEq, Eq)]
enum Token {
    Num(i64),
    Name(String),
    Op(u8),
    Open,
    Close,
}

#[inline]
fn next(s: &mut u64) -> u64 {
    *s = s
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *s >> 33
}

fn log_text(n: u64) -> String {
    let mut s = 42u64;
    let mut out = String::new();
    for _ in 0..n {
        let r = next(&mut s);
        let path = next(&mut s) % 500;
        let status = if next(&mut s) % 20 == 0 { 500 } else { 200 };
        let user = next(&mut s) % 1000;
        let bytes = next(&mut s) % 50000;
        let _ = writeln!(
            out,
            "10.0.{}.{} user{} GET /shop/items/{} {} {} Mozilla/5.0",
            r % 7,
            r % 251,
            user,
            path,
            status,
            bytes
        );
    }
    out
}

fn parse_hit(line: &str) -> Option<Hit> {
    let parts: Vec<&str> = line.split(' ').collect();
    if parts.len() != 7 {
        return None;
    }
    let status: u32 = parts[4].parse().ok()?;
    let size: u64 = parts[5].parse().ok()?;
    Some(Hit {
        ip: parts[0].to_string(),
        user: parts[1].to_string(),
        path: parts[3].to_string(),
        status,
        bytes: size,
        agent: parts[6].to_string(),
    })
}

fn weblog(text: &str) -> u64 {
    let hits: Vec<Hit> = text.lines().filter_map(parse_hit).collect();
    let big: Vec<Hit> = hits.into_iter().filter(|h| h.bytes > 1000).collect();

    let mut by_path: Map<String, PathStats> = new_map();
    for h in &big {
        let e = if h.status >= 500 { 1u64 } else { 0u64 };
        if let Some(p) = by_path.get_mut(&h.path) {
            p.hits += 1;
            p.bytes += h.bytes;
            p.errors += e;
        } else {
            by_path.insert(
                h.path.clone(),
                PathStats {
                    hits: 1,
                    bytes: h.bytes,
                    errors: e,
                },
            );
        }
    }

    let mut users: Map<String, Vec<u64>> = new_map();
    for h in &big {
        if let Some(xs) = users.get_mut(&h.user) {
            xs.push(h.bytes);
        } else {
            users.insert(h.user.clone(), vec![h.bytes]);
        }
    }

    let mut rows: Vec<(String, u64)> = by_path.into_iter().map(|(k, v)| (k, v.bytes)).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));

    let mut out = String::new();
    for (k, v) in &rows {
        let _ = writeln!(out, "{}: {}", k, v);
    }

    let mut total = out.len() as u64;
    for xs in users.values() {
        let sum: u64 = xs
            .iter()
            .map(|&x| x * 2)
            .filter(|&x| x % 3 == 0)
            .sum();
        total += sum;
    }
    total
}

fn expr_text(s: &mut u64, depth: u64, out: &mut String) {
    if depth == 0 || next(s) % 5 == 0 {
        if next(s) % 2 == 0 {
            let _ = write!(out, "{}", next(s) % 100);
        } else {
            let _ = write!(out, "v{}", next(s) % 20);
        }
        return;
    }
    out.push('(');
    expr_text(s, depth - 1, out);
    let op = match next(s) % 3 {
        0 => " + ",
        1 => " * ",
        _ => " - ",
    };
    out.push_str(op);
    expr_text(s, depth - 1, out);
    out.push(')');
}

fn tokens(text: &str) -> Vec<Token> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == b' ' {
            i += 1;
        } else if c == b'(' {
            out.push(Token::Open);
            i += 1;
        } else if c == b')' {
            out.push(Token::Close);
            i += 1;
        } else if c.is_ascii_digit() {
            let mut v = 0i64;
            while i < b.len() && b[i].is_ascii_digit() {
                v = v * 10 + (b[i] - b'0') as i64;
                i += 1;
            }
            out.push(Token::Num(v));
        } else if c.is_ascii_lowercase() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_lowercase() || b[i].is_ascii_digit()) {
                i += 1;
            }
            out.push(Token::Name(text[start..i].to_string()));
        } else {
            out.push(Token::Op(c));
            i += 1;
        }
    }
    out
}

fn parse(ts: &[Token], at: &mut usize) -> Expr {
    let t = &ts[*at];
    *at += 1;
    match t {
        Token::Num(n) => Expr::Num(*n),
        Token::Name(s) => Expr::Var(s.clone()),
        Token::Open => {
            let a = parse(ts, at);
            let op = &ts[*at];
            *at += 1;
            let b = parse(ts, at);
            *at += 1;
            if *op == Token::Op(b'+') {
                Expr::Add(Box::new(a), Box::new(b))
            } else if *op == Token::Op(b'*') {
                Expr::Mul(Box::new(a), Box::new(b))
            } else {
                Expr::Sub(Box::new(a), Box::new(b))
            }
        }
        Token::Op(_) | Token::Close => panic!("bad token"),
    }
}

fn simplify(e: Expr) -> Expr {
    match e {
        Expr::Num(n) => Expr::Num(n),
        Expr::Var(s) => Expr::Var(s),
        Expr::Add(a, b) => {
            let x = simplify(*a);
            let y = simplify(*b);
            if let (Expr::Num(n), Expr::Num(m)) = (&x, &y) {
                return Expr::Num(n.wrapping_add(*m));
            }
            if let Expr::Num(0) = x {
                return y;
            }
            Expr::Add(Box::new(x), Box::new(y))
        }
        Expr::Mul(a, b) => {
            let x = simplify(*a);
            let y = simplify(*b);
            if let (Expr::Num(n), Expr::Num(m)) = (&x, &y) {
                return Expr::Num(n.wrapping_mul(*m));
            }
            if let Expr::Num(1) = x {
                return y;
            }
            Expr::Mul(Box::new(x), Box::new(y))
        }
        Expr::Sub(a, b) => {
            let x = simplify(*a);
            let y = simplify(*b);
            if let (Expr::Num(n), Expr::Num(m)) = (&x, &y) {
                return Expr::Num(n.wrapping_sub(*m));
            }
            Expr::Sub(Box::new(x), Box::new(y))
        }
    }
}

fn eval(e: &Expr, env: &Map<String, i64>) -> i64 {
    match e {
        Expr::Num(n) => *n,
        Expr::Var(s) => env.get(s).copied().unwrap_or(0),
        Expr::Add(a, b) => eval(a, env).wrapping_add(eval(b, env)),
        Expr::Mul(a, b) => eval(a, env).wrapping_mul(eval(b, env)),
        Expr::Sub(a, b) => eval(a, env).wrapping_sub(eval(b, env)),
    }
}

fn exprs(texts: &[String]) -> u64 {
    let mut env: Map<String, i64> = new_map();
    for i in 0u64..20 {
        env.insert(format!("v{}", i), (i as i64) + 3);
    }
    let mut total = 0i64;
    for t in texts {
        let ts = tokens(t);
        let mut at = 0usize;
        let e = parse(&ts, &mut at);
        let s = simplify(e);
        total = total.wrapping_add(eval(&s, &env));
    }
    total as u64
}

fn doc_texts(n: u64) -> Vec<String> {
    let mut s = 7u64;
    let mut out = Vec::new();
    for _ in 0..n {
        let mut d = String::new();
        for _ in 0u64..60 {
            let r = next(&mut s);
            match r % 6 {
                0 => d.push_str("The "),
                1 => d.push_str("of "),
                2 => d.push_str("and, "),
                _ => {
                    let _ = write!(d, "Word{}s ", (r >> 4) % 3000);
                }
            }
        }
        out.push(d);
    }
    out
}

fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(' ') {
        let lower = w.to_lowercase();
        let t = lower.strip_suffix(',').unwrap_or(&lower);
        if !t.is_empty() {
            out.push(t.to_string());
        }
    }
    out
}

fn index(docs: &[String]) -> u64 {
    let stop = ["the", "of", "and"];
    let mut inv: Map<String, Vec<u64>> = new_map();
    for (d, text) in docs.iter().enumerate() {
        let d = d as u64;
        let all = words(text);
        for w in all {
            if !stop.contains(&w.as_str()) {
                let stem = w.strip_suffix('s').unwrap_or(&w);
                if let Some(xs) = inv.get_mut(stem) {
                    xs.push(d);
                } else {
                    inv.insert(stem.to_string(), vec![d]);
                }
            }
        }
    }
    let mut total = inv.len() as u64;
    for q in 0u64..2000 {
        let q1 = format!("word{}", q);
        let q2 = format!("word{}", q + 1);
        let a = inv.get(&q1).map(|v| v.as_slice()).unwrap_or(&[]);
        let b = inv.get(&q2).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut i = 0usize;
        let mut j = 0usize;
        let mut both = Vec::new();
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                both.push(a[i]);
                i += 1;
                j += 1;
            } else if a[i] < b[j] {
                i += 1;
            } else {
                j += 1;
            }
        }
        total += both.len() as u64;
    }
    total
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "weblog".to_string());
    let reps = 20u64;
    let mut total = 0u64;
    let ns: u128;
    if mode == "weblog" {
        let text = log_text(20000);
        let start = Instant::now();
        for _ in 0..reps {
            total = total.wrapping_add(weblog(&text));
        }
        ns = start.elapsed().as_nanos();
    } else if mode == "exprs" {
        let mut s = 99u64;
        let mut texts = Vec::new();
        for _ in 0u64..2000 {
            let mut t = String::new();
            expr_text(&mut s, 7, &mut t);
            texts.push(t);
        }
        let start = Instant::now();
        for _ in 0..reps {
            total = total.wrapping_add(exprs(&texts));
        }
        ns = start.elapsed().as_nanos();
    } else {
        let docs = doc_texts(3000);
        let start = Instant::now();
        for _ in 0..reps {
            total = total.wrapping_add(index(&docs));
        }
        ns = start.elapsed().as_nanos();
    }
    println!("{{\"mode\":\"{}\",\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, total, ns);
}
