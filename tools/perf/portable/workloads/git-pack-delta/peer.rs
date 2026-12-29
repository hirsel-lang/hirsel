use std::io::{Read, Write};
use std::path::Path;
use std::{env, fs, time::Instant};

mod delta {
    include!(env!("GIX_DELTA"));
}

const LIMIT: usize = 2097152;

struct Step {
    program: Vec<u8>,
    target: Vec<u8>,
}

struct Case {
    base: Vec<u8>,
    steps: Vec<Step>,
    current: Vec<u8>,
    spare: Vec<u8>,
}

fn number(data: &mut &[u8]) -> usize {
    let (word, rest) = data.split_at(8);
    *data = rest;
    u64::from_le_bytes(word.try_into().unwrap()) as usize
}

fn blob(data: &mut &[u8]) -> Vec<u8> {
    let n = number(data);
    let (buf, rest) = data.split_at(n);
    *data = rest;
    buf.to_vec()
}

fn header(p: &[u8]) -> gix_error::Result<(u64, u64, usize)> {
    let (source, a) = delta::decode_header_size(p)?;
    let (len, b) = delta::decode_header_size(&p[a..])?;
    Ok((source, len, a + b))
}

fn apply(base: &[u8], p: &[u8], dest: &mut [u8]) -> usize {
    let (source, len, pos) = header(p).unwrap();
    assert_eq!(source, base.len() as u64);
    assert!(source <= LIMIT as u64 && len <= LIMIT as u64);
    delta::apply(base, &mut dest[..len as usize], &p[pos..]).unwrap();
    len as usize
}

fn reject(mut data: &[u8]) {
    assert_eq!(number(&mut data), 6);
    for i in 0..6 {
        let p = blob(&mut data);
        if let Ok((source, len, pos)) = header(&p) {
            assert_eq!(source, 1);
            assert!(len <= LIMIT as u64);
            let mut out = vec![0; len as usize];
            assert!(
                delta::apply(b"x", &mut out, &p[pos..]).is_err(),
                "accepted damaged program {i}"
            );
        }
    }
    assert!(data.is_empty());
}

fn toggle(args: &[String], cmd: &[u8]) {
    if args.len() == 7
        && args[4] == "--perf-fifo"
        && Path::new(&args[5]).exists()
        && Path::new(&args[6]).exists()
    {
        fs::OpenOptions::new()
            .write(true)
            .open(&args[5])
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0; 5];
        fs::File::open(&args[6])
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let raw = fs::read(&args[2]).unwrap();
    if args[1] == "reject" {
        return reject(&raw);
    }
    assert_eq!(args[1], "run");
    let rounds: usize = args[3].parse().unwrap();
    assert!(rounds > 0);
    let mut data = &raw[..];
    let count = number(&mut data);
    let (mut steps, mut bytes) = (0, 0);
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let base = blob(&mut data);
        let hops = number(&mut data);
        assert!(hops == 1 || hops == 16);
        let mut edits = Vec::new();
        for _ in 0..hops {
            let program = blob(&mut data);
            let target = blob(&mut data);
            steps += 1;
            bytes += target.len();
            edits.push(Step { program, target });
        }
        let max = edits.iter().map(|s| s.target.len()).max().unwrap();
        let (mut current, mut spare) = (vec![0; max], vec![0; max]);
        let mut n = 0;
        for (i, step) in edits.iter().enumerate() {
            let src = if i == 0 { &base[..] } else { &current[..n] };
            let (source, len, _) = header(&step.program).unwrap();
            assert_eq!((source, len), (src.len() as u64, step.target.len() as u64));
            n = apply(src, &step.program, &mut spare);
            assert!(&spare[..n] == step.target, "target mismatch at hop {i}");
            std::mem::swap(&mut current, &mut spare);
        }
        items.push(Case {
            base,
            steps: edits,
            current,
            spare,
        });
    }
    assert!(data.is_empty());
    toggle(&args, b"enable\n");
    let begin = Instant::now();
    for _ in 0..rounds {
        for item in &mut items {
            let mut n = apply(&item.base, &item.steps[0].program, &mut item.current);
            for (hop, step) in item.steps.iter().enumerate().skip(1) {
                n = if hop % 2 == 1 {
                    apply(&item.current[..n], &step.program, &mut item.spare)
                } else {
                    apply(&item.spare[..n], &step.program, &mut item.current)
                };
            }
        }
        std::hint::black_box(&items);
    }
    let ns = begin.elapsed().as_nanos();
    toggle(&args, b"disable\n");
    let mut digest = 14695981039346656037u64;
    for item in &items {
        let body = if item.steps.len() % 2 == 1 {
            &item.current
        } else {
            &item.spare
        };
        let target = &item.steps.last().unwrap().target;
        assert!(&body[..target.len()] == target, "timed target mismatch");
        for &b in &body[..target.len()] {
            digest = (digest ^ b as u64).wrapping_mul(1099511628211);
        }
    }
    let bytes = bytes * rounds;
    let steps = steps * rounds;
    println!("{{\"rounds\":{rounds},\"cases\":{count},\"steps\":{steps},\"bytes\":{bytes},\"digest\":\"{digest:016x}\",\"kernel_ns\":{ns}}}");
}
