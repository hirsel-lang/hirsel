mod corpus;
mod oracle;

use corpus::*;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

pub fn sha(bytes: &[u8]) -> String {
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
            let mut answer = [0u8; 5];
            ack.read_exact(&mut answer).unwrap();
            assert_eq!(&answer, b"ack\n\0");
        }
    }
}

pub fn cli_check(hirsel: bool, path: &str) -> Command {
    let mut cmd = Command::new(if hirsel { "./htoml" } else { "./taplo" });
    cmd.env_clear().env("LC_ALL", "C");
    if hirsel {
        cmd.args(["--check", path]);
    } else {
        cmd.env("RUST_LOG", "off")
            .args(["check", "--colors=never", "--no-auto-config", "--no-schema", path]);
    }
    cmd
}

pub fn cli_get(hirsel: bool, path: &str, query: &str) -> Command {
    let mut cmd = Command::new(if hirsel { "./htoml" } else { "./taplo" });
    cmd.env_clear().env("LC_ALL", "C");
    if hirsel {
        cmd.args(["--get", query, path]);
    } else {
        cmd.env("RUST_LOG", "off")
            .args(["get", "--colors=never", "-f", path, "-o", "json", query]);
    }
    cmd
}

pub fn cli_json(hirsel: bool, path: &str) -> Command {
    let mut cmd = Command::new(if hirsel { "./htoml" } else { "./taplo" });
    cmd.env_clear().env("LC_ALL", "C");
    if hirsel {
        cmd.args(["--json", path]);
    } else {
        cmd.env("RUST_LOG", "off")
            .args(["get", "--colors=never", "-f", path, "-o", "json"]);
    }
    cmd
}

pub fn cli_fmt(hirsel: bool, path: &str, raw: &[u8]) -> Vec<u8> {
    if hirsel {
        let mut cmd = Command::new("./htoml");
        cmd.env_clear().env("LC_ALL", "C").args(["--fmt", path]);
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "htoml --fmt failed on {path}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    } else {
        let mut child = Command::new("./taplo")
            .env_clear()
            .env("LC_ALL", "C")
            .env("RUST_LOG", "off")
            .args(["fmt", "--colors=never", "--no-auto-config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(raw).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "taplo fmt failed on {path}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }
}

fn success(out: Output, ctx: &str) -> Vec<u8> {
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{ctx}: {:?} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn warm_total_bytes() -> usize {
    let mut total = 0usize;
    for i in 0..WARM_COUNT {
        total += fs::metadata(warm_path(i)).unwrap().len() as usize;
    }
    total
}

fn warm_bench(hirsel: bool, row: &str, window: &mut Window) -> (Vec<u8>, u128) {
    let mut child = Command::new(if hirsel { "./bench" } else { "./peer" })
        .arg(row)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    output.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    let mut raw = Vec::with_capacity(16 << 20);
    window.toggle(b"enable\n");
    let start = Instant::now();
    input.write_all(b"!").unwrap();
    output.read_until(0, &mut raw).unwrap();
    let ns = start.elapsed().as_nanos();
    window.toggle(b"disable\n");
    assert_eq!(raw.pop(), Some(0));
    assert!(raw.is_empty());
    input.write_all(b"?").unwrap();
    output.read_to_end(&mut raw).unwrap();
    assert!(child.wait().unwrap().success());
    (raw, ns)
}

fn report(hirsel: bool, case: &str, units: usize, ns: u128, output: &[u8]) {
    let engine = if hirsel { "hirsel" } else { "taplo" };
    let digest = sha(output);
    println!(
        r#"{{"case":"{case}","engine":"{engine}","units":{units},"kernel_ns":{ns},"digest":"{digest}"}}"#
    );
}

fn warm_page_cache(paths: &[String]) {
    let mut acc = 0usize;
    for p in paths {
        acc = acc.wrapping_add(fs::read(p).unwrap().len());
    }
    std::hint::black_box(acc);
}

fn cold_startup(row: &str, mut windows: [Window; 2], selected: Option<usize>, order: usize) {
    let paths: Vec<String> = (0..COLD_COUNT).map(cold_path).collect();
    warm_page_cache(&paths);
    let queries: Vec<String> = fs::read_to_string("inputs/cold-queries.txt")
        .unwrap()
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(queries.len(), COLD_COUNT);

    let mut outputs = [Vec::new(), Vec::new()];
    let mut totals = [0u128; 2];
    let arm_order = if order == 0 { [0usize, 1usize] } else { [1usize, 0usize] };

    for i in 0..LAUNCHES {
        let idx = i % COLD_COUNT;
        let file = &paths[idx];
        let query = &queries[idx];
        for &arm in &arm_order {
            if let Some(only) = selected {
                if only != arm {
                    continue;
                }
            }
            let mut cmd = match row {
                "cold-check" => cli_check(arm == 0, file),
                "cold-get" => cli_get(arm == 0, file, query),
                _ => panic!("unknown cold row {row}"),
            };
            windows[arm].toggle(b"enable\n");
            let start = Instant::now();
            let out = cmd.output().unwrap();
            totals[arm] += start.elapsed().as_nanos();
            windows[arm].toggle(b"disable\n");
            let stdout = success(out, file);
            if row == "cold-check" {
                outputs[arm].push(b'0');
            } else {
                outputs[arm].extend_from_slice(&stdout);
            }
        }
    }

    for &arm in &arm_order {
        if selected.is_none_or(|x| x == arm) {
            report(arm == 0, row, LAUNCHES, totals[arm], &outputs[arm]);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "generate" => generate(),
        "oracle" => oracle::check(),
        "pair" => {
            // driver pair <cold-check|cold-get> <order:0|1> --perf-fifo ctlA ackA --perf-fifo ctlB ackB
            assert_eq!(args.len(), 9);
            let row = args[1].as_str();
            let order: usize = args[2].parse().unwrap();
            cold_startup(
                row,
                [Window::new(&args[3..6]), Window::new(&args[6..9])],
                None,
                order,
            );
        }
        "bench" => {
            // driver bench <setup_dir> <hirsel|taplo> <row> [--perf-fifo ctl ack]
            let mut window = Window::new(&args[4..]);
            std::env::set_current_dir(&args[1]).unwrap();
            let arm = match args[2].as_str() {
                "hirsel" => 0,
                "taplo" => 1,
                _ => panic!("unknown engine"),
            };
            match args[3].as_str() {
                row @ ("cold-check" | "cold-get") => {
                    let mut windows = [Window(None), Window(None)];
                    windows[arm] = window;
                    cold_startup(row, windows, Some(arm), 0);
                }
                row @ ("warm-check" | "warm-get" | "warm-fmt") => {
                    let bytes = warm_total_bytes();
                    let (raw, ns) = warm_bench(arm == 0, row, &mut window);
                    report(arm == 0, row, bytes, ns, &raw);
                }
                other => panic!("unknown row {other}"),
            }
        }
        other => panic!("expected generate, oracle, bench, or pair, got {other}"),
    }
}
