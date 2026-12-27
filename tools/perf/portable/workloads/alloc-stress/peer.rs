use std::{
    env,
    fs::{File, OpenOptions},
    hint::black_box,
    io::{Read, Write},
    sync::mpsc::sync_channel,
    thread,
    time::Instant,
};

const OPS: u64 = 1048576;
const BATCH: u64 = 64;

fn advance(x: u64) -> u64 {
    x.wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}

fn block(n: u64, x: u64) -> Vec<u8> {
    let mut b = vec![(x >> 32) as u8; n as usize];
    b[n as usize - 1] = (x >> 48) as u8;
    black_box(b)
}

fn release(b: Vec<u8>) -> u64 {
    if b.is_empty() {
        return 0;
    }
    b.len() as u64 * 65536 + b[0] as u64 * 256 + b[b.len() - 1] as u64
}

fn churn(id: u64, larson: bool) -> u64 {
    let count = if larson { 5000 } else { 10000 };
    let mut x = 4141 + id;
    let mut slots: Vec<_> = (0..count)
        .map(|_| {
            x = advance(x);
            if larson || x >> 63 == 0 {
                block(8 + (x >> 16) % 992, x)
            } else {
                Vec::new()
            }
        })
        .collect();
    let mut sum = 0;
    for _ in 0..OPS {
        x = advance(x);
        let r = x >> 24;
        let i = if larson {
            r % count
        } else if x % 5 == 0 {
            2000 + r % 8000
        } else {
            r % 2000
        };
        let slot = &mut slots[i as usize];
        let occupied = !slot.is_empty();
        if occupied {
            sum += release(std::mem::take(slot));
        }
        if larson || !occupied {
            let base = 8 << ((x >> 8) % 9);
            let n = if larson {
                8 + (x >> 8) % 992
            } else {
                base + ((x >> 12) & (base - 1))
            };
            *slot = block(n, x);
        }
    }
    sum + slots.into_iter().map(release).sum::<u64>()
}

fn scratch(id: u64, initial: Vec<u8>) -> u64 {
    let mut sum = release(initial);
    for i in 0..16384 {
        let mut b = block(16, advance(id + i));
        let mut k = 0;
        for _ in 0..4096 {
            b[k] = b[k].wrapping_add(1);
            k = (b[k] & 15) as usize;
        }
        sum += release(b) + k as u64;
    }
    sum
}

fn batch(x: u64) -> Vec<Vec<u8>> {
    (0..BATCH).map(|i| block(64, advance(x + i))).collect()
}

fn consume(b: Vec<Vec<u8>>) -> u64 {
    b.into_iter().map(release).sum()
}

fn round(name: &str, n: u64) -> u64 {
    let mut workers = Vec::new();
    for id in 0..n {
        match name {
            "xmalloc" if n == 1 => workers.push(thread::spawn(|| {
                (0..OPS / BATCH).map(|i| consume(batch(i * BATCH))).sum()
            })),
            "xmalloc" => {
                if id % 2 != 0 {
                    continue;
                }
                let (tx, rx) = sync_channel(4);
                workers.push(thread::spawn(move || {
                    for i in 0..2 * OPS / BATCH {
                        tx.send(batch(id * OPS + i * BATCH)).unwrap();
                    }
                    0u64
                }));
                workers.push(thread::spawn(move || rx.into_iter().map(consume).sum()));
            }
            "cache-scratch" => {
                let initial = block(16, id);
                workers.push(thread::spawn(move || scratch(id, initial)));
            }
            "alloc-test" | "larson" => {
                let larson = name == "larson";
                workers.push(thread::spawn(move || churn(id, larson)));
            }
            _ => panic!("unknown workload"),
        }
    }
    workers.into_iter().map(|t| t.join().unwrap()).sum()
}

fn toggle(ctl: &str, ack: &str, command: &str) {
    let mut out = OpenOptions::new().write(true).open(ctl).unwrap();
    let mut from = File::open(ack).unwrap();
    out.write_all(command.as_bytes()).unwrap();
    let mut got = [0; 5];
    from.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let name = args[1].as_str();
    let n: u64 = args[2].parse().unwrap();
    let rounds: u64 = args[3].parse().unwrap();
    assert!(matches!(n, 1 | 4 | 8 | 16));
    let perf = args.get(5).zip(args.get(6));
    if let Some((ctl, ack)) = perf {
        toggle(ctl, ack, "enable\n");
    }
    let start = Instant::now();
    let sum: u64 = (0..rounds).map(|_| round(name, n)).sum();
    let mut ns = start.elapsed().as_nanos();
    if let Some((ctl, ack)) = perf {
        toggle(ctl, ack, "disable\n");
    }
    if args[4] == "check" {
        ns = 0;
    }
    let ops = rounds * n * if name == "cache-scratch" { 16384 * 4096 } else { OPS };
    println!("{{\"ops\":{ops},\"digest\":\"{sum}\",\"kernel_ns\":{ns}}}");
}
