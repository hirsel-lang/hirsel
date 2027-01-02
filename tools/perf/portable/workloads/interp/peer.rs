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

#[derive(PartialEq, Eq)]
enum Tok { Int(i64), Str(String), Sym(String), Lp, Rp }

enum Expr {
    Num(i64), Str(String), Var(String),
    Let(String, Box<Expr>),
    Set(String, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    While(Box<Expr>, Box<Expr>),
    Block(Vec<Expr>),
    Call(String, Vec<Expr>),
    Bin(u8, Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    Idx(Box<Expr>, Box<Expr>),
}

#[derive(Clone)]
enum Val { Int(i64), Str(String), List(Vec<Val>), Null }

struct Func { params: Vec<String>, body: Expr }

struct Program { funcs: Map<String, Func>, main: Expr }

#[inline]
fn next(s: &mut u64) -> u64 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *s >> 33
}

fn gen_program(iters: u64, heavy_str: bool) -> String {
    let mut s = 777u64;
    let mut src = String::new();
    src.push_str("(fn fib (n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))\n");
    src.push_str("(fn score (a b tag) (begin\n");
    src.push_str("  (let acc (+ (* a 3) b))\n  (let i 0)\n  (let label tag)\n");
    src.push_str("  (while (< i 6) (begin\n    (let step (% (+ acc (* i 7)) 97))\n");
    src.push_str("    (if (< step 40) (set acc (+ acc step)) (set acc (+ (- acc step) 13)))\n");
    if heavy_str {
        src.push_str("    (set label (+ (+ label \"-\") (str step)))\n");
    }
    src.push_str("    (set i (+ i 1))))\n  (+ acc (len label))))\n");
    src.push_str("(fn fold_arr (xs k) (begin\n  (let i 0) (let tot 0) (let n (len xs))\n");
    src.push_str("  (while (< i n) (begin\n    (let v (idx xs i))\n");
    src.push_str("    (if (!= v k) (set tot (+ tot (* v (+ i 1)))) 0)\n    (set i (+ i 1))))\n  tot))\n");
    src.push_str("(begin\n  (let total 0)\n  (let tbl (list 3 7 11 17 23 29 31 37))\n  (let round 0)\n");
    let _ = writeln!(src, "  (while (< round {}) (begin", iters);
    src.push_str("    (let f (fib (+ 12 (% round 4))))\n");
    src.push_str("    (let sc (score f round (+ \"k\" (str (% round 19)))))\n");
    src.push_str("    (let arr (list (% round 13) (% sc 29) (% f 31) (idx tbl (% round 8)) (% (+ sc f) 41)))\n");
    src.push_str("    (let fl (fold_arr arr (% round 17)))\n");
    src.push_str("    (set total (+ (+ total sc) fl))\n    (set round (+ round 1))))\n");
    let bonus = next(&mut s) % 100;
    let _ = writeln!(src, "  (+ total {}))", bonus);
    src
}

fn tokenize(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
            i += 1;
        } else if c == b'(' {
            out.push(Tok::Lp); i += 1;
        } else if c == b')' {
            out.push(Tok::Rp); i += 1;
        } else if c == b'"' {
            i += 1;
            let start = i;
            while i < b.len() && b[i] != b'"' { i += 1; }
            out.push(Tok::Str(src[start..i].to_string()));
            i += 1;
        } else if c.is_ascii_digit() {
            let mut v = 0i64;
            while i < b.len() && b[i].is_ascii_digit() {
                v = v * 10 + (b[i] - b'0') as i64;
                i += 1;
            }
            out.push(Tok::Int(v));
        } else {
            let start = i;
            while i < b.len() && !matches!(b[i], b' ' | b'\n' | b'\r' | b'\t' | b'(' | b')') {
                i += 1;
            }
            out.push(Tok::Sym(src[start..i].to_string()));
        }
    }
    out
}

fn expect_sym(ts: &[Tok], at: &mut usize) -> String {
    let s = match &ts[*at] { Tok::Sym(s) => s.clone(), _ => panic!("expected sym") };
    *at += 1;
    s
}

fn parse_expr(ts: &[Tok], at: &mut usize) -> Expr {
    let t = &ts[*at];
    *at += 1;
    match t {
        Tok::Int(n) => Expr::Num(*n),
        Tok::Str(s) => Expr::Str(s.clone()),
        Tok::Sym(s) => Expr::Var(s.clone()),
        Tok::Lp => {
            let head = expect_sym(ts, at);
            let res = match head.as_str() {
                "let" => { let n = expect_sym(ts, at); Expr::Let(n, Box::new(parse_expr(ts, at))) }
                "set" => { let n = expect_sym(ts, at); Expr::Set(n, Box::new(parse_expr(ts, at))) }
                "if" => {
                    let c = parse_expr(ts, at); let a = parse_expr(ts, at); let b = parse_expr(ts, at);
                    Expr::If(Box::new(c), Box::new(a), Box::new(b))
                }
                "while" => {
                    let c = parse_expr(ts, at); let b = parse_expr(ts, at);
                    Expr::While(Box::new(c), Box::new(b))
                }
                "begin" => {
                    let mut xs = Vec::new();
                    while ts[*at] != Tok::Rp { xs.push(parse_expr(ts, at)); }
                    Expr::Block(xs)
                }
                "list" => {
                    let mut xs = Vec::new();
                    while ts[*at] != Tok::Rp { xs.push(parse_expr(ts, at)); }
                    Expr::List(xs)
                }
                "idx" => {
                    let a = parse_expr(ts, at); let b = parse_expr(ts, at);
                    Expr::Idx(Box::new(a), Box::new(b))
                }
                "+" | "-" | "*" | "%" | "<" | "==" | "!=" => {
                    let op = match head.as_str() {
                        "+" => b'+', "-" => b'-', "*" => b'*', "%" => b'%',
                        "<" => b'<', "==" => b'=', _ => b'!',
                    };
                    let a = parse_expr(ts, at); let b = parse_expr(ts, at);
                    Expr::Bin(op, Box::new(a), Box::new(b))
                }
                _ => {
                    let mut args = Vec::new();
                    while ts[*at] != Tok::Rp { args.push(parse_expr(ts, at)); }
                    Expr::Call(head, args)
                }
            };
            *at += 1;
            res
        }
        Tok::Rp => panic!("unexpected )"),
    }
}

fn parse_program(ts: &[Tok]) -> Program {
    let mut at = 0usize;
    let mut funcs = new_map();
    while at + 1 < ts.len() && ts[at] == Tok::Lp && matches!(&ts[at + 1], Tok::Sym(s) if s == "fn") {
        at += 2;
        let name = expect_sym(ts, &mut at);
        at += 1;
        let mut params = Vec::new();
        while ts[at] != Tok::Rp { params.push(expect_sym(ts, &mut at)); }
        at += 1;
        let body = parse_expr(ts, &mut at);
        at += 1;
        funcs.insert(name, Func { params, body });
    }
    let main = parse_expr(ts, &mut at);
    Program { funcs, main }
}

fn env_get(scopes: &[Map<String, Val>], name: &str) -> Val {
    for scope in scopes.iter().rev() {
        if let Some(v) = scope.get(name) { return v.clone(); }
    }
    Val::Null
}

fn env_define(scopes: &mut [Map<String, Val>], name: &str, val: Val) {
    if let Some(top) = scopes.last_mut() {
        if let Some(slot) = top.get_mut(name) { *slot = val; } else { top.insert(name.to_string(), val); }
    }
}

fn env_set(scopes: &mut [Map<String, Val>], name: &str, val: Val) {
    for scope in scopes.iter_mut().rev() {
        if let Some(slot) = scope.get_mut(name) { *slot = val; return; }
    }
    env_define(scopes, name, val);
}

fn as_int(v: &Val) -> i64 { match v { Val::Int(n) => *n, _ => 0 } }

fn eval(e: &Expr, funcs: &Map<String, Func>, scopes: &mut Vec<Map<String, Val>>) -> Val {
    match e {
        Expr::Num(n) => Val::Int(*n),
        Expr::Str(s) => Val::Str(s.clone()),
        Expr::Var(name) => env_get(scopes, name),
        Expr::Let(name, expr) => { let v = eval(expr, funcs, scopes); env_define(scopes, name, v); Val::Null }
        Expr::Set(name, expr) => { let v = eval(expr, funcs, scopes); env_set(scopes, name, v); Val::Null }
        Expr::If(cond, a, b) => if as_int(&eval(cond, funcs, scopes)) != 0 { eval(a, funcs, scopes) } else { eval(b, funcs, scopes) },
        Expr::While(cond, body) => {
            while as_int(&eval(cond, funcs, scopes)) != 0 { let _ = eval(body, funcs, scopes); }
            Val::Null
        }
        Expr::Block(xs) => {
            scopes.push(new_map());
            let mut last = Val::Null;
            for x in xs { last = eval(x, funcs, scopes); }
            scopes.pop();
            last
        }
        Expr::List(xs) => Val::List(xs.iter().map(|x| eval(x, funcs, scopes)).collect()),
        Expr::Idx(base, idx) => {
            let bv = eval(base, funcs, scopes);
            let iv = as_int(&eval(idx, funcs, scopes)) as usize;
            match bv { Val::List(xs) => xs[iv].clone(), _ => Val::Null }
        }
        Expr::Bin(op, a, b) => {
            let lv = eval(a, funcs, scopes);
            let rv = eval(b, funcs, scopes);
            if *op == b'+' {
                if let (Val::Str(ls), Val::Str(rs)) = (&lv, &rv) {
                    let mut s = ls.clone();
                    s.push_str(rs);
                    return Val::Str(s);
                }
                return Val::Int(as_int(&lv).wrapping_add(as_int(&rv)));
            }
            let (l, r) = (as_int(&lv), as_int(&rv));
            match *op {
                b'-' => Val::Int(l.wrapping_sub(r)),
                b'*' => Val::Int(l.wrapping_mul(r)),
                b'%' => Val::Int(if r == 0 { 0 } else { l % r }),
                b'<' => Val::Int(if l < r { 1 } else { 0 }),
                b'=' => Val::Int(if l == r { 1 } else { 0 }),
                _ => Val::Int(if l != r { 1 } else { 0 }),
            }
        }
        Expr::Call(name, arg_exprs) => {
            let args: Vec<Val> = arg_exprs.iter().map(|ae| eval(ae, funcs, scopes)).collect();
            if name == "len" {
                return match &args[0] {
                    Val::Str(s) => Val::Int(s.len() as i64),
                    Val::List(xs) => Val::Int(xs.len() as i64),
                    _ => Val::Int(0),
                };
            }
            if name == "str" { return Val::Str(as_int(&args[0]).to_string()); }
            let func = funcs.get(name).expect("unknown fn");
            let mut frame = new_map();
            for (p, a) in func.params.iter().zip(args.into_iter()) {
                frame.insert(p.clone(), a);
            }
            scopes.push(frame);
            let res = eval(&func.body, funcs, scopes);
            scopes.pop();
            res
        }
    }
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "default".to_string());
    let heavy_str = mode == "strings";
    let iters = if heavy_str { 2200u64 } else { 3000u64 };
    let src = gen_program(iters, heavy_str);
    let start = Instant::now();
    let ts = tokenize(&src);
    let prog = parse_program(&ts);
    let mut scopes = vec![new_map()];
    let res = eval(&prog.main, &prog.funcs, &mut scopes);
    let digest = as_int(&res) as u64;
    let ns = start.elapsed().as_nanos();
    println!("{{\"mode\":\"{}\",\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, digest, ns);
}
