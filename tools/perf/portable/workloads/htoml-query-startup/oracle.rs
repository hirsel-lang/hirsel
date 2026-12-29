use crate::corpus::*;
use crate::{cli_check, cli_fmt, cli_get, cli_json, sha};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Debug, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self { b: s.as_bytes(), i: 0 }
    }

    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.i >= self.b.len() || self.b[self.i] != b'"' {
            return Err("expected '\"'".into());
        }
        self.i += 1;
        let mut s = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Ok(s),
                b'\\' => {
                    if self.i >= self.b.len() {
                        return Err("truncated escape".into());
                    }
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'"' => s.push('"'),
                        b'\\' => s.push('\\'),
                        b'/' => s.push('/'),
                        b'b' => s.push('\u{0008}'),
                        b'f' => s.push('\u{000c}'),
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'u' => {
                            if self.i + 4 > self.b.len() {
                                return Err("truncated \\u".into());
                            }
                            let hex = std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap();
                            self.i += 4;
                            let code = u32::from_str_radix(hex, 16).map_err(|_| "bad \\u")?;
                            s.push(char::from_u32(code).ok_or("bad scalar")?);
                        }
                        _ => return Err(format!("bad escape \\{}", e as char)),
                    }
                }
                _ => {
                    let start = self.i - 1;
                    while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' {
                        self.i += 1;
                    }
                    s.push_str(std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "utf8")?);
                }
            }
        }
        Err("unterminated string".into())
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        if self.i >= self.b.len() {
            return Err("unexpected eof".into());
        }
        match self.b[self.i] {
            b'"' => Ok(JsonVal::Str(self.parse_str()?)),
            b'{' => {
                self.i += 1;
                let mut map = BTreeMap::new();
                self.skip_ws();
                if self.i < self.b.len() && self.b[self.i] == b'}' {
                    self.i += 1;
                    return Ok(JsonVal::Obj(map));
                }
                loop {
                    let k = self.parse_str()?;
                    self.skip_ws();
                    if self.i >= self.b.len() || self.b[self.i] != b':' {
                        return Err("expected ':'".into());
                    }
                    self.i += 1;
                    let v = self.parse_val()?;
                    map.insert(k, v);
                    self.skip_ws();
                    if self.i >= self.b.len() {
                        return Err("unterminated object".into());
                    }
                    match self.b[self.i] {
                        b',' => self.i += 1,
                        b'}' => {
                            self.i += 1;
                            return Ok(JsonVal::Obj(map));
                        }
                        _ => return Err("expected ',' or '}'".into()),
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut arr = Vec::new();
                self.skip_ws();
                if self.i < self.b.len() && self.b[self.i] == b']' {
                    self.i += 1;
                    return Ok(JsonVal::Arr(arr));
                }
                loop {
                    arr.push(self.parse_val()?);
                    self.skip_ws();
                    if self.i >= self.b.len() {
                        return Err("unterminated array".into());
                    }
                    match self.b[self.i] {
                        b',' => self.i += 1,
                        b']' => {
                            self.i += 1;
                            return Ok(JsonVal::Arr(arr));
                        }
                        _ => return Err("expected ',' or ']'".into()),
                    }
                }
            }
            b't' => {
                if self.b[self.i..].starts_with(b"true") {
                    self.i += 4;
                    Ok(JsonVal::Bool(true))
                } else {
                    Err("bad token".into())
                }
            }
            b'f' => {
                if self.b[self.i..].starts_with(b"false") {
                    self.i += 5;
                    Ok(JsonVal::Bool(false))
                } else {
                    Err("bad token".into())
                }
            }
            b'n' => {
                if self.b[self.i..].starts_with(b"null") {
                    self.i += 4;
                    Ok(JsonVal::Null)
                } else {
                    Err("bad token".into())
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = self.i;
                while self.i < self.b.len()
                    && matches!(self.b[self.i], b'-' | b'+' | b'0'..=b'9' | b'.' | b'e' | b'E')
                {
                    self.i += 1;
                }
                let tok = std::str::from_utf8(&self.b[start..self.i]).unwrap();
                if tok.contains('.') || tok.contains('e') || tok.contains('E') {
                    let f: f64 = tok.parse().map_err(|_| format!("bad float {tok}"))?;
                    Ok(JsonVal::Float(f))
                } else {
                    let n: i64 = tok.parse().map_err(|_| format!("bad int {tok}"))?;
                    Ok(JsonVal::Int(n))
                }
            }
            c => Err(format!("unexpected byte '{}'", c as char)),
        }
    }
}

fn parse_json(s: &str) -> Result<JsonVal, String> {
    let mut p = JsonParser::new(s);
    let v = p.parse_val()?;
    p.skip_ws();
    if p.i != p.b.len() {
        return Err(format!("trailing bytes in json: {}", &s[p.i..]));
    }
    Ok(v)
}

fn push_escaped_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn canonicalize(val: &JsonVal, out: &mut String) {
    match val {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Int(n) => out.push_str(&n.to_string()),
        JsonVal::Float(f) => {
            let v = if *f == 0.0 { 0.0 } else { *f };
            out.push_str(&format!("{v}"));
        }
        JsonVal::Str(s) => push_escaped_json_str(out, s),
        JsonVal::Arr(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                canonicalize(item, out);
            }
            out.push(']');
        }
        JsonVal::Obj(map) => {
            out.push('{');
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                push_escaped_json_str(out, k);
                out.push(':');
                canonicalize(v, out);
            }
            out.push('}');
        }
    }
}

fn canon_json_str(s: &str) -> String {
    let v = parse_json(s).unwrap_or_else(|e| panic!("invalid json ({e}): {s}"));
    let mut out = String::new();
    canonicalize(&v, &mut out);
    out
}

/// Compare `htoml --get` output (raw string for Text/DateTime, compact JSON for others)
/// against `taplo get -o json` output (always JSON). Returns canonical JSON string on match.
fn verify_get_parity(htoml_out: &str, taplo_json: &str, ctx: &str) -> String {
    let taplo_val = parse_json(taplo_json)
        .unwrap_or_else(|e| panic!("{ctx}: invalid taplo json ({e}): {taplo_json}"));
    let htoml_trimmed = htoml_out.strip_suffix('\n').unwrap_or(htoml_out);
    match &taplo_val {
        JsonVal::Str(expected) => {
            assert_eq!(
                htoml_trimmed, expected,
                "{ctx}: scalar string mismatch (htoml={htoml_trimmed:?}, taplo={expected:?})"
            );
        }
        _ => {
            let htoml_val = parse_json(htoml_trimmed).unwrap_or_else(|e| {
                panic!("{ctx}: invalid htoml json ({e}): {htoml_trimmed}")
            });
            assert_eq!(
                htoml_val, taplo_val,
                "{ctx}: structured/numeric mismatch (htoml={htoml_trimmed}, taplo={taplo_json})"
            );
        }
    }
    let mut out = String::new();
    canonicalize(&taplo_val, &mut out);
    out
}

fn taplo_ast_batch(framed_tomls: &[u8]) -> Vec<String> {
    let mut child = Command::new("./peer")
        .arg("ast-batch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(framed_tomls).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "peer ast-batch failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(canon_json_str)
        .collect()
}

pub fn check() {
    let cold_queries: Vec<String> = fs::read_to_string("inputs/cold-queries.txt")
        .unwrap()
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(cold_queries.len(), COLD_COUNT);

    // 1. Cold corpus: --check, --get, --fmt, --json parity across all 64 files
    let mut cold_get_canon = Vec::new();
    let mut cold_json_canon = Vec::new();
    let mut cold_fmt_hirsel_framed = Vec::new();
    let mut cold_fmt_taplo_framed = Vec::new();
    let mut cold_orig_framed = Vec::new();

    for i in 0..COLD_COUNT {
        let path = cold_path(i);
        let raw = fs::read(&path).unwrap();
        writeln!(&mut cold_orig_framed, "{}", raw.len()).unwrap();
        cold_orig_framed.extend_from_slice(&raw);

        // --check
        let h_chk = cli_check(true, &path).output().unwrap();
        let t_chk = cli_check(false, &path).output().unwrap();
        assert!(h_chk.status.success(), "htoml --check failed on {path}");
        assert!(t_chk.status.success(), "taplo check failed on {path}");

        // --get
        let q = &cold_queries[i];
        let h_get = cli_get(true, &path, q).output().unwrap();
        let t_get = cli_get(false, &path, q).output().unwrap();
        assert!(h_get.status.success(), "htoml --get {q} failed on {path}");
        assert!(t_get.status.success(), "taplo get {q} failed on {path}");
        let canon = verify_get_parity(
            std::str::from_utf8(&h_get.stdout).unwrap(),
            std::str::from_utf8(&t_get.stdout).unwrap(),
            &format!("cold[{i}] {q}"),
        );
        cold_get_canon.extend_from_slice(canon.as_bytes());
        cold_get_canon.push(b'\n');

        // --json
        let h_js = cli_json(true, &path).output().unwrap();
        let t_js = cli_json(false, &path).output().unwrap();
        assert!(h_js.status.success(), "htoml --json failed on {path}");
        assert!(t_js.status.success(), "taplo json failed on {path}");
        let hc = canon_json_str(std::str::from_utf8(&h_js.stdout).unwrap());
        let tc = canon_json_str(std::str::from_utf8(&t_js.stdout).unwrap());
        assert_eq!(hc, tc, "cold[{i}] --json mismatch");
        cold_json_canon.extend_from_slice(hc.as_bytes());
        cold_json_canon.push(b'\n');

        // --fmt
        let h_fmt = cli_fmt(true, &path, &raw);
        let t_fmt = cli_fmt(false, &path, &raw);
        writeln!(&mut cold_fmt_hirsel_framed, "{}", h_fmt.len()).unwrap();
        cold_fmt_hirsel_framed.extend_from_slice(&h_fmt);
        writeln!(&mut cold_fmt_taplo_framed, "{}", t_fmt.len()).unwrap();
        cold_fmt_taplo_framed.extend_from_slice(&t_fmt);
    }

    // Prove semantic TOML AST round-trip on cold --fmt outputs via taplo parser
    let cold_orig_asts = taplo_ast_batch(&cold_orig_framed);
    let cold_hfmt_asts = taplo_ast_batch(&cold_fmt_hirsel_framed);
    let cold_tfmt_asts = taplo_ast_batch(&cold_fmt_taplo_framed);
    assert_eq!(cold_orig_asts.len(), COLD_COUNT);
    assert_eq!(cold_hfmt_asts, cold_orig_asts, "cold htoml --fmt AST round-trip mismatch");
    assert_eq!(cold_tfmt_asts, cold_orig_asts, "cold taplo fmt AST round-trip mismatch");

    // 2. Warm 12 MiB corpus (1,024 configs): check, get (4,096 queries), fmt AST round-trip, json export
    let h_wchk = Command::new("./bench").args(["warm-check", "--direct"]).output().unwrap();
    let t_wchk = Command::new("./peer").args(["warm-check", "--direct"]).output().unwrap();
    assert!(h_wchk.status.success() && t_wchk.status.success());
    assert_eq!(h_wchk.stdout, b"ok:1024\n");
    assert_eq!(t_wchk.stdout, b"ok:1024\n");

    let h_wget = Command::new("./bench").args(["warm-get", "--direct"]).output().unwrap();
    let t_wget = Command::new("./peer").args(["warm-get", "--direct"]).output().unwrap();
    assert!(h_wget.status.success() && t_wget.status.success());
    let h_wget_str = String::from_utf8(h_wget.stdout).unwrap();
    let t_wget_str = String::from_utf8(t_wget.stdout).unwrap();
    let h_lines: Vec<&str> = h_wget_str.lines().collect();
    let t_lines: Vec<&str> = t_wget_str.lines().collect();
    assert_eq!(h_lines.len(), WARM_COUNT * WARM_QUERIES_PER_DOC);
    assert_eq!(t_lines.len(), WARM_COUNT * WARM_QUERIES_PER_DOC);
    let mut warm_get_canon = Vec::new();
    for (idx, (hl, tl)) in h_lines.iter().zip(t_lines.iter()).enumerate() {
        let c = verify_get_parity(hl, tl, &format!("warm-get[{idx}]"));
        warm_get_canon.extend_from_slice(c.as_bytes());
        warm_get_canon.push(b'\n');
    }

    let h_wjson = Command::new("./bench").args(["warm-json", "--direct"]).output().unwrap();
    let t_wjson = Command::new("./peer").args(["warm-json", "--direct"]).output().unwrap();
    assert!(h_wjson.status.success() && t_wjson.status.success());
    let h_jstr = String::from_utf8(h_wjson.stdout).unwrap();
    let t_jstr = String::from_utf8(t_wjson.stdout).unwrap();
    let h_jlines: Vec<&str> = h_jstr.lines().collect();
    let t_jlines: Vec<&str> = t_jstr.lines().collect();
    assert_eq!(h_jlines.len(), WARM_COUNT);
    assert_eq!(t_jlines.len(), WARM_COUNT);
    let mut warm_json_canon = Vec::new();
    let mut warm_orig_asts = Vec::with_capacity(WARM_COUNT);
    for (idx, (hl, tl)) in h_jlines.iter().zip(t_jlines.iter()).enumerate() {
        let hc = canon_json_str(hl);
        let tc = canon_json_str(tl);
        assert_eq!(hc, tc, "warm-json[{idx}] mismatch");
        warm_json_canon.extend_from_slice(hc.as_bytes());
        warm_json_canon.push(b'\n');
        warm_orig_asts.push(hc);
    }

    let h_wfmt = Command::new("./bench").args(["warm-fmt", "--direct"]).output().unwrap();
    let t_wfmt = Command::new("./peer").args(["warm-fmt", "--direct"]).output().unwrap();
    assert!(h_wfmt.status.success() && t_wfmt.status.success());
    let warm_hfmt_asts = taplo_ast_batch(&h_wfmt.stdout);
    let warm_tfmt_asts = taplo_ast_batch(&t_wfmt.stdout);
    assert_eq!(warm_hfmt_asts, warm_orig_asts, "warm htoml --fmt AST round-trip mismatch");
    assert_eq!(warm_tfmt_asts, warm_orig_asts, "warm taplo fmt AST round-trip mismatch");

    // 3. 64 malformed / negative cases: identical non-zero refusal
    let mut neg_summary = String::new();
    for i in 0..NEG_FILE_COUNT {
        let path = neg_path(i);
        let h = cli_check(true, &path).output().unwrap();
        let t = cli_check(false, &path).output().unwrap();
        assert!(!h.status.success(), "htoml unexpectedly accepted malformed {path}");
        assert!(!t.status.success(), "taplo unexpectedly accepted malformed {path}");
        neg_summary.push_str(&format!("malformed-{i:02} rejected\n"));
    }
    for (i, bad_q) in NEG_MISSING_PATHS.iter().enumerate() {
        let path = cold_path(i % COLD_COUNT);
        let h = cli_get(true, &path, bad_q).output().unwrap();
        let t = cli_get(false, &path, bad_q).output().unwrap();
        assert!(!h.status.success(), "htoml unexpectedly accepted missing path {bad_q}");
        assert!(!t.status.success(), "taplo unexpectedly accepted missing path {bad_q}");
        neg_summary.push_str(&format!("missing-path-{i:02} rejected\n"));
    }
    for (i, missing_file) in NEG_MISSING_FILES.iter().enumerate() {
        let h = cli_get(true, missing_file, "package.name").output().unwrap();
        let t = cli_get(false, missing_file, "package.name").output().unwrap();
        assert!(!h.status.success(), "htoml unexpectedly accepted nonexistent {missing_file}");
        assert!(!t.status.success(), "taplo unexpectedly accepted nonexistent {missing_file}");
        neg_summary.push_str(&format!("nonexistent-{i:02} rejected\n"));
    }

    // Write deterministic answer artifacts and print SHA-256 table compatible with sha256sum
    fs::create_dir_all("answers").unwrap();
    fs::write("answers/cold-check.txt", format!("ok:{COLD_COUNT}\n")).unwrap();
    fs::write("answers/cold-get.canon.jsonl", &cold_get_canon).unwrap();
    fs::write("answers/cold-json.canon.jsonl", &cold_json_canon).unwrap();
    fs::write("answers/cold-fmt-hirsel.framed", &cold_fmt_hirsel_framed).unwrap();
    fs::write("answers/cold-fmt-taplo.framed", &cold_fmt_taplo_framed).unwrap();
    fs::write("answers/warm-check.txt", b"ok:1024\n").unwrap();
    fs::write("answers/warm-get.canon.jsonl", &warm_get_canon).unwrap();
    fs::write("answers/warm-json.canon.jsonl", &warm_json_canon).unwrap();
    fs::write("answers/warm-fmt-hirsel.framed", &h_wfmt.stdout).unwrap();
    fs::write("answers/warm-fmt-taplo.framed", &t_wfmt.stdout).unwrap();
    fs::write("answers/negative-64.txt", neg_summary.as_bytes()).unwrap();

    for name in [
        "answers/cold-check.txt",
        "answers/cold-get.canon.jsonl",
        "answers/cold-json.canon.jsonl",
        "answers/cold-fmt-hirsel.framed",
        "answers/cold-fmt-taplo.framed",
        "answers/warm-check.txt",
        "answers/warm-get.canon.jsonl",
        "answers/warm-json.canon.jsonl",
        "answers/warm-fmt-hirsel.framed",
        "answers/warm-fmt-taplo.framed",
        "answers/negative-64.txt",
    ] {
        let bytes = fs::read(name).unwrap();
        println!("{}  {name}", sha(&bytes));
    }
}
