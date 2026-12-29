use chrono::{DateTime, TimeZone};
use rrule::{RRule, RRuleSet, Tz};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::time::Instant;
fn control(dir: Option<&Path>, cmd: &[u8]) {
    let Some(dir) = dir else { return };
    OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap()
        .write_all(cmd)
        .unwrap();
    let mut ack = [0; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut ack)
        .unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn measure(dir: Option<&Path>, f: impl FnOnce()) -> u128 {
    control(dir, b"enable\n");
    let start = Instant::now();
    f();
    let elapsed = start.elapsed().as_nanos();
    control(dir, b"disable\n");
    elapsed
}

fn sha256(text: &str) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

struct Input {
    start: DateTime<Tz>,
    lo: i64,
    hi: i64,
    cap: usize,
    rule: String,
}

fn load(line: &str) -> Input {
    let mut fields = line.split('\t');
    let start = fields.next().unwrap().parse().unwrap();
    let row = Input {
        start: Tz::LOCAL.timestamp_opt(start, 0).unwrap(),
        lo: fields.next().unwrap().parse().unwrap(),
        hi: fields.next().unwrap().parse().unwrap(),
        cap: fields.next().unwrap().parse().unwrap(),
        rule: fields.next().unwrap().to_owned(),
    };
    assert!(fields.next().is_none());
    row
}

fn native(row: &Input) -> Option<RRule> {
    RRule::from_str(&row.rule).ok()?.validate(row.start).ok()
}

fn parse(row: &Input) -> Option<RRule> {
    let r = native(row)?;
    // RFC 5545 section 3.3.10 prohibits specifying both, even when both parse.
    (r.get_count().is_none() || r.get_until().is_none()).then_some(r)
}

fn expand(set: &RRuleSet) -> Vec<i64> {
    let times: Vec<_> = set.into_iter().take(4097).map(|d| d.timestamp()).collect();
    assert!(times.len() <= 4096, "series did not exhaust");
    times
}

struct Window {
    stop: &'static str,
    times: Vec<i64>,
}

fn slice(row: &Input, full: &[i64]) -> Window {
    let mut times = Vec::new();
    for &t in full {
        if t < row.lo {
            continue;
        }
        if t >= row.hi {
            return Window { stop: "end", times };
        }
        if times.len() == row.cap {
            return Window {
                stop: "limit",
                times,
            };
        }
        times.push(t);
    }
    Window {
        stop: "exhausted",
        times,
    }
}

fn append(out: &mut String, stop: &str, times: &[i64]) {
    out.push_str(stop);
    for t in times {
        write!(out, "\t{t}").unwrap();
    }
    out.push('\n');
}

fn oracle(root: &Path, rows: &[Input]) {
    let mut text = String::new();
    let mut native_exceptions = Vec::new();
    for row in rows {
        if let Some(rule) = parse(row) {
            let full = expand(&RRuleSet::new(row.start).rrule(rule));
            let part = slice(row, &full);
            append(&mut text, "exhausted", &full);
            append(&mut text, part.stop, &part.times);
        } else {
            if native(row).is_some() {
                native_exceptions.push(row.rule.as_str());
                eprintln!("native accepts, RFC validation rejects {}", row.rule);
            }
            text.push_str("invalid\n");
        }
    }
    assert_eq!(native_exceptions, ["FREQ=DAILY;COUNT=4;UNTIL=20000201"]);
    fs::write(root.join("oracle.peer"), text).unwrap();
}

fn main() {
    std::env::set_var("TZ", "UTC");
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let op = args[2].as_str();
    let raw = fs::read_to_string(root.join("rules.tsv")).unwrap();
    let rows: Vec<_> = raw.lines().map(load).collect();
    if op == "oracle" {
        return oracle(root, &rows);
    }
    let passes: usize = args[3].parse().unwrap();
    assert!((1..=64).contains(&passes));
    let dir = args
        .get(4)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let mut text = String::new();
    let (ns, units) = if op == "parse" {
        let units = rows.len() * passes;
        let mut tokens = Vec::with_capacity(units);
        let ns = measure(dir, || {
            for _ in 0..passes {
                for row in &rows {
                    tokens.push(black_box(parse(row)).map_or(0, |r| {
                        (u64::from(r.get_interval()) << 32) | u64::from(r.get_count().unwrap_or(0))
                    }));
                }
            }
        });
        for t in tokens {
            writeln!(text, "{t}").unwrap();
        }
        (ns, units)
    } else {
        let valid: Vec<_> = rows
            .iter()
            .filter_map(|row| Some((row, RRuleSet::new(row.start).rrule(parse(row)?))))
            .collect();
        let units = valid.len() * passes;
        let mut output = Vec::with_capacity(units);
        let ns = match op {
            "expand" => measure(dir, || {
                for _ in 0..passes {
                    for (_, set) in &valid {
                        output.push(Window {
                            stop: "exhausted",
                            times: expand(set),
                        });
                    }
                }
            }),
            "window" => {
                let series: Vec<_> = valid.iter().map(|(_, set)| expand(set)).collect();
                measure(dir, || {
                    for _ in 0..passes {
                        for ((row, _), full) in valid.iter().zip(&series) {
                            output.push(slice(row, full));
                        }
                    }
                })
            }
            _ => panic!("unknown row"),
        };
        for part in output {
            append(&mut text, part.stop, &part.times);
        }
        (ns, units)
    };
    let digest = sha256(&text);
    println!(
        r#"{{"op":"{op}","passes":{passes},"units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#
    );
}
