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

enum Doc {
    Text(String),
    Line,
    SoftLine,
    Concat(Box<Doc>, Box<Doc>),
    Nest(usize, Box<Doc>),
    Group(Box<Doc>),
}

struct FnDecl {
    name: String,
    module: String,
    params: Vec<(String, String)>,
    ret_ty: String,
    doc_words: Vec<String>,
    stmts: Vec<String>,
    props: Vec<(String, String)>,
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

fn cat(a: Doc, b: Doc) -> Doc { Doc::Concat(Box::new(a), Box::new(b)) }
fn nest(n: usize, d: Doc) -> Doc { Doc::Nest(n, Box::new(d)) }
fn group(d: Doc) -> Doc { Doc::Group(Box::new(d)) }

fn gen_decls(count: u64) -> Vec<FnDecl> {
    let mut s = 54321u64;
    let mods = ["net", "store", "query", "codec", "auth", "sched"];
    let tys = ["u64", "String", "Bytes", "Option[Record]", "List[Entry]", "Map[String, u64]"];
    let vocab = [
        "validates", "incoming", "request", "payload", "against", "active", "schema",
        "enforces", "strict", "budget", "limits", "before", "allocating", "buffers",
        "returns", "normalized", "records", "preserving", "deterministic", "ordering",
    ];
    let mut out = Vec::new();
    for i in 0..count {
        let r1 = next(&mut s);
        let r2 = next(&mut s);
        let m = mods[(r1 % 6) as usize];
        let nparams = (r2 % 4) + 2;
        let mut params = Vec::new();
        for p in 0..nparams {
            let rp = next(&mut s);
            params.push((format!("arg_{}_{}", p, rp % 13), tys[(rp % 6) as usize].to_string()));
        }
        let nwords = (r1 % 10) + 12;
        let mut doc_words = Vec::new();
        for _ in 0..nwords {
            let rw = next(&mut s);
            doc_words.push(vocab[(rw % 20) as usize].to_string());
        }
        let nstmts = (r2 % 4) + 3;
        let mut stmts = Vec::new();
        for k in 0..nstmts {
            let rs = next(&mut s);
            stmts.push(format!("let v{} = check_{}(arg_0, {}, \"tag-{}\")", k, m, rs % 500, rs % 37));
        }
        let props = vec![
            ("module".to_string(), m.to_string()),
            ("cost_class".to_string(), format!("tier-{}", r1 % 4)),
            ("owner".to_string(), format!("team-{}", r2 % 7)),
            ("stability".to_string(), if r1 % 3 == 0 { "stable" } else { "internal" }.to_string()),
        ];
        out.push(FnDecl {
            name: format!("handle_{}_{}", m, i),
            module: m.to_string(),
            params,
            ret_ty: tys[((r1 + r2) % 6) as usize].to_string(),
            doc_words,
            stmts,
            props,
        });
    }
    out
}

fn pad_right(s: &str, width: usize) -> String {
    let mut out = s.to_string();
    while out.len() < width {
        out.push(' ');
    }
    out
}

fn build_decl_doc(d: &FnDecl) -> Doc {
    let mut comment = Doc::Text("///".to_string());
    for w in &d.doc_words {
        comment = cat(comment, cat(Doc::SoftLine, Doc::Text(w.clone())));
    }
    let comment_doc = group(nest(4, comment));

    let mut plist = Doc::Text(String::new());
    for (i, p) in d.params.iter().enumerate() {
        let item = Doc::Text(format!("{}: {}", p.0, p.1));
        if i == 0 {
            plist = item;
        } else {
            plist = cat(plist, cat(Doc::Text(",".to_string()), cat(Doc::SoftLine, item)));
        }
    }
    let sig = group(cat(
        Doc::Text(format!("pub fn {}(", d.name)),
        cat(
            nest(4, cat(Doc::SoftLine, plist)),
            cat(Doc::SoftLine, Doc::Text(format!(") -> {} {{", d.ret_ty))),
        ),
    ));

    let mut body = Doc::Text(String::new());
    for st in &d.stmts {
        body = cat(body, cat(Doc::Line, Doc::Text(format!("{};", st))));
    }

    let max_k = d.props.iter().map(|kv| kv.0.len()).max().unwrap_or(0);
    let mut meta = Doc::Text(String::new());
    for kv in &d.props {
        let padded = pad_right(&kv.0, max_k + 2);
        meta = cat(meta, cat(Doc::Line, Doc::Text(format!("// {}= {}", padded, kv.1))));
    }

    cat(
        comment_doc,
        cat(
            Doc::Line,
            cat(
                sig,
                cat(
                    nest(4, cat(meta, body)),
                    cat(Doc::Line, Doc::Text("}".to_string())),
                ),
            ),
        ),
    )
}

fn fits_flat(d: &Doc, rem: isize) -> isize {
    if rem < 0 {
        return -1;
    }
    match d {
        Doc::Text(s) => rem - s.len() as isize,
        Doc::Line => -1,
        Doc::SoftLine => rem - 1,
        Doc::Concat(a, b) => {
            let r1 = fits_flat(a, rem);
            if r1 < 0 { -1 } else { fits_flat(b, r1) }
        }
        Doc::Nest(_, inner) | Doc::Group(inner) => fits_flat(inner, rem),
    }
}

fn trim_end(s: &str) -> String {
    s.trim_end_matches(' ').to_string()
}

fn push_indent(out: &mut String, n: usize) {
    for _ in 0..n {
        out.push(' ');
    }
}

fn render_doc(
    d: &Doc,
    indent: usize,
    flat: bool,
    width: usize,
    col: &mut usize,
    lines: &mut Vec<String>,
    cur: &mut String,
) {
    match d {
        Doc::Text(s) => {
            cur.push_str(s);
            *col += s.len();
        }
        Doc::Line => {
            lines.push(trim_end(cur));
            cur.clear();
            push_indent(cur, indent);
            *col = indent;
        }
        Doc::SoftLine => {
            if flat {
                cur.push(' ');
                *col += 1;
            } else {
                lines.push(trim_end(cur));
                cur.clear();
                push_indent(cur, indent);
                *col = indent;
            }
        }
        Doc::Concat(a, b) => {
            render_doc(a, indent, flat, width, col, lines, cur);
            render_doc(b, indent, flat, width, col, lines, cur);
        }
        Doc::Nest(n, inner) => {
            render_doc(inner, indent + n, flat, width, col, lines, cur);
        }
        Doc::Group(inner) => {
            let rem = width as isize - *col as isize;
            let use_flat = flat || fits_flat(inner, rem) >= 0;
            render_doc(inner, indent, use_flat, width, col, lines, cur);
        }
    }
}

fn format_all(decls: &[FnDecl], width: usize) -> u64 {
    let mut by_mod: Map<String, Vec<u64>> = new_map();
    let mut rendered = String::new();
    let mut line_no = 1u64;

    for d in decls {
        let doc = build_decl_doc(d);
        let mut lines = Vec::new();
        let mut cur = String::new();
        let mut col = 0usize;
        render_doc(&doc, 0, false, width, &mut col, &mut lines, &mut cur);
        lines.push(trim_end(&cur));

        let start_line = line_no;
        if let Some(xs) = by_mod.get_mut(&d.module) {
            xs.push(start_line);
        } else {
            by_mod.insert(d.module.clone(), vec![start_line]);
        }

        for ln in &lines {
            let num = pad_right(&line_no.to_string(), 6);
            let _ = writeln!(rendered, "{}| {}", num, ln);
            line_no += 1;
        }
        rendered.push('\n');
        line_no += 1;
    }

    let mut mods: Vec<&String> = by_mod.keys().collect();
    mods.sort();
    for m in mods {
        if let Some(xs) = by_mod.get(m) {
            let _ = writeln!(rendered, "# {}: {} items (first={})", m, xs.len(), xs[0]);
        }
    }
    fnv1a(&rendered).wrapping_add(line_no)
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "default".to_string());
    let width = if mode == "narrow" { 44 } else { 72 };
    let decls = gen_decls(1400);
    let reps = 45u64;
    let start = Instant::now();
    let mut digest = 0u64;
    for _ in 0..reps {
        digest = digest.wrapping_add(format_all(&decls, width));
    }
    let ns = start.elapsed().as_nanos();
    println!("{{\"mode\":\"{}\",\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, digest, ns);
}
