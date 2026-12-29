use std::io::{self, Read, Write};
use taplo::{dom::Keys, formatter, parser};

fn signal(expected: u8) {
    io::stdout().flush().unwrap();
    let mut byte = [0u8; 1];
    io::stdin().read_exact(&mut byte).unwrap();
    assert_eq!(byte[0], expected);
}

fn load_sources(count: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let path = format!("inputs/warm-{i:04}.toml");
        out.push(std::fs::read_to_string(&path).unwrap());
    }
    out
}

fn load_queries() -> Vec<String> {
    std::fs::read_to_string("inputs/warm-queries.txt")
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn run_check(sources: &[String]) -> usize {
    let mut ok = 0usize;
    for src in sources {
        let parsed = parser::parse(src);
        assert!(parsed.errors.is_empty(), "parse error in warm corpus");
        let dom = parsed.into_dom();
        dom.validate().expect("semantic error in warm corpus");
        ok += 1;
    }
    ok
}

fn run_get(sources: &[String], queries: &[String]) -> Vec<String> {
    let q_per_doc = queries.len() / sources.len();
    let mut results = Vec::with_capacity(queries.len());
    for (i, src) in sources.iter().enumerate() {
        let base = i * q_per_doc;
        for j in 0..q_per_doc {
            let parsed = parser::parse(src);
            assert!(parsed.errors.is_empty(), "parse error in warm-get");
            let dom = parsed.into_dom();
            dom.validate().expect("semantic error in warm-get");
            let keys: Keys = queries[base + j].parse().expect("invalid query pattern");
            let mut matches = dom.find_all_matches(keys, false).expect("match failed");
            assert_eq!(matches.len(), 1, "expected 1 match for {}", queries[base + j]);
            let (_, node) = matches.next().unwrap();
            let rendered = serde_json::to_string(&node).expect("json serialize failed");
            results.push(rendered);
        }
    }
    results
}

fn run_fmt(sources: &[String]) -> Vec<String> {
    let mut results = Vec::with_capacity(sources.len());
    let opts = formatter::Options::default();
    for src in sources {
        let parsed = parser::parse(src);
        assert!(parsed.errors.is_empty(), "parse error in warm-fmt");
        let formatted = formatter::format_syntax(parsed.into_syntax(), opts.clone());
        results.push(formatted);
    }
    results
}

fn run_json(sources: &[String]) -> Vec<String> {
    let mut results = Vec::with_capacity(sources.len());
    for src in sources {
        let parsed = parser::parse(src);
        assert!(parsed.errors.is_empty(), "parse error in warm-json");
        let dom = parsed.into_dom();
        dom.validate().expect("semantic error in warm-json");
        results.push(serde_json::to_string(&dom).expect("json serialize failed"));
    }
    results
}

fn run_ast_batch() {
    let mut stdin = io::stdin().lock();
    let mut raw = Vec::new();
    stdin.read_to_end(&mut raw).unwrap();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut pos = 0usize;
    while pos < raw.len() {
        let nl = raw[pos..].iter().position(|&b| b == b'\n').unwrap();
        let len_str = std::str::from_utf8(&raw[pos..pos + nl]).unwrap();
        let len: usize = len_str.parse().unwrap();
        pos += nl + 1;
        let doc_str = std::str::from_utf8(&raw[pos..pos + len]).unwrap();
        pos += len;
        let parsed = parser::parse(doc_str);
        assert!(parsed.errors.is_empty(), "formatted output failed taplo parse");
        let dom = parsed.into_dom();
        dom.validate().expect("formatted output failed taplo validate");
        let json = serde_json::to_string(&dom).unwrap();
        writeln!(out, "{json}").unwrap();
    }
    out.flush().unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().expect("expected mode").as_str();
    if mode == "ast-batch" {
        run_ast_batch();
        return;
    }
    let direct = args.get(1).map(String::as_str) == Some("--direct");
    let sources = load_sources(1024);
    let queries = if mode == "warm-get" {
        load_queries()
    } else {
        Vec::new()
    };

    if !direct {
        println!("ready");
        signal(b'!');
    }

    let mut check_count = 0usize;
    let mut held = Vec::new();
    match mode {
        "warm-check" => check_count = run_check(&sources),
        "warm-get" => held = run_get(&sources, &queries),
        "warm-fmt" => held = run_fmt(&sources),
        "warm-json" => held = run_json(&sources),
        _ => panic!("unknown mode: {mode}"),
    }

    if !direct {
        print!("\0");
        signal(b'?');
    }

    let mut out = io::BufWriter::new(io::stdout().lock());
    match mode {
        "warm-check" => writeln!(out, "ok:{check_count}").unwrap(),
        "warm-get" | "warm-json" => {
            for item in held {
                writeln!(out, "{item}").unwrap();
            }
        }
        "warm-fmt" => {
            for item in held {
                writeln!(out, "{}", item.len()).unwrap();
                out.write_all(item.as_bytes()).unwrap();
            }
        }
        _ => unreachable!(),
    }
    out.flush().unwrap();
}
