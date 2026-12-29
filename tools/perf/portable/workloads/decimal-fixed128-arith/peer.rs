use rust_decimal::{Decimal, RoundingStrategy as Strategy};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::time::Instant;

const MODES: [Strategy; 7] = [
    Strategy::MidpointNearestEven,
    Strategy::MidpointAwayFromZero,
    Strategy::MidpointTowardZero,
    Strategy::ToPositiveInfinity,
    Strategy::ToNegativeInfinity,
    Strategy::AwayFromZero,
    Strategy::ToZero,
];

struct Pair {
    x: Decimal,
    y: Decimal,
    target: u32,
    mode: Strategy,
}

fn parse(s: &str) -> Decimal {
    Decimal::from_str_exact(s).unwrap()
}

fn rounded(value: Decimal, target: u32, mode: Strategy) -> Decimal {
    let mut r = value.round_dp_with_strategy(target, mode);
    if r.scale() != target {
        r.rescale(target);
        assert_eq!(
            r.scale(),
            target,
            "requested scale {target} for {value} yielded {r}"
        );
    }
    r
}

fn quotient(p: &Pair, mode: Strategy) -> Option<Decimal> {
    p.x.checked_div(p.y).map(|q| rounded(q, p.target, mode))
}

fn text(d: Option<Decimal>) -> String {
    d.map_or_else(|| "Overflow".into(), |v| v.to_string())
}

fn fixed(value: Option<Decimal>, scale: u32) -> String {
    text(value.map(|mut v| {
        assert!(v.scale() <= scale);
        v.rescale(scale);
        assert_eq!(v.scale(), scale);
        v
    }))
}

fn fixtures(path: &str, count: usize) {
    let raw = fs::read_to_string(path).unwrap();
    let mut checked = 0;
    for line in raw.lines() {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 8);
        if f[0] == "wide" {
            continue;
        }
        assert_eq!(f[0], "shared");
        checked += 1;
        if f[2] == "parse" {
            assert!(Decimal::from_str_exact(f[3]).is_err(), "{}", f[1]);
            continue;
        }
        let x = parse(f[3]);
        let y = parse(f[4]);
        let target = f[5].parse().unwrap();
        let mode = MODES[f[6].parse::<usize>().unwrap()];
        let got = match f[2] {
            "add" => fixed(x.checked_add(y), x.scale().max(y.scale())),
            "subtract" => fixed(x.checked_sub(y), x.scale().max(y.scale())),
            "multiply" => fixed(x.checked_mul(y), x.scale() + y.scale()),
            "divide" if y.is_zero() => {
                assert!(x.checked_div(y).is_none());
                "DivisionByZero".to_string()
            }
            "divide" => text(x.checked_div(y).map(|q| rounded(q, target, mode))),
            "quantize" => rounded(x, target, mode).to_string(),
            "compare" => (x.cmp(&y) as i8).to_string(),
            _ => panic!("unknown vector {line}"),
        };
        assert_eq!(got, f[7], "{line}");
    }
    assert_eq!(checked, count);
}

fn oracle(pairs: &[Pair]) {
    fixtures("dectest.tsv", 2386);
    fixtures("reject.tsv", 15);
    let mut output = BufWriter::new(File::create("shared.peer").unwrap());
    for p in pairs {
        for v in [p.x, p.y] {
            let n = v.mantissa();
            let magnitude = n.unsigned_abs();
            write!(
                output,
                "{v}\t{}:{}:{}\t{}\t",
                n < 0,
                magnitude >> 64,
                magnitude as u64,
                v.scale()
            )
            .unwrap();
        }
        let (x, y) = (p.x, p.y);
        write!(
            output,
            "{}\t{}\t{}\t{}",
            text(x.checked_add(y)),
            text(x.checked_sub(y)),
            text(x.checked_mul(y)),
            x.cmp(&y) as i8
        )
        .unwrap();
        for mode in MODES {
            write!(
                output,
                "\t{}\t{}",
                text(quotient(p, mode)),
                rounded(x, p.target, mode)
            )
            .unwrap();
        }
        writeln!(output).unwrap();
    }
    output.flush().unwrap();
}

fn perf_ctl(dir: Option<&String>, command: &[u8]) {
    let Some(dir) = dir else { return };
    let path = Path::new(dir).join("perf.ctl");
    if !path.exists() {
        return;
    }
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .write_all(command)
        .unwrap();
    let mut ack = [0; 5];
    File::open(Path::new(dir).join("perf.ack"))
        .unwrap()
        .read_exact(&mut ack)
        .unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn observe(value: Option<Decimal>) -> u64 {
    match value {
        None => u64::MAX,
        Some(d) => {
            let m = d.mantissa();
            let n = m.unsigned_abs();
            (n as u64) ^ (n >> 64) as u64 ^ ((d.scale() as u64) << 48) ^ ((m < 0) as u64) << 63
        }
    }
}

fn convert(s: &str) -> u64 {
    let text = parse(s).to_string();
    let b = text.as_bytes();
    ((b.len() as u64) << 16) | ((b[0] as u64) << 8) | b[b.len() - 1] as u64
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    std::env::set_current_dir(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    let raw = fs::read_to_string("shared.tsv").unwrap();
    let mut pairs = Vec::with_capacity(65536);
    let mut texts = Vec::with_capacity(131072);
    for line in raw.lines() {
        let mut f = line.split('\t');
        let a = f.next().unwrap();
        let b = f.next().unwrap();
        let target = f.next().unwrap().parse().unwrap();
        let mode = MODES[f.next().unwrap().parse::<usize>().unwrap()];
        assert!(f.next().is_none());
        pairs.push(Pair {
            x: parse(a),
            y: parse(b),
            target,
            mode,
        });
        texts.extend([a, b]);
    }
    assert_eq!(pairs.len(), 65536);
    let op = args[1].as_str();
    if op == "oracle" {
        return oracle(&pairs);
    }
    let passes: u64 = args[2].parse().unwrap();
    assert!((1..=128).contains(&passes));
    let units = passes
        * if op == "parse-print" {
            texts.len()
        } else {
            pairs.len()
        } as u64;
    let mut guard = 0u64;
    let mut keep = |v: u64| guard = guard.rotate_left(7).wrapping_add(v);
    perf_ctl(args.get(3), b"enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        match op {
            "parse-print" => {
                for s in &texts {
                    keep(convert(s));
                }
            }
            "add" => {
                for p in &pairs {
                    keep(observe(p.x.checked_add(p.y)));
                }
            }
            "sub" => {
                for p in &pairs {
                    keep(observe(p.x.checked_sub(p.y)));
                }
            }
            "mul" => {
                for p in &pairs {
                    keep(observe(p.x.checked_mul(p.y)));
                }
            }
            "div" => {
                for p in &pairs {
                    keep(observe(quotient(p, p.mode)));
                }
            }
            "rescale" => {
                for p in &pairs {
                    keep(observe(Some(rounded(p.x, p.target, p.mode))));
                }
            }
            "compare" => {
                for p in &pairs {
                    keep((p.x.cmp(&p.y) as i8 + 1) as u64);
                }
            }
            _ => panic!("unknown operation"),
        }
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(args.get(3), b"disable\n");
    println!("{{\"op\":\"{op}\",\"passes\":{passes},\"units\":{units},\"digest\":\"{guard}\",\"kernel_ns\":{ns}}}");
}
