use std::time::Instant;
fn next(state: u64) -> u64 {
    let a = state ^ (state << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}
fn report(name: &str, units: u64, elapsed: u128, digest: u64) {
    println!("{name}\t{}\t{digest:016x}", elapsed * 1000 / units as u128)
}
fn samples_f32(n: usize, mut s: u64) -> Vec<f32> {
    (0..n)
        .map(|_| {
            s = next(s);
            (((s >> 43) as i32 - 1048576) as f32) * (1.0 / 1048576.0)
        })
        .collect()
}
fn digest_f32(xs: &[f32], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v.to_bits() as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_f64(n: usize, mut s: u64) -> Vec<f64> {
    (0..n)
        .map(|_| {
            s = next(s);
            (((s >> 43) as i32 - 1048576) as f64) * (1.0 / 1048576.0)
        })
        .collect()
}
fn digest_f64(xs: &[f64], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v.to_bits() as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_i16(n: usize, mut s: u64) -> Vec<i16> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as i16
        })
        .collect()
}
fn digest_i16(xs: &[i16], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u16 as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_i32(n: usize, mut s: u64) -> Vec<i32> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as i32
        })
        .collect()
}
fn digest_i32(xs: &[i32], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u32 as u64)).wrapping_mul(1099511628211)
    })
}
fn digest_i64(xs: &[i64], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u64 as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_i8(n: usize, mut s: u64) -> Vec<i8> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as i8
        })
        .collect()
}
fn digest_i8(xs: &[i8], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u8 as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_u16(n: usize, mut s: u64) -> Vec<u16> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as u16
        })
        .collect()
}
fn digest_u16(xs: &[u16], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u16 as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_u32(n: usize, mut s: u64) -> Vec<u32> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as u32
        })
        .collect()
}
fn digest_u32(xs: &[u32], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u32 as u64)).wrapping_mul(1099511628211)
    })
}
fn samples_u8(n: usize, mut s: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as u8
        })
        .collect()
}
fn digest_u8(xs: &[u8], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u8 as u64)).wrapping_mul(1099511628211)
    })
}
fn run_i8_i8_to_i8(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let b = samples_i8(16384, 32);
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i8(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16(name: &str, rounds: u64, work: fn(&[i16], &[i16], &mut [i16])) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(16384, 32);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32(name: &str, rounds: u64, work: fn(&[i32], &[i32], &mut [i32])) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(16384, 32);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32(name: &str, rounds: u64, work: fn(&[i32], &mut [i32])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i64_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i64]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(16384, 32);
    let mut z = vec![0i64; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i64(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32(name: &str, rounds: u64, work: fn(&[f32], &[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(16384, 32);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 16384];
    if name == "sqrt_f32" {
        for x in &mut a {
            *x = x.abs()
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(16384, 32);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64(name: &str, rounds: u64, work: fn(&[f64], &[f64], &mut [f64])) {
    let mut a = samples_f64(16384, 31);
    let b = samples_f64(16384, 32);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_f64(name: &str, rounds: u64, work: fn(&[f64], &mut [f64])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(16384, 31);
    let b = samples_f64(16384, 32);
    let mut z = vec![0.0f64; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_u8_u8_to_u8(name: &str, rounds: u64, work: fn(&[u8], &[u8], &mut [u8])) {
    let mut a = samples_u8(16384, 31);
    let b = samples_u8(16384, 32);
    let mut z = vec![0u8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(16384, 31);
    let mut z = vec![0u8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16(name: &str, rounds: u64, work: fn(&[u16], &[u16], &mut [u16])) {
    let mut a = samples_u16(16384, 31);
    let b = samples_u16(16384, 32);
    let mut z = vec![0u16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u16_to_u16(name: &str, rounds: u64, work: fn(&[u16], &mut [u16])) {
    let mut a = samples_u16(16384, 31);
    let mut z = vec![0u16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u32_u32_to_u32(name: &str, rounds: u64, work: fn(&[u32], &[u32], &mut [u32])) {
    let mut a = samples_u32(16384, 31);
    let b = samples_u32(16384, 32);
    let mut z = vec![0u32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run_u32_to_u32(name: &str, rounds: u64, work: fn(&[u32], &mut [u32])) {
    let mut a = samples_u32(16384, 31);
    let mut z = vec![0u32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run__to_i8(name: &str, rounds: u64, work: fn(&mut [i8])) {
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run__to_i16(name: &str, rounds: u64, work: fn(&mut [i16])) {
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run__to_i32(name: &str, rounds: u64, work: fn(&mut [i32])) {
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run__to_f32(name: &str, rounds: u64, work: fn(&mut [f32])) {
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run__to_f64(name: &str, rounds: u64, work: fn(&mut [f64])) {
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i8_16384_1_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i8_u32_16384_1_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &mut [i8], &mut [u32]),
) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 1];
    let mut v = vec![0u32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&v, digest_i8(&z, 14695981039346656037u64)),
    );
}
fn run_i8_to_i32_16384_1_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i32])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_16384_16384_1_16384(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let b = samples_i8(16384, 32);
    let mut z = vec![0i8; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_16384_1_16384(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_u32_16384_1_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &mut [i16], &mut [u32]),
) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 1];
    let mut v = vec![0u32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_i16_to_i64_16384_1_16384(name: &str, rounds: u64, work: fn(&[i16], &mut [i64])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i64; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i64(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(16384, 32);
    let mut z = vec![0i16; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32_16384_1_16384(name: &str, rounds: u64, work: fn(&[i32], &mut [i32])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32_u32_16384_1_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &mut [i32], &mut [u32]),
) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i32; 1];
    let mut v = vec![0u32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&v, digest_i32(&z, 14695981039346656037u64)),
    );
}
fn run_i32_to_i64_16384_1_16384(name: &str, rounds: u64, work: fn(&[i32], &mut [i64])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i64; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i64(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(16384, 32);
    let mut z = vec![0i32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32_256_1_256(name: &str, rounds: u64, work: fn(&[i32], &mut [i32])) {
    let mut a = samples_i32(256, 31);
    let mut z = vec![0i32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 256,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_1_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_u32_16384_1_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [u32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 1];
    let mut v = vec![0u32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f64_to_f64_16384_1_16384(name: &str, rounds: u64, work: fn(&[f64], &mut [f64])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0.0f64; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_f64_u32_16384_1_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &mut [f64], &mut [u32]),
) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0.0f64; 1];
    let mut v = vec![0u32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&v, digest_f64(&z, 14695981039346656037u64)),
    );
}
fn run_f32_to_f64_16384_1_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f64])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f64; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i16(name: &str, rounds: u64, work: fn(&[i8], &mut [i16])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i32(name: &str, rounds: u64, work: fn(&[i8], &mut [i32])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_f32(name: &str, rounds: u64, work: fn(&[i8], &mut [f32])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_f64(name: &str, rounds: u64, work: fn(&[i8], &mut [f64])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i8(name: &str, rounds: u64, work: fn(&[i16], &mut [i8])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i32(name: &str, rounds: u64, work: fn(&[i16], &mut [i32])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_f32(name: &str, rounds: u64, work: fn(&[i16], &mut [f32])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_f64(name: &str, rounds: u64, work: fn(&[i16], &mut [f64])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i8(name: &str, rounds: u64, work: fn(&[i32], &mut [i8])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i16(name: &str, rounds: u64, work: fn(&[i32], &mut [i16])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_f32(name: &str, rounds: u64, work: fn(&[i32], &mut [f32])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_f64(name: &str, rounds: u64, work: fn(&[i32], &mut [f64])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_i8(name: &str, rounds: u64, work: fn(&[f32], &mut [i8])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_i16(name: &str, rounds: u64, work: fn(&[f32], &mut [i16])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_i32(name: &str, rounds: u64, work: fn(&[f32], &mut [i32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f64(name: &str, rounds: u64, work: fn(&[f32], &mut [f64])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_i8(name: &str, rounds: u64, work: fn(&[f64], &mut [i8])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_i16(name: &str, rounds: u64, work: fn(&[f64], &mut [i16])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_i32(name: &str, rounds: u64, work: fn(&[f64], &mut [i32])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_f32(name: &str, rounds: u64, work: fn(&[f64], &mut [f32])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run__to_u16(name: &str, rounds: u64, work: fn(&mut [u16])) {
    let mut z = vec![0u16; 16384];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_16384_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_8192_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(8192, 32);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_16384_2_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(16384, 32);
    let mut z = vec![0.0f32; 2];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_16384_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(16384, 32);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_8192_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_16384_16384_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(16384, 31);
    let b = samples_f64(16384, 32);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_f64_16384_8192_8192(name: &str, rounds: u64, work: fn(&[f64], &mut [f64])) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0.0f64; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_16384_16384_8192(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_16384_8192_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(8192, 32);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i32_128_128_2_64(name: &str, rounds: u64, work: fn(&[i16], &[i16], &mut [i32])) {
    let mut a = samples_i16(128, 31);
    let b = samples_i16(128, 32);
    let mut z = vec![0i32; 2];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 128];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 64,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_16384_16384_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(16384, 32);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32_16384_16384_8192(name: &str, rounds: u64, work: fn(&[i32], &mut [i32])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_16384_8192_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(8192, 32);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i64_16384_16384_2_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i64]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(16384, 32);
    let mut z = vec![0i64; 2];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i64(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_16384_16384_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(16384, 32);
    let mut z = vec![0i32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i32], &mut [i32])) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_16384_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(16384, 32);
    let mut z = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_2_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 2];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_8192_2_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(8192, 32);
    let mut z = vec![0.0f32; 2];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_i16_16384_8192_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 8192];
    let mut v = vec![0i16; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_f32_to_f32_f32_16384_8192_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 8192];
    let mut v = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f32_to_f64_f64_16384_8192_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f64], &mut [f64]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f64; 8192];
    let mut v = vec![0.0f64; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f64(&v, digest_f64(&z, 14695981039346656037u64)),
    );
}
fn run_i8_to_i16_i16_16384_8192_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i16; 8192];
    let mut v = vec![0i16; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_i8_to_f32_f32_16384_8192_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &mut [f32], &mut [f32]),
) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0.0f32; 8192];
    let mut v = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_to_f32_f32_16384_8192_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &mut [f32], &mut [f32]),
) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0.0f32; 8192];
    let mut v = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_to_i8_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i16], &mut [i8])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i8; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f64_16384_8192_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [f64])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f64; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i16_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i8], &mut [i16])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i16; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i8_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_f32_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i8], &mut [f32])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_f32_16384_8192_8192(name: &str, rounds: u64, work: fn(&[i16], &mut [f32])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_8192_8192_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(8192, 31);
    let b = samples_f32(8192, 32);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8192,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f64_to_f64(name: &str, rounds: u64, work: fn(&[f32], &[f64], &mut [f64])) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f64(16384, 32);
    let mut z = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_1024_1024_1024_1024(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(1024, 31);
    let b = samples_i8(1024, 32);
    let mut z = vec![0i8; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_16384_64_256_16384(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let b = samples_i8(64, 32);
    let mut z = vec![0i8; 256];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_32768_32768_16384(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(32768, 31);
    let mut z = vec![0i16; 32768];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 32768];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(1024, 31);
    let b = samples_i16(1024, 32);
    let mut z = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_16384_64_256_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(64, 32);
    let mut z = vec![0i16; 256];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_2048_2048_2048_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i16(2048, 32);
    let mut z = vec![0i16; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_to_i32_32768_32768_16384(name: &str, rounds: u64, work: fn(&[i32], &mut [i32])) {
    let mut a = samples_i32(32768, 31);
    let mut z = vec![0i32; 32768];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 32768];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(1024, 31);
    let b = samples_i32(1024, 32);
    let mut z = vec![0i32; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_16384_64_256_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(64, 32);
    let mut z = vec![0i32; 256];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_2048_2048_2048_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(2048, 31);
    let b = samples_i32(2048, 32);
    let mut z = vec![0i32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_32768_32768_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(32768, 31);
    let mut z = vec![0.0f32; 32768];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 32768];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(1024, 31);
    let b = samples_f32(1024, 32);
    let mut z = vec![0.0f32; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_64_256_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(64, 32);
    let mut z = vec![0.0f32; 256];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_2048_2048_2048_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2048, 31);
    let b = samples_f32(2048, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(1024, 31);
    let b = samples_f64(1024, 32);
    let mut z = vec![0.0f64; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_256_256_511_511(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(256, 31);
    let b = samples_i8(256, 32);
    let mut z = vec![0i8; 511];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_256_256_128_128(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(256, 31);
    let b = samples_i8(256, 32);
    let mut z = vec![0i8; 128];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 128,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_766_256_511_511(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(766, 31);
    let b = samples_i8(256, 32);
    let mut z = vec![0i8; 511];
    a[..255].fill(0);
    a[511..].fill(0);
    let start = Instant::now();
    for r in 0..rounds {
        a[255] = a[255 + r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_766_256_128_128(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(766, 31);
    let b = samples_i8(256, 32);
    let mut z = vec![0i8; 128];
    a[..255].fill(0);
    a[511..].fill(0);
    let start = Instant::now();
    for r in 0..rounds {
        a[255] = a[255 + r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 128,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_4111_16_4096_4096(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(4111, 31);
    let b = samples_i8(16, 32);
    let mut z = vec![0i8; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4111];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_256_256_511_511(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(256, 31);
    let b = samples_i16(256, 32);
    let mut z = vec![0i16; 511];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_256_256_128_128(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(256, 31);
    let b = samples_i16(256, 32);
    let mut z = vec![0i16; 128];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 128,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_766_256_511_511(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(766, 31);
    let b = samples_i16(256, 32);
    let mut z = vec![0i16; 511];
    a[..255].fill(0);
    a[511..].fill(0);
    let start = Instant::now();
    for r in 0..rounds {
        a[255] = a[255 + r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_766_256_128_128(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(766, 31);
    let b = samples_i16(256, 32);
    let mut z = vec![0i16; 128];
    a[..255].fill(0);
    a[511..].fill(0);
    let start = Instant::now();
    for r in 0..rounds {
        a[255] = a[255 + r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 128,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_4111_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(4111, 31);
    let b = samples_i16(16, 32);
    let mut z = vec![0i16; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4111];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_8207_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(8207, 31);
    let b = samples_i16(16, 32);
    let mut z = vec![0i16; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8207];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_2063_32_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(2063, 31);
    let b = samples_i16(32, 32);
    let mut z = vec![0i16; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2063];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_256_256_511_511(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(256, 31);
    let b = samples_i32(256, 32);
    let mut z = vec![0i32; 511];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_256_256_128_128(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(256, 31);
    let b = samples_i32(256, 32);
    let mut z = vec![0i32; 128];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 128,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_4111_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(4111, 31);
    let b = samples_i32(16, 32);
    let mut z = vec![0i32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4111];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_8207_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(8207, 31);
    let b = samples_i32(16, 32);
    let mut z = vec![0i32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8207];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_2063_32_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(2063, 31);
    let b = samples_i32(32, 32);
    let mut z = vec![0i32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2063];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_256_256_511_511(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(256, 31);
    let b = samples_f32(256, 32);
    let mut z = vec![0.0f32; 511];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_256_256_128_128(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(256, 31);
    let b = samples_f32(256, 32);
    let mut z = vec![0.0f32; 128];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 128,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_4111_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(4111, 31);
    let b = samples_f32(16, 32);
    let mut z = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4111];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_8207_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(8207, 31);
    let b = samples_f32(16, 32);
    let mut z = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8207];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_2063_32_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2063, 31);
    let b = samples_f32(32, 32);
    let mut z = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2063];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_256_256_511_511(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(256, 31);
    let b = samples_f64(256, 32);
    let mut z = vec![0.0f64; 511];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 511,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_4111_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(4111, 31);
    let b = samples_f64(16, 32);
    let mut z = vec![0.0f64; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4111];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_8207_16_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(8207, 31);
    let b = samples_f64(16, 32);
    let mut z = vec![0.0f64; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8207];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn sat8(x: i32) -> i8 {
    x.clamp(-128, 127) as i8
}
fn sat16(x: i32) -> i16 {
    x.clamp(-32768, 32767) as i16
}
fn sat32(x: i64) -> i32 {
    x.clamp(-2147483648, 2147483647) as i32
}
#[inline(never)]
fn add_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat8(x + y);
    }
}
#[inline(never)]
fn sub_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat8(x - y);
    }
}
#[inline(never)]
fn mult_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat8((x * y) >> 7);
    }
}
#[inline(never)]
fn negate_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat8(-x);
    }
}
#[inline(never)]
fn abs_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat8(if x < 0 { -x } else { x });
    }
}
#[inline(never)]
fn offset_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat8(x + 16);
    }
}
#[inline(never)]
fn scale_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat8((x * 96) >> 6);
    }
}
#[inline(never)]
fn clip_q7(a: &[i8], z: &mut [i8]) {
    for (o, &x) in z.iter_mut().zip(a) {
        *o = x.clamp(-64, 64)
    }
}
#[inline(never)]
fn shift_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat8(x * 4);
    }
}
#[inline(never)]
fn add_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat16(x + y);
    }
}
#[inline(never)]
fn sub_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat16(x - y);
    }
}
#[inline(never)]
fn negate_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat16(-x);
    }
}
#[inline(never)]
fn abs_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat16(if x < 0 { -x } else { x });
    }
}
#[inline(never)]
fn offset_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat16(x + 4096);
    }
}
#[inline(never)]
fn scale_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat16((x * 24576) >> 14);
    }
}
#[inline(never)]
fn clip_q15(a: &[i16], z: &mut [i16]) {
    for (o, &x) in z.iter_mut().zip(a) {
        *o = x.clamp(-16384, 16384)
    }
}
#[inline(never)]
fn shift_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat16(x * 4);
    }
}
#[inline(never)]
fn add_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        z[i] = sat32(x + y);
    }
}
#[inline(never)]
fn sub_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        z[i] = sat32(x - y);
    }
}
#[inline(never)]
fn mult_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        let high = (x * y) >> 32;
        let scaled = if high > 1073741823 {
            2147483646
        } else {
            high * 2
        };
        z[i] = ((scaled) as i32);
    }
}
#[inline(never)]
fn negate_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        z[i] = sat32(-x);
    }
}
#[inline(never)]
fn abs_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        z[i] = sat32(if x < 0 { -x } else { x });
    }
}
#[inline(never)]
fn offset_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        z[i] = sat32(x + 268435456);
    }
}
#[inline(never)]
fn scale_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        z[i] = sat32(((x * 1610612736) >> 32) * 4);
    }
}
#[inline(never)]
fn clip_q31(a: &[i32], z: &mut [i32]) {
    for (o, &x) in z.iter_mut().zip(a) {
        *o = x.clamp(-1073741824, 1073741824)
    }
}
#[inline(never)]
fn shift_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        z[i] = sat32(x * 4);
    }
}
#[inline(never)]
fn dot_prod_q31(a: &[i32], b: &[i32], z: &mut [i64]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        total += (x * y) >> 14;
    }
    z[0] = total;
}
#[inline(never)]
fn add_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] + b[i];
    }
}
#[inline(never)]
fn sub_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] - b[i];
    }
}
#[inline(never)]
fn mult_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] * b[i];
    }
}
#[inline(never)]
fn negate_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = -a[i];
    }
}
#[inline(never)]
fn abs_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = (a[i]).abs();
    }
}
#[inline(never)]
fn offset_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] + 0.125;
    }
}
#[inline(never)]
fn scale_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] * 0.75;
    }
}
#[inline(never)]
fn clip_f32(a: &[f32], z: &mut [f32]) {
    for (o, &x) in z.iter_mut().zip(a) {
        *o = x.clamp(-0.625, 0.625)
    }
}
#[inline(never)]
fn dot_prod_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i] * b[i];
    }
    z[0] = total;
}
#[inline(never)]
fn add_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = a[i] + b[i];
    }
}
#[inline(never)]
fn sub_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = a[i] - b[i];
    }
}
#[inline(never)]
fn mult_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = a[i] * b[i];
    }
}
#[inline(never)]
fn negate_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = -a[i];
    }
}
#[inline(never)]
fn abs_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = (a[i]).abs();
    }
}
#[inline(never)]
fn offset_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = a[i] + 0.125;
    }
}
#[inline(never)]
fn scale_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = a[i] * 0.75;
    }
}
#[inline(never)]
fn dot_prod_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += a[i] * b[i];
    }
    z[0] = total;
}
#[inline(never)]
fn and_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        z[i] = a[i] & b[i];
    }
}
#[inline(never)]
fn or_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        z[i] = a[i] | b[i];
    }
}
#[inline(never)]
fn xor_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        z[i] = a[i] ^ b[i];
    }
}
#[inline(never)]
fn not_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        z[i] = !a[i];
    }
}
#[inline(never)]
fn and_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for i in 0usize..z.len() {
        z[i] = a[i] & b[i];
    }
}
#[inline(never)]
fn or_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for i in 0usize..z.len() {
        z[i] = a[i] | b[i];
    }
}
#[inline(never)]
fn xor_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for i in 0usize..z.len() {
        z[i] = a[i] ^ b[i];
    }
}
#[inline(never)]
fn not_u16(a: &[u16], z: &mut [u16]) {
    for i in 0usize..z.len() {
        z[i] = !a[i];
    }
}
#[inline(never)]
fn and_u32(a: &[u32], b: &[u32], z: &mut [u32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] & b[i];
    }
}
#[inline(never)]
fn or_u32(a: &[u32], b: &[u32], z: &mut [u32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] | b[i];
    }
}
#[inline(never)]
fn xor_u32(a: &[u32], b: &[u32], z: &mut [u32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] ^ b[i];
    }
}
#[inline(never)]
fn not_u32(a: &[u32], z: &mut [u32]) {
    for i in 0usize..z.len() {
        z[i] = !a[i];
    }
}
#[inline(never)]
fn copy_q7(a: &[i8], z: &mut [i8]) {
    z.copy_from_slice(a);
}
#[inline(never)]
fn fill_q7(z: &mut [i8]) {
    z.fill(47);
}
#[inline(never)]
fn copy_q15(a: &[i16], z: &mut [i16]) {
    z.copy_from_slice(a);
}
#[inline(never)]
fn fill_q15(z: &mut [i16]) {
    z.fill(47);
}
#[inline(never)]
fn copy_q31(a: &[i32], z: &mut [i32]) {
    z.copy_from_slice(a);
}
#[inline(never)]
fn fill_q31(z: &mut [i32]) {
    z.fill(47);
}
#[inline(never)]
fn copy_f32(a: &[f32], z: &mut [f32]) {
    z.copy_from_slice(a);
}
#[inline(never)]
fn fill_f32(z: &mut [f32]) {
    z.fill(0.625);
}
#[inline(never)]
fn copy_f64(a: &[f64], z: &mut [f64]) {
    z.copy_from_slice(a);
}
#[inline(never)]
fn fill_f64(z: &mut [f64]) {
    z.fill(0.625);
}
#[inline(never)]
fn min_no_idx_q7(a: &[i8], z: &mut [i8]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn min_q7(a: &[i8], z: &mut [i8], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn max_no_idx_q7(a: &[i8], z: &mut [i8]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn max_q7(a: &[i8], z: &mut [i8], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmin_no_idx_q7(a: &[i8], z: &mut [i8]) {
    let mut best = magnitude_q7(a[0]);
    for i in 1usize..a.len() {
        let x = magnitude_q7(a[i]);
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
fn magnitude_q7(v: i8) -> i8 {
    v.saturating_abs()
}
#[inline(never)]
fn absmin_q7(a: &[i8], z: &mut [i8], v: &mut [u32]) {
    let mut best = magnitude_q7(a[0]);
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = magnitude_q7(a[i]);
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmax_no_idx_q7(a: &[i8], z: &mut [i8]) {
    let mut best = magnitude_q7(a[0]);
    for i in 1usize..a.len() {
        let x = magnitude_q7(a[i]);
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmax_q7(a: &[i8], z: &mut [i8], v: &mut [u32]) {
    let mut best = magnitude_q7(a[0]);
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = magnitude_q7(a[i]);
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn mean_q7(a: &[i8], z: &mut [i8]) {
    let mut total = 0i32;
    for i in 0usize..a.len() {
        total += ((a[i]) as i32);
    }
    z[0] = ((total / 16384) as i8);
}
#[inline(never)]
fn power_q7(a: &[i8], z: &mut [i32]) {
    let mut total = 0i32;
    for i in 0usize..a.len() {
        let x: i32 = ((a[i]) as i32);
        total += x * x;
    }
    z[0] = total;
}
#[inline(never)]
fn mse_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    let mut total = 0i32;
    for i in 0usize..a.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let d = (x >> 1) - (y >> 1);
        total += d * d;
    }
    z[0] = sat8((total / 16384) >> 5);
}
#[inline(never)]
fn min_no_idx_q15(a: &[i16], z: &mut [i16]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn min_q15(a: &[i16], z: &mut [i16], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn max_no_idx_q15(a: &[i16], z: &mut [i16]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn max_q15(a: &[i16], z: &mut [i16], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmin_no_idx_q15(a: &[i16], z: &mut [i16]) {
    let mut best = magnitude_q15(a[0]);
    for i in 1usize..a.len() {
        let x = magnitude_q15(a[i]);
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
fn magnitude_q15(v: i16) -> i16 {
    v.saturating_abs()
}
#[inline(never)]
fn absmin_q15(a: &[i16], z: &mut [i16], v: &mut [u32]) {
    let mut best = magnitude_q15(a[0]);
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = magnitude_q15(a[i]);
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmax_no_idx_q15(a: &[i16], z: &mut [i16]) {
    let mut best = magnitude_q15(a[0]);
    for i in 1usize..a.len() {
        let x = magnitude_q15(a[i]);
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmax_q15(a: &[i16], z: &mut [i16], v: &mut [u32]) {
    let mut best = magnitude_q15(a[0]);
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = magnitude_q15(a[i]);
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn mean_q15(a: &[i16], z: &mut [i16]) {
    let mut total = 0i32;
    for i in 0usize..a.len() {
        total += ((a[i]) as i32);
    }
    z[0] = ((total / 16384) as i16);
}
#[inline(never)]
fn power_q15(a: &[i16], z: &mut [i64]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        total += x * x;
    }
    z[0] = total;
}
#[inline(never)]
fn mse_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        let d = (x >> 1) - (y >> 1);
        total += d * d;
    }
    z[0] = sat16(((total >> 27) as i32));
}
#[inline(never)]
fn var_q15(a: &[i16], z: &mut [i16]) {
    let mut sum = 0i64;
    let mut squares = 0i64;
    for i in 0usize..a.len() {
        let value: i64 = ((a[i]) as i64);
        let x = value;
        sum += x;
        squares += x * x;
    }
    let variance = squares / 16383 - sum * sum / 268419072;
    z[0] = ((variance >> 15) as i16);
}
#[inline(never)]
fn min_no_idx_q31(a: &[i32], z: &mut [i32]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn min_q31(a: &[i32], z: &mut [i32], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn max_no_idx_q31(a: &[i32], z: &mut [i32]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn max_q31(a: &[i32], z: &mut [i32], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmin_no_idx_q31(a: &[i32], z: &mut [i32]) {
    let mut best = magnitude_q31(a[0]);
    for i in 1usize..a.len() {
        let x = magnitude_q31(a[i]);
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
fn magnitude_q31(v: i32) -> i32 {
    v.saturating_abs()
}
#[inline(never)]
fn absmin_q31(a: &[i32], z: &mut [i32], v: &mut [u32]) {
    let mut best = magnitude_q31(a[0]);
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = magnitude_q31(a[i]);
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmax_no_idx_q31(a: &[i32], z: &mut [i32]) {
    let mut best = magnitude_q31(a[0]);
    for i in 1usize..a.len() {
        let x = magnitude_q31(a[i]);
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmax_q31(a: &[i32], z: &mut [i32], v: &mut [u32]) {
    let mut best = magnitude_q31(a[0]);
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = magnitude_q31(a[i]);
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn mean_q31(a: &[i32], z: &mut [i32]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        total += ((a[i]) as i64);
    }
    z[0] = ((total / 16384) as i32);
}
#[inline(never)]
fn power_q31(a: &[i32], z: &mut [i64]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        total += (x * x) >> 14;
    }
    z[0] = total;
}
#[inline(never)]
fn mse_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        let d = (x >> 1) - (y >> 1);
        total += (d * d) >> 14;
    }
    z[0] = ((total >> 29) as i32);
}
#[inline(never)]
fn var_q31(a: &[i32], z: &mut [i32]) {
    let mut sum = 0i64;
    let mut squares = 0i64;
    for i in 0usize..a.len() {
        let value: i64 = ((a[i]) as i64);
        let x = value >> 8;
        sum += x;
        squares += x * x;
    }
    let variance = squares / 255 - sum * sum / 65280;
    z[0] = ((variance >> 15) as i32);
}
#[inline(never)]
fn min_no_idx_f32(a: &[f32], z: &mut [f32]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn min_f32(a: &[f32], z: &mut [f32], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn max_no_idx_f32(a: &[f32], z: &mut [f32]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn max_f32(a: &[f32], z: &mut [f32], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmin_no_idx_f32(a: &[f32], z: &mut [f32]) {
    let mut best = (a[0]).abs();
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmin_f32(a: &[f32], z: &mut [f32], v: &mut [u32]) {
    let mut best = (a[0]).abs();
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmax_no_idx_f32(a: &[f32], z: &mut [f32]) {
    let mut best = (a[0]).abs();
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmax_f32(a: &[f32], z: &mut [f32], v: &mut [u32]) {
    let mut best = (a[0]).abs();
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn accumulate_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i];
    }
    z[0] = total;
}
#[inline(never)]
fn mean_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i];
    }
    z[0] = total / 16384.0;
}
#[inline(never)]
fn power_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i] * a[i];
    }
    z[0] = total;
}
#[inline(never)]
fn mse_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        let d = a[i] - b[i];
        total += d * d;
    }
    z[0] = total / 16384.0;
}
#[inline(never)]
fn var_f32(a: &[f32], z: &mut [f32]) {
    let mut sum = 0.0f32;
    for &x in a {
        sum += x;
    }
    let mean = sum / 16384.0;
    let mut squares = 0.0f32;
    for &x in a {
        let d = x - mean;
        squares += d * d;
    }
    z[0] = squares / 16383.0;
}
#[inline(never)]
fn std_f32(a: &[f32], z: &mut [f32]) {
    let mut sum = 0.0f32;
    for &x in a {
        sum += x;
    }
    let mean = sum / 16384.0;
    let mut squares = 0.0f32;
    for &x in a {
        let d = x - mean;
        squares += d * d;
    }
    z[0] = (squares / 16383.0).sqrt();
}
#[inline(never)]
fn rms_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i] * a[i];
    }
    z[0] = (total / 16384.0).sqrt();
}
#[inline(never)]
fn min_no_idx_f64(a: &[f64], z: &mut [f64]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn min_f64(a: &[f64], z: &mut [f64], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn max_no_idx_f64(a: &[f64], z: &mut [f64]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn max_f64(a: &[f64], z: &mut [f64], v: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = a[i];
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmin_no_idx_f64(a: &[f64], z: &mut [f64]) {
    let mut best = (a[0]).abs();
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x < best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmin_f64(a: &[f64], z: &mut [f64], v: &mut [u32]) {
    let mut best = (a[0]).abs();
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x < best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn absmax_no_idx_f64(a: &[f64], z: &mut [f64]) {
    let mut best = (a[0]).abs();
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x > best {
            best = x;
        }
    }
    z[0] = best;
}
#[inline(never)]
fn absmax_f64(a: &[f64], z: &mut [f64], v: &mut [u32]) {
    let mut best = (a[0]).abs();
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let x = (a[i]).abs();
        if x > best {
            best = x;
            pos = ((i) as u32);
        }
    }
    z[0] = best;
    v[0] = pos;
}
#[inline(never)]
fn accumulate_f64(a: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += a[i];
    }
    z[0] = total;
}
#[inline(never)]
fn mean_f64(a: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += a[i];
    }
    z[0] = total / 16384.0;
}
#[inline(never)]
fn power_f64(a: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += a[i] * a[i];
    }
    z[0] = total;
}
#[inline(never)]
fn mse_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        let d = a[i] - b[i];
        total += d * d;
    }
    z[0] = total / 16384.0;
}
#[inline(never)]
fn var_f64(a: &[f64], z: &mut [f64]) {
    let mut sum = 0.0f64;
    for &x in a {
        sum += x;
    }
    let mean = sum / 16384.0;
    let mut squares = 0.0f64;
    for &x in a {
        let d = x - mean;
        squares += d * d;
    }
    z[0] = squares / 16383.0;
}
#[inline(never)]
fn std_f64(a: &[f64], z: &mut [f64]) {
    let mut sum = 0.0f64;
    for &x in a {
        sum += x;
    }
    let mean = sum / 16384.0;
    let mut squares = 0.0f64;
    for &x in a {
        let d = x - mean;
        squares += d * d;
    }
    z[0] = (squares / 16383.0).sqrt();
}
#[inline(never)]
fn wide_sum_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += ((a[i]) as f64);
    }
    z[0] = ((total) as f32);
}
#[inline(never)]
fn wide_sum_f32_ggf(a: &[f32], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += ((a[i]) as f64);
    }
    z[0] = total;
}
#[inline(never)]
fn wide_dot_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += ((a[i] * b[i]) as f64);
    }
    z[0] = ((total) as f32);
}
#[inline(never)]
fn wide_norm_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += ((a[i] * a[i]) as f64);
    }
    z[0] = (total as f32).sqrt();
}
#[inline(never)]
fn wide_norm_inv_f32(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        total += ((a[i] * a[i]) as f64);
    }
    z[0] = 1.0 / (total as f32).sqrt();
}
#[inline(never)]
fn prefix_f32(a: &[f32], z: &mut [f32]) {
    z[0] = a[0];
    for i in 1usize..a.len() {
        z[i] = z[i - 1] + a[i];
    }
}
#[inline(never)]
fn q7_to_q15(a: &[i8], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i16 = ((a[i]) as i16);
        z[i] = x << 8;
    }
}
#[inline(never)]
fn q7_to_q31(a: &[i8], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = x << 24;
    }
}
#[inline(never)]
fn q7_to_f32(a: &[i8], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[i]) as f32);
        z[i] = x / 128.0;
    }
}
#[inline(never)]
fn q7_to_f64(a: &[i8], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let x: f64 = ((a[i]) as f64);
        z[i] = x / 128.0;
    }
}
#[inline(never)]
fn q15_to_q7(a: &[i16], z: &mut [i8]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i] >> 8) as i8);
    }
}
#[inline(never)]
fn q15_to_q31(a: &[i16], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = x << 16;
    }
}
#[inline(never)]
fn q15_to_f32(a: &[i16], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[i]) as f32);
        z[i] = x / 32768.0;
    }
}
#[inline(never)]
fn q15_to_f64(a: &[i16], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let x: f64 = ((a[i]) as f64);
        z[i] = x / 32768.0;
    }
}
#[inline(never)]
fn q31_to_q7(a: &[i32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i] >> 24) as i8);
    }
}
#[inline(never)]
fn q31_to_q15(a: &[i32], z: &mut [i16]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i] >> 16) as i16);
    }
}
#[inline(never)]
fn q31_to_f32(a: &[i32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[i]) as f32);
        z[i] = x / 2147483648.0;
    }
}
#[inline(never)]
fn q31_to_f64(a: &[i32], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let x: f64 = ((a[i]) as f64);
        z[i] = x / 2147483648.0;
    }
}
#[inline(never)]
fn f32_to_q7(a: &[f32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let scaled = a[i] * 128.0;
        let x: i32 = ((scaled) as i32);
        z[i] = sat8(x);
    }
}
#[inline(never)]
fn f32_to_q15(a: &[f32], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let scaled = a[i] * 32768.0;
        let x: i32 = ((scaled) as i32);
        z[i] = sat16(x);
    }
}
#[inline(never)]
fn f32_to_q31(a: &[f32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let scaled = a[i] * 2147483648.0;
        let x: i64 = ((scaled) as i64);
        z[i] = sat32(x);
    }
}
#[inline(never)]
fn f32_to_f64(a: &[f32], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i]) as f64);
    }
}
#[inline(never)]
fn f64_to_q7(a: &[f64], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let scaled = a[i] * 128.0;
        let x: i32 = ((scaled) as i32);
        z[i] = sat8(x);
    }
}
#[inline(never)]
fn f64_to_q15(a: &[f64], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let scaled = a[i] * 32768.0;
        let x: i32 = ((scaled) as i32);
        z[i] = sat16(x);
    }
}
#[inline(never)]
fn f64_to_q31(a: &[f64], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let scaled = a[i] * 2147483648.0;
        let x: i64 = ((scaled) as i64);
        z[i] = sat32(x);
    }
}
#[inline(never)]
fn f64_to_f32(a: &[f64], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i]) as f32);
    }
}
#[inline(never)]
fn fill_half_bits(z: &mut [u16]) {
    z.fill(14592);
}
#[inline(never)]
fn copy_half_bits(a: &[u16], z: &mut [u16]) {
    z.copy_from_slice(a);
}
#[inline(never)]
fn conjugate_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[j] = a[j];
        z[j + 1] = -a[j + 1];
    }
}
#[inline(never)]
fn complex_gain_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let gain = b[i];
        z[j] = x * gain;
        z[j + 1] = y * gain;
    }
}
#[inline(never)]
fn complex_dot_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut real = 0.0f32;
    let mut imag = 0.0f32;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let p = b[j];
        let r = b[j + 1];
        real += x * p;
        imag += x * r;
        real -= y * r;
        imag += y * p;
    }
    z[0] = real;
    z[1] = imag;
}
#[inline(never)]
fn complex_product_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let p = b[j];
        let r = b[j + 1];
        z[j] = x * p - y * r;
        z[j + 1] = x * r + y * p;
    }
}
#[inline(never)]
fn complex_power_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        z[i] = x * x + y * y;
    }
}
#[inline(never)]
fn magnitude_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        z[i] = (x * x + y * y).sqrt();
    }
}
#[inline(never)]
fn complex_product_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let p = b[j];
        let r = b[j + 1];
        z[j] = x * p - y * r;
        z[j + 1] = x * r + y * p;
    }
}
#[inline(never)]
fn complex_power_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        z[i] = x * x + y * y;
    }
}
#[inline(never)]
fn magnitude_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        z[i] = (x * x + y * y).sqrt();
    }
}
#[inline(never)]
fn conjugate_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[j] = a[j];
        let y: i32 = ((a[j + 1]) as i32);
        z[j + 1] = sat16(-y);
    }
}
#[inline(never)]
fn complex_gain_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i32 = ((a[j]) as i32);
        let y: i32 = ((a[j + 1]) as i32);
        let gain: i32 = ((b[i]) as i32);
        z[j] = sat16((x * gain) >> 15);
        z[j + 1] = sat16((y * gain) >> 15);
    }
}
#[inline(never)]
fn complex_dot_q15(a: &[i16], b: &[i16], z: &mut [i32]) {
    let mut real = 0i64;
    let mut imag = 0i64;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let p: i64 = ((b[j]) as i64);
        let r: i64 = ((b[j + 1]) as i64);
        real += x * p;
        imag += x * r;
        real -= y * r;
        imag += y * p;
    }
    z[0] = ((real >> 6) as i32);
    z[1] = ((imag >> 6) as i32);
}
#[inline(never)]
fn complex_product_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i32 = ((a[j]) as i32);
        let y: i32 = ((a[j + 1]) as i32);
        let p: i32 = ((b[j]) as i32);
        let r: i32 = ((b[j + 1]) as i32);
        let real = ((x * p) >> 17) - ((y * r) >> 17);
        let imag = ((x * r) >> 17) + ((y * p) >> 17);
        z[j] = ((real) as i16);
        z[j + 1] = ((imag) as i16);
    }
}
#[inline(never)]
fn complex_power_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let power = x * x + y * y;
        z[i] = ((power >> 17) as i16);
    }
}
#[inline(never)]
fn conjugate_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[j] = a[j];
        let y: i64 = ((a[j + 1]) as i64);
        z[j + 1] = sat32(-y);
    }
}
#[inline(never)]
fn complex_gain_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let gain: i64 = ((b[i]) as i64);
        z[j] = sat32((x * gain) >> 31);
        z[j + 1] = sat32((y * gain) >> 31);
    }
}
#[inline(never)]
fn complex_dot_q31(a: &[i32], b: &[i32], z: &mut [i64]) {
    let mut real = 0i64;
    let mut imag = 0i64;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let p: i64 = ((b[j]) as i64);
        let r: i64 = ((b[j + 1]) as i64);
        real += (x * p) >> 14;
        imag += (x * r) >> 14;
        real -= (y * r) >> 14;
        imag += (y * p) >> 14;
    }
    z[0] = real;
    z[1] = imag;
}
#[inline(never)]
fn complex_product_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let p: i64 = ((b[j]) as i64);
        let r: i64 = ((b[j + 1]) as i64);
        let real = ((x * p) >> 33) - ((y * r) >> 33);
        let imag = ((x * r) >> 33) + ((y * p) >> 33);
        z[j] = ((real) as i32);
        z[j + 1] = ((imag) as i32);
    }
}
#[inline(never)]
fn complex_power_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let power = ((x * x) >> 33) + ((y * y) >> 33);
        z[i] = ((power) as i32);
    }
}
#[inline(never)]
fn real_bias(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[j] = a[j] + b[i];
        z[j + 1] = a[j + 1];
    }
}
#[inline(never)]
fn multiply_conjugate(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let p = b[j];
        let r = b[j + 1];
        z[j] = x * p + y * r;
        z[j + 1] = y * p - x * r;
    }
}
#[inline(never)]
fn complex_scale(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[j] = a[j] * 0.75 - a[j + 1] * 0.25;
        z[j + 1] = a[j] * 0.25 + a[j + 1] * 0.75;
    }
}
#[inline(never)]
fn add_scaled_conjugate(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let p = b[j];
        let r = b[j + 1];
        z[j] = x + (p * 0.75 + r * 0.25);
        z[j + 1] = y + (p * 0.25 - r * 0.75);
    }
}
#[inline(never)]
fn distance_squared(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[0] - b[j];
        let y = a[1] - b[j + 1];
        z[i] = (x * x + y * y);
    }
}
#[inline(never)]
fn scaled_distance_squared(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[0] - b[j];
        let y = a[1] - b[j + 1];
        z[i] = (x * x + y * y) * 0.75;
    }
}
#[inline(never)]
fn complex_sum(a: &[f32], z: &mut [f32]) {
    let mut real = 0.0f32;
    let mut imag = 0.0f32;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        real += a[j];
        imag += a[j + 1];
    }
    z[0] = real;
    z[1] = imag;
}
#[inline(never)]
fn complex_real_dot(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut real = 0.0f32;
    let mut imag = 0.0f32;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        real += a[j] * b[i];
        imag += a[j + 1] * b[i];
    }
    z[0] = real;
    z[1] = imag;
}
#[inline(never)]
fn conjugate_dot(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut real = 0.0f32;
    let mut imag = 0.0f32;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = a[j + 1];
        let p = b[j];
        let r = b[j + 1];
        real += x * p + y * r;
        imag += y * p - x * r;
    }
    z[0] = real;
    z[1] = imag;
}
#[inline(never)]
fn paired_complex_dot(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut re = 0.0f32;
    let mut im = 0.0f32;
    let mut re_odd = 0.0f32;
    let mut im_odd = 0.0f32;
    for i in 0usize..a.len() / 4 {
        let j = i * 4;
        re += a[j] * b[j] - a[j + 1] * b[j + 1];
        im += a[j] * b[j + 1] + a[j + 1] * b[j];
        re_odd += a[j + 2] * b[j + 2] - a[j + 3] * b[j + 3];
        im_odd += a[j + 2] * b[j + 3] + a[j + 3] * b[j + 2];
    }
    z[0] = re + re_odd;
    z[1] = im + im_odd;
}
#[inline(never)]
fn split_i16(a: &[i16], z: &mut [i16], v: &mut [i16]) {
    for i in 0usize..z.len() {
        z[i] = a[2 * i];
        v[i] = a[2 * i + 1];
    }
}
#[inline(never)]
fn split_f32(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[2 * i];
        v[i] = a[2 * i + 1];
    }
}
#[inline(never)]
fn split_f64(a: &[f32], z: &mut [f64], v: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = ((a[2 * i]) as f64);
        v[i] = ((a[2 * i + 1]) as f64);
    }
}
#[inline(never)]
fn split_scaled_i8(a: &[i8], z: &mut [i16], v: &mut [i16]) {
    for i in 0usize..z.len() {
        let z_lane: i16 = ((a[2 * i]) as i16);
        z[i] = z_lane * 256;
        let v_lane: i16 = ((a[2 * i + 1]) as i16);
        v[i] = v_lane * 256;
    }
}
#[inline(never)]
fn split_normalize_i8(a: &[i8], z: &mut [f32], v: &mut [f32]) {
    for i in 0usize..z.len() {
        let z_lane: f32 = ((a[2 * i]) as f32);
        z[i] = z_lane * 0.0078125;
        let v_lane: f32 = ((a[2 * i + 1]) as f32);
        v[i] = v_lane * 0.0078125;
    }
}
#[inline(never)]
fn split_normalize_i16(a: &[i16], z: &mut [f32], v: &mut [f32]) {
    for i in 0usize..z.len() {
        let z_lane: f32 = ((a[2 * i]) as f32);
        z[i] = z_lane / 32000.0;
        let v_lane: f32 = ((a[2 * i + 1]) as f32);
        v[i] = v_lane / 32000.0;
    }
}
#[inline(never)]
fn real_i16(a: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[i] = a[j];
    }
}
#[inline(never)]
fn real_high_i16(a: &[i16], z: &mut [i8]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[i] = ((a[j] >> 8) as i8);
    }
}
#[inline(never)]
fn real_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[i] = a[j];
    }
}
#[inline(never)]
fn imag_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[i] = a[j + 1];
    }
}
#[inline(never)]
fn real_f64(a: &[f32], z: &mut [f64]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[i] = ((a[j]) as f64);
    }
}
#[inline(never)]
fn real_scaled_i8(a: &[i8], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i16 = ((a[j]) as i16);
        z[i] = x * 128;
    }
}
#[inline(never)]
fn real_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        z[i] = a[j];
    }
}
#[inline(never)]
fn real_normalize_i8(a: &[i8], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: f32 = ((a[j]) as f32);
        z[i] = x * 0.0078125;
    }
}
#[inline(never)]
fn real_normalize_i16(a: &[i16], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: f32 = ((a[j]) as f32);
        z[i] = x * 0.00003125;
    }
}
#[inline(never)]
fn interleave_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() {
        z[2 * i] = a[i];
        z[2 * i + 1] = b[i];
    }
}
#[inline(never)]
fn complex_cast_i16(a: &[i16], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i]) as f32);
    }
}
#[inline(never)]
fn normalize_i8(a: &[i8], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[i]) as f32);
        z[i] = x * 0.0078125;
    }
}
#[inline(never)]
fn round_sat_i8(a: &[f32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x = (a[i] * 256.0).round_ties_even();
        let v: i32 = ((x) as i32);
        z[i] = sat8(v);
    }
}
#[inline(never)]
fn normalize_i16(a: &[i16], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[i]) as f32);
        z[i] = x / 32000.0;
    }
}
#[inline(never)]
fn round_sat_i16(a: &[f32], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x = (a[i] * 65536.0).round_ties_even();
        let v: i32 = ((x) as i32);
        z[i] = sat16(v);
    }
}
#[inline(never)]
fn normalize_i32(a: &[i32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[i]) as f32);
        z[i] = x * 0.0000000004656612873077392578125;
    }
}
#[inline(never)]
fn round_sat_i32(a: &[f32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x = (a[i] * 4294967296.0).round_ties_even();
        let v: i64 = ((x) as i64);
        z[i] = sat32(v);
    }
}
#[inline(never)]
fn mixed_add(a: &[f32], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i]) as f64) + b[i];
    }
}
#[inline(never)]
fn mixed_mult(a: &[f32], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        z[i] = ((a[i]) as f64) * b[i];
    }
}
#[inline(never)]
fn sat_add_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: u32 = ((a[i]) as u32);
        let y: u32 = ((b[i]) as u32);
        let sum = x + y;
        z[i] = if sum > 255 { 255 } else { ((sum) as u8) };
    }
}
#[inline(never)]
fn sat_add_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for i in 0usize..z.len() {
        let x: u32 = ((a[i]) as u32);
        let y: u32 = ((b[i]) as u32);
        let sum = x + y;
        z[i] = if sum > 65535 { 65535 } else { ((sum) as u16) };
    }
}
#[inline(never)]
fn sgn_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x > 0.0 {
            1.0
        } else if x < 0.0 {
            -1.0
        } else {
            0.0
        };
    }
}
#[inline(never)]
fn relu_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x > 0.0 { x } else { 0.0 };
    }
}
#[inline(never)]
fn step_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x > 0.0 { 1.0 } else { 0.0 };
    }
}
#[inline(never)]
fn sqr_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = x * x;
    }
}
#[inline(never)]
fn sqrt_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = (x).sqrt();
    }
}
#[inline(never)]
fn div_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = x / b[i];
    }
}
#[inline(never)]
fn mad1_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = x * 0.75 + 0.125;
    }
}
#[inline(never)]
fn hardsigmoid_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = (a[i] + 3.0) / 6.0;
        let gate = if x < 0.0 {
            0.0
        } else if x > 1.0 {
            1.0
        } else {
            x
        };
        z[i] = gate;
    }
}
#[inline(never)]
fn hardswish_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = (a[i] + 3.0) / 6.0;
        let gate = if x < 0.0 {
            0.0
        } else if x > 1.0 {
            1.0
        } else {
            x
        };
        z[i] = a[i] * gate;
    }
}
#[inline(never)]
fn leaky_relu(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let above = if x > 0.0 { x } else { 0.0 };
        let below = if x < 0.0 { x } else { 0.0 };
        z[i] = above + 0.125 * below;
    }
}
#[inline(never)]
fn relu_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] < 0 { 0 } else { a[i] };
    }
}
#[inline(never)]
fn relu_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] < 0 { 0 } else { a[i] };
    }
}
#[inline(never)]
fn relu6_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x < 0 {
            0
        } else if x > 6 {
            6
        } else {
            x
        };
    }
}
#[inline(never)]
fn pair_max_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let y = b[i];
        z[i] = if x > y { x } else { y };
    }
}
#[inline(never)]
fn pair_max_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let y = b[i];
        z[i] = if x > y { x } else { y };
    }
}
#[inline(never)]
fn pair_max_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] > b[i] { a[i] } else { b[i] };
    }
}
#[inline(never)]
fn pair_min_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { x } else { y };
    }
}
#[inline(never)]
fn pair_min_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let y = b[i];
        z[i] = if x < y { x } else { y };
    }
}
#[inline(never)]
fn pair_min_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] < b[i] { a[i] } else { b[i] };
    }
}
#[inline(never)]
fn subc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = x - 0.25;
    }
}
#[inline(never)]
fn rsubc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = 0.25 - x;
    }
}
#[inline(never)]
fn divc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = x / 0.75;
    }
}
#[inline(never)]
fn rdivc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = 0.75 / x;
    }
}
#[inline(never)]
fn sqrdiff_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let d = a[i] - b[i];
        z[i] = d * d;
    }
}
#[inline(never)]
fn sqrdiffc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let d = a[i] - 0.25;
        z[i] = d * d;
    }
}
#[inline(never)]
fn maxc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x > 0.25 { x } else { 0.25 };
    }
}
#[inline(never)]
fn minc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x < 0.25 { x } else { 0.25 };
    }
}
#[inline(never)]
fn rndne_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = (x).round_ties_even();
    }
}
#[inline(never)]
fn rndd_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = (x).floor();
    }
}
#[inline(never)]
fn rndu_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = (x).ceil();
    }
}
#[inline(never)]
fn rndz_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = (x).trunc();
    }
}
#[inline(never)]
fn mat_trans_q7(a: &[i8], z: &mut [i8]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            z[x * 128 + y] = a[y * 128 + x];
        }
    }
}
#[inline(never)]
fn mat_mult_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0i32;
            for j in 0usize..32 {
                let x: i32 = ((a[row * 32 + j]) as i32);
                let y: i32 = ((b[j * 32 + col]) as i32);
                sum += x * y;
            }
            z[row * 32 + col] = sat8(sum >> 7);
        }
    }
}
#[inline(never)]
fn mat_vec_mult_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for row in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..64 {
            let x: i32 = ((a[row * 64 + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum += x * y;
        }
        z[row] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn mat_trans_q15(a: &[i16], z: &mut [i16]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            z[x * 128 + y] = a[y * 128 + x];
        }
    }
}
#[inline(never)]
fn mat_cmplx_trans_q15(a: &[i16], z: &mut [i16]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            let src = (y * 128 + x) * 2;
            let dst = (x * 128 + y) * 2;
            z[dst] = a[src];
            z[dst + 1] = a[src + 1];
        }
    }
}
#[inline(never)]
fn mat_mult_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0i64;
            for j in 0usize..32 {
                let x: i64 = ((a[row * 32 + j]) as i64);
                let y: i64 = ((b[j * 32 + col]) as i64);
                sum += x * y;
            }
            z[row * 32 + col] = sat16(((sum >> 15) as i32));
        }
    }
}
#[inline(never)]
fn mat_vec_mult_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for row in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..64 {
            let x: i64 = ((a[row * 64 + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum += x * y;
        }
        z[row] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn mat_mult_fast_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0i32;
            for j in 0usize..32 {
                let x: i32 = ((a[row * 32 + j]) as i32);
                let y: i32 = ((b[j * 32 + col]) as i32);
                sum = sum.wrapping_add(x * y);
            }
            z[row * 32 + col] = ((sum >> 15) as i16);
        }
    }
}
#[inline(never)]
fn complex_matrix_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut real = 0i64;
            let mut imag = 0i64;
            for j in 0usize..32 {
                let l = 2 * (32 * row + j);
                let r = 2 * (32 * j + col);
                let x: i64 = ((a[l]) as i64);
                let y: i64 = ((a[l + 1]) as i64);
                let u: i64 = ((b[r]) as i64);
                let v: i64 = ((b[r + 1]) as i64);
                real += x * u;
                real -= y * v;
                imag += y * u;
                imag += x * v;
            }
            let dst = 2 * (32 * row + col);
            z[dst] = sat16(((real >> 15) as i32));
            z[dst + 1] = sat16(((imag >> 15) as i32));
        }
    }
}
#[inline(never)]
fn mat_trans_q31(a: &[i32], z: &mut [i32]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            z[x * 128 + y] = a[y * 128 + x];
        }
    }
}
#[inline(never)]
fn mat_cmplx_trans_q31(a: &[i32], z: &mut [i32]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            let src = (y * 128 + x) * 2;
            let dst = (x * 128 + y) * 2;
            z[dst] = a[src];
            z[dst + 1] = a[src + 1];
        }
    }
}
#[inline(never)]
fn mat_mult_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0i64;
            for j in 0usize..32 {
                let x: i64 = ((a[row * 32 + j]) as i64);
                let y: i64 = ((b[j * 32 + col]) as i64);
                sum = sum.wrapping_add(x * y);
            }
            z[row * 32 + col] = ((sum >> 31) as i32);
        }
    }
}
#[inline(never)]
fn mat_vec_mult_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for row in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..64 {
            let x: i64 = ((a[row * 64 + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[row] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn mat_mult_fast_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0i32;
            for j in 0usize..32 {
                let x: i64 = ((a[row * 32 + j]) as i64);
                let y: i64 = ((b[j * 32 + col]) as i64);
                let product = x * y;
                let high: i32 = ((product >> 32) as i32);
                sum = sum.wrapping_add(high);
            }
            z[row * 32 + col] = sum.wrapping_shl(1);
        }
    }
}
#[inline(never)]
fn complex_matrix_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut real = 0i64;
            let mut imag = 0i64;
            for j in 0usize..32 {
                let l = 2 * (32 * row + j);
                let r = 2 * (32 * j + col);
                let x: i64 = ((a[l]) as i64);
                let y: i64 = ((a[l + 1]) as i64);
                let u: i64 = ((b[r]) as i64);
                let v: i64 = ((b[r + 1]) as i64);
                real = real.wrapping_add(x * u);
                real = real.wrapping_sub(y * v);
                imag = imag.wrapping_add(y * u);
                imag = imag.wrapping_add(x * v);
            }
            let dst = 2 * (32 * row + col);
            z[dst] = sat32(real >> 31);
            z[dst + 1] = sat32(imag >> 31);
        }
    }
}
#[inline(never)]
fn mat_trans_f32(a: &[f32], z: &mut [f32]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            z[x * 128 + y] = a[y * 128 + x];
        }
    }
}
#[inline(never)]
fn mat_cmplx_trans_f32(a: &[f32], z: &mut [f32]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            let src = (y * 128 + x) * 2;
            let dst = (x * 128 + y) * 2;
            z[dst] = a[src];
            z[dst + 1] = a[src + 1];
        }
    }
}
#[inline(never)]
fn mat_mult_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0.0f32;
            for j in 0usize..32 {
                sum += a[row * 32 + j] * b[j * 32 + col];
            }
            z[row * 32 + col] = sum;
        }
    }
}
#[inline(never)]
fn mat_vec_mult_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..z.len() {
        let mut sum = 0.0f32;
        for j in 0usize..64 {
            sum += a[row * 64 + j] * b[j];
        }
        z[row] = sum;
    }
}
#[inline(never)]
fn complex_matrix_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut real = 0.0f32;
            let mut imag = 0.0f32;
            for j in 0usize..32 {
                let l = 2 * (32 * row + j);
                let r = 2 * (32 * j + col);
                let x = a[l];
                let y = a[l + 1];
                let u = b[r];
                let v = b[r + 1];
                real += x * u;
                real -= y * v;
                imag += y * u;
                imag += x * v;
            }
            let dst = 2 * (32 * row + col);
            z[dst] = real;
            z[dst + 1] = imag;
        }
    }
}
#[inline(never)]
fn mat_trans_f64(a: &[f64], z: &mut [f64]) {
    for y in 0usize..128 {
        for x in 0usize..128 {
            z[x * 128 + y] = a[y * 128 + x];
        }
    }
}
#[inline(never)]
fn mat_mult_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for row in 0usize..32 {
        for col in 0usize..32 {
            let mut sum = 0.0f64;
            for j in 0usize..32 {
                sum += a[row * 32 + j] * b[j * 32 + col];
            }
            z[row * 32 + col] = sum;
        }
    }
}
#[inline(never)]
fn conv_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[i - j]) as i32);
            sum += x * y;
        }
        z[dst] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn conv_partial_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[i - j]) as i32);
            sum += x * y;
        }
        z[dst] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn correlate_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[j + 255 - i]) as i32);
            sum += x * y;
        }
        z[dst] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn conv_opt_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let mut sum = 0i32;
        for j in 0usize..256 {
            let x: i32 = ((a[i + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum += x * y;
        }
        z[dst] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn conv_partial_opt_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let mut sum = 0i32;
        for j in 0usize..256 {
            let x: i32 = ((a[i + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum += x * y;
        }
        z[dst] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn correlate_opt_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let mut sum = 0i32;
        for j in 0usize..256 {
            let x: i32 = ((a[i + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum += x * y;
        }
        z[dst] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn fir_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i32 = ((a[i + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum += x * y;
        }
        z[i] = sat8(sum >> 7);
    }
}
#[inline(never)]
fn conv_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i64;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[i - j]) as i64);
            sum += x * y;
        }
        z[dst] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn conv_fast_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[i - j]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = ((sum >> 15) as i16);
    }
}
#[inline(never)]
fn conv_fast_opt_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[i - j]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = sat16(sum >> 15);
    }
}
#[inline(never)]
fn conv_partial_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i64;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[i - j]) as i64);
            sum += x * y;
        }
        z[dst] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn conv_partial_fast_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[i - j]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = ((sum >> 15) as i16);
    }
}
#[inline(never)]
fn conv_partial_fast_opt_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[i - j]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = sat16(sum >> 15);
    }
}
#[inline(never)]
fn correlate_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i64;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[j + 255 - i]) as i64);
            sum += x * y;
        }
        z[dst] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn correlate_fast_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[j + 255 - i]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = ((sum >> 15) as i16);
    }
}
#[inline(never)]
fn correlate_fast_opt_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i32 = ((a[j]) as i32);
            let y: i32 = ((b[j + 255 - i]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = sat16(sum >> 15);
    }
}
#[inline(never)]
fn conv_opt_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let mut sum = 0i64;
        for j in 0usize..256 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum += x * y;
        }
        z[dst] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn conv_partial_opt_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let mut sum = 0i64;
        for j in 0usize..256 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum += x * y;
        }
        z[dst] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn correlate_opt_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let mut sum = 0i64;
        for j in 0usize..256 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum += x * y;
        }
        z[dst] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn fir_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..16 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum += x * y;
        }
        z[i] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn fir_fast_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i32 = ((a[i + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[i] = sat16(sum >> 15);
    }
}
#[inline(never)]
fn fir_decimate_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..16 {
            let x: i64 = ((a[2 * i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum += x * y;
        }
        z[i] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn fir_decimate_fast_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i32 = ((a[2 * i + j]) as i32);
            let y: i32 = ((b[j]) as i32);
            sum = sum.wrapping_add(x * y);
        }
        z[i] = sat16(sum >> 15);
    }
}
#[inline(never)]
fn fir_interpolate_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..16 {
            let x: i64 = ((a[i / 2 + j]) as i64);
            let y: i64 = ((b[2 * j + 1 - i % 2]) as i64);
            sum += x * y;
        }
        z[i] = sat16(((sum >> 15) as i32));
    }
}
#[inline(never)]
fn conv_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i64;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[i - j]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn conv_fast_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[i - j]) as i64);
            let product = x * y;
            let high: i32 = ((product >> 32) as i32);
            sum = sum.wrapping_add(high);
        }
        z[dst] = sum.wrapping_shl(1);
    }
}
#[inline(never)]
fn conv_partial_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i64;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[i - j]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn conv_partial_fast_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[i - j]) as i64);
            let product = x * y;
            let high: i32 = ((product >> 32) as i32);
            sum = sum.wrapping_add(high);
        }
        z[dst] = sum.wrapping_shl(1);
    }
}
#[inline(never)]
fn correlate_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i64;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[j + 255 - i]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[dst] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn correlate_fast_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0i32;
        for j in begin..end {
            let x: i64 = ((a[j]) as i64);
            let y: i64 = ((b[j + 255 - i]) as i64);
            let product = x * y;
            let high: i32 = ((product >> 32) as i32);
            sum = sum.wrapping_add(high);
        }
        z[dst] = sum.wrapping_shl(1);
    }
}
#[inline(never)]
fn fir_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..16 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[i] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn fir_fast_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            let product = x * y + 2147483648;
            let high: i32 = ((product >> 32) as i32);
            sum = sum.wrapping_add(high);
        }
        z[i] = sum.wrapping_shl(1);
    }
}
#[inline(never)]
fn fir_decimate_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..16 {
            let x: i64 = ((a[2 * i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[i] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn fir_decimate_fast_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i64 = ((a[2 * i + j]) as i64);
            let y: i64 = ((b[j]) as i64);
            let product = x * y;
            let high: i32 = ((product >> 32) as i32);
            sum = sum.wrapping_add(high);
        }
        z[i] = sum.wrapping_shl(1);
    }
}
#[inline(never)]
fn fir_interpolate_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..16 {
            let x: i64 = ((a[i / 2 + j]) as i64);
            let y: i64 = ((b[2 * j + 1 - i % 2]) as i64);
            sum = sum.wrapping_add(x * y);
        }
        z[i] = ((sum >> 31) as i32);
    }
}
#[inline(never)]
fn conv_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0.0f32;
        for j in begin..end {
            sum += a[j] * b[i - j];
        }
        z[dst] = sum;
    }
}
#[inline(never)]
fn conv_partial_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for dst in 0usize..z.len() {
        let i = dst + 128;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0.0f32;
        for j in begin..end {
            sum += a[j] * b[i - j];
        }
        z[dst] = sum;
    }
}
#[inline(never)]
fn correlate_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0.0f32;
        for j in begin..end {
            sum += a[j] * b[j + 255 - i];
        }
        z[dst] = sum;
    }
}
#[inline(never)]
fn fir_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let mut sum = 0.0f32;
        for j in 0usize..16 {
            sum += a[i + j] * b[j];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn fir_decimate_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let mut sum = 0.0f32;
        for j in 0usize..16 {
            sum += a[2 * i + j] * b[j];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn fir_interpolate_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let mut sum = 0.0f32;
        for j in 0usize..16 {
            sum += a[i / 2 + j] * b[2 * j + 1 - i % 2];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn correlate_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for dst in 0usize..z.len() {
        let i = dst;
        let begin = if i > 255 { i - 255 } else { 0usize };
        let end = if i < 256 { i + 1 } else { 256usize };
        let mut sum = 0.0f64;
        for j in begin..end {
            sum += a[j] * b[j + 255 - i];
        }
        z[dst] = sum;
    }
}
#[inline(never)]
fn fir_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let mut sum = 0.0f64;
        for j in 0usize..16 {
            sum += a[i + j] * b[j];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn fir_decimate_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..z.len() {
        let mut sum = 0.0f64;
        for j in 0usize..16 {
            sum += a[2 * i + j] * b[j];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn biquad_cascade_df2t_f32(a: &[f32], z: &mut [f32]) {
    let mut d0_1 = 0.0f32;
    let mut d0_2 = 0.0f32;
    for i in 0usize..a.len() {
        let x0 = a[i];
        let y0 = 0.25 * x0 + d0_1;
        d0_1 = (0.5 * x0 + d0_2) + 0.125 * y0;
        d0_2 = 0.25 * x0 + -0.0625 * y0;
        z[i] = y0;
    }
}
#[inline(never)]
fn biquad_cascade_stereo_df2t_f32(a: &[f32], z: &mut [f32]) {
    let mut d0_1 = 0.0f32;
    let mut d0_2 = 0.0f32;
    let mut d1_1 = 0.0f32;
    let mut d1_2 = 0.0f32;
    for i in 0usize..a.len() / 2 {
        let x0 = a[2 * i + 0];
        let y0 = 0.25 * x0 + d0_1;
        d0_1 = (0.5 * x0 + 0.125 * y0) + d0_2;
        d0_2 = 0.25 * x0 + -0.0625 * y0;
        z[2 * i + 0] = y0;
        let x1 = a[2 * i + 1];
        let y1 = 0.25 * x1 + d1_1;
        d1_1 = (0.5 * x1 + 0.125 * y1) + d1_2;
        d1_2 = 0.25 * x1 + -0.0625 * y1;
        z[2 * i + 1] = y1;
    }
}
#[inline(never)]
fn biquad_cascade_df2t_f64(a: &[f64], z: &mut [f64]) {
    let mut d0_1 = 0.0f64;
    let mut d0_2 = 0.0f64;
    for i in 0usize..a.len() {
        let x0 = a[i];
        let y0 = 0.25 * x0 + d0_1;
        d0_1 = (0.5 * x0 + d0_2) + 0.125 * y0;
        d0_2 = 0.25 * x0 + -0.0625 * y0;
        z[i] = y0;
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("abs_f32\t203\nabs_f64\t210\nabs_q15\t131\nabs_q31\t149\nabs_q7\t132\nabsmax_f32\t173\nabsmax_f64\t169\nabsmax_no_idx_f32\t223\nabsmax_no_idx_f64\t318\nabsmax_no_idx_q15\t104\nabsmax_no_idx_q31\t90\nabsmax_no_idx_q7\t94\nabsmax_q15\t103\nabsmax_q31\t83\nabsmax_q7\t95\nabsmin_f32\t169\nabsmin_f64\t179\nabsmin_no_idx_f32\t269\nabsmin_no_idx_f64\t283\nabsmin_no_idx_q15\t88\nabsmin_no_idx_q31\t96\nabsmin_no_idx_q7\t94\nabsmin_q15\t96\nabsmin_q31\t93\nabsmin_q7\t91\naccumulate_f32\t241\naccumulate_f64\t235\nadd_f32\t463\nadd_f64\t204\nadd_q15\t82\nadd_q31\t77\nadd_q7\t87\nadd_scaled_conjugate\t133\nand_u16\t2219\nand_u32\t411\nand_u8\t3299\nbiquad_cascade_df2t_f32\t72\nbiquad_cascade_df2t_f64\t55\nbiquad_cascade_stereo_df2t_f32\t92\nclip_f32\t67\nclip_q15\t66\nclip_q31\t61\nclip_q7\t69\ncomplex_cast_i16\t233\ncomplex_dot_f32\t219\ncomplex_dot_q15\t6189\ncomplex_dot_q31\t115\ncomplex_gain_f32\t176\ncomplex_gain_q15\t134\ncomplex_gain_q31\t128\ncomplex_matrix_f32\t35\ncomplex_matrix_q15\t24\ncomplex_matrix_q31\t27\ncomplex_power_f32\t273\ncomplex_power_f64\t273\ncomplex_power_q15\t270\ncomplex_power_q31\t280\ncomplex_product_f32\t123\ncomplex_product_f64\t113\ncomplex_product_q15\t116\ncomplex_product_q31\t122\ncomplex_real_dot\t383\ncomplex_scale\t151\ncomplex_sum\t466\nconjugate_dot\t185\nconjugate_f32\t298\nconjugate_q15\t237\nconjugate_q31\t212\nconv_f32\t40\nconv_fast_opt_q15\t40\nconv_fast_q15\t40\nconv_fast_q31\t40\nconv_opt_q15\t23\nconv_opt_q7\t21\nconv_partial_f32\t110\nconv_partial_fast_opt_q15\t110\nconv_partial_fast_q15\t107\nconv_partial_fast_q31\t110\nconv_partial_opt_q15\t95\nconv_partial_opt_q7\t82\nconv_partial_q15\t103\nconv_partial_q31\t116\nconv_partial_q7\t88\nconv_q15\t39\nconv_q31\t44\nconv_q7\t34\ncopy_f32\t1419\ncopy_f64\t203\ncopy_half_bits\t1443\ncopy_q15\t1995\ncopy_q31\t534\ncopy_q7\t4624\ncorrelate_f32\t35\ncorrelate_f64\t40\ncorrelate_fast_opt_q15\t32\ncorrelate_fast_q15\t38\ncorrelate_fast_q31\t30\ncorrelate_opt_q15\t21\ncorrelate_opt_q7\t19\ncorrelate_q15\t31\ncorrelate_q31\t34\ncorrelate_q7\t31\ndistance_squared\t256\ndiv_f32\t304\ndivc_f32\t506\ndot_prod_f32\t236\ndot_prod_f64\t228\ndot_prod_q31\t185\nf32_to_f64\t189\nf32_to_q15\t98\nf32_to_q31\t81\nf32_to_q7\t103\nf64_to_f32\t180\nf64_to_q15\t106\nf64_to_q31\t93\nf64_to_q7\t105\nfill_f32\t1754\nfill_f64\t879\nfill_half_bits\t3335\nfill_q15\t3372\nfill_q31\t1681\nfill_q7\t356\nfir_decimate_f32\t40\nfir_decimate_f64\t41\nfir_decimate_fast_q15\t29\nfir_decimate_fast_q31\t35\nfir_decimate_q15\t26\nfir_decimate_q31\t36\nfir_f32\t52\nfir_f64\t52\nfir_fast_q15\t37\nfir_fast_q31\t40\nfir_interpolate_f32\t29\nfir_interpolate_q15\t31\nfir_interpolate_q31\t38\nfir_q15\t37\nfir_q31\t50\nfir_q7\t34\nhardsigmoid_f32\t144\nhardswish_f32\t105\nimag_f32\t688\ninterleave_f32\t382\nleaky_relu\t155\nmad1_f32\t1223\nmagnitude_f32\t198\nmagnitude_f64\t171\nmat_cmplx_trans_f32\t76\nmat_cmplx_trans_q15\t88\nmat_cmplx_trans_q31\t75\nmat_mult_f32\t68\nmat_mult_f64\t70\nmat_mult_fast_q15\t80\nmat_mult_fast_q31\t74\nmat_mult_q15\t65\nmat_mult_q31\t84\nmat_mult_q7\t60\nmat_trans_f32\t167\nmat_trans_f64\t90\nmat_trans_q15\t102\nmat_trans_q31\t153\nmat_trans_q7\t175\nmat_vec_mult_f32\t145\nmat_vec_mult_q15\t114\nmat_vec_mult_q31\t182\nmat_vec_mult_q7\t162\nmax_f32\t260\nmax_f64\t259\nmax_no_idx_f32\t686\nmax_no_idx_f64\t720\nmax_no_idx_q15\t239\nmax_no_idx_q31\t239\nmax_no_idx_q7\t225\nmax_q15\t223\nmax_q31\t223\nmax_q7\t212\nmaxc_f32\t358\nmean_f32\t239\nmean_f64\t230\nmean_q15\t313\nmean_q31\t370\nmean_q7\t327\nmin_f32\t260\nmin_f64\t260\nmin_no_idx_f32\t620\nmin_no_idx_f64\t685\nmin_no_idx_q15\t243\nmin_no_idx_q31\t243\nmin_no_idx_q7\t239\nmin_q15\t223\nmin_q31\t160\nmin_q7\t202\nminc_f32\t411\nmixed_add\t277\nmixed_mult\t281\nmse_f32\t240\nmse_f64\t225\nmse_q15\t200\nmse_q31\t167\nmse_q7\t177\nmult_f32\t358\nmult_f64\t279\nmult_q31\t151\nmult_q7\t197\nmultiply_conjugate\t202\nnegate_f32\t1677\nnegate_f64\t233\nnegate_q15\t235\nnegate_q31\t206\nnegate_q7\t259\nnormalize_i16\t163\nnormalize_i32\t271\nnormalize_i8\t273\nnot_u16\t4015\nnot_u32\t1988\nnot_u8\t7629\noffset_f32\t1668\noffset_f64\t228\noffset_q15\t252\noffset_q31\t230\noffset_q7\t240\nor_u16\t2522\nor_u32\t523\nor_u8\t3989\npair_max_f32\t471\npair_max_f64\t234\npair_max_i8\t256\npair_min_f32\t495\npair_min_f64\t233\npair_min_i8\t204\npaired_complex_dot\t277\npower_f32\t233\npower_f64\t226\npower_q15\t309\npower_q31\t272\npower_q7\t266\nprefix_f32\t48\nq15_to_f32\t223\nq15_to_f64\t245\nq15_to_q31\t372\nq15_to_q7\t371\nq31_to_f32\t232\nq31_to_f64\t250\nq31_to_q15\t372\nq31_to_q7\t370\nq7_to_f32\t222\nq7_to_f64\t229\nq7_to_q15\t373\nq7_to_q31\t372\nrdivc_f32\t580\nreal_bias\t292\nreal_f32\t856\nreal_f64\t349\nreal_high_i16\t589\nreal_i16\t645\nreal_i8\t658\nreal_normalize_i16\t386\nreal_normalize_i8\t405\nreal_scaled_i8\t573\nrelu6_i8\t51\nrelu_f32\t383\nrelu_q15\t246\nrelu_q7\t275\nrms_f32\t243\nrndd_f32\t334\nrndne_f32\t286\nrndu_f32\t350\nrndz_f32\t331\nround_sat_i16\t37\nround_sat_i32\t36\nround_sat_i8\t36\nrsubc_f32\t1460\nsat_add_u16\t283\nsat_add_u8\t275\nscale_f32\t1457\nscale_f64\t265\nscale_q15\t84\nscale_q31\t78\nscale_q7\t90\nscaled_distance_squared\t408\nsgn_f32\t47\nshift_q15\t52\nshift_q31\t50\nshift_q7\t53\nsplit_f32\t574\nsplit_f64\t237\nsplit_i16\t196\nsplit_normalize_i16\t157\nsplit_normalize_i8\t266\nsplit_scaled_i8\t304\nsqr_f32\t919\nsqrdiff_f32\t638\nsqrdiffc_f32\t1362\nsqrt_f32\t136\nstd_f32\t117\nstd_f64\t116\nstep_f32\t293\nsub_f32\t651\nsub_f64\t278\nsub_q15\t108\nsub_q31\t101\nsub_q7\t111\nsubc_f32\t1913\nvar_f32\t119\nvar_f64\t118\nvar_q15\t234\nvar_q31\t4172\nwide_dot_f32\t209\nwide_norm_f32\t219\nwide_norm_inv_f32\t223\nwide_sum_f32\t231\nwide_sum_f32_ggf\t243\nxor_u16\t3052\nxor_u32\t651\nxor_u8\t5172\n");
        return;
    }
    let rounds: u64 = args[1].parse().unwrap();
    assert!(rounds > 0);
    let name = args[2].as_str();
    match name {
        "abs_f32" => run_f32_to_f32(name, rounds, abs_f32),
        "abs_f64" => run_f64_to_f64(name, rounds, abs_f64),
        "abs_q15" => run_i16_to_i16(name, rounds, abs_q15),
        "abs_q31" => run_i32_to_i32(name, rounds, abs_q31),
        "abs_q7" => run_i8_to_i8(name, rounds, abs_q7),
        "absmax_f32" => run_f32_to_f32_u32_16384_1_1_16384(name, rounds, absmax_f32),
        "absmax_f64" => run_f64_to_f64_u32_16384_1_1_16384(name, rounds, absmax_f64),
        "absmax_no_idx_f32" => run_f32_to_f32_16384_1_16384(name, rounds, absmax_no_idx_f32),
        "absmax_no_idx_f64" => run_f64_to_f64_16384_1_16384(name, rounds, absmax_no_idx_f64),
        "absmax_no_idx_q15" => run_i16_to_i16_16384_1_16384(name, rounds, absmax_no_idx_q15),
        "absmax_no_idx_q31" => run_i32_to_i32_16384_1_16384(name, rounds, absmax_no_idx_q31),
        "absmax_no_idx_q7" => run_i8_to_i8_16384_1_16384(name, rounds, absmax_no_idx_q7),
        "absmax_q15" => run_i16_to_i16_u32_16384_1_1_16384(name, rounds, absmax_q15),
        "absmax_q31" => run_i32_to_i32_u32_16384_1_1_16384(name, rounds, absmax_q31),
        "absmax_q7" => run_i8_to_i8_u32_16384_1_1_16384(name, rounds, absmax_q7),
        "absmin_f32" => run_f32_to_f32_u32_16384_1_1_16384(name, rounds, absmin_f32),
        "absmin_f64" => run_f64_to_f64_u32_16384_1_1_16384(name, rounds, absmin_f64),
        "absmin_no_idx_f32" => run_f32_to_f32_16384_1_16384(name, rounds, absmin_no_idx_f32),
        "absmin_no_idx_f64" => run_f64_to_f64_16384_1_16384(name, rounds, absmin_no_idx_f64),
        "absmin_no_idx_q15" => run_i16_to_i16_16384_1_16384(name, rounds, absmin_no_idx_q15),
        "absmin_no_idx_q31" => run_i32_to_i32_16384_1_16384(name, rounds, absmin_no_idx_q31),
        "absmin_no_idx_q7" => run_i8_to_i8_16384_1_16384(name, rounds, absmin_no_idx_q7),
        "absmin_q15" => run_i16_to_i16_u32_16384_1_1_16384(name, rounds, absmin_q15),
        "absmin_q31" => run_i32_to_i32_u32_16384_1_1_16384(name, rounds, absmin_q31),
        "absmin_q7" => run_i8_to_i8_u32_16384_1_1_16384(name, rounds, absmin_q7),
        "accumulate_f32" => run_f32_to_f32_16384_1_16384(name, rounds, accumulate_f32),
        "accumulate_f64" => run_f64_to_f64_16384_1_16384(name, rounds, accumulate_f64),
        "add_f32" => run_f32_f32_to_f32(name, rounds, add_f32),
        "add_f64" => run_f64_f64_to_f64(name, rounds, add_f64),
        "add_q15" => run_i16_i16_to_i16(name, rounds, add_q15),
        "add_q31" => run_i32_i32_to_i32(name, rounds, add_q31),
        "add_q7" => run_i8_i8_to_i8(name, rounds, add_q7),
        "add_scaled_conjugate" => {
            run_f32_f32_to_f32_16384_16384_16384_8192(name, rounds, add_scaled_conjugate)
        }
        "and_u16" => run_u16_u16_to_u16(name, rounds, and_u16),
        "and_u32" => run_u32_u32_to_u32(name, rounds, and_u32),
        "and_u8" => run_u8_u8_to_u8(name, rounds, and_u8),
        "biquad_cascade_df2t_f32" => run_f32_to_f32(name, rounds, biquad_cascade_df2t_f32),
        "biquad_cascade_df2t_f64" => run_f64_to_f64(name, rounds, biquad_cascade_df2t_f64),
        "biquad_cascade_stereo_df2t_f32" => {
            run_f32_to_f32(name, rounds, biquad_cascade_stereo_df2t_f32)
        }
        "clip_f32" => run_f32_to_f32(name, rounds, clip_f32),
        "clip_q15" => run_i16_to_i16(name, rounds, clip_q15),
        "clip_q31" => run_i32_to_i32(name, rounds, clip_q31),
        "clip_q7" => run_i8_to_i8(name, rounds, clip_q7),
        "complex_cast_i16" => run_i16_to_f32(name, rounds, complex_cast_i16),
        "complex_dot_f32" => run_f32_f32_to_f32_16384_16384_2_8192(name, rounds, complex_dot_f32),
        "complex_dot_q15" => run_i16_i16_to_i32_128_128_2_64(name, rounds, complex_dot_q15),
        "complex_dot_q31" => run_i32_i32_to_i64_16384_16384_2_8192(name, rounds, complex_dot_q31),
        "complex_gain_f32" => {
            run_f32_f32_to_f32_16384_8192_16384_8192(name, rounds, complex_gain_f32)
        }
        "complex_gain_q15" => {
            run_i16_i16_to_i16_16384_8192_16384_8192(name, rounds, complex_gain_q15)
        }
        "complex_gain_q31" => {
            run_i32_i32_to_i32_16384_8192_16384_8192(name, rounds, complex_gain_q31)
        }
        "complex_matrix_f32" => {
            run_f32_f32_to_f32_2048_2048_2048_1024(name, rounds, complex_matrix_f32)
        }
        "complex_matrix_q15" => {
            run_i16_i16_to_i16_2048_2048_2048_1024(name, rounds, complex_matrix_q15)
        }
        "complex_matrix_q31" => {
            run_i32_i32_to_i32_2048_2048_2048_1024(name, rounds, complex_matrix_q31)
        }
        "complex_power_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, complex_power_f32),
        "complex_power_f64" => run_f64_to_f64_16384_8192_8192(name, rounds, complex_power_f64),
        "complex_power_q15" => run_i16_to_i16_16384_8192_8192(name, rounds, complex_power_q15),
        "complex_power_q31" => run_i32_to_i32_16384_8192_8192(name, rounds, complex_power_q31),
        "complex_product_f32" => {
            run_f32_f32_to_f32_16384_16384_16384_8192(name, rounds, complex_product_f32)
        }
        "complex_product_f64" => {
            run_f64_f64_to_f64_16384_16384_16384_8192(name, rounds, complex_product_f64)
        }
        "complex_product_q15" => {
            run_i16_i16_to_i16_16384_16384_16384_8192(name, rounds, complex_product_q15)
        }
        "complex_product_q31" => {
            run_i32_i32_to_i32_16384_16384_16384_8192(name, rounds, complex_product_q31)
        }
        "complex_real_dot" => run_f32_f32_to_f32_16384_8192_2_8192(name, rounds, complex_real_dot),
        "complex_scale" => run_f32_to_f32_16384_16384_8192(name, rounds, complex_scale),
        "complex_sum" => run_f32_to_f32_16384_2_8192(name, rounds, complex_sum),
        "conjugate_dot" => run_f32_f32_to_f32_16384_16384_2_8192(name, rounds, conjugate_dot),
        "conjugate_f32" => run_f32_to_f32_16384_16384_8192(name, rounds, conjugate_f32),
        "conjugate_q15" => run_i16_to_i16_16384_16384_8192(name, rounds, conjugate_q15),
        "conjugate_q31" => run_i32_to_i32_16384_16384_8192(name, rounds, conjugate_q31),
        "conv_f32" => run_f32_f32_to_f32_256_256_511_511(name, rounds, conv_f32),
        "conv_fast_opt_q15" => run_i16_i16_to_i16_256_256_511_511(name, rounds, conv_fast_opt_q15),
        "conv_fast_q15" => run_i16_i16_to_i16_256_256_511_511(name, rounds, conv_fast_q15),
        "conv_fast_q31" => run_i32_i32_to_i32_256_256_511_511(name, rounds, conv_fast_q31),
        "conv_opt_q15" => run_i16_i16_to_i16_766_256_511_511(name, rounds, conv_opt_q15),
        "conv_opt_q7" => run_i8_i8_to_i8_766_256_511_511(name, rounds, conv_opt_q7),
        "conv_partial_f32" => run_f32_f32_to_f32_256_256_128_128(name, rounds, conv_partial_f32),
        "conv_partial_fast_opt_q15" => {
            run_i16_i16_to_i16_256_256_128_128(name, rounds, conv_partial_fast_opt_q15)
        }
        "conv_partial_fast_q15" => {
            run_i16_i16_to_i16_256_256_128_128(name, rounds, conv_partial_fast_q15)
        }
        "conv_partial_fast_q31" => {
            run_i32_i32_to_i32_256_256_128_128(name, rounds, conv_partial_fast_q31)
        }
        "conv_partial_opt_q15" => {
            run_i16_i16_to_i16_766_256_128_128(name, rounds, conv_partial_opt_q15)
        }
        "conv_partial_opt_q7" => run_i8_i8_to_i8_766_256_128_128(name, rounds, conv_partial_opt_q7),
        "conv_partial_q15" => run_i16_i16_to_i16_256_256_128_128(name, rounds, conv_partial_q15),
        "conv_partial_q31" => run_i32_i32_to_i32_256_256_128_128(name, rounds, conv_partial_q31),
        "conv_partial_q7" => run_i8_i8_to_i8_256_256_128_128(name, rounds, conv_partial_q7),
        "conv_q15" => run_i16_i16_to_i16_256_256_511_511(name, rounds, conv_q15),
        "conv_q31" => run_i32_i32_to_i32_256_256_511_511(name, rounds, conv_q31),
        "conv_q7" => run_i8_i8_to_i8_256_256_511_511(name, rounds, conv_q7),
        "copy_f32" => run_f32_to_f32(name, rounds, copy_f32),
        "copy_f64" => run_f64_to_f64(name, rounds, copy_f64),
        "copy_half_bits" => run_u16_to_u16(name, rounds, copy_half_bits),
        "copy_q15" => run_i16_to_i16(name, rounds, copy_q15),
        "copy_q31" => run_i32_to_i32(name, rounds, copy_q31),
        "copy_q7" => run_i8_to_i8(name, rounds, copy_q7),
        "correlate_f32" => run_f32_f32_to_f32_256_256_511_511(name, rounds, correlate_f32),
        "correlate_f64" => run_f64_f64_to_f64_256_256_511_511(name, rounds, correlate_f64),
        "correlate_fast_opt_q15" => {
            run_i16_i16_to_i16_256_256_511_511(name, rounds, correlate_fast_opt_q15)
        }
        "correlate_fast_q15" => {
            run_i16_i16_to_i16_256_256_511_511(name, rounds, correlate_fast_q15)
        }
        "correlate_fast_q31" => {
            run_i32_i32_to_i32_256_256_511_511(name, rounds, correlate_fast_q31)
        }
        "correlate_opt_q15" => run_i16_i16_to_i16_766_256_511_511(name, rounds, correlate_opt_q15),
        "correlate_opt_q7" => run_i8_i8_to_i8_766_256_511_511(name, rounds, correlate_opt_q7),
        "correlate_q15" => run_i16_i16_to_i16_256_256_511_511(name, rounds, correlate_q15),
        "correlate_q31" => run_i32_i32_to_i32_256_256_511_511(name, rounds, correlate_q31),
        "correlate_q7" => run_i8_i8_to_i8_256_256_511_511(name, rounds, correlate_q7),
        "distance_squared" => {
            run_f32_f32_to_f32_16384_16384_8192_8192(name, rounds, distance_squared)
        }
        "div_f32" => run_f32_f32_to_f32(name, rounds, div_f32),
        "divc_f32" => run_f32_to_f32(name, rounds, divc_f32),
        "dot_prod_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, dot_prod_f32),
        "dot_prod_f64" => run_f64_f64_to_f64_16384_16384_1_16384(name, rounds, dot_prod_f64),
        "dot_prod_q31" => run_i32_i32_to_i64_16384_16384_1_16384(name, rounds, dot_prod_q31),
        "f32_to_f64" => run_f32_to_f64(name, rounds, f32_to_f64),
        "f32_to_q15" => run_f32_to_i16(name, rounds, f32_to_q15),
        "f32_to_q31" => run_f32_to_i32(name, rounds, f32_to_q31),
        "f32_to_q7" => run_f32_to_i8(name, rounds, f32_to_q7),
        "f64_to_f32" => run_f64_to_f32(name, rounds, f64_to_f32),
        "f64_to_q15" => run_f64_to_i16(name, rounds, f64_to_q15),
        "f64_to_q31" => run_f64_to_i32(name, rounds, f64_to_q31),
        "f64_to_q7" => run_f64_to_i8(name, rounds, f64_to_q7),
        "fill_f32" => run__to_f32(name, rounds, fill_f32),
        "fill_f64" => run__to_f64(name, rounds, fill_f64),
        "fill_half_bits" => run__to_u16(name, rounds, fill_half_bits),
        "fill_q15" => run__to_i16(name, rounds, fill_q15),
        "fill_q31" => run__to_i32(name, rounds, fill_q31),
        "fill_q7" => run__to_i8(name, rounds, fill_q7),
        "fir_decimate_f32" => run_f32_f32_to_f32_8207_16_4096_4096(name, rounds, fir_decimate_f32),
        "fir_decimate_f64" => run_f64_f64_to_f64_8207_16_4096_4096(name, rounds, fir_decimate_f64),
        "fir_decimate_fast_q15" => {
            run_i16_i16_to_i16_8207_16_4096_4096(name, rounds, fir_decimate_fast_q15)
        }
        "fir_decimate_fast_q31" => {
            run_i32_i32_to_i32_8207_16_4096_4096(name, rounds, fir_decimate_fast_q31)
        }
        "fir_decimate_q15" => run_i16_i16_to_i16_8207_16_4096_4096(name, rounds, fir_decimate_q15),
        "fir_decimate_q31" => run_i32_i32_to_i32_8207_16_4096_4096(name, rounds, fir_decimate_q31),
        "fir_f32" => run_f32_f32_to_f32_4111_16_4096_4096(name, rounds, fir_f32),
        "fir_f64" => run_f64_f64_to_f64_4111_16_4096_4096(name, rounds, fir_f64),
        "fir_fast_q15" => run_i16_i16_to_i16_4111_16_4096_4096(name, rounds, fir_fast_q15),
        "fir_fast_q31" => run_i32_i32_to_i32_4111_16_4096_4096(name, rounds, fir_fast_q31),
        "fir_interpolate_f32" => {
            run_f32_f32_to_f32_2063_32_4096_4096(name, rounds, fir_interpolate_f32)
        }
        "fir_interpolate_q15" => {
            run_i16_i16_to_i16_2063_32_4096_4096(name, rounds, fir_interpolate_q15)
        }
        "fir_interpolate_q31" => {
            run_i32_i32_to_i32_2063_32_4096_4096(name, rounds, fir_interpolate_q31)
        }
        "fir_q15" => run_i16_i16_to_i16_4111_16_4096_4096(name, rounds, fir_q15),
        "fir_q31" => run_i32_i32_to_i32_4111_16_4096_4096(name, rounds, fir_q31),
        "fir_q7" => run_i8_i8_to_i8_4111_16_4096_4096(name, rounds, fir_q7),
        "hardsigmoid_f32" => run_f32_to_f32(name, rounds, hardsigmoid_f32),
        "hardswish_f32" => run_f32_to_f32(name, rounds, hardswish_f32),
        "imag_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, imag_f32),
        "interleave_f32" => run_f32_f32_to_f32_8192_8192_16384_8192(name, rounds, interleave_f32),
        "leaky_relu" => run_f32_to_f32(name, rounds, leaky_relu),
        "mad1_f32" => run_f32_to_f32(name, rounds, mad1_f32),
        "magnitude_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, magnitude_f32),
        "magnitude_f64" => run_f64_to_f64_16384_8192_8192(name, rounds, magnitude_f64),
        "mat_cmplx_trans_f32" => {
            run_f32_to_f32_32768_32768_16384(name, rounds, mat_cmplx_trans_f32)
        }
        "mat_cmplx_trans_q15" => {
            run_i16_to_i16_32768_32768_16384(name, rounds, mat_cmplx_trans_q15)
        }
        "mat_cmplx_trans_q31" => {
            run_i32_to_i32_32768_32768_16384(name, rounds, mat_cmplx_trans_q31)
        }
        "mat_mult_f32" => run_f32_f32_to_f32_1024_1024_1024_1024(name, rounds, mat_mult_f32),
        "mat_mult_f64" => run_f64_f64_to_f64_1024_1024_1024_1024(name, rounds, mat_mult_f64),
        "mat_mult_fast_q15" => {
            run_i16_i16_to_i16_1024_1024_1024_1024(name, rounds, mat_mult_fast_q15)
        }
        "mat_mult_fast_q31" => {
            run_i32_i32_to_i32_1024_1024_1024_1024(name, rounds, mat_mult_fast_q31)
        }
        "mat_mult_q15" => run_i16_i16_to_i16_1024_1024_1024_1024(name, rounds, mat_mult_q15),
        "mat_mult_q31" => run_i32_i32_to_i32_1024_1024_1024_1024(name, rounds, mat_mult_q31),
        "mat_mult_q7" => run_i8_i8_to_i8_1024_1024_1024_1024(name, rounds, mat_mult_q7),
        "mat_trans_f32" => run_f32_to_f32(name, rounds, mat_trans_f32),
        "mat_trans_f64" => run_f64_to_f64(name, rounds, mat_trans_f64),
        "mat_trans_q15" => run_i16_to_i16(name, rounds, mat_trans_q15),
        "mat_trans_q31" => run_i32_to_i32(name, rounds, mat_trans_q31),
        "mat_trans_q7" => run_i8_to_i8(name, rounds, mat_trans_q7),
        "mat_vec_mult_f32" => run_f32_f32_to_f32_16384_64_256_16384(name, rounds, mat_vec_mult_f32),
        "mat_vec_mult_q15" => run_i16_i16_to_i16_16384_64_256_16384(name, rounds, mat_vec_mult_q15),
        "mat_vec_mult_q31" => run_i32_i32_to_i32_16384_64_256_16384(name, rounds, mat_vec_mult_q31),
        "mat_vec_mult_q7" => run_i8_i8_to_i8_16384_64_256_16384(name, rounds, mat_vec_mult_q7),
        "max_f32" => run_f32_to_f32_u32_16384_1_1_16384(name, rounds, max_f32),
        "max_f64" => run_f64_to_f64_u32_16384_1_1_16384(name, rounds, max_f64),
        "max_no_idx_f32" => run_f32_to_f32_16384_1_16384(name, rounds, max_no_idx_f32),
        "max_no_idx_f64" => run_f64_to_f64_16384_1_16384(name, rounds, max_no_idx_f64),
        "max_no_idx_q15" => run_i16_to_i16_16384_1_16384(name, rounds, max_no_idx_q15),
        "max_no_idx_q31" => run_i32_to_i32_16384_1_16384(name, rounds, max_no_idx_q31),
        "max_no_idx_q7" => run_i8_to_i8_16384_1_16384(name, rounds, max_no_idx_q7),
        "max_q15" => run_i16_to_i16_u32_16384_1_1_16384(name, rounds, max_q15),
        "max_q31" => run_i32_to_i32_u32_16384_1_1_16384(name, rounds, max_q31),
        "max_q7" => run_i8_to_i8_u32_16384_1_1_16384(name, rounds, max_q7),
        "maxc_f32" => run_f32_to_f32(name, rounds, maxc_f32),
        "mean_f32" => run_f32_to_f32_16384_1_16384(name, rounds, mean_f32),
        "mean_f64" => run_f64_to_f64_16384_1_16384(name, rounds, mean_f64),
        "mean_q15" => run_i16_to_i16_16384_1_16384(name, rounds, mean_q15),
        "mean_q31" => run_i32_to_i32_16384_1_16384(name, rounds, mean_q31),
        "mean_q7" => run_i8_to_i8_16384_1_16384(name, rounds, mean_q7),
        "min_f32" => run_f32_to_f32_u32_16384_1_1_16384(name, rounds, min_f32),
        "min_f64" => run_f64_to_f64_u32_16384_1_1_16384(name, rounds, min_f64),
        "min_no_idx_f32" => run_f32_to_f32_16384_1_16384(name, rounds, min_no_idx_f32),
        "min_no_idx_f64" => run_f64_to_f64_16384_1_16384(name, rounds, min_no_idx_f64),
        "min_no_idx_q15" => run_i16_to_i16_16384_1_16384(name, rounds, min_no_idx_q15),
        "min_no_idx_q31" => run_i32_to_i32_16384_1_16384(name, rounds, min_no_idx_q31),
        "min_no_idx_q7" => run_i8_to_i8_16384_1_16384(name, rounds, min_no_idx_q7),
        "min_q15" => run_i16_to_i16_u32_16384_1_1_16384(name, rounds, min_q15),
        "min_q31" => run_i32_to_i32_u32_16384_1_1_16384(name, rounds, min_q31),
        "min_q7" => run_i8_to_i8_u32_16384_1_1_16384(name, rounds, min_q7),
        "minc_f32" => run_f32_to_f32(name, rounds, minc_f32),
        "mixed_add" => run_f32_f64_to_f64(name, rounds, mixed_add),
        "mixed_mult" => run_f32_f64_to_f64(name, rounds, mixed_mult),
        "mse_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, mse_f32),
        "mse_f64" => run_f64_f64_to_f64_16384_16384_1_16384(name, rounds, mse_f64),
        "mse_q15" => run_i16_i16_to_i16_16384_16384_1_16384(name, rounds, mse_q15),
        "mse_q31" => run_i32_i32_to_i32_16384_16384_1_16384(name, rounds, mse_q31),
        "mse_q7" => run_i8_i8_to_i8_16384_16384_1_16384(name, rounds, mse_q7),
        "mult_f32" => run_f32_f32_to_f32(name, rounds, mult_f32),
        "mult_f64" => run_f64_f64_to_f64(name, rounds, mult_f64),
        "mult_q31" => run_i32_i32_to_i32(name, rounds, mult_q31),
        "mult_q7" => run_i8_i8_to_i8(name, rounds, mult_q7),
        "multiply_conjugate" => {
            run_f32_f32_to_f32_16384_16384_16384_8192(name, rounds, multiply_conjugate)
        }
        "negate_f32" => run_f32_to_f32(name, rounds, negate_f32),
        "negate_f64" => run_f64_to_f64(name, rounds, negate_f64),
        "negate_q15" => run_i16_to_i16(name, rounds, negate_q15),
        "negate_q31" => run_i32_to_i32(name, rounds, negate_q31),
        "negate_q7" => run_i8_to_i8(name, rounds, negate_q7),
        "normalize_i16" => run_i16_to_f32(name, rounds, normalize_i16),
        "normalize_i32" => run_i32_to_f32(name, rounds, normalize_i32),
        "normalize_i8" => run_i8_to_f32(name, rounds, normalize_i8),
        "not_u16" => run_u16_to_u16(name, rounds, not_u16),
        "not_u32" => run_u32_to_u32(name, rounds, not_u32),
        "not_u8" => run_u8_to_u8(name, rounds, not_u8),
        "offset_f32" => run_f32_to_f32(name, rounds, offset_f32),
        "offset_f64" => run_f64_to_f64(name, rounds, offset_f64),
        "offset_q15" => run_i16_to_i16(name, rounds, offset_q15),
        "offset_q31" => run_i32_to_i32(name, rounds, offset_q31),
        "offset_q7" => run_i8_to_i8(name, rounds, offset_q7),
        "or_u16" => run_u16_u16_to_u16(name, rounds, or_u16),
        "or_u32" => run_u32_u32_to_u32(name, rounds, or_u32),
        "or_u8" => run_u8_u8_to_u8(name, rounds, or_u8),
        "pair_max_f32" => run_f32_f32_to_f32(name, rounds, pair_max_f32),
        "pair_max_f64" => run_f64_f64_to_f64(name, rounds, pair_max_f64),
        "pair_max_i8" => run_i8_i8_to_i8(name, rounds, pair_max_i8),
        "pair_min_f32" => run_f32_f32_to_f32(name, rounds, pair_min_f32),
        "pair_min_f64" => run_f64_f64_to_f64(name, rounds, pair_min_f64),
        "pair_min_i8" => run_i8_i8_to_i8(name, rounds, pair_min_i8),
        "paired_complex_dot" => {
            run_f32_f32_to_f32_16384_16384_2_8192(name, rounds, paired_complex_dot)
        }
        "power_f32" => run_f32_to_f32_16384_1_16384(name, rounds, power_f32),
        "power_f64" => run_f64_to_f64_16384_1_16384(name, rounds, power_f64),
        "power_q15" => run_i16_to_i64_16384_1_16384(name, rounds, power_q15),
        "power_q31" => run_i32_to_i64_16384_1_16384(name, rounds, power_q31),
        "power_q7" => run_i8_to_i32_16384_1_16384(name, rounds, power_q7),
        "prefix_f32" => run_f32_to_f32(name, rounds, prefix_f32),
        "q15_to_f32" => run_i16_to_f32(name, rounds, q15_to_f32),
        "q15_to_f64" => run_i16_to_f64(name, rounds, q15_to_f64),
        "q15_to_q31" => run_i16_to_i32(name, rounds, q15_to_q31),
        "q15_to_q7" => run_i16_to_i8(name, rounds, q15_to_q7),
        "q31_to_f32" => run_i32_to_f32(name, rounds, q31_to_f32),
        "q31_to_f64" => run_i32_to_f64(name, rounds, q31_to_f64),
        "q31_to_q15" => run_i32_to_i16(name, rounds, q31_to_q15),
        "q31_to_q7" => run_i32_to_i8(name, rounds, q31_to_q7),
        "q7_to_f32" => run_i8_to_f32(name, rounds, q7_to_f32),
        "q7_to_f64" => run_i8_to_f64(name, rounds, q7_to_f64),
        "q7_to_q15" => run_i8_to_i16(name, rounds, q7_to_q15),
        "q7_to_q31" => run_i8_to_i32(name, rounds, q7_to_q31),
        "rdivc_f32" => run_f32_to_f32(name, rounds, rdivc_f32),
        "real_bias" => run_f32_f32_to_f32_16384_8192_16384_8192(name, rounds, real_bias),
        "real_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, real_f32),
        "real_f64" => run_f32_to_f64_16384_8192_8192(name, rounds, real_f64),
        "real_high_i16" => run_i16_to_i8_16384_8192_8192(name, rounds, real_high_i16),
        "real_i16" => run_i16_to_i16_16384_8192_8192(name, rounds, real_i16),
        "real_i8" => run_i8_to_i8_16384_8192_8192(name, rounds, real_i8),
        "real_normalize_i16" => run_i16_to_f32_16384_8192_8192(name, rounds, real_normalize_i16),
        "real_normalize_i8" => run_i8_to_f32_16384_8192_8192(name, rounds, real_normalize_i8),
        "real_scaled_i8" => run_i8_to_i16_16384_8192_8192(name, rounds, real_scaled_i8),
        "relu6_i8" => run_i8_to_i8(name, rounds, relu6_i8),
        "relu_f32" => run_f32_to_f32(name, rounds, relu_f32),
        "relu_q15" => run_i16_to_i16(name, rounds, relu_q15),
        "relu_q7" => run_i8_to_i8(name, rounds, relu_q7),
        "rms_f32" => run_f32_to_f32_16384_1_16384(name, rounds, rms_f32),
        "rndd_f32" => run_f32_to_f32(name, rounds, rndd_f32),
        "rndne_f32" => run_f32_to_f32(name, rounds, rndne_f32),
        "rndu_f32" => run_f32_to_f32(name, rounds, rndu_f32),
        "rndz_f32" => run_f32_to_f32(name, rounds, rndz_f32),
        "round_sat_i16" => run_f32_to_i16(name, rounds, round_sat_i16),
        "round_sat_i32" => run_f32_to_i32(name, rounds, round_sat_i32),
        "round_sat_i8" => run_f32_to_i8(name, rounds, round_sat_i8),
        "rsubc_f32" => run_f32_to_f32(name, rounds, rsubc_f32),
        "sat_add_u16" => run_u16_u16_to_u16(name, rounds, sat_add_u16),
        "sat_add_u8" => run_u8_u8_to_u8(name, rounds, sat_add_u8),
        "scale_f32" => run_f32_to_f32(name, rounds, scale_f32),
        "scale_f64" => run_f64_to_f64(name, rounds, scale_f64),
        "scale_q15" => run_i16_to_i16(name, rounds, scale_q15),
        "scale_q31" => run_i32_to_i32(name, rounds, scale_q31),
        "scale_q7" => run_i8_to_i8(name, rounds, scale_q7),
        "scaled_distance_squared" => {
            run_f32_f32_to_f32_16384_16384_8192_8192(name, rounds, scaled_distance_squared)
        }
        "sgn_f32" => run_f32_to_f32(name, rounds, sgn_f32),
        "shift_q15" => run_i16_to_i16(name, rounds, shift_q15),
        "shift_q31" => run_i32_to_i32(name, rounds, shift_q31),
        "shift_q7" => run_i8_to_i8(name, rounds, shift_q7),
        "split_f32" => run_f32_to_f32_f32_16384_8192_8192_8192(name, rounds, split_f32),
        "split_f64" => run_f32_to_f64_f64_16384_8192_8192_8192(name, rounds, split_f64),
        "split_i16" => run_i16_to_i16_i16_16384_8192_8192_8192(name, rounds, split_i16),
        "split_normalize_i16" => {
            run_i16_to_f32_f32_16384_8192_8192_8192(name, rounds, split_normalize_i16)
        }
        "split_normalize_i8" => {
            run_i8_to_f32_f32_16384_8192_8192_8192(name, rounds, split_normalize_i8)
        }
        "split_scaled_i8" => run_i8_to_i16_i16_16384_8192_8192_8192(name, rounds, split_scaled_i8),
        "sqr_f32" => run_f32_to_f32(name, rounds, sqr_f32),
        "sqrdiff_f32" => run_f32_f32_to_f32(name, rounds, sqrdiff_f32),
        "sqrdiffc_f32" => run_f32_to_f32(name, rounds, sqrdiffc_f32),
        "sqrt_f32" => run_f32_to_f32(name, rounds, sqrt_f32),
        "std_f32" => run_f32_to_f32_16384_1_16384(name, rounds, std_f32),
        "std_f64" => run_f64_to_f64_16384_1_16384(name, rounds, std_f64),
        "step_f32" => run_f32_to_f32(name, rounds, step_f32),
        "sub_f32" => run_f32_f32_to_f32(name, rounds, sub_f32),
        "sub_f64" => run_f64_f64_to_f64(name, rounds, sub_f64),
        "sub_q15" => run_i16_i16_to_i16(name, rounds, sub_q15),
        "sub_q31" => run_i32_i32_to_i32(name, rounds, sub_q31),
        "sub_q7" => run_i8_i8_to_i8(name, rounds, sub_q7),
        "subc_f32" => run_f32_to_f32(name, rounds, subc_f32),
        "var_f32" => run_f32_to_f32_16384_1_16384(name, rounds, var_f32),
        "var_f64" => run_f64_to_f64_16384_1_16384(name, rounds, var_f64),
        "var_q15" => run_i16_to_i16_16384_1_16384(name, rounds, var_q15),
        "var_q31" => run_i32_to_i32_256_1_256(name, rounds, var_q31),
        "wide_dot_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, wide_dot_f32),
        "wide_norm_f32" => run_f32_to_f32_16384_1_16384(name, rounds, wide_norm_f32),
        "wide_norm_inv_f32" => run_f32_to_f32_16384_1_16384(name, rounds, wide_norm_inv_f32),
        "wide_sum_f32" => run_f32_to_f32_16384_1_16384(name, rounds, wide_sum_f32),
        "wide_sum_f32_ggf" => run_f32_to_f64_16384_1_16384(name, rounds, wide_sum_f32_ggf),
        "xor_u16" => run_u16_u16_to_u16(name, rounds, xor_u16),
        "xor_u32" => run_u32_u32_to_u32(name, rounds, xor_u32),
        "xor_u8" => run_u8_u8_to_u8(name, rounds, xor_u8),
        _ => std::process::exit(2),
    }
}
