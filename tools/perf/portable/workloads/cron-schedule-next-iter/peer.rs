use chrono::{DateTime, Utc};
use croner::{
    parser::{CronParser, Seconds, Year},
    Cron,
};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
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

fn sha256(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

const SCHEDULES: usize = 4096;
const STARTS: usize = 16;
const PAIRS: usize = SCHEDULES * STARTS;

fn generate(root: &Path) {
    let mut state = 0x43524f4eu64;
    let mut draw = |n: u64| {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        (z ^ (z >> 31)) % n
    };
    let mut expressions = String::new();
    let mut seen = BTreeSet::new();
    while seen.len() < SCHEDULES {
        let i = seen.len();
        let m = draw(60);
        let h = draw(24);
        let d = 1 + draw(28);
        let w = draw(7);
        let s = 2 + draw(12);
        let e = match i {
            0 => "*/5 * * * *".into(),
            1 => "15-45/3 * * * *".into(),
            2 => "0 3 29 2 *".into(),
            3 => "30 9 13 * 5".into(),
            4 => "0 0 * * MON-FRI".into(),
            5 => "0 0 1 JAN,APR,JUL,OCT *".into(),
            6 => "1,10-20/5 8-12/2 * jan,Mar Mon-FRI".into(),
            7 => "0 0 * * 7".into(),
            _ => match i % 8 {
                0 => format!("*/{s} {}-23/{} * * *", h % 12, 2 + w),
                1 => format!("{}-{}/{} */{} * * MON-FRI", m % 20, 40 + m % 20, s, 2 + w),
                2 => format!("{m} {h} 29 2 *"),
                3 => format!("{m} {h} {d} * {w}"),
                4 => format!("{m} {h} * MAR-NOV MON-FRI"),
                5 => format!("{m} {h} {d} JAN,APR,JUL,OCT *"),
                6 => format!(
                    "{},20-39/{s},{} {},{} 1,13,28 2,5,8,11 MON,WED,FRI",
                    m % 20,
                    40 + m % 20,
                    h % 12,
                    12 + h % 12
                ),
                _ => format!("{m} {h} 31 1,3,5,7,8,10,12 *"),
            },
        };
        if seen.insert(e.clone()) {
            expressions.push_str(&e);
            expressions.push('\n');
        }
    }
    fs::write(root.join("expressions.txt"), expressions).unwrap();

    let mut starts = Vec::with_capacity(PAIRS * 8);
    let mut used = BTreeSet::new();
    for i in 0..PAIRS {
        let t = match i {
            0 => 0,
            1 => 59,
            2 => 60,
            3 => 946684799,
            4 => 946684800,
            5 => 2147483647,
            32 => 951793199,
            33 => 951793200,
            34 => 4102444799,
            35 => 3981312000,
            36 => 1709164800,
            _ => loop {
                let t = draw(4102444800);
                if !used.contains(&t) {
                    break t;
                }
            },
        };
        assert!(used.insert(t));
        starts.extend_from_slice(&t.to_le_bytes());
    }
    fs::write(root.join("starts.bin"), starts).unwrap();

    let mut bad = String::new();
    for k in 0..16 {
        for e in [
            format!("{} {k} * * *", 60 + k),
            format!("{k} {} * * *", 24 + k),
            format!("{k} 0 0 * *"),
            format!("{k} 0 {} * *", 32 + k),
            format!("{k} 0 * 0 *"),
            format!("{k} 0 * {} *", 13 + k),
            format!("{k} 0 * * {}", 8 + k),
            format!("*/0 {k} * * *"),
            format!("{k} 2-17/0 * * *"),
            format!("{k} 3 * *"),
            format!("{k} 3 * * * *"),
            format!("1-x {k} * * *"),
            format!("{k} 3 * XYZ *"),
            format!("{k} 3 * * FOO"),
            format!("{k} 3 * * 1-9"),
            format!("{k} 0 1-32 * *"),
        ] {
            bad.push_str(&e);
            bad.push('\n');
        }
    }
    fs::write(root.join("negative.txt"), bad).unwrap();
}

fn words(values: impl Iterator<Item = i64>) -> Vec<u8> {
    values.flat_map(i64::to_le_bytes).collect()
}

fn run(root: &Path, op: &str, dir: Option<&Path>, verify: bool) -> Vec<u8> {
    let parser = CronParser::builder()
        .seconds(Seconds::Disallowed)
        .year(Year::Disallowed)
        .dom_and_dow(false)
        .build();
    let raw = fs::read_to_string(root.join(if op == "reject" {
        "negative.txt"
    } else {
        "expressions.txt"
    }))
    .unwrap();
    let lines: Vec<_> = raw.lines().collect();
    assert_eq!(lines.len(), if op == "reject" { 256 } else { SCHEDULES });
    let starts: Vec<DateTime<Utc>> = fs::read(root.join("starts.bin"))
        .unwrap()
        .chunks_exact(8)
        .map(|w| DateTime::from_timestamp(i64::from_le_bytes(w.try_into().unwrap()), 0).unwrap())
        .collect();
    assert_eq!(starts.len(), PAIRS);
    let (ns, units, answer) = match op {
        "parse" => {
            let units = 8 * SCHEDULES;
            let mut parsed = Vec::with_capacity(units);
            let ns = measure(dir, || {
                for _ in 0..8 {
                    for &line in &lines {
                        parsed.push(parser.parse(line).unwrap());
                    }
                }
            });
            let answer = words(parsed.iter().enumerate().map(|(i, c)| {
                c.find_next_occurrence(&starts[(i % SCHEDULES) * STARTS], false)
                    .unwrap()
                    .timestamp()
            }));
            (ns, units, answer)
        }
        "reject" => {
            let units = 128 * lines.len();
            let mut answer = Vec::with_capacity(units);
            let ns = measure(dir, || {
                for _ in 0..128 {
                    for &line in &lines {
                        answer.push(u8::from(parser.parse(line).is_err()));
                    }
                }
            });
            for (i, &flag) in answer.iter().enumerate() {
                assert_eq!(flag, 1, "accepted {}", lines[i % lines.len()]);
            }
            (ns, units, answer)
        }
        "next" | "iter64" => {
            let specs: Vec<Cron> = lines
                .iter()
                .map(|line| parser.parse(line).unwrap())
                .collect();
            let units = if op == "next" { PAIRS } else { 64 * PAIRS };
            let mut results = Vec::with_capacity(units);
            let ns = measure(dir, || {
                for (spec, group) in specs.iter().zip(starts.chunks_exact(STARTS)) {
                    for start in group {
                        if op == "next" {
                            results
                                .push(spec.find_next_occurrence(start, false).unwrap().timestamp());
                        } else {
                            let mut iter = spec.iter_after(*start);
                            for _ in 0..64 {
                                results.push(iter.next().unwrap().timestamp());
                            }
                        }
                    }
                }
            });
            assert_eq!(results.len(), units);
            (ns, units, words(results.into_iter()))
        }
        _ => panic!("unknown operation"),
    };
    if !verify {
        println!(
            r#"{{"op":"{op}","units":{units},"digest":"{}","kernel_ns":{ns}}}"#,
            sha256(&answer)
        );
    }
    answer
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let op = &args[2];
    if op == "generate" {
        return generate(root);
    }
    if op == "verify" {
        for row in ["parse", "next", "iter64", "reject"] {
            fs::write(
                root.join(format!("peer-{row}.bin")),
                run(root, row, None, true),
            )
            .unwrap();
        }
    } else {
        let dir = args
            .get(3)
            .map(Path::new)
            .filter(|p| p.join("perf.ctl").exists());
        run(root, op, dir, false);
    }
}
