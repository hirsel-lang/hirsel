#![forbid(unsafe_code)]

use std::time::Instant;

const LENGTH: usize = 1_000_003;
const PASSES: u32 = 200;

fn sum(xs: &[u32]) -> u32 {
    let mut total = 0u32;
    for &x in xs {
        total = total.wrapping_add(x);
    }
    total
}

fn count_below(xs: &[u32], limit: u32) -> u32 {
    let mut n = 0u32;
    for &x in xs {
        if x < limit {
            n = n.wrapping_add(1);
        }
    }
    n
}

fn scale(xs: &mut [u32], by: u32) {
    for x in xs {
        *x = x.wrapping_mul(by);
    }
}

fn main() {
    let mut xs = Vec::with_capacity(LENGTH);
    for i in 0..LENGTH {
        xs.push(i as u32);
    }
    let mut answer = 0u32;
    let mut ops = 0;
    let start = Instant::now();
    match std::env::args().nth(1).as_deref() {
        Some("sum") => {
            for p in 0..PASSES {
                xs[0] = p;
                answer = answer.wrapping_add(sum(&xs));
                ops += xs.len();
            }
        }
        Some("count") => {
            for p in 0..PASSES {
                answer = answer.wrapping_add(count_below(&xs, p));
                ops += xs.len();
            }
        }
        Some("scale") => {
            for _ in 0..PASSES {
                scale(&mut xs, 3);
                ops += xs.len();
            }
            answer = xs[1];
        }
        _ => std::process::exit(2),
    }
    let ns = start.elapsed().as_nanos();
    if std::env::args().nth(2).as_deref() == Some("check")
        && std::env::args().nth(1).as_deref() == Some("scale")
    {
        for (i, &x) in xs.iter().enumerate() {
            if x != (i as u32).wrapping_mul(2_868_424_865) {
                std::process::exit(1);
            }
        }
    }
    println!(r#"{{"answer":{answer},"ops":{ops},"kernel_ns":{ns}}}"#);
}
