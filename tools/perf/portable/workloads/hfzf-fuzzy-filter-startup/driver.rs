use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

const QUERIES: [&str; 32] = [
    "re",
    "sr",
    "io",
    "ab",
    "rs",
    "st",
    "UI",
    "FS",
    "cfg",
    "rdr",
    "idx",
    "buf",
    "Json",
    "HTTP",
    "db_tx",
    "Token",
    "sConf",
    "Parser",
    "getVal",
    "fsPath",
    "netSock",
    "ReadFile",
    "load_json",
    "buildIndex",
    "parseHeader",
    "formatString",
    "validateToken",
    "parse_response",
    "readFileHandler",
    "buildIndexBuffer",
    "QxZq",
    "zzzzzzzzzzzzzzzz",
];

struct SplitMix64(u64);

impl SplitMix64 {
    fn pick<'a>(&mut self, words: &[&'a str]) -> &'a str {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        words[((x ^ (x >> 31)) % words.len() as u64) as usize]
    }

    fn line(&mut self, i: usize, warm: bool) -> String {
        let root = self.pick(&[
            "src", "tests", "packages", "lib", "tools", "examples", "internal",
        ]);
        let module = self.pick(&[
            "frontend", "runtime", "parser", "config", "protocol", "storage", "network", "compiler",
        ]);
        let folder = self.pick(&[
            "source", "fixtures", "drivers", "utils", "symbols", "handlers", "platform", "client",
        ]);
        let verb = self.pick(&[
            "build", "read", "parse", "load", "get", "validate", "write", "format", "decode",
            "find",
        ]);
        let object = self.pick(&[
            "Index", "File", "HTTP", "Value", "Header", "Json", "Token", "Response", "Config",
            "String", "Path", "Socket", "Buffer",
        ]);
        let ext = self.pick(&["rs", "hirsel", "cpp", "ts", "go", "java", "py"]);
        let mut path = format!("repo/{root}/{module}/{folder}/{verb}{object}_{i:06}.{ext}");
        if warm {
            let prefix = self.pick(&["db_tx", "cfg", "UI", "FS", "idx", "HTTP", "buf", "io"]);
            let suffix = self.pick(&["Handler", "Buffer", "Parser", "Reader", "Writer", "Builder"]);
            path += &format!("::{prefix}_{verb}_{}_{suffix}", object.to_ascii_lowercase());
        }
        path
    }
}

fn generate() {
    fs::create_dir_all("inputs").unwrap();
    let mut rng = SplitMix64(0x48465a46);
    for i in 0..=64 {
        let warm = i == 64;
        let name = if warm {
            "warm".to_owned()
        } else {
            format!("cold{i:02}")
        };
        let mut out = std::io::BufWriter::new(File::create(format!("inputs/{name}")).unwrap());
        for j in 0..if warm { 200_000 } else { 256 } {
            writeln!(out, "{}", rng.line(j, warm)).unwrap();
        }
        out.flush().unwrap();
    }
    fs::write("inputs/queries", QUERIES.join("\n") + "\n").unwrap();
    fs::write("inputs/empty", []).unwrap();
}

fn sha(bytes: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()[..64].to_owned()
}

fn mode(fold: bool) -> &'static str {
    if fold { "ignore" } else { "respect" }
}

fn cli(
    window: &mut Window,
    h: bool,
    file: &str,
    query: &str,
    fold: bool,
    limit: bool,
) -> (String, u128) {
    let mut cmd = Command::new(if h { "./hfzf" } else { "./sk" });
    if h {
        if fold {
            cmd.arg("-i");
        }
        if limit {
            cmd.args(["--limit", "8"]);
        }
    } else {
        cmd.args(["--case", mode(fold)]);
    }
    cmd.env_remove("SKIM_DEFAULT_OPTIONS")
        .env_remove("SKIM_LOG")
        .env_remove("SKIM_DEFAULT_COMMAND")
        .args(["--filter", query])
        .stdin(File::open(file).unwrap());
    window.toggle(b"enable\n");
    let start = Instant::now();
    let out = cmd.output().unwrap();
    let ns = start.elapsed().as_nanos();
    window.toggle(b"disable\n");
    let expected = if !h && out.stdout.is_empty() { 1 } else { 0 };
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{cmd:?} {file}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stderr.is_empty(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (String::from_utf8(out.stdout).unwrap(), ns)
}

fn canonical(text: &str) -> String {
    let mut lines: Vec<_> = text.lines().collect();
    lines.sort_unstable();
    let mut result = String::new();
    for line in lines {
        result.push_str(line);
        result.push('\n');
    }
    result
}

fn matches(line: &str, query: &str, fold: bool) -> bool {
    let mut bytes = line.bytes();
    query
        .bytes()
        .all(|q| bytes.any(|b| b == q || (fold && b.eq_ignore_ascii_case(&q))))
}

fn check_set(want: &str, got: &str, label: &str, query: &str) {
    if want != got {
        let n = want
            .lines()
            .zip(got.lines())
            .take_while(|(a, b)| a == b)
            .count();
        panic!(
            "{label} {query} mismatch at {n}: {:?} vs {:?} ({} vs {} rows)",
            want.lines().nth(n),
            got.lines().nth(n),
            want.lines().count(),
            got.lines().count()
        );
    }
}

fn program(h: bool) -> &'static str {
    if h { "./bench" } else { "./peer" }
}

fn audit(h: bool, fold: bool, query: &str, index: &HashMap<&str, usize>, want: &str) -> String {
    let out = Command::new(program(h))
        .args([mode(fold), query])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let raw = String::from_utf8(out.stdout).unwrap();
    let mut ranked = String::new();
    let mut top = String::new();
    let mut previous = None;
    for (i, row) in raw.strip_suffix('\n').unwrap().lines().enumerate() {
        let (score, line) = row.split_once('\t').unwrap();
        let key = (Reverse(score.parse::<i64>().unwrap()), index[line]);
        assert!(
            previous.is_none_or(|p| p < key),
            "unstable score order {query} {line}"
        );
        previous = Some(key);
        ranked.push_str(line);
        ranked.push('\n');
        if i < 8 {
            top.push_str(row);
            top.push('\n');
        }
    }
    top.push('\n');
    let full = cli(&mut Window(None), h, "inputs/warm", query, fold, false).0;
    check_set(
        want,
        &canonical(&full),
        if h { "hfzf" } else { "sk" },
        query,
    );
    if h {
        check_set(&ranked, &full, "CLI ranking", query);
        let limit = cli(&mut Window(None), h, "inputs/warm", query, fold, true).0;
        let prefix: String = ranked.split_inclusive('\n').take(8).collect();
        check_set(&prefix, &limit, "CLI --limit", query);
    } else {
        check_set(want, &canonical(&ranked), "FuzzyEngine", query);
    }
    top
}

struct Window(Option<(File, File)>);

impl Window {
    fn new(args: &[String]) -> Self {
        match args {
            [] => Self(None),
            [flag, ctl, ack] if flag == "--perf-fifo" => Self(Some((
                File::options().write(true).open(ctl).unwrap(),
                File::open(ack).unwrap(),
            ))),
            _ => panic!("expected --perf-fifo CTL ACK"),
        }
    }

    fn toggle(&mut self, command: &[u8]) {
        if let Some((ctl, ack)) = &mut self.0 {
            ctl.write_all(command).unwrap();
            let mut answer = [0; 5];
            ack.read_exact(&mut answer).unwrap();
            assert_eq!(&answer, b"ack\n\0");
        }
    }
}

fn warm(h: bool, fold: bool, window: &mut Window) -> (String, u128) {
    let mut child = Command::new(program(h))
        .arg(mode(fold))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    let mut done = String::new();
    output.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    window.toggle(b"enable\n");
    let start = Instant::now();
    input.write_all(b"!").unwrap();
    output.read_line(&mut done).unwrap();
    let ns = start.elapsed().as_nanos();
    window.toggle(b"disable\n");
    assert_eq!(done, "done\n");
    input.write_all(b"?").unwrap();
    let mut raw = String::new();
    output.read_to_string(&mut raw).unwrap();
    assert!(child.wait().unwrap().success());
    (raw, ns)
}

fn cold(h: bool, window: &mut Window) -> (String, u128) {
    let mut batches = Vec::new();
    let mut ns = 0;
    for i in 0..64 {
        let name = format!("inputs/cold{i:02}");
        let query = QUERIES[i / 2];
        let (text, time) = cli(window, h, &name, query, i % 2 == 1, false);
        ns += time;
        batches.push(text);
    }
    let mut result = String::new();
    for batch in batches {
        result += &canonical(&batch);
        result.push('\n');
    }
    (result, ns)
}

fn oracle() {
    let mut window = Window(None);
    let mut expected = String::new();
    for i in 0..64 {
        let input = fs::read_to_string(format!("inputs/cold{i:02}")).unwrap();
        let rows: String = input
            .split_inclusive('\n')
            .filter(|line| matches(line, QUERIES[i / 2], i % 2 == 1))
            .collect();
        expected += &canonical(&rows);
        expected.push('\n');
    }
    for h in [true, false] {
        check_set(&expected, &cold(h, &mut window).0, "startup", "batch");
        for file in ["inputs/empty", "inputs/cold00"] {
            assert!(
                cli(&mut window, h, file, "zzzzzzzzzzzzzzzz", false, false)
                    .0
                    .is_empty()
            );
        }
    }
    println!("startup sets {}", sha(expected.as_bytes()));
    let source = fs::read_to_string("inputs/warm").unwrap();
    let index: HashMap<_, _> = source
        .lines()
        .enumerate()
        .map(|(i, line)| (line, i))
        .collect();
    assert_eq!(index.len(), 200_000);
    for fold in [false, true] {
        let mut hirsel = String::new();
        let mut skim = String::new();
        for query in QUERIES {
            let hits: String = source
                .split_inclusive('\n')
                .filter(|line| matches(line, query, fold))
                .collect();
            let want = canonical(&hits);
            hirsel += &audit(true, fold, query, &index, &want);
            skim += &audit(false, fold, query, &index, &want);
            println!(
                "{} {query} {} {}",
                mode(fold),
                want.lines().count(),
                sha(want.as_bytes())
            );
        }
        for (h, engine, want) in [(true, "hirsel", hirsel), (false, "skim", skim)] {
            let (ranked, _) = warm(h, fold, &mut window);
            check_set(&want, &ranked, engine, "top-8");
            println!("warm-{} {engine} {}", mode(fold), sha(ranked.as_bytes()));
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "generate" => generate(),
        "oracle" => oracle(),
        "bench" => {
            let mut window = Window::new(&args[4..]);
            std::env::set_current_dir(&args[1]).unwrap();
            let h = match args[2].as_str() {
                "hirsel" => true,
                "skim" => false,
                _ => panic!("unknown engine"),
            };
            let row = &args[3];
            let ((result, ns), units) = match row.as_str() {
                "startup" => (cold(h, &mut window), 64),
                "warm-respect" => (warm(h, false, &mut window), 32),
                "warm-ignore" => (warm(h, true, &mut window), 32),
                _ => panic!("unknown row"),
            };
            let digest = sha(result.as_bytes());
            println!(r#"{{"case":"{row}","units":{units},"kernel_ns":{ns},"digest":"{digest}"}}"#);
        }
        _ => panic!("expected generate, oracle or bench"),
    }
}
