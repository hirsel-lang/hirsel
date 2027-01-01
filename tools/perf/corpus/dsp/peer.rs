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
fn samples_i64(n: usize, mut s: u64) -> Vec<i64> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as i64
        })
        .collect()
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
fn samples_u64(n: usize, mut s: u64) -> Vec<u64> {
    (0..n)
        .map(|_| {
            s = next(s);
            (s >> 32) as u64
        })
        .collect()
}
fn digest_u64(xs: &[u64], seed: u64) -> u64 {
    xs.iter().fold(seed, |h, &v| {
        (h ^ (v as u64 as u64)).wrapping_mul(1099511628211)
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
    if name == "sqrt_f32" || name == "inverse_root" || name == "reciprocal_root" {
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
    let mut b = samples_f64(16384, 32);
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
    let mut b = samples_f64(16384, 32);
    let mut z = vec![0.0f64; 1];
    if name == "kullback_leibler_f64" {
        for value in &mut a {
            *value = ((*value).abs() + 0.5) / 16384.0;
        }
    }
    if name == "kullback_leibler_f64" {
        for value in &mut b {
            *value = ((*value).abs() + 0.5) / 16384.0;
        }
    }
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
    if name == "inplace_scale" || name == "inplace_acc1" {
        z = samples_f32(16384, 37);
    }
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
    if name == "entropy_f64" {
        for value in &mut a {
            *value = ((*value).abs() + 0.5) / 16384.0;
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
    if name == "short_magnitude" {
        for x in &mut a {
            *x >>= 1;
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
    let b: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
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
    let b: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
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
    let mut b = samples_f32(256, 32);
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
    let mut b = samples_f32(256, 32);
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
fn run_i32_to_u8(name: &str, rounds: u64, work: fn(&[i32], &mut [u8])) {
    let mut a = samples_i32(16384, 31);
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
fn run_f32_to_f32_32768_8192_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(32768, 31);
    let mut z = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 32768];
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
fn run_f32_to_f32_36864_4096_4096(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(36864, 31);
    let mut z = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 36864];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i16_to_i16_32768_8192_8192(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(32768, 31);
    let mut z = vec![0i16; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 32768];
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
fn run_i8_to_i8_32768_8192_8192(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(32768, 31);
    let mut z = vec![0i8; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 32768];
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
fn run_i8_to_i8_36864_4096_4096(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(36864, 31);
    let mut z = vec![0i8; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 36864];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_36864_4096_4096(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(36864, 31);
    let mut z = vec![0u8; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 36864];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_24576_8192_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(24576, 31);
    let mut z = vec![0.0f32; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 24576];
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
fn run_i8_i8_to_i8_2592_288_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2592, 31);
    let b = samples_i8(288, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2048_32_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(32, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2080_160_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2080, 31);
    let b = samples_i8(160, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2080];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2592_36_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2592, 31);
    let b = samples_i8(36, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2048_256_1024_1024(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(256, 32);
    let mut z = vec![0i8; 1024];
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
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2592_576_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2592, 31);
    let b = samples_i8(576, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2048_64_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(64, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2080_320_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2080, 31);
    let b = samples_i8(320, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2080];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2592_72_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2592, 31);
    let b = samples_i8(72, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_2048_512_1024_1024(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
    let mut z = vec![0i8; 1024];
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
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_to_i16_2592_576_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &mut [i16]),
) {
    let mut a = samples_i16(2592, 31);
    let b = samples_i8(576, 32);
    let mut z = vec![0i16; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_to_i16_2592_72_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &mut [i16]),
) {
    let mut a = samples_i16(2592, 31);
    let b = samples_i8(72, 32);
    let mut z = vec![0i16; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_to_i16_2048_512_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(512, 32);
    let mut z = vec![0i16; 1024];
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
fn run_f32_f32_to_f32_2592_576_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2592, 31);
    let b = samples_f32(576, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_2048_64_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2048, 31);
    let b = samples_f32(64, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_2080_320_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2080, 31);
    let b = samples_f32(320, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2080];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_2592_72_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2592, 31);
    let b = samples_f32(72, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_2048_512_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2048, 31);
    let b = samples_f32(512, 32);
    let mut z = vec![0.0f32; 1024];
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
fn run_i8_to_i8_7749_8192_8192(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(7749, 31);
    let mut z = vec![0i8; 8192];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 7749];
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
fn run_f32_f32_to_f32_8192_128_8320_8320(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(8192, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0.0f32; 8320];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8320,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_9216_128_9344_9344(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(9216, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0.0f32; 9344];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 9344,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_4608_512_5120_5120(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(4608, 31);
    let b = samples_f32(512, 32);
    let mut z = vec![0.0f32; 5120];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4608];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 5120,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_8192_128_8320_8320(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(8192, 31);
    let b = samples_u16(128, 32);
    let mut z = vec![0u16; 8320];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8320,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_9216_128_9344_9344(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(9216, 31);
    let b = samples_u16(128, 32);
    let mut z = vec![0u16; 9344];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 9344,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_4608_512_5120_5120(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(4608, 31);
    let b = samples_u16(512, 32);
    let mut z = vec![0u16; 5120];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4608];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 5120,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_u16_16384_1_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [u16])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u16; 1];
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
fn run_f32_to_u16_16384_1_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [u16])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u16; 1];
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
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_u32_16384_1_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [u32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u32; 1];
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
fn run_f32_to_u32_16384_1_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [u32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u32; 1];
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
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run_u64_to_u64(name: &str, rounds: u64, work: fn(&[u64], &mut [u64])) {
    let mut a = samples_u64(16384, 31);
    let mut z = vec![0u64; 16384];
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
        digest_u64(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_u8(name: &str, rounds: u64, work: fn(&[f32], &mut [u8])) {
    let mut a = samples_f32(16384, 31);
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
fn run_f32_to_i16_16384_8192_8192(name: &str, rounds: u64, work: fn(&[f32], &mut [i16])) {
    let mut a = samples_f32(16384, 31);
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
fn run_f32_f32_to_i16_8192_8192_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [i16]),
) {
    let mut a = samples_f32(8192, 31);
    let b = samples_f32(8192, 32);
    let mut z = vec![0i16; 16384];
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
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_i16_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [i16]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(16384, 32);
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
fn run_i8_i8_to_i16_16384_16384_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &mut [i16]),
) {
    let mut a = samples_i8(16384, 31);
    let b = samples_i8(16384, 32);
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
fn run_i8_i8_to_f32_16384_16384_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &mut [f32]),
) {
    let mut a = samples_i8(16384, 31);
    let b = samples_i8(16384, 32);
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
fn run_i16_i16_to_i16_16384_16384_2_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(16384, 32);
    let mut z = vec![0i16; 2];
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
fn run_f32_to_f32_f32_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let mut v = vec![0.0f32; 1];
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
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_f32_to_f32_8192_16384_2_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[f32], &mut [f32]),
) {
    let mut a = samples_i16(8192, 31);
    let b = samples_f32(16384, 32);
    let mut z = vec![0.0f32; 2];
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
fn run_f32_to_i32_16384_1_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [i32])) {
    let mut a = samples_f32(16384, 31);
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
fn run_f32_to_f32_f64_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f64]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let mut v = vec![0.0f64; 1];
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
        digest_f64(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_u8_to_u8_16384_1_16384(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(16384, 31);
    let mut z = vec![0u8; 1];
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
fn run_f32_to_f32_16384_2_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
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
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_128_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 128];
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
fn run_i8_to_i8_16384_2_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 2];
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
fn run_i8_to_i8_16384_128_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 128];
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
fn run_u8_to_u8_16384_2_16384(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(16384, 31);
    let mut z = vec![0u8; 2];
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
fn run_u8_to_u8_16384_128_16384(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(16384, 31);
    let mut z = vec![0u8; 128];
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
fn run_i8_to_i32_16384_256_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i32])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i32; 256];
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
fn run_i8_to_i64_16384_256_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i64])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i64; 256];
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
fn run_f32_f32_to_f32_16384_24_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b: [f32; 24] = [
        1.0,
        0.0,
        0.9238795325112867,
        0.3826834323650898,
        0.7071067811865476,
        0.7071067811865475,
        0.38268343236508984,
        0.9238795325112867,
        0.0,
        1.0,
        -0.3826834323650897,
        0.9238795325112867,
        -0.7071067811865475,
        0.7071067811865476,
        -0.9238795325112867,
        0.3826834323650899,
        -1.0,
        0.0,
        -0.9238795325112868,
        -0.38268343236508967,
        -0.7071067811865477,
        -0.7071067811865475,
        -0.38268343236509034,
        -0.9238795325112865,
    ];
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
fn run_i16_i16_to_i16_16384_24_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i16; 24] = [
        32767, 0, 30273, 12539, 23170, 23170, 12539, 30273, 0, 32767, -12540, 30273, -23171, 23170,
        -30274, 12539, -32768, 0, -30274, -12540, -23171, -23171, -12540, -30274,
    ];
    let mut z = vec![0i16; 16384];
    if name != "radix2_q15" && name != "radix2_q31" {
        for x in &mut a {
            *x >>= 1;
        }
    }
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
fn run_i32_i32_to_i32_16384_24_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b: [i32; 24] = [
        2147483647,
        0,
        1984016188,
        821806413,
        1518500249,
        1518500249,
        821806413,
        1984016188,
        0,
        2147483647,
        -821806414,
        1984016188,
        -1518500250,
        1518500249,
        -1984016189,
        821806413,
        -2147483648,
        0,
        -1984016189,
        -821806414,
        -1518500250,
        -1518500250,
        -821806414,
        -1984016189,
    ];
    let mut z = vec![0i32; 16384];
    if name != "radix2_q15" && name != "radix2_q31" {
        for x in &mut a {
            *x >>= 1;
        }
    }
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
fn run_f32_f32_to_f32_1024_512_512_512(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(1024, 31);
    let b = samples_f32(512, 32);
    let mut z = vec![0.0f32; 512];
    for i in 0..32 {
        a[i * 33] = 33.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 512,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_1024_1024_1024(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(1024, 31);
    let mut z = vec![0.0f32; 1024];
    for i in 0..32 {
        a[i * 33] = 33.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f64_f64_to_f64_1024_512_512_512(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(1024, 31);
    let b = samples_f64(512, 32);
    let mut z = vec![0.0f64; 512];
    for i in 0..32 {
        a[i * 33] = 33.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 512,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f64_to_f64_1024_1024_1024(name: &str, rounds: u64, work: fn(&[f64], &mut [f64])) {
    let mut a = samples_f64(1024, 31);
    let mut z = vec![0.0f64; 1024];
    for i in 0..32 {
        a[i * 33] = 33.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f64(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_256_64_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut b = samples_f32(256, 32);
    let mut z = vec![0.0f32; 64];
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
fn run_i8_to_i8_u32_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &mut [i8], &mut [u32]),
) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 16384];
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
fn run_i16_to_i16_u32_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &mut [i16], &mut [u32]),
) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 16384];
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
fn run_i32_to_i32_u32_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &mut [i32], &mut [u32]),
) {
    let mut a = samples_i32(16384, 31);
    let mut z = vec![0i32; 16384];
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
fn run_i16_i16_to_i8(name: &str, rounds: u64, work: fn(&[i16], &[i16], &mut [i8])) {
    let mut a = samples_i16(16384, 31);
    let b = samples_i16(16384, 32);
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
fn run_f32_f32_to_f32_2064_192_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2064, 31);
    let b = samples_f32(192, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2064];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16400_24_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16400, 31);
    let b = samples_f32(24, 32);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16400];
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
fn run_f32_to_f32_2592_18432_18432(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(2592, 31);
    let mut z = vec![0.0f32; 18432];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 18432,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u16_to_u16_2592_18432_18432(name: &str, rounds: u64, work: fn(&[u16], &mut [u16])) {
    let mut a = samples_u16(2592, 31);
    let mut z = vec![0u16; 18432];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2592];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 18432,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_9216_144_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(9216, 31);
    let b = samples_f32(144, 32);
    let mut z = vec![0.0f32; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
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
fn run_f32_f32_to_f32_1024_144_1296_1296(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(1024, 31);
    let b = samples_f32(144, 32);
    let mut z = vec![0.0f32; 1296];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1296,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_i32_1024_144_1296_1296_1296(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &mut [i8], &mut [i32]),
) {
    let mut a = samples_i8(1024, 31);
    let b = samples_i8(144, 32);
    let mut z = vec![0i8; 1296];
    let mut v = vec![0i32; 1296];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1296,
        elapsed,
        digest_i32(&v, digest_i8(&z, 14695981039346656037u64)),
    );
}
fn run_u8_to_f32(name: &str, rounds: u64, work: fn(&[u8], &mut [f32])) {
    let mut a = samples_u8(16384, 31);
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
fn run_u8_to_i32_16384_1_16384(name: &str, rounds: u64, work: fn(&[u8], &mut [i32])) {
    let mut a = samples_u8(16384, 31);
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
fn run_f32_f32_to_f32_16384_128_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(128, 32);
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
fn run_f32_f32_to_f32_9216_1024_10240_10240(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(9216, 31);
    let b = samples_f32(1024, 32);
    let mut z = vec![0.0f32; 10240];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 10240,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_8192_8192_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(8192, 31);
    let b = samples_u16(8192, 32);
    let mut z = vec![0u16; 16384];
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
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_9216_1024_10240_10240(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(9216, 31);
    let b = samples_u16(1024, 32);
    let mut z = vec![0u16; 10240];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 10240,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_49152_49152_16384(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(49152, 31);
    let mut z = vec![0u8; 49152];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 49152];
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
fn run_f32_f32_to_f32_3072_112_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(3072, 31);
    let b = samples_f32(112, 32);
    let mut z = vec![0.0f32; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3072];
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
fn run_f32_f32_to_f32_4096_10_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let b = samples_f32(10, 32);
    let mut z = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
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
fn run_f32_f32_to_f32_18432_160_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(18432, 31);
    let b = samples_f32(160, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 18432];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_4096_528_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let b = samples_f32(528, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_8192_528_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(8192, 31);
    let b = samples_f32(528, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_18432_144_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(18432, 31);
    let b = samples_i8(144, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 18432];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_i8_18432_144_16_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [i8]),
) {
    let mut a = samples_i8(18432, 31);
    let b = samples_i8(144, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0i8; 2048];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 18432];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_u8_u8_to_u8_18432_144_2048_2048(name: &str, rounds: u64, work: fn(&[u8], &[u8], &mut [u8])) {
    let mut a = samples_u8(18432, 31);
    let b = samples_u8(144, 32);
    let mut z = vec![0u8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 18432];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_64_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 64];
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
fn run_u16_u16_to_u16_1152_128_1280_1280(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(1152, 31);
    let b = samples_u16(128, 32);
    let mut z = vec![0u16; 1280];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1152];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1280,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_3456_128_3584_3584(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(3456, 31);
    let b = samples_u16(128, 32);
    let mut z = vec![0u16; 3584];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3456];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 3584,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_u16_u16_to_u16_8192_128_8704_8704(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16]),
) {
    let mut a = samples_u16(8192, 31);
    let b = samples_u16(128, 32);
    let mut z = vec![0u16; 8704];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8704,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_1152_128_1280_1280(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(1152, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0.0f32; 1280];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1152];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1280,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_3456_128_3584_3584(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(3456, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0.0f32; 3584];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3456];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 3584,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_8192_128_8704_8704(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(8192, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0.0f32; 8704];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8704,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_u8_8192_8704_8704(name: &str, rounds: u64, work: fn(&[i8], &mut [u8])) {
    let mut a = samples_i8(8192, 31);
    let mut z = vec![0u8; 8704];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8704,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_u8_9216_9728_9728(name: &str, rounds: u64, work: fn(&[i8], &mut [u8])) {
    let mut a = samples_i8(9216, 31);
    let mut z = vec![0u8; 9728];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 9728,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_u8_1152_1664_1664(name: &str, rounds: u64, work: fn(&[i8], &mut [u8])) {
    let mut a = samples_i8(1152, 31);
    let mut z = vec![0u8; 1664];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1152];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1664,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_u8_8192_10240_10240(name: &str, rounds: u64, work: fn(&[i8], &mut [u8])) {
    let mut a = samples_i8(8192, 31);
    let mut z = vec![0u8; 10240];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 10240,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_8192_8704_8704(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(8192, 31);
    let mut z = vec![0u8; 8704];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8704,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_9216_9728_9728(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(9216, 31);
    let mut z = vec![0u8; 9728];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 9728,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_1152_1664_1664(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(1152, 31);
    let mut z = vec![0u8; 1664];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1152];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1664,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_8192_10240_10240(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(8192, 31);
    let mut z = vec![0u8; 10240];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 10240,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_4096_16384_4096(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(4096, 31);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_8192_16384_1024_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(8192, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(1024, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_8192_16384_2048_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(8192, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(2048, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_10240_16384_1024_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(10240, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(1024, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 10240];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_10240_16384_2048_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(10240, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(2048, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 10240];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_f32_16384_16384_1024_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_i8(16384, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(1024, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i64_to_i32(name: &str, rounds: u64, work: fn(&[i64], &mut [i32])) {
    let mut a = samples_i64(16384, 31);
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
fn run_f32_f32_f32_to_f32_16384_32_32_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(32, 32);
    let mut c = samples_f32(32, 33);
    let mut z = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_16384_32768_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 32768];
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
fn run_f32_to_f32_16384_17424_17424(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 17424];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 17424,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_to_i8_16384_32768_16384(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 32768];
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
fn run_i8_to_i8_16384_17424_17424(name: &str, rounds: u64, work: fn(&[i8], &mut [i8])) {
    let mut a = samples_i8(16384, 31);
    let mut z = vec![0i8; 17424];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 17424,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_u16_to_u16_16384_32768_16384(name: &str, rounds: u64, work: fn(&[u16], &mut [u16])) {
    let mut a = samples_u16(16384, 31);
    let mut z = vec![0u16; 32768];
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
fn run_u16_to_u16_16384_17424_17424(name: &str, rounds: u64, work: fn(&[u16], &mut [u16])) {
    let mut a = samples_u16(16384, 31);
    let mut z = vec![0u16; 17424];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 17424,
        elapsed,
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i8_4096_4096_2048_2048(name: &str, rounds: u64, work: fn(&[i8], &[i8], &mut [i8])) {
    let mut a = samples_i8(4096, 31);
    let b = samples_i8(4096, 32);
    let mut z = vec![0i8; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_4096_4096_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(4096, 31);
    let b = samples_i16(4096, 32);
    let mut z = vec![0i16; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_4096_4096_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let b = samples_f32(4096, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_to_i8_2048_256_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &mut [i8]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(256, 32);
    let mut z = vec![0i8; 1024];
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
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_to_i8_2048_512_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &mut [i8]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(512, 32);
    let mut z = vec![0i8; 1024];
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
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_to_i8_2048_512_2048_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &mut [i8]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(512, 32);
    let mut z = vec![0i8; 2048];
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
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_i32_to_i32_2048_512_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i32], &mut [i32]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
    let mut c = samples_i32(1024, 33);
    let mut z = vec![0i32; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_2048_512_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i16(512, 32);
    let mut z = vec![0i16; 1024];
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
fn run_i16_i8_i16_to_i16_2048_512_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(512, 32);
    let c = samples_i16(1024, 33);
    let mut z = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_i16_to_i16_2048_512_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i16], &mut [i16]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
    let c = samples_i16(1024, 33);
    let mut z = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i16_2048_512_2048_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &mut [i16]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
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
fn run_i8_to_i32_16128_64_16128(name: &str, rounds: u64, work: fn(&[i8], &mut [i32])) {
    let mut a = samples_i8(16128, 31);
    let mut z = vec![0i32; 64];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16128];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16128,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u32_16128_64_16128(name: &str, rounds: u64, work: fn(&[u8], &mut [u32])) {
    let mut a = samples_u8(16128, 31);
    let mut z = vec![0u32; 64];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16128];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16128,
        elapsed,
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run_u8_u32_to_u8_16384_256_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[u32], &mut [u8]),
) {
    let mut a = samples_u8(16384, 31);
    let mut b = samples_u32(256, 32);
    let mut z = vec![0u8; 16384];
    for x in &mut b {
        *x = (*x >> 16) + 1;
    }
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
fn run_f32_i8_f32_to_f32_2048_256_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2048, 31);
    let b = samples_i8(256, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0.0f32; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_i8_f32_to_f32_2048_512_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(2048, 31);
    let b = samples_i8(512, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0.0f32; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_f32_2048_128_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(128, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0.0f32; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_f32_2048_256_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(256, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0.0f32; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_f32_2048_512_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0.0f32; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_i8_2048_128_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [i8]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(128, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0i8; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_i8_2048_256_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [i8]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(256, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0i8; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_f32_to_i8_2048_512_16_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [i8]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
    let mut c = samples_f32(16, 33);
    let mut z = vec![0i8; 1024];
    for x in &mut c {
        *x = (x.abs() + 0.5) / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_u8_u8_to_u8_2048_512_1024_1024(name: &str, rounds: u64, work: fn(&[u8], &[u8], &mut [u8])) {
    let mut a = samples_u8(2048, 31);
    let b = samples_u8(512, 32);
    let mut z = vec![0u8; 1024];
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
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u16_f32_to_u8_8192_128_16896_16896(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[f32], &mut [u8]),
) {
    let mut a = samples_u16(8192, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0u8; 16896];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16896,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u16_f32_to_u8_9216_128_18944_18944(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[f32], &mut [u8]),
) {
    let mut a = samples_u16(9216, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0u8; 18944];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 9216];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 18944,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u16_f32_to_u8_1152_128_2816_2816(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[f32], &mut [u8]),
) {
    let mut a = samples_u16(1152, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0u8; 2816];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1152];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2816,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_f32_to_u8_8192_128_8704_8704(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[f32], &mut [u8]),
) {
    let mut a = samples_u8(8192, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0u8; 8704];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 8704,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_f32_to_u8_4096_128_4608_4608(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[f32], &mut [u8]),
) {
    let mut a = samples_u8(4096, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0u8; 4608];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4608,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_2048_2560_2560(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(2048, 31);
    let mut z = vec![0u8; 2560];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2560,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_2048_3072_3072(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(2048, 31);
    let mut z = vec![0u8; 3072];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 3072,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_4096_4608_4608(name: &str, rounds: u64, work: fn(&[u8], &mut [u8])) {
    let mut a = samples_u8(4096, 31);
    let mut z = vec![0u8; 4608];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4608,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_u8_f32_to_u8_4096_256_4608_4608(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[f32], &mut [u8]),
) {
    let mut a = samples_u8(4096, 31);
    let mut b = samples_f32(256, 32);
    let mut z = vec![0u8; 4608];
    for value in &mut b {
        *value = ((*value).abs() * 128.0).round_ties_even().mul_add(1.0, 1.0) / 65536.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4608,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_u8_16384_17408_16384(name: &str, rounds: u64, work: fn(&[f32], &mut [u8])) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u8; 17408];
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
fn run_i8_i8_f32_to_f32_4096_512_32_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_i8(4096, 31);
    let b = samples_i8(512, 32);
    let mut c = samples_f32(32, 33);
    let mut z = vec![0.0f32; 1024];
    for value in &mut c {
        *value = ((*value).abs() * 128.0).round_ties_even().mul_add(1.0, 1.0) / 65536.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run__to_u32_17408_16384(name: &str, rounds: u64, work: fn(&mut [u32])) {
    let mut z = vec![0u32; 17408];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run_u32_to_u32_16384_18432_18432(name: &str, rounds: u64, work: fn(&[u32], &mut [u32])) {
    let mut a = samples_u32(16384, 31);
    let mut z = vec![0u32; 18432];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 18432,
        elapsed,
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_5_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(5, 32);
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
fn run_f32_to_f32_f32_16384_16384_2_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0.0f32; 16384];
    let mut v = vec![0.0f32; 2];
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
fn run_i16_to_i16_16384_4096_4096(name: &str, rounds: u64, work: fn(&[i16], &mut [i16])) {
    let mut a = samples_i16(16384, 31);
    let mut z = vec![0i16; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_4096_16384_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(4096, 31);
    let b = samples_i16(16384, 32);
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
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
fn run_i16_u16_i16_to_i16_4096_4096_16384_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[u16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(4096, 31);
    let b = samples_u16(4096, 32);
    let c = samples_i16(16384, 33);
    let mut z = vec![0i16; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_u8_i16_to_i16_8_64_64_32_32(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[u8], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(8, 31);
    let b: [u8; 64] = [
        0, 255, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0, 255, 0, 0,
        255, 0, 255, 255, 0, 255, 0, 0, 255, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255,
        255, 0, 0, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255,
    ];
    let c = samples_i16(64, 33);
    let mut z = vec![0i16; 32];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 32,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_u8_to_u8_u8_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &mut [u8], &mut [u8]),
) {
    let mut a = samples_u8(1024, 31);
    let mut z = vec![0u8; 1024];
    let mut v = vec![0u8; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_u8(&v, digest_u8(&z, 14695981039346656037u64)),
    );
}
fn run_u8_u8_u8_to_u8_u8_1024_1024_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[u8], &[u8], &mut [u8], &mut [u8]),
) {
    let mut a = samples_u8(1024, 31);
    let b = samples_u8(1024, 32);
    let c = samples_u8(1024, 33);
    let mut z = vec![0u8; 1024];
    let mut v = vec![0u8; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_u8(&v, digest_u8(&z, 14695981039346656037u64)),
    );
}
fn run_u8_u8_to_u32_u8_512_64_512_128_256(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[u8], &mut [u32], &mut [u8]),
) {
    let mut a = samples_u8(512, 31);
    let b: [u8; 64] = [
        0, 255, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0, 255, 0, 0,
        255, 0, 255, 255, 0, 255, 0, 0, 255, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255,
        255, 0, 0, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255,
    ];
    let mut z = vec![0u32; 512];
    let mut v = vec![0u8; 128];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 512];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 256,
        elapsed,
        digest_u8(&v, digest_u32(&z, 14695981039346656037u64)),
    );
}
fn run_u8_u8_to_u32_u8_u8_512_64_512_128_250_256(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[u8], &mut [u32], &mut [u8], &mut [u8]),
) {
    let mut a = samples_u8(512, 31);
    let b: [u8; 64] = [
        0, 255, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0, 255, 0, 0,
        255, 0, 255, 255, 0, 255, 0, 0, 255, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255,
        255, 0, 0, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255,
    ];
    let mut z = vec![0u32; 512];
    let mut v = vec![0u8; 128];
    let mut w = vec![0u8; 250];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 512];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 256,
        elapsed,
        digest_u8(&w, digest_u8(&v, digest_u32(&z, 14695981039346656037u64))),
    );
}
fn run_f32_f32_to_f32_i32_u32_16384_128_16512_16384_129_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32], &mut [i32], &mut [u32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(128, 32);
    let mut z = vec![0.0f32; 16512];
    let mut v = vec![0i32; 16384];
    let mut w = vec![0u32; 129];
    for i in 0..16384 {
        if (i * 13 + i / 128) % 7 > 1 {
            a[i] = 0.0f32;
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&w, digest_i32(&v, digest_f32(&z, 14695981039346656037u64))),
    );
}
fn run_u16_u16_to_u16_i32_u32_16384_128_16512_16384_129_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u16], &[u16], &mut [u16], &mut [i32], &mut [u32]),
) {
    let mut a = samples_u16(16384, 31);
    let b = samples_u16(128, 32);
    let mut z = vec![0u16; 16512];
    let mut v = vec![0i32; 16384];
    let mut w = vec![0u32; 129];
    for i in 0..16384 {
        if (i * 13 + i / 128) % 7 > 1 {
            a[i] = 0u16;
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_u32(&w, digest_i32(&v, digest_u16(&z, 14695981039346656037u64))),
    );
}
fn run_f32_f32_i32_to_f32_4096_1088_1024_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &[i32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let b = samples_f32(1088, 32);
    let mut c = samples_i32(1024, 33);
    let mut z = vec![0.0f32; 2048];
    for i in 0..1024 {
        c[i] = if i % 16 == 15 { -105 } else { 7 };
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_f32_f32_to_u8_4096_256_128_5632_5632(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[f32], &[f32], &mut [u8]),
) {
    let mut a = samples_u8(4096, 31);
    let mut b = samples_f32(256, 32);
    let mut c = samples_f32(128, 33);
    let mut z = vec![0u8; 5632];
    for value in &mut b {
        *value = ((*value).abs() * 128.0).round_ties_even().mul_add(1.0, 1.0) / 65536.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 5632,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_i16_i64_to_i16_16384_32_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i64], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i64; 32] = [
        536870912, 506166750, 480191942, 457845052, 438353264, 421156193, 405836263, 392075079,
        379625062, 368290407, 357913941, 348367849, 339546978, 331363921, 323745341, 316629190,
        309962566, 303700050, 297802400, 292235509, 286969573, 281978417, 277238947, 272730696,
        268435456, 264336964, 260420644, 256673389, 253083375, 249639903, 246333269, 243154642,
    ];
    let mut z = vec![0i16; 8192];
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
fn run_i32_i64_to_i32_16384_32_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i64], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b: [i64; 32] = [
        536870912, 506166750, 480191942, 457845052, 438353264, 421156193, 405836263, 392075079,
        379625062, 368290407, 357913941, 348367849, 339546978, 331363921, 323745341, 316629190,
        309962566, 303700050, 297802400, 292235509, 286969573, 281978417, 277238947, 272730696,
        268435456, 264336964, 260420644, 256673389, 253083375, 249639903, 246333269, 243154642,
    ];
    let mut z = vec![0i32; 8192];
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
fn run_i16_i64_to_i16_16384_16_8192_8192(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i64], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i64; 16] = [
        8192, 7327, 6689, 6193, 5793, 5461, 5181, 4940, 4730, 4544, 4379, 4230, 4096, 3974, 3862,
        3759,
    ];
    let mut z = vec![0i16; 8192];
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
fn run_i16_i64_to_i16_16384_16_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i64], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i64; 16] = [
        8192, 7327, 6689, 6193, 5793, 5461, 5181, 4940, 4730, 4544, 4379, 4230, 4096, 3974, 3862,
        3759,
    ];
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
fn run_i32_i64_to_i32_256_32_1_256(name: &str, rounds: u64, work: fn(&[i32], &[i64], &mut [i32])) {
    let mut a = samples_i32(256, 31);
    let b: [i64; 32] = [
        536870912, 506166750, 480191942, 457845052, 438353264, 421156193, 405836263, 392075079,
        379625062, 368290407, 357913941, 348367849, 339546978, 331363921, 323745341, 316629190,
        309962566, 303700050, 297802400, 292235509, 286969573, 281978417, 277238947, 272730696,
        268435456, 264336964, 260420644, 256673389, 253083375, 249639903, 246333269, 243154642,
    ];
    let mut z = vec![0i32; 1];
    if name == "fixed_rms_q31" {
        for x in &mut a {
            *x >>= 8;
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 256,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_u8_to_f32_4159_8_8_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &[u8], &mut [f32]),
) {
    let mut a = samples_f32(4159, 31);
    let mut b = samples_f32(8, 32);
    let c = samples_u8(8, 33);
    let mut z = vec![0.0f32; 4096];
    for x in &mut b {
        *x = (*x) * 0.0625;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4159];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_f32_4096_8_4096_8_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let mut b = samples_f32(8, 32);
    let mut z = vec![0.0f32; 4096];
    let mut v = vec![0.0f32; 8];
    for x in &mut b {
        *x = (*x) * 0.0625;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f32_f32_to_f32_f32_4096_17_4096_8_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let mut b = samples_f32(17, 32);
    let mut z = vec![0.0f32; 4096];
    let mut v = vec![0.0f32; 8];
    for x in &mut b {
        *x = (*x) * 0.0625;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i16_u8_to_i16_4159_8_8_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &[u8], &mut [i16]),
) {
    let mut a = samples_i16(4159, 31);
    let mut b = samples_i16(8, 32);
    let c = samples_u8(8, 33);
    let mut z = vec![0i16; 4096];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4159];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i16_to_i16_i16_4096_8_4096_8_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(4096, 31);
    let mut b = samples_i16(8, 32);
    let mut z = vec![0i16; 4096];
    let mut v = vec![0i16; 8];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i16_to_i16_i16_4096_17_4096_8_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(4096, 31);
    let mut b = samples_i16(17, 32);
    let mut z = vec![0i16; 4096];
    let mut v = vec![0i16; 8];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_i32_i32_u8_to_i32_4159_8_8_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &[u8], &mut [i32]),
) {
    let mut a = samples_i32(4159, 31);
    let mut b = samples_i32(8, 32);
    let c = samples_u8(8, 33);
    let mut z = vec![0i32; 4096];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4159];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_to_i32_i32_4096_8_4096_8_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32], &mut [i32]),
) {
    let mut a = samples_i32(4096, 31);
    let mut b = samples_i32(8, 32);
    let mut z = vec![0i32; 4096];
    let mut v = vec![0i32; 8];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i32(&v, digest_i32(&z, 14695981039346656037u64)),
    );
}
fn run_i32_i32_to_i32_i32_4096_17_4096_8_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32], &mut [i32]),
) {
    let mut a = samples_i32(4096, 31);
    let mut b = samples_i32(17, 32);
    let mut z = vec![0i32; 4096];
    let mut v = vec![0i32; 8];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i32(&v, digest_i32(&z, 14695981039346656037u64)),
    );
}
fn run_i8_i8_u8_to_i8_4159_8_8_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[u8], &mut [i8]),
) {
    let mut a = samples_i8(4159, 31);
    let mut b = samples_i8(8, 32);
    let c = samples_u8(8, 33);
    let mut z = vec![0i8; 4096];
    for x in &mut b {
        *x = (*x) >> 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4159];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_i8(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_f32_f32_1031_1024_1024_1024_8_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(1031, 31);
    let b = samples_f32(1024, 32);
    let mut z = vec![0.0f32; 1024];
    let mut v = vec![0.0f32; 1024];
    let mut w = vec![0.0f32; 8];
    a[..7].fill(0.0f32);
    let start = Instant::now();
    for r in 0..rounds {
        a[7] = a[7 + r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&w, digest_f32(&v, digest_f32(&z, 14695981039346656037u64))),
    );
}
fn run_i16_i16_to_i16_i16_i16_1031_1024_1024_1024_8_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(1031, 31);
    let b = samples_i16(1024, 32);
    let mut z = vec![0i16; 1024];
    let mut v = vec![0i16; 1024];
    let mut w = vec![0i16; 8];
    a[..7].fill(0i16);
    let start = Instant::now();
    for r in 0..rounds {
        a[7] = a[7 + r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&w, digest_i16(&v, digest_i16(&z, 14695981039346656037u64))),
    );
}
fn run_i32_i32_to_i32_i32_i32_1031_1024_1024_1024_8_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32], &mut [i32], &mut [i32]),
) {
    let mut a = samples_i32(1031, 31);
    let b = samples_i32(1024, 32);
    let mut z = vec![0i32; 1024];
    let mut v = vec![0i32; 1024];
    let mut w = vec![0i32; 8];
    a[..7].fill(0i32);
    for x in &mut a {
        *x >>= 4;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[7] = a[7 + r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i32(&w, digest_i32(&v, digest_i32(&z, 14695981039346656037u64))),
    );
}
fn run_f32_to_f32_65_65_64(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(65, 31);
    let mut z = vec![0.0f32; 65];
    a[0] = 128.0;
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 64];
        std::hint::black_box(work)(&a, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 64,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u16_to_u16_32768_32768_16384(name: &str, rounds: u64, work: fn(&[u16], &mut [u16])) {
    let mut a = samples_u16(32768, 31);
    let mut z = vec![0u16; 32768];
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
        digest_u16(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_f32_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(1024, 31);
    let mut z = vec![0.0f32; 1024];
    let mut v = vec![0.0f32; 1024];
    for i in 0..32 {
        a[i * 33] = 33.0;
        for j in 0..i {
            a[i * 32 + j] = a[j * 32 + i];
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        a[32] = a[1];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f32_to_f32_f32_u16_1024_1024_1024_32_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32], &mut [u16]),
) {
    let mut a = samples_f32(1024, 31);
    let mut z = vec![0.0f32; 1024];
    let mut v = vec![0.0f32; 1024];
    let mut w = vec![0u16; 32];
    for i in 0..32 {
        a[i * 33] = 33.0;
        for j in 0..i {
            a[i * 32 + j] = a[j * 32 + i];
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        a[32] = a[1];
        std::hint::black_box(work)(&a, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_u16(&w, digest_f32(&v, digest_f32(&z, 14695981039346656037u64))),
    );
}
fn run_f64_to_f64_f64_16384_16384_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &mut [f64], &mut [f64]),
) {
    let mut a = samples_f64(16384, 31);
    let mut z = vec![0.0f64; 16384];
    let mut v = vec![0.0f64; 1];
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
        digest_f64(&v, digest_f64(&z, 14695981039346656037u64)),
    );
}
fn run_f64_to_f64_f64_1024_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &mut [f64], &mut [f64]),
) {
    let mut a = samples_f64(1024, 31);
    let mut z = vec![0.0f64; 1024];
    let mut v = vec![0.0f64; 1024];
    for i in 0..32 {
        a[i * 33] = 33.0;
        for j in 0..i {
            a[i * 32 + j] = a[j * 32 + i];
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        a[32] = a[1];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f64(&v, digest_f64(&z, 14695981039346656037u64)),
    );
}
fn run_f64_to_f64_f64_u16_1024_1024_1024_32_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &mut [f64], &mut [f64], &mut [u16]),
) {
    let mut a = samples_f64(1024, 31);
    let mut z = vec![0.0f64; 1024];
    let mut v = vec![0.0f64; 1024];
    let mut w = vec![0u16; 32];
    for i in 0..32 {
        a[i * 33] = 33.0;
        for j in 0..i {
            a[i * 32 + j] = a[j * 32 + i];
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 31];
        a[32] = a[1];
        std::hint::black_box(work)(&a, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_u16(&w, digest_f64(&v, digest_f64(&z, 14695981039346656037u64))),
    );
}
fn run_f32_to_f32_256_256_256(name: &str, rounds: u64, work: fn(&[f32], &mut [f32])) {
    let mut a = samples_f32(256, 31);
    let mut z = vec![0.0f32; 256];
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
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_f32_4096_4096_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(4096, 31);
    let mut z = vec![0.0f32; 4096];
    let mut v = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f64_f64_to_f64_16384_24_16384_8192(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64]),
) {
    let mut a = samples_f64(16384, 31);
    let b: [f64; 24] = [
        1.0,
        0.0,
        0.9238795325112867,
        0.3826834323650898,
        0.7071067811865476,
        0.7071067811865475,
        0.38268343236508984,
        0.9238795325112867,
        0.0,
        1.0,
        -0.3826834323650897,
        0.9238795325112867,
        -0.7071067811865475,
        0.7071067811865476,
        -0.9238795325112867,
        0.3826834323650899,
        -1.0,
        0.0,
        -0.9238795325112868,
        -0.38268343236508967,
        -0.7071067811865477,
        -0.7071067811865475,
        -0.38268343236509034,
        -0.9238795325112865,
    ];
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
fn run_f32_f32_to_f32_16384_257_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut b = samples_f32(257, 32);
    let mut z = vec![0.0f32; 16384];
    for (i, x) in b.iter_mut().enumerate() {
        *x = (i as f64 / 256.0).exp2() as f32;
    }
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
fn run_u8_i8_f32_to_f32_2048_16384_640_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(2048, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(640, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_4096_16384_768_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(4096, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(768, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_3328_16384_640_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(3328, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(640, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3328];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_3328_16384_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(3328, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3328];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_4096_16384_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(4096, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_8192_16384_1536_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(8192, 31);
    let b = samples_i8(16384, 32);
    let mut c = samples_f32(1536, 33);
    let mut z = vec![0.0f32; 1];
    for x in &mut c {
        *x = (*x * 256.0).round_ties_even() / 256.0;
    }
    for i in 512..c.len() {
        c[i] = if i % 2 == 0 { 0.03125 } else { 0.0625 };
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_i8_i16_f32_16384_16384_1024_64_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [i8], &mut [i16], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0i8; 16384];
    let mut v = vec![0i16; 1024];
    let mut w = vec![0.0f32; 64];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&w, digest_i16(&v, digest_i8(&z, 14695981039346656037u64))),
    );
}
fn run_u8_f32_f32_to_f32_16384_16384_256_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(16384, 31);
    let b = samples_f32(16384, 32);
    let mut c = samples_f32(256, 33);
    let mut z = vec![0.0f32; 1];
    for i in 0..256 {
        let exp = (i >> 3) & 15;
        let fraction = i & 7;
        let value = if exp == 0 {
            fraction as f32 / 512.0
        } else {
            f32::from_bits((((exp + 120) << 23) | (fraction << 20)) as u32)
        };
        c[i] = if i < 128 { value } else { -value };
    }
    for x in &mut a {
        if *x & 127 == 127 {
            *x = 0;
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_u8_256_2304_2304_256(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [u8]),
) {
    let mut a = samples_f32(256, 31);
    let mut z = vec![0.0f32; 2304];
    let mut v = vec![0u8; 2304];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 256];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 256,
        elapsed,
        digest_u8(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run__to_f32_u8_2304_2304_256(name: &str, rounds: u64, work: fn(&mut [f32], &mut [u8])) {
    let mut z = vec![0.0f32; 2304];
    let mut v = vec![0u8; 2304];
    let start = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(work)(&mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 256,
        elapsed,
        digest_u8(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i32_to_i16_16384_256_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i32], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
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
fn run_i16_i16_i16_to_i16_16384_513_513_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &[i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i16; 513] = [
        1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3,
        3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5,
        5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8,
        9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 13, 13, 13, 13, 14,
        14, 14, 14, 15, 15, 15, 16, 16, 16, 16, 17, 17, 17, 18, 18, 18, 19, 19, 20, 20, 20, 21, 21,
        22, 22, 22, 23, 23, 24, 24, 25, 25, 26, 26, 27, 27, 28, 28, 29, 30, 30, 31, 31, 32, 33, 33,
        34, 35, 35, 36, 37, 37, 38, 39, 40, 40, 41, 42, 43, 44, 45, 45, 46, 47, 48, 49, 50, 51, 52,
        53, 54, 55, 56, 57, 59, 60, 61, 62, 63, 65, 66, 67, 68, 70, 71, 73, 74, 75, 77, 78, 80, 82,
        83, 85, 86, 88, 90, 92, 93, 95, 97, 99, 101, 103, 105, 107, 109, 111, 114, 116, 118, 121,
        123, 125, 128, 130, 133, 135, 138, 141, 144, 147, 149, 152, 155, 158, 162, 165, 168, 171,
        175, 178, 182, 185, 189, 193, 196, 200, 204, 208, 212, 217, 221, 225, 230, 234, 239, 243,
        248, 253, 258, 263, 268, 274, 279, 285, 290, 296, 302, 308, 314, 320, 326, 333, 339, 346,
        353, 360, 367, 374, 381, 389, 397, 405, 412, 421, 429, 437, 446, 455, 464, 473, 482, 492,
        501, 511, 521, 532, 542, 553, 564, 575, 586, 598, 610, 622, 634, 646, 659, 672, 685, 699,
        713, 727, 741, 756, 771, 786, 801, 817, 833, 850, 866, 884, 901, 919, 937, 955, 974, 993,
        1013, 1033, 1053, 1074, 1095, 1117, 1139, 1161, 1184, 1208, 1231, 1256, 1281, 1306, 1332,
        1358, 1385, 1412, 1440, 1468, 1497, 1527, 1557, 1587, 1619, 1651, 1683, 1716, 1750, 1785,
        1820, 1856, 1892, 1930, 1968, 2007, 2046, 2087, 2128, 2170, 2213, 2256, 2301, 2346, 2392,
        2440, 2488, 2537, 2587, 2638, 2690, 2743, 2797, 2852, 2908, 2966, 3024, 3084, 3145, 3207,
        3270, 3334, 3400, 3467, 3536, 3605, 3676, 3749, 3823, 3898, 3975, 4054, 4134, 4215, 4298,
        4383, 4469, 4558, 4647, 4739, 4833, 4928, 5025, 5124, 5225, 5328, 5433, 5541, 5650, 5761,
        5875, 5991, 6109, 6230, 6352, 6478, 6605, 6736, 6869, 7004, 7142, 7283, 7427, 7573, 7723,
        7875, 8030, 8189, 8350, 8515, 8683, 8854, 9029, 9207, 9388, 9573, 9762, 9955, 10151, 10351,
        10555, 10764, 10976, 11192, 11413, 11638, 11868, 12102, 12341, 12584, 12832, 13085, 13343,
        13606, 13875, 14149, 14428, 14712, 15002, 15298, 15600, 15908, 16221, 16541, 16868, 17200,
        17539, 17885, 18238, 18598, 18965, 19339, 19720, 20109, 20506, 20910, 21323, 21743, 22172,
        22609, 23055, 23510, 23974, 24446, 24929, 25420, 25922, 26433, 26954, 27486, 28028, 28581,
        29144, 29719, 30305, 30903, 31513, 32134, 32767,
    ];
    let c: [i16; 513] = [
        32767, 32704, 32640, 32577, 32514, 32451, 32388, 32326, 32264, 32202, 32140, 32079, 32018,
        31957, 31896, 31835, 31775, 31715, 31655, 31596, 31536, 31477, 31418, 31359, 31301, 31242,
        31184, 31127, 31069, 31011, 30954, 30897, 30840, 30784, 30728, 30671, 30615, 30560, 30504,
        30449, 30394, 30339, 30284, 30229, 30175, 30121, 30067, 30013, 29959, 29906, 29853, 29800,
        29747, 29694, 29642, 29589, 29537, 29485, 29434, 29382, 29331, 29280, 29229, 29178, 29127,
        29077, 29026, 28976, 28926, 28876, 28827, 28777, 28728, 28679, 28630, 28581, 28533, 28484,
        28436, 28388, 28340, 28292, 28244, 28197, 28150, 28103, 28056, 28009, 27962, 27916, 27869,
        27823, 27777, 27731, 27685, 27640, 27594, 27549, 27504, 27459, 27414, 27369, 27324, 27280,
        27236, 27192, 27148, 27104, 27060, 27016, 26973, 26930, 26887, 26844, 26801, 26758, 26715,
        26673, 26631, 26588, 26546, 26504, 26462, 26421, 26379, 26338, 26297, 26255, 26214, 26174,
        26133, 26092, 26052, 26011, 25971, 25931, 25891, 25851, 25811, 25771, 25732, 25693, 25653,
        25614, 25575, 25536, 25497, 25459, 25420, 25382, 25343, 25305, 25267, 25229, 25191, 25153,
        25116, 25078, 25041, 25003, 24966, 24929, 24892, 24855, 24818, 24782, 24745, 24709, 24672,
        24636, 24600, 24564, 24528, 24492, 24457, 24421, 24385, 24350, 24315, 24280, 24245, 24210,
        24175, 24140, 24105, 24071, 24036, 24002, 23967, 23933, 23899, 23865, 23831, 23797, 23764,
        23730, 23697, 23663, 23630, 23597, 23564, 23530, 23498, 23465, 23432, 23399, 23367, 23334,
        23302, 23269, 23237, 23205, 23173, 23141, 23109, 23077, 23046, 23014, 22982, 22951, 22920,
        22888, 22857, 22826, 22795, 22764, 22733, 22703, 22672, 22641, 22611, 22580, 22550, 22520,
        22490, 22459, 22429, 22399, 22370, 22340, 22310, 22280, 22251, 22221, 22192, 22163, 22134,
        22104, 22075, 22046, 22017, 21988, 21960, 21931, 21902, 21874, 21845, 21817, 21789, 21760,
        21732, 21704, 21676, 21648, 21620, 21592, 21565, 21537, 21509, 21482, 21454, 21427, 21400,
        21372, 21345, 21318, 21291, 21264, 21237, 21210, 21183, 21157, 21130, 21103, 21077, 21050,
        21024, 20998, 20972, 20945, 20919, 20893, 20867, 20841, 20815, 20790, 20764, 20738, 20713,
        20687, 20662, 20636, 20611, 20586, 20560, 20535, 20510, 20485, 20460, 20435, 20410, 20385,
        20361, 20336, 20311, 20287, 20262, 20238, 20214, 20189, 20165, 20141, 20117, 20092, 20068,
        20044, 20021, 19997, 19973, 19949, 19925, 19902, 19878, 19855, 19831, 19808, 19784, 19761,
        19738, 19715, 19692, 19668, 19645, 19622, 19600, 19577, 19554, 19531, 19508, 19486, 19463,
        19441, 19418, 19396, 19373, 19351, 19329, 19306, 19284, 19262, 19240, 19218, 19196, 19174,
        19152, 19130, 19108, 19087, 19065, 19043, 19022, 19000, 18979, 18957, 18936, 18915, 18893,
        18872, 18851, 18830, 18809, 18787, 18766, 18745, 18725, 18704, 18683, 18662, 18641, 18621,
        18600, 18579, 18559, 18538, 18518, 18497, 18477, 18457, 18437, 18416, 18396, 18376, 18356,
        18336, 18316, 18296, 18276, 18256, 18236, 18216, 18197, 18177, 18157, 18138, 18118, 18098,
        18079, 18059, 18040, 18021, 18001, 17982, 17963, 17944, 17924, 17905, 17886, 17867, 17848,
        17829, 17810, 17791, 17772, 17754, 17735, 17716, 17697, 17679, 17660, 17642, 17623, 17605,
        17586, 17568, 17549, 17531, 17513, 17494, 17476, 17458, 17440, 17422, 17404, 17386, 17368,
        17350, 17332, 17314, 17296, 17278, 17261, 17243, 17225, 17207, 17190, 17172, 17155, 17137,
        17120, 17102, 17085, 17067, 17050, 17033, 17015, 16998, 16981, 16964, 16947, 16930, 16913,
        16895, 16878, 16862, 16845, 16828, 16811, 16794, 16777, 16760, 16744, 16727, 16710, 16694,
        16677, 16661, 16644, 16628, 16611, 16595, 16578, 16562, 16546, 16529, 16513, 16497, 16481,
        16464, 16448, 16432, 16416, 16400, 16384,
    ];
    let mut z = vec![0i16; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_to_i32_2048_1152_3120_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &mut [i32]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(1152, 32);
    let mut z = vec![0i32; 3120];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_5120_16384_192_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(5120, 31);
    let b = samples_i8(16384, 32);
    let c = samples_f32(192, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 5120];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_6912_16384_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(6912, 31);
    let b = samples_i8(16384, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 6912];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_8960_16384_192_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(8960, 31);
    let b = samples_i8(16384, 32);
    let c = samples_f32(192, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8960];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_11008_16384_192_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(11008, 31);
    let b = samples_i8(16384, 32);
    let c = samples_f32(192, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 11008];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_13312_16384_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(13312, 31);
    let b = samples_i8(16384, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 13312];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_8192_16400_1024_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(8192, 31);
    let b = samples_i8(16400, 32);
    let c = samples_f32(1024, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8192];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_8576_16400_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(8576, 31);
    let b = samples_i8(16400, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 8576];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_3072_32768_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(3072, 31);
    let b = samples_i8(32768, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3072];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_3584_32768_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(3584, 31);
    let b = samples_i8(32768, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 3584];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_4096_18432_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(4096, 31);
    let b = samples_i8(18432, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4096];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_4608_20480_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(4608, 31);
    let b = samples_i8(20480, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 4608];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_5120_24576_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(5120, 31);
    let b = samples_i8(24576, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 5120];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_6144_17408_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(6144, 31);
    let b = samples_i8(17408, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 6144];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_u8_i8_f32_to_f32_6912_18432_128_1_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[i8], &[f32], &mut [f32]),
) {
    let mut a = samples_u8(6912, 31);
    let b = samples_i8(18432, 32);
    let c = samples_f32(128, 33);
    let mut z = vec![0.0f32; 1];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 6912];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_u8_u8_16384_8192_1024_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [u8], &mut [u8]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u8; 8192];
    let mut v = vec![0u8; 1024];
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
        digest_u8(&v, digest_u8(&z, 14695981039346656037u64)),
    );
}
fn run_f32_to_u8_u8_16384_8192_512_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [u8], &mut [u8]),
) {
    let mut a = samples_f32(16384, 31);
    let mut z = vec![0u8; 8192];
    let mut v = vec![0u8; 512];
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
        digest_u8(&v, digest_u8(&z, 14695981039346656037u64)),
    );
}
fn run_i8_i8_i32_to_i16_2048_512_256_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i32], &mut [i16]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(512, 32);
    let c: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
    let mut z = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i8_i8_i32_to_i8_i16_2048_2048_256_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i32], &mut [i8], &mut [i16]),
) {
    let mut a = samples_i8(2048, 31);
    let b = samples_i8(2048, 32);
    let c: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
    let mut z = vec![0i8; 1024];
    let mut v = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&v, digest_i8(&z, 14695981039346656037u64)),
    );
}
fn run_i8_i8_i32_to_i8_i16_1024_2048_256_1024_16_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i32], &mut [i8], &mut [i16]),
) {
    let mut a = samples_i8(1024, 31);
    let b = samples_i8(2048, 32);
    let c: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
    let mut z = vec![0i8; 1024];
    let mut v = vec![0i16; 16];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&v, digest_i8(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i8_i32_to_i16_2048_512_256_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &[i32], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(512, 32);
    let c: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
    let mut z = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i16_i8_i32_to_i16_i16_2048_2048_256_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &[i32], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b = samples_i8(2048, 32);
    let c: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
    let mut z = vec![0i16; 1024];
    let mut v = vec![0i16; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i8_i32_to_i16_i16_1024_2048_256_1024_16_1024(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i8], &[i32], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(1024, 31);
    let b = samples_i8(2048, 32);
    let c: [i32; 256] = [
        32768, 33451, 34133, 34813, 35492, 36169, 36843, 37513, 38179, 38841, 39498, 40149, 40793,
        41432, 42063, 42687, 43303, 43911, 44511, 45101, 45682, 46254, 46816, 47369, 47911, 48442,
        48964, 49474, 49974, 50463, 50941, 51408, 51865, 52310, 52744, 53168, 53581, 53982, 54374,
        54754, 55124, 55484, 55834, 56173, 56502, 56822, 57132, 57433, 57724, 58006, 58279, 58544,
        58800, 59048, 59287, 59519, 59743, 59959, 60168, 60370, 60565, 60753, 60934, 61109, 61278,
        61441, 61598, 61750, 61896, 62036, 62172, 62302, 62428, 62549, 62666, 62778, 62886, 62990,
        63090, 63186, 63279, 63368, 63453, 63536, 63615, 63691, 63764, 63835, 63903, 63968, 64030,
        64090, 64148, 64203, 64257, 64308, 64357, 64405, 64450, 64494, 64535, 64576, 64614, 64651,
        64687, 64721, 64754, 64786, 64816, 64845, 64873, 64900, 64925, 64950, 64974, 64997, 65018,
        65039, 65060, 65079, 65097, 65115, 65132, 65149, 65164, 65179, 65194, 65208, 65221, 65234,
        65246, 65258, 65269, 65280, 65291, 65300, 65310, 65319, 65328, 65337, 65345, 65352, 65360,
        65367, 65374, 65381, 65387, 65393, 65399, 65404, 65410, 65415, 65420, 65425, 65429, 65433,
        65438, 65442, 65445, 65449, 65453, 65456, 65459, 65462, 65465, 65468, 65471, 65474, 65476,
        65479, 65481, 65483, 65485, 65488, 65489, 65491, 65493, 65495, 65497, 65498, 65500, 65501,
        65503, 65504, 65505, 65507, 65508, 65509, 65510, 65511, 65512, 65513, 65514, 65515, 65516,
        65517, 65517, 65518, 65519, 65520, 65520, 65521, 65522, 65522, 65523, 65523, 65524, 65524,
        65525, 65525, 65526, 65526, 65526, 65527, 65527, 65528, 65528, 65528, 65529, 65529, 65529,
        65529, 65530, 65530, 65530, 65530, 65531, 65531, 65531, 65531, 65531, 65532, 65532, 65532,
        65532, 65532, 65532, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65533, 65534, 65534,
        65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534, 65534,
    ];
    let mut z = vec![0i16; 1024];
    let mut v = vec![0i16; 16];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_f32_f32_f32_to_f32_f32_2048_2048_257_1024_1024_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(2048, 31);
    let b = samples_f32(2048, 32);
    let c: [f32; 257] = [
        0.000000000,
        0.015623729,
        0.031239831,
        0.046840698,
        0.062418747,
        0.077966441,
        0.093476304,
        0.108940930,
        0.124353002,
        0.139705303,
        0.154990730,
        0.170202308,
        0.185333200,
        0.200376719,
        0.215326340,
        0.230175711,
        0.244918662,
        0.259549215,
        0.274061589,
        0.288450213,
        0.302709729,
        0.316835001,
        0.330821117,
        0.344663398,
        0.358357398,
        0.371898910,
        0.385283966,
        0.398508842,
        0.411570056,
        0.424464368,
        0.437188785,
        0.449740552,
        0.462117157,
        0.474316325,
        0.486336017,
        0.498174426,
        0.509829974,
        0.521301305,
        0.532587286,
        0.543686996,
        0.554599722,
        0.565324958,
        0.575862391,
        0.586211902,
        0.596373555,
        0.606347593,
        0.616134427,
        0.625734636,
        0.635148952,
        0.644378261,
        0.653423588,
        0.662286096,
        0.670967074,
        0.679467935,
        0.687790205,
        0.695935517,
        0.703905604,
        0.711702294,
        0.719327501,
        0.726783220,
        0.734071520,
        0.741194537,
        0.748154470,
        0.754953575,
        0.761594156,
        0.768078563,
        0.774409187,
        0.780588452,
        0.786618812,
        0.792502746,
        0.798242755,
        0.803841353,
        0.809301070,
        0.814624443,
        0.819814012,
        0.824872321,
        0.829801910,
        0.834605315,
        0.839285062,
        0.843843670,
        0.848283640,
        0.852607461,
        0.856817601,
        0.860916511,
        0.864906618,
        0.868790325,
        0.872570011,
        0.876248029,
        0.879826700,
        0.883308319,
        0.886695149,
        0.889989423,
        0.893193340,
        0.896309067,
        0.899338735,
        0.902284443,
        0.905148254,
        0.907932195,
        0.910638259,
        0.913268402,
        0.915824544,
        0.918308568,
        0.920722322,
        0.923067616,
        0.925346225,
        0.927559888,
        0.929710307,
        0.931799149,
        0.933828043,
        0.935798587,
        0.937712339,
        0.939570826,
        0.941375538,
        0.943127934,
        0.944829436,
        0.946481434,
        0.948085286,
        0.949642317,
        0.951153820,
        0.952621057,
        0.954045260,
        0.955427629,
        0.956769334,
        0.958071518,
        0.959335293,
        0.960561744,
        0.961751926,
        0.962906871,
        0.964027580,
        0.965115031,
        0.966170173,
        0.967193935,
        0.968187217,
        0.969150896,
        0.970085827,
        0.970992841,
        0.971872746,
        0.972726329,
        0.973554356,
        0.974357571,
        0.975136698,
        0.975892441,
        0.976625484,
        0.977336493,
        0.978026115,
        0.978694978,
        0.979343695,
        0.979972859,
        0.980583047,
        0.981174821,
        0.981748725,
        0.982305290,
        0.982845029,
        0.983368443,
        0.983876017,
        0.984368222,
        0.984845517,
        0.985308347,
        0.985757143,
        0.986192324,
        0.986614298,
        0.987023461,
        0.987420196,
        0.987804876,
        0.988177862,
        0.988539507,
        0.988890151,
        0.989230124,
        0.989559749,
        0.989879336,
        0.990189189,
        0.990489600,
        0.990780856,
        0.991063231,
        0.991336996,
        0.991602409,
        0.991859725,
        0.992109186,
        0.992351033,
        0.992585494,
        0.992812795,
        0.993033152,
        0.993246775,
        0.993453870,
        0.993654634,
        0.993849260,
        0.994037935,
        0.994220838,
        0.994398146,
        0.994570029,
        0.994736652,
        0.994898175,
        0.995054754,
        0.995206538,
        0.995353675,
        0.995496305,
        0.995634567,
        0.995768593,
        0.995898513,
        0.996024452,
        0.996146531,
        0.996264868,
        0.996379578,
        0.996490771,
        0.996598555,
        0.996703034,
        0.996804309,
        0.996902478,
        0.996997635,
        0.997089874,
        0.997179283,
        0.997265949,
        0.997349955,
        0.997431384,
        0.997510313,
        0.997586821,
        0.997660979,
        0.997732862,
        0.997802538,
        0.997870075,
        0.997935538,
        0.997998991,
        0.998060496,
        0.998120112,
        0.998177898,
        0.998233908,
        0.998288199,
        0.998340822,
        0.998391828,
        0.998441268,
        0.998489189,
        0.998535637,
        0.998580659,
        0.998624298,
        0.998666595,
        0.998707593,
        0.998747332,
        0.998785849,
        0.998823182,
        0.998859369,
        0.998894443,
        0.998928439,
        0.998961390,
        0.998993329,
        0.999024286,
        0.999054291,
        0.999083374,
        0.999111563,
        0.999138886,
        0.999165368,
        0.999191037,
        0.999215916,
        0.999240031,
        0.999263404,
        0.999286059,
        0.999308017,
        0.999329300,
    ];
    let mut z = vec![0.0f32; 1024];
    let mut v = vec![0.0f32; 1024];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f32_f32_f32_to_f32_f32_1024_2048_257_1024_16_1024(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(1024, 31);
    let b = samples_f32(2048, 32);
    let c: [f32; 257] = [
        0.000000000,
        0.015623729,
        0.031239831,
        0.046840698,
        0.062418747,
        0.077966441,
        0.093476304,
        0.108940930,
        0.124353002,
        0.139705303,
        0.154990730,
        0.170202308,
        0.185333200,
        0.200376719,
        0.215326340,
        0.230175711,
        0.244918662,
        0.259549215,
        0.274061589,
        0.288450213,
        0.302709729,
        0.316835001,
        0.330821117,
        0.344663398,
        0.358357398,
        0.371898910,
        0.385283966,
        0.398508842,
        0.411570056,
        0.424464368,
        0.437188785,
        0.449740552,
        0.462117157,
        0.474316325,
        0.486336017,
        0.498174426,
        0.509829974,
        0.521301305,
        0.532587286,
        0.543686996,
        0.554599722,
        0.565324958,
        0.575862391,
        0.586211902,
        0.596373555,
        0.606347593,
        0.616134427,
        0.625734636,
        0.635148952,
        0.644378261,
        0.653423588,
        0.662286096,
        0.670967074,
        0.679467935,
        0.687790205,
        0.695935517,
        0.703905604,
        0.711702294,
        0.719327501,
        0.726783220,
        0.734071520,
        0.741194537,
        0.748154470,
        0.754953575,
        0.761594156,
        0.768078563,
        0.774409187,
        0.780588452,
        0.786618812,
        0.792502746,
        0.798242755,
        0.803841353,
        0.809301070,
        0.814624443,
        0.819814012,
        0.824872321,
        0.829801910,
        0.834605315,
        0.839285062,
        0.843843670,
        0.848283640,
        0.852607461,
        0.856817601,
        0.860916511,
        0.864906618,
        0.868790325,
        0.872570011,
        0.876248029,
        0.879826700,
        0.883308319,
        0.886695149,
        0.889989423,
        0.893193340,
        0.896309067,
        0.899338735,
        0.902284443,
        0.905148254,
        0.907932195,
        0.910638259,
        0.913268402,
        0.915824544,
        0.918308568,
        0.920722322,
        0.923067616,
        0.925346225,
        0.927559888,
        0.929710307,
        0.931799149,
        0.933828043,
        0.935798587,
        0.937712339,
        0.939570826,
        0.941375538,
        0.943127934,
        0.944829436,
        0.946481434,
        0.948085286,
        0.949642317,
        0.951153820,
        0.952621057,
        0.954045260,
        0.955427629,
        0.956769334,
        0.958071518,
        0.959335293,
        0.960561744,
        0.961751926,
        0.962906871,
        0.964027580,
        0.965115031,
        0.966170173,
        0.967193935,
        0.968187217,
        0.969150896,
        0.970085827,
        0.970992841,
        0.971872746,
        0.972726329,
        0.973554356,
        0.974357571,
        0.975136698,
        0.975892441,
        0.976625484,
        0.977336493,
        0.978026115,
        0.978694978,
        0.979343695,
        0.979972859,
        0.980583047,
        0.981174821,
        0.981748725,
        0.982305290,
        0.982845029,
        0.983368443,
        0.983876017,
        0.984368222,
        0.984845517,
        0.985308347,
        0.985757143,
        0.986192324,
        0.986614298,
        0.987023461,
        0.987420196,
        0.987804876,
        0.988177862,
        0.988539507,
        0.988890151,
        0.989230124,
        0.989559749,
        0.989879336,
        0.990189189,
        0.990489600,
        0.990780856,
        0.991063231,
        0.991336996,
        0.991602409,
        0.991859725,
        0.992109186,
        0.992351033,
        0.992585494,
        0.992812795,
        0.993033152,
        0.993246775,
        0.993453870,
        0.993654634,
        0.993849260,
        0.994037935,
        0.994220838,
        0.994398146,
        0.994570029,
        0.994736652,
        0.994898175,
        0.995054754,
        0.995206538,
        0.995353675,
        0.995496305,
        0.995634567,
        0.995768593,
        0.995898513,
        0.996024452,
        0.996146531,
        0.996264868,
        0.996379578,
        0.996490771,
        0.996598555,
        0.996703034,
        0.996804309,
        0.996902478,
        0.996997635,
        0.997089874,
        0.997179283,
        0.997265949,
        0.997349955,
        0.997431384,
        0.997510313,
        0.997586821,
        0.997660979,
        0.997732862,
        0.997802538,
        0.997870075,
        0.997935538,
        0.997998991,
        0.998060496,
        0.998120112,
        0.998177898,
        0.998233908,
        0.998288199,
        0.998340822,
        0.998391828,
        0.998441268,
        0.998489189,
        0.998535637,
        0.998580659,
        0.998624298,
        0.998666595,
        0.998707593,
        0.998747332,
        0.998785849,
        0.998823182,
        0.998859369,
        0.998894443,
        0.998928439,
        0.998961390,
        0.998993329,
        0.999024286,
        0.999054291,
        0.999083374,
        0.999111563,
        0.999138886,
        0.999165368,
        0.999191037,
        0.999215916,
        0.999240031,
        0.999263404,
        0.999286059,
        0.999308017,
        0.999329300,
    ];
    let mut z = vec![0.0f32; 1024];
    let mut v = vec![0.0f32; 16];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 1024,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i8_i8_i8_to_i8_i8_512_512_16896_512_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i8], &mut [i8], &mut [i8]),
) {
    let mut a = samples_i8(512, 31);
    let b = samples_i8(512, 32);
    let c = samples_i8(16896, 33);
    let mut z = vec![0i8; 512];
    let mut v = vec![0i8; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 512];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i8(&v, digest_i8(&z, 14695981039346656037u64)),
    );
}
fn run_i8_i8_i16_to_i8_i16_512_512_16896_512_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[i8], &[i16], &mut [i8], &mut [i16]),
) {
    let mut a = samples_i8(512, 31);
    let b = samples_i8(512, 32);
    let mut c = samples_i16(16896, 33);
    let mut z = vec![0i8; 512];
    let mut v = vec![0i16; 16384];
    for x in &mut c[16384..] {
        *x >>= 6;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 512];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&v, digest_i8(&z, 14695981039346656037u64)),
    );
}
fn run_f32_f32_f32_to_f32_f32_512_512_16896_512_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(512, 31);
    let b = samples_f32(512, 32);
    let c = samples_f32(16896, 33);
    let mut z = vec![0.0f32; 512];
    let mut v = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 512];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i16_to_i16_i16_16384_88_32768_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(16384, 31);
    let b: [i16; 88] = [
        32767, 0, 30273, 12539, 23170, 23170, 12539, 30273, 0, 32767, -12540, 30273, -23171, 23170,
        -30274, 12539, -32768, 0, -30274, -12540, -23171, -23171, -12540, -30274, 16384, -16384,
        16384, 16384, 13188, -16069, 19580, 16069, 10114, -15137, 22654, 15137, 7282, -13623,
        25486, 13623, 4799, -11585, 27969, 11585, 2761, -9102, 30007, 9102, 1247, -6270, 31521,
        6270, 315, -3196, 32453, 3196, 0, 0, 32767, 0, 315, 3196, 32453, -3196, 1247, 6270, 31521,
        -6270, 2761, 9102, 30007, -9102, 4799, 11585, 27969, -11585, 7282, 13623, 25486, -13623,
        10114, 15137, 22654, -15137, 13188, 16069, 19580, -16069,
    ];
    let mut z = vec![0i16; 32768];
    let mut v = vec![0i16; 16384];
    if name != "radix2_q15" && name != "radix2_q31" {
        for x in &mut a {
            *x >>= 1;
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i16(&v, digest_i16(&z, 14695981039346656037u64)),
    );
}
fn run_i32_i32_to_i32_i32_16384_88_32768_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b: [i32; 88] = [
        2147483647,
        0,
        1984016188,
        821806413,
        1518500249,
        1518500249,
        821806413,
        1984016188,
        0,
        2147483647,
        -821806414,
        1984016188,
        -1518500250,
        1518500249,
        -1984016189,
        821806413,
        -2147483648,
        0,
        -1984016189,
        -821806414,
        -1518500250,
        -1518500250,
        -821806414,
        -1984016189,
        1073741824,
        -1073741824,
        1073741824,
        1073741824,
        864265186,
        -1053110176,
        1283218462,
        1053110176,
        662838617,
        -992008094,
        1484645031,
        992008094,
        477202829,
        -892783698,
        1670280819,
        892783698,
        314491699,
        -759250125,
        1832991949,
        759250125,
        180958126,
        -596538995,
        1966525522,
        596538995,
        81733730,
        -410903207,
        2065749918,
        410903207,
        20631648,
        -209476638,
        2126852000,
        209476638,
        0,
        0,
        2147483647,
        0,
        20631648,
        209476638,
        2126852000,
        -209476638,
        81733730,
        410903207,
        2065749918,
        -410903207,
        180958126,
        596538995,
        1966525522,
        -596538995,
        314491699,
        759250125,
        1832991949,
        -759250125,
        477202829,
        892783698,
        1670280819,
        -892783698,
        662838617,
        992008094,
        1484645031,
        -992008094,
        864265186,
        1053110176,
        1283218462,
        -1053110176,
    ];
    let mut z = vec![0i32; 32768];
    let mut v = vec![0i32; 16384];
    if name != "radix2_q15" && name != "radix2_q31" {
        for x in &mut a {
            *x >>= 1;
        }
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_i32(&v, digest_i32(&z, 14695981039346656037u64)),
    );
}
fn run_f32_f32_to_f32_f32_16384_56_16384_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b: [f32; 56] = [
        1.0,
        0.0,
        0.9238795325112867,
        0.3826834323650898,
        0.7071067811865476,
        0.7071067811865475,
        0.38268343236508984,
        0.9238795325112867,
        0.0,
        1.0,
        -0.3826834323650897,
        0.9238795325112867,
        -0.7071067811865475,
        0.7071067811865476,
        -0.9238795325112867,
        0.3826834323650899,
        -1.0,
        0.0,
        -0.9238795325112868,
        -0.38268343236508967,
        -0.7071067811865477,
        -0.7071067811865475,
        -0.38268343236509034,
        -0.9238795325112865,
        0.0,
        1.0,
        0.19509032201612825,
        0.9807852804032304,
        0.3826834323650898,
        0.9238795325112867,
        0.5555702330196022,
        0.8314696123025452,
        0.7071067811865475,
        0.7071067811865476,
        0.8314696123025452,
        0.5555702330196023,
        0.9238795325112867,
        0.38268343236508984,
        0.9807852804032304,
        0.19509032201612833,
        1.0,
        0.0,
        0.9807852804032304,
        -0.1950903220161282,
        0.9238795325112867,
        -0.3826834323650897,
        0.8314696123025455,
        -0.555570233019602,
        0.7071067811865476,
        -0.7071067811865475,
        0.5555702330196022,
        -0.8314696123025453,
        0.3826834323650899,
        -0.9238795325112867,
        0.1950903220161286,
        -0.9807852804032304,
    ];
    let mut z = vec![0.0f32; 16384];
    let mut v = vec![0.0f32; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f64_f64_to_f64_f64_16384_56_16384_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &[f64], &mut [f64], &mut [f64]),
) {
    let mut a = samples_f64(16384, 31);
    let b: [f64; 56] = [
        1.0,
        0.0,
        0.9238795325112867,
        0.3826834323650898,
        0.7071067811865476,
        0.7071067811865475,
        0.38268343236508984,
        0.9238795325112867,
        0.0,
        1.0,
        -0.3826834323650897,
        0.9238795325112867,
        -0.7071067811865475,
        0.7071067811865476,
        -0.9238795325112867,
        0.3826834323650899,
        -1.0,
        0.0,
        -0.9238795325112868,
        -0.38268343236508967,
        -0.7071067811865477,
        -0.7071067811865475,
        -0.38268343236509034,
        -0.9238795325112865,
        0.0,
        1.0,
        0.19509032201612825,
        0.9807852804032304,
        0.3826834323650898,
        0.9238795325112867,
        0.5555702330196022,
        0.8314696123025452,
        0.7071067811865475,
        0.7071067811865476,
        0.8314696123025452,
        0.5555702330196023,
        0.9238795325112867,
        0.38268343236508984,
        0.9807852804032304,
        0.19509032201612833,
        1.0,
        0.0,
        0.9807852804032304,
        -0.1950903220161282,
        0.9238795325112867,
        -0.3826834323650897,
        0.8314696123025455,
        -0.555570233019602,
        0.7071067811865476,
        -0.7071067811865475,
        0.5555702330196022,
        -0.8314696123025453,
        0.3826834323650899,
        -0.9238795325112867,
        0.1950903220161286,
        -0.9807852804032304,
    ];
    let mut z = vec![0.0f64; 16384];
    let mut v = vec![0.0f64; 16384];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
        elapsed,
        digest_f64(&v, digest_f64(&z, 14695981039346656037u64)),
    );
}
fn run_f32_to_f32_f32_768_768_24_768(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [f32]),
) {
    let mut a = samples_f32(768, 31);
    let mut z = vec![0.0f32; 768];
    let mut v = vec![0.0f32; 24];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 768];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 768,
        elapsed,
        digest_f32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_f64_to_f64_f64_768_768_24_768(
    name: &str,
    rounds: u64,
    work: fn(&[f64], &mut [f64], &mut [f64]),
) {
    let mut a = samples_f64(768, 31);
    let mut z = vec![0.0f64; 768];
    let mut v = vec![0.0f64; 24];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 768];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 768,
        elapsed,
        digest_f64(&v, digest_f64(&z, 14695981039346656037u64)),
    );
}
fn run_i32_i32_to_i32_16384_5_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &mut [i32]),
) {
    let mut a = samples_i32(16384, 31);
    let b = samples_i32(5, 32);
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
fn run_i32_to_i32_i32_65_64_1_64(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &mut [i32], &mut [i32]),
) {
    let mut a = samples_i32(65, 31);
    let mut z = vec![0i32; 64];
    let mut v = vec![0i32; 1];
    a[0] = 1610612736;
    for x in &mut a[1..] {
        *x >>= 8;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[1] = a[1 + r as usize % 64];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 64,
        elapsed,
        digest_i32(&v, digest_i32(&z, 14695981039346656037u64)),
    );
}
fn run_i16_i16_i64_to_i16_i16_i16_2055_2048_64_2048_2048_8_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &[i64], &mut [i16], &mut [i16], &mut [i16]),
) {
    let mut a = samples_i16(2055, 31);
    let b = samples_i16(2048, 32);
    let c: [i64; 64] = [
        32513, 32017, 31536, 31068, 30615, 30174, 29746, 29330, 28926, 28532, 28149, 27776, 27413,
        27060, 26715, 26379, 26051, 25731, 25420, 25115, 24818, 24528, 24244, 23967, 23696, 23431,
        23172, 22919, 22671, 22429, 22192, 21959, 21732, 21509, 21290, 21076, 20867, 20661, 20460,
        20262, 20068, 19878, 19691, 19508, 19328, 19152, 18978, 18808, 18641, 18477, 18315, 18157,
        18001, 17848, 17697, 17549, 17403, 17260, 17119, 16980, 16844, 16710, 16578, 16448,
    ];
    let mut z = vec![0i16; 2048];
    let mut v = vec![0i16; 2048];
    let mut w = vec![0i16; 8];
    a[..7].fill(0);
    for i in 7..a.len() {
        a[i] = a[i] >> 3;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[7] = a[7 + r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i16(&w, digest_i16(&v, digest_i16(&z, 14695981039346656037u64))),
    );
}
fn run_i32_i32_i64_to_i32_i32_i32_2055_2048_64_2048_2048_8_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &[i64], &mut [i32], &mut [i32], &mut [i32]),
) {
    let mut a = samples_i32(2055, 31);
    let b = samples_i32(2048, 32);
    let c: [i64; 64] = [
        2130836487, 2098304633, 2066751180, 2036132644, 2006408079, 1977538898, 1949488701,
        1922223125, 1895709703, 1869917734, 1844818167, 1820383489, 1796587627, 1773405851,
        1750814693, 1728791867, 1707316192, 1686367527, 1665926708, 1645975490, 1626496490,
        1607473140, 1588889635, 1570730896, 1552982525, 1535630765, 1518662469, 1502065065,
        1485826524, 1469935331, 1454380460, 1439151345, 1424237859, 1409630292, 1395319324,
        1381296014, 1367551775, 1354078359, 1340867838, 1327912593, 1315205296, 1302738895,
        1290506605, 1278501892, 1266718465, 1255150260, 1243791434, 1232636354, 1221679586,
        1210915889, 1200340204, 1189947649, 1179733506, 1169693221, 1159822392, 1150116765,
        1140572227, 1131184802, 1121950640, 1112866020, 1103927337, 1095131103, 1086473940,
        1077952576,
    ];
    let mut z = vec![0i32; 2048];
    let mut v = vec![0i32; 2048];
    let mut w = vec![0i32; 8];
    a[..7].fill(0);
    for i in 7..a.len() {
        a[i] = (a[i] >> 19) * 65536;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[7] = a[7 + r as usize % 1024];
        std::hint::black_box(work)(&a, &b, &c, &mut z, &mut v, &mut w);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i32(&w, digest_i32(&v, digest_i32(&z, 14695981039346656037u64))),
    );
}
fn run_i16_i16_i64_to_i16_2048_176_32_256_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i16], &[i16], &[i64], &mut [i16]),
) {
    let mut a = samples_i16(2048, 31);
    let b: [i16; 176] = [
        32767, 0, 30273, 12539, 23170, 23170, 12539, 30273, 0, 32767, -12540, 30273, -23171, 23170,
        -30274, 12539, -32768, 0, -30274, -12540, -23171, -23171, -12540, -30274, 16384, -16384,
        16384, 16384, 13188, -16069, 19580, 16069, 10114, -15137, 22654, 15137, 7282, -13623,
        25486, 13623, 4799, -11585, 27969, 11585, 2761, -9102, 30007, 9102, 1247, -6270, 31521,
        6270, 315, -3196, 32453, 3196, 0, 0, 32767, 0, 315, 3196, 32453, -3196, 1247, 6270, 31521,
        -6270, 2761, 9102, 30007, -9102, 4799, 11585, 27969, -11585, 7282, 13623, 25486, -13623,
        10114, 15137, 22654, -15137, 13188, 16069, 19580, -16069, 0, 157, 624, 1381, 2399, 3641,
        5057, 6594, 8192, 9790, 11327, 12743, 13985, 15003, 15760, 16227, 16384, 16227, 15760,
        15003, 13985, 12743, 11327, 9790, 8192, 6594, 5057, 3641, 2399, 1381, 624, 157, 8192,
        16384, 8192, 8192, 16384, 8192, 8192, 16384, 8192, 8192, 16384, 8192, 8192, 16384, 8192,
        8192, 16384, 8192, 8192, 16384, 8192, 8192, 16384, 8192, 8192, 8192, 8192, 8192, 8192,
        8192, 8192, 8192, 8035, 6811, 4551, 1598, -1598, -4551, -6811, -8035, 7568, 3135, -3135,
        -7568, -7568, -3135, 3135, 7568, 6811, -1598, -8035, -4551, 4551, 8035, 1598, -6811,
    ];
    let c: [i64; 32] = [
        536870912, 506166750, 480191942, 457845052, 438353264, 421156193, 405836263, 392075079,
        379625062, 368290407, 357913941, 348367849, 339546978, 331363921, 323745341, 316629190,
        309962566, 303700050, 297802400, 292235509, 286969573, 281978417, 277238947, 272730696,
        268435456, 264336964, 260420644, 256673389, 253083375, 249639903, 246333269, 243154642,
    ];
    let mut z = vec![0i16; 256];
    for i in 0..64 {
        a[i * 32 + 31] = 32767;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i16(&z, 14695981039346656037u64),
    );
}
fn run_i32_i32_i64_to_i32_2048_176_32_256_2048(
    name: &str,
    rounds: u64,
    work: fn(&[i32], &[i32], &[i64], &mut [i32]),
) {
    let mut a = samples_i32(2048, 31);
    let b: [i32; 176] = [
        2147483647,
        0,
        1984016188,
        821806413,
        1518500249,
        1518500249,
        821806413,
        1984016188,
        0,
        2147483647,
        -821806414,
        1984016188,
        -1518500250,
        1518500249,
        -1984016189,
        821806413,
        -2147483648,
        0,
        -1984016189,
        -821806414,
        -1518500250,
        -1518500250,
        -821806414,
        -1984016189,
        1073741824,
        -1073741824,
        1073741824,
        1073741824,
        864265186,
        -1053110176,
        1283218462,
        1053110176,
        662838617,
        -992008094,
        1484645031,
        992008094,
        477202829,
        -892783698,
        1670280819,
        892783698,
        314491699,
        -759250125,
        1832991949,
        759250125,
        180958126,
        -596538995,
        1966525522,
        596538995,
        81733730,
        -410903207,
        2065749918,
        410903207,
        20631648,
        -209476638,
        2126852000,
        209476638,
        0,
        0,
        2147483647,
        0,
        20631648,
        209476638,
        2126852000,
        -209476638,
        81733730,
        410903207,
        2065749918,
        -410903207,
        180958126,
        596538995,
        1966525522,
        -596538995,
        314491699,
        759250125,
        1832991949,
        -759250125,
        477202829,
        892783698,
        1670280819,
        -892783698,
        662838617,
        992008094,
        1484645031,
        -992008094,
        864265186,
        1053110176,
        1283218462,
        -1053110176,
        0,
        10315824,
        40866865,
        90479063,
        157245850,
        238601414,
        331419309,
        432132593,
        536870912,
        641609231,
        742322515,
        835140410,
        916495974,
        983262761,
        1032874959,
        1063426000,
        1073741824,
        1063426000,
        1032874959,
        983262761,
        916495974,
        835140410,
        742322515,
        641609231,
        536870912,
        432132593,
        331419309,
        238601414,
        157245850,
        90479063,
        40866865,
        10315824,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        1073741824,
        536870912,
        536870912,
        536870912,
        536870912,
        536870912,
        536870912,
        536870912,
        536870912,
        536870912,
        526555088,
        446391849,
        298269498,
        104738319,
        -104738319,
        -298269498,
        -446391849,
        -526555088,
        496004047,
        205451603,
        -205451603,
        -496004047,
        -496004047,
        -205451603,
        205451603,
        496004047,
        446391849,
        -104738319,
        -526555088,
        -298269498,
        298269498,
        526555088,
        104738319,
        -446391849,
    ];
    let c: [i64; 32] = [
        536870912, 506166750, 480191942, 457845052, 438353264, 421156193, 405836263, 392075079,
        379625062, 368290407, 357913941, 348367849, 339546978, 331363921, 323745341, 316629190,
        309962566, 303700050, 297802400, 292235509, 286969573, 281978417, 277238947, 272730696,
        268435456, 264336964, 260420644, 256673389, 253083375, 249639903, 246333269, 243154642,
    ];
    let mut z = vec![0i32; 256];
    for i in 0..64 {
        a[i * 32 + 31] = 2147483647;
    }
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &c, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_i32(&z, 14695981039346656037u64),
    );
}
fn run_f32_to_f32_u32_18432_2048_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &mut [f32], &mut [u32]),
) {
    let mut a = samples_f32(18432, 31);
    let mut z = vec![0.0f32; 2048];
    let mut v = vec![0u32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 18432];
        std::hint::black_box(work)(&a, &mut z, &mut v);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_u32(&v, digest_f32(&z, 14695981039346656037u64)),
    );
}
fn run_u32_u32_to_u32_2048_2048_18432_2048(
    name: &str,
    rounds: u64,
    work: fn(&[u32], &[u32], &mut [u32]),
) {
    let mut a = samples_u32(2048, 31);
    let b = samples_u32(2048, 32);
    let mut z = vec![0u32; 18432];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 2048];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_u32(&z, 14695981039346656037u64),
    );
}
fn run_u8_u8_to_u8_16384_256_16384_16384(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[u8], &mut [u8]),
) {
    let mut a = samples_u8(16384, 31);
    let b = samples_u8(256, 32);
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
fn run_i8_u16_to_i8_16384_1024_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[i8], &[u16], &mut [i8]),
) {
    let mut a = samples_i8(16384, 31);
    let b = samples_u16(1024, 32);
    let mut z = vec![0i8; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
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
fn run_u8_u16_to_u8_16384_1024_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[u8], &[u16], &mut [u8]),
) {
    let mut a = samples_u8(16384, 31);
    let b = samples_u16(1024, 32);
    let mut z = vec![0u8; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 4096,
        elapsed,
        digest_u8(&z, 14695981039346656037u64),
    );
}
fn run_f32_f32_to_f32_16384_1024_4096_4096(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(1024, 32);
    let mut z = vec![0.0f32; 4096];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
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
fn run_f32_f32_to_f32_16384_132_2048_2048(
    name: &str,
    rounds: u64,
    work: fn(&[f32], &[f32], &mut [f32]),
) {
    let mut a = samples_f32(16384, 31);
    let b = samples_f32(132, 32);
    let mut z = vec![0.0f32; 2048];
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        std::hint::black_box(work)(&a, &b, &mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 2048,
        elapsed,
        digest_f32(&z, 14695981039346656037u64),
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
fn shrink(x: i32) -> i32 {
    let high = ((x as i64 * 1610612736 + 1073741824) >> 31) as i32;
    (high >> 8) + i32::from((high & 255) > 127 + i32::from(high < 0))
}
fn shrink_wide(x: i64) -> i32 {
    ((((x * 24576) >> 22) + 1) >> 1) as i32
}
fn clip_unit(x: f32) -> f32 {
    x.clamp(-0.75, 0.75)
}
fn nibble(x: i8, pos: usize) -> i32 {
    let bits = ((x as i32) >> (4 * (pos % 2))) & 15;
    (bits ^ 8) - 8
}

#[inline(never)]
fn requant_fp32_i8(a: &[i32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let v: f32 = ((a[i]) as f32);
        let scaled = v * 0.0000000894069671630859375;
        let clipped = if scaled < -131.0 {
            -131.0
        } else if scaled > 124.0 {
            124.0
        } else {
            scaled
        };
        let rounded = (clipped).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y + 3) as i8);
    }
}
#[inline(never)]
fn requant_rndnu_i8(a: &[i32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let v: i64 = ((a[i]) as i64);
        let scaled = (v * 12582912 + 70368744177664) >> 47;
        let y = if scaled < -131 {
            -131
        } else if scaled > 124 {
            124
        } else {
            scaled
        };
        z[i] = ((y + 3) as i8);
    }
}
#[inline(never)]
fn range_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x < -85 {
            -85
        } else if x > 90 {
            90
        } else {
            x
        };
    }
}
#[inline(never)]
fn requant_fp32_u8(a: &[i32], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let v: f32 = ((a[i]) as f32);
        let scaled = v * 0.0000000894069671630859375;
        let clipped = if scaled < -129.0 {
            -129.0
        } else if scaled > 126.0 {
            126.0
        } else {
            scaled
        };
        let rounded = (clipped).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y + 129) as u8);
    }
}
#[inline(never)]
fn requant_rndnu_u8(a: &[i32], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let v: i64 = ((a[i]) as i64);
        let scaled = (v * 12582912 + 70368744177664) >> 47;
        let y = if scaled < -129 {
            -129
        } else if scaled > 126 {
            126
        } else {
            scaled
        };
        z[i] = ((y + 129) as u8);
    }
}
#[inline(never)]
fn range_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x < 42 {
            42
        } else if x > 218 {
            218
        } else {
            x
        };
    }
}
#[inline(never)]
fn quantized_mul_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat8(shrink((x + 3) * (y - 2)) + 4);
    }
}
#[inline(never)]
fn quantized_mul_i16(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat16(shrink(x * y));
    }
}
#[inline(never)]
fn max_pool_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 256 * 1024 + (i / 8 % 32) * 16 + i % 8;
        let mut value = -1.0f32;
        for y in 0usize..2 {
            for x_pos in 0usize..2 {
                let x = a[base + y * 512 + x_pos * 8];
                if x > value {
                    value = x
                }
            }
        }
        z[i] = clip_unit(value);
    }
}
#[inline(never)]
fn maximum_nine_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let mut best = -1.0f32;
        for j in 0usize..9 {
            let x = a[base + 16 * j];
            if x > best {
                best = x
            }
        }
        z[i] = clip_unit(best);
    }
}
#[inline(never)]
fn avg_pool_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 256 * 1024 + (i / 8 % 32) * 16 + i % 8;
        let mut value = 0.0f32;
        for y in 0usize..2 {
            for x_pos in 0usize..2 {
                let x = a[base + y * 512 + x_pos * 8];
                value += x;
            }
        }
        z[i] = clip_unit(value / 4.0);
    }
}
#[inline(never)]
fn average_nine_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let left = (a[base + 32] + a[base + 48]) + (a[base + 64] + a[base + 80]);
        let edge = (a[base] + a[base + 16]) + a[base + 128];
        let right = edge + (a[base + 96] + a[base + 112]);
        z[i] = clip_unit((left + right) * 0.1111111111111111);
    }
}
#[inline(never)]
fn max_pool_i16(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let base = i / 256 * 1024 + (i / 8 % 32) * 16 + i % 8;
        let mut value = -32768i16;
        for y in 0usize..2 {
            for x_pos in 0usize..2 {
                let x = a[base + y * 512 + x_pos * 8];
                if x > value {
                    value = x
                }
            }
        }
        let rounded = value;
        let clipped = if rounded < -24000 {
            -24000
        } else if rounded > 24000 {
            24000
        } else {
            rounded
        };
        z[i] = clipped;
    }
}
#[inline(never)]
fn avg_pool_i16(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let base = i / 256 * 1024 + (i / 8 % 32) * 16 + i % 8;
        let mut value = 0i32;
        for y in 0usize..2 {
            for x_pos in 0usize..2 {
                let x = a[base + y * 512 + x_pos * 8];
                value += ((x) as i32);
            }
        }
        let rounded = if value > 0 {
            (value + 2) / 4
        } else {
            (value - 2) / 4
        };
        let clipped = if rounded < -24000 {
            -24000
        } else if rounded > 24000 {
            24000
        } else {
            rounded
        };
        z[i] = ((clipped) as i16);
    }
}
#[inline(never)]
fn max_pool_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let base = i / 256 * 1024 + (i / 8 % 32) * 16 + i % 8;
        let mut value = -128i8;
        for y in 0usize..2 {
            for x_pos in 0usize..2 {
                let x = a[base + y * 512 + x_pos * 8];
                if x > value {
                    value = x
                }
            }
        }
        let rounded = value;
        let clipped = if rounded < -100 {
            -100
        } else if rounded > 100 {
            100
        } else {
            rounded
        };
        z[i] = clipped;
    }
}
#[inline(never)]
fn maximum_nine_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let mut best = -128i8;
        for j in 0usize..9 {
            let x = a[base + 16 * j];
            if x > best {
                best = x
            }
        }
        z[i] = if best < -85 {
            -85
        } else if best > 90 {
            90
        } else {
            best
        };
    }
}
#[inline(never)]
fn avg_pool_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let base = i / 256 * 1024 + (i / 8 % 32) * 16 + i % 8;
        let mut value = 0i32;
        for y in 0usize..2 {
            for x_pos in 0usize..2 {
                let x = a[base + y * 512 + x_pos * 8];
                value += ((x) as i32);
            }
        }
        let rounded = if value > 0 {
            (value + 2) / 4
        } else {
            (value - 2) / 4
        };
        let clipped = if rounded < -100 {
            -100
        } else if rounded > 100 {
            100
        } else {
            rounded
        };
        z[i] = ((clipped) as i8);
    }
}
#[inline(never)]
fn average_nine_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let mut sum = 0i32;
        for j in 0usize..9 {
            sum += ((a[base + 16 * j]) as i32);
        }
        let x: f32 = ((sum) as f32);
        let rounded = (x * 0.1111111111111111).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y + 0) as i8);
    }
}
#[inline(never)]
fn maximum_nine_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let mut best = 0u8;
        for j in 0usize..9 {
            let x = a[base + 16 * j];
            if x > best {
                best = x
            }
        }
        z[i] = if best < 42 {
            42
        } else if best > 218 {
            218
        } else {
            best
        };
    }
}
#[inline(never)]
fn average_nine_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let mut sum = -1152i32;
        for j in 0usize..9 {
            sum += ((a[base + 16 * j]) as i32);
        }
        let x: f32 = ((sum) as f32);
        let rounded = (x * 0.1111111111111111).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y + 128) as u8);
    }
}
#[inline(never)]
fn max_pool_2_clipped(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 32 + i % 16;
        let x = a[base];
        let y = a[base + 16];
        let best = if x > y { x } else { y };
        z[i] = clip_unit(best);
    }
}
#[inline(never)]
fn max_pool_2(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 32 + i % 16;
        let x = a[base];
        let y = a[base + 16];
        let best = if x > y { x } else { y };
        z[i] = best;
    }
}
#[inline(never)]
fn max_pool_3(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 48 + i % 16;
        let x = a[base];
        let y = a[base + 16];
        let best = if x > y { x } else { y };
        let third = a[base + 32];
        z[i] = if best > third { best } else { third };
    }
}
#[inline(never)]
fn convolve_s4(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..72 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + j / 24 * 144 + j % 24;
            let pos = channel * 72 + j;
            let x: i32 = ((a[src]) as i32);
            let y = nibble(b[pos / 2], pos);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn convolve_1x1_s4(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..8 {
            let src = pixel * 8 + j;
            let pos = channel * 8 + j;
            let x: i32 = ((a[src]) as i32);
            let y = nibble(b[pos / 2], pos);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn convolve_1_x_n_s4(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..40 {
            let src = pixel * 8 + j;
            let pos = channel * 40 + j;
            let x: i32 = ((a[src]) as i32);
            let y = nibble(b[pos / 2], pos);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn depthwise_conv_s4(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + (j / 3 * 18 + j % 3) * 8 + channel;
            let pos = j * 8 + channel;
            let x: i32 = ((a[src]) as i32);
            let y = nibble(b[pos / 2], pos);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn fully_connected_s4(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let pixel = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let src = pixel * 32 + j;
            let pos = channel * 32 + j;
            let x: i32 = ((a[src]) as i32);
            let y = nibble(b[pos / 2], pos);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn convolve_s8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..72 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + j / 24 * 144 + j % 24;
            let pos = channel * 72 + j;
            let x: i32 = ((a[src]) as i32);
            let y: i32 = ((b[pos]) as i32);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn convolve_1x1_s8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..8 {
            let src = pixel * 8 + j;
            let pos = channel * 8 + j;
            let x: i32 = ((a[src]) as i32);
            let y: i32 = ((b[pos]) as i32);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn convolve_1_x_n_s8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..40 {
            let src = pixel * 8 + j;
            let pos = channel * 40 + j;
            let x: i32 = ((a[src]) as i32);
            let y: i32 = ((b[pos]) as i32);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn depthwise_conv_s8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + (j / 3 * 18 + j % 3) * 8 + channel;
            let pos = j * 8 + channel;
            let x: i32 = ((a[src]) as i32);
            let y: i32 = ((b[pos]) as i32);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn fully_connected_s8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let pixel = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let src = pixel * 32 + j;
            let pos = channel * 32 + j;
            let x: i32 = ((a[src]) as i32);
            let y: i32 = ((b[pos]) as i32);
            sum += (x + 3) * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn convolve_s16(a: &[i16], b: &[i8], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i64;
        for j in 0usize..72 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + j / 24 * 144 + j % 24;
            let pos = channel * 72 + j;
            let x: i64 = ((a[src]) as i64);
            let y: i64 = ((b[pos]) as i64);
            sum += x * y;
        }
        z[i] = sat16(shrink_wide(sum));
    }
}
#[inline(never)]
fn depthwise_conv_s16(a: &[i16], b: &[i8], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0i64;
        for j in 0usize..9 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + (j / 3 * 18 + j % 3) * 8 + channel;
            let pos = j * 8 + channel;
            let x: i64 = ((a[src]) as i64);
            let y: i64 = ((b[pos]) as i64);
            sum += x * y;
        }
        z[i] = sat16(shrink_wide(sum));
    }
}
#[inline(never)]
fn fully_connected_s16(a: &[i16], b: &[i8], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let pixel = i / 16;
        let mut sum = 0i64;
        for j in 0usize..32 {
            let src = pixel * 32 + j;
            let pos = channel * 32 + j;
            let x: i64 = ((a[src]) as i64);
            let y: i64 = ((b[pos]) as i64);
            sum += x * y;
        }
        z[i] = sat16(shrink_wide(sum));
    }
}
#[inline(never)]
fn convolve_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for j in 0usize..72 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + j / 24 * 144 + j % 24;
            let pos = channel * 72 + j;
            sum += a[src] * b[pos];
        }
        z[i] = clip_unit(sum);
    }
}
#[inline(never)]
fn convolve_1x1_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for j in 0usize..8 {
            let src = pixel * 8 + j;
            let pos = channel * 8 + j;
            sum += a[src] * b[pos];
        }
        z[i] = clip_unit(sum);
    }
}
#[inline(never)]
fn convolve_1_x_n_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for j in 0usize..40 {
            let src = pixel * 8 + j;
            let pos = channel * 40 + j;
            sum += a[src] * b[pos];
        }
        z[i] = clip_unit(sum);
    }
}
#[inline(never)]
fn depthwise_conv_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for j in 0usize..9 {
            let start = (pixel / 16 * 18 + pixel % 16) * 8;
            let src = start + (j / 3 * 18 + j % 3) * 8 + channel;
            let pos = j * 8 + channel;
            sum += a[src] * b[pos];
        }
        z[i] = clip_unit(sum);
    }
}
#[inline(never)]
fn fully_connected_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let pixel = i / 16;
        let mut sum = 0.0f32;
        for j in 0usize..32 {
            let src = pixel * 32 + j;
            let pos = channel * 32 + j;
            sum += a[src] * b[pos];
        }
        z[i] = clip_unit(sum);
    }
}
#[inline(never)]
fn pack_filters(a: &[i8], z: &mut [i8]) {
    for block in 0usize..16 {
        for chunk in 0usize..8 {
            for lane in 0usize..4 {
                for j in 0usize..16 {
                    let row = block * 4 + lane;
                    let col = chunk * 16 + j;
                    let dst = ((block * 8 + chunk) * 4 + lane) * 16 + j;
                    z[dst] = if row < 63 && col < 123 {
                        a[row * 123 + col]
                    } else {
                        0
                    };
                }
            }
        }
    }
}
#[inline(never)]
fn pack_goi_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..16 {
        let base = tile * 520;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..64 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[channel * 64 + k];
            }
        }
    }
}
#[inline(never)]
fn pack_gio_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..16 {
        let base = tile * 520;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..64 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[k * 128 + channel];
            }
        }
    }
}
#[inline(never)]
fn pack_goki_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..16 {
        let base = tile * 584;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..72 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[channel * 72 + k];
            }
        }
    }
}
#[inline(never)]
fn pack_ghw_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..64 {
        let base = tile * 80;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..9 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[channel * 9 + k % 3 * 3 + k / 3];
            }
        }
    }
}
#[inline(never)]
fn pack_hwg_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..64 {
        let base = tile * 80;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..9 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[(k % 3 * 3 + k / 3) * 512 + channel];
            }
        }
    }
}
#[inline(never)]
fn pack_goi_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..16 {
        let base = tile * 520;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..64 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[channel * 64 + k];
            }
        }
    }
}
#[inline(never)]
fn pack_gio_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..16 {
        let base = tile * 520;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..64 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[k * 128 + channel];
            }
        }
    }
}
#[inline(never)]
fn pack_goki_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..16 {
        let base = tile * 584;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..72 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[channel * 72 + k];
            }
        }
    }
}
#[inline(never)]
fn pack_ghw_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..64 {
        let base = tile * 80;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..9 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[channel * 9 + k % 3 * 3 + k / 3];
            }
        }
    }
}
#[inline(never)]
fn pack_hwg_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..64 {
        let base = tile * 80;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for k in 0usize..9 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + k * 8 + lane] = a[(k % 3 * 3 + k / 3) * 512 + channel];
            }
        }
    }
}
#[inline(never)]
fn argmin_u16(a: &[f32], z: &mut [u16]) {
    let mut best = a[0];
    let mut pos = 0u16;
    for i in 1usize..a.len() {
        let value = a[i];
        if value < best {
            best = value;
            pos = ((i) as u16);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn complex_argmin_u16(a: &[f32], z: &mut [u16]) {
    let mut best = a[0] * a[0] + a[1] * a[1];
    let mut pos = 0u16;
    for i in 1usize..a.len() / 2 {
        let value = a[2 * i] * a[2 * i] + a[2 * i + 1] * a[2 * i + 1];
        if value < best {
            best = value;
            pos = ((i) as u16);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn argmin_u32(a: &[f32], z: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let value = a[i];
        if value < best {
            best = value;
            pos = ((i) as u32);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn complex_argmin_u32(a: &[f32], z: &mut [u32]) {
    let mut best = a[0] * a[0] + a[1] * a[1];
    let mut pos = 0u32;
    for i in 1usize..a.len() / 2 {
        let value = a[2 * i] * a[2 * i] + a[2 * i + 1] * a[2 * i + 1];
        if value < best {
            best = value;
            pos = ((i) as u32);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn argmax_u16(a: &[f32], z: &mut [u16]) {
    let mut best = a[0];
    let mut pos = 0u16;
    for i in 1usize..a.len() {
        let value = a[i];
        if value > best {
            best = value;
            pos = ((i) as u16);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn complex_argmax_u16(a: &[f32], z: &mut [u16]) {
    let mut best = a[0] * a[0] + a[1] * a[1];
    let mut pos = 0u16;
    for i in 1usize..a.len() / 2 {
        let value = a[2 * i] * a[2 * i] + a[2 * i + 1] * a[2 * i + 1];
        if value > best {
            best = value;
            pos = ((i) as u16);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn argmax_u32(a: &[f32], z: &mut [u32]) {
    let mut best = a[0];
    let mut pos = 0u32;
    for i in 1usize..a.len() {
        let value = a[i];
        if value > best {
            best = value;
            pos = ((i) as u32);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn complex_argmax_u32(a: &[f32], z: &mut [u32]) {
    let mut best = a[0] * a[0] + a[1] * a[1];
    let mut pos = 0u32;
    for i in 1usize..a.len() / 2 {
        let value = a[2 * i] * a[2 * i] + a[2 * i + 1] * a[2 * i + 1];
        if value > best {
            best = value;
            pos = ((i) as u32);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn slice_i8(a: &[f32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] >= 0.0 { 1 } else { 0 };
    }
}
#[inline(never)]
fn slice_i32(a: &[f32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] >= 0.0 { 1 } else { 0 };
    }
}
#[inline(never)]
fn inverse_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = 1.0 / a[i];
    }
}
#[inline(never)]
fn swap_u16(a: &[u16], z: &mut [u16]) {
    for (dst, x) in z.iter_mut().zip(a) {
        *dst = x.swap_bytes()
    }
}
#[inline(never)]
fn swap_u32(a: &[u32], z: &mut [u32]) {
    for (dst, x) in z.iter_mut().zip(a) {
        *dst = x.swap_bytes()
    }
}
#[inline(never)]
fn ones_u32(a: &[u32], z: &mut [u32]) {
    for (dst, x) in z.iter_mut().zip(a) {
        *dst = x.count_ones() as u32
    }
}
#[inline(never)]
fn swap_u64(a: &[u64], z: &mut [u64]) {
    for (dst, x) in z.iter_mut().zip(a) {
        *dst = x.swap_bytes()
    }
}
#[inline(never)]
fn ones_u64(a: &[u64], z: &mut [u64]) {
    for (dst, x) in z.iter_mut().zip(a) {
        *dst = x.count_ones() as u64
    }
}
#[inline(never)]
fn bit_reverse(a: &[u32], z: &mut [u32]) {
    for (dst, x) in z.iter_mut().zip(a) {
        *dst = x.reverse_bits()
    }
}
#[inline(never)]
fn modular_max(a: &[i16], z: &mut [i16]) {
    z[0] = a
        .iter()
        .copied()
        .reduce(|x, y| if x.wrapping_sub(y) > 0 { x } else { y })
        .unwrap();
}
#[inline(never)]
fn pair_modular_max(a: &[i16], z: &mut [i16]) {
    for (dst, p) in z.iter_mut().zip(a.chunks_exact(2)) {
        *dst = if p[0].wrapping_sub(p[1]) > 0 {
            p[0]
        } else {
            p[1]
        }
    }
}
#[inline(never)]
fn bias_round_u8(a: &[f32], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x = a[i] * 175.0 + 128.0;
        let clipped = if x < 0.0 {
            0.0
        } else if x > 255.0 {
            255.0
        } else {
            x
        };
        let y = (clipped).round_ties_even();
        z[i] = ((y) as u8);
    }
}
#[inline(never)]
fn complex_round(a: &[f32], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let clipped = if x < -32768.0 {
            -32768.0
        } else if x > 32767.0 {
            32767.0
        } else {
            x
        };
        let y = (clipped).round_ties_even();
        z[i] = ((y) as i16);
    }
}
#[inline(never)]
fn scaled_deinterleave_real(a: &[f32], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = a[j];
        let y = (x * 16384.0).round_ties_even();
        z[i] = ((y) as i16);
    }
}
#[inline(never)]
fn scaled_magnitude(a: &[f32], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x = (a[j] * a[j] + a[j + 1] * a[j + 1]).sqrt();
        let y = (x * 16384.0).round_ties_even();
        z[i] = ((y) as i16);
    }
}
#[inline(never)]
fn normalized_length(a: &[i16], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let r: f32 = ((a[j]) as f32);
        let s: f32 = ((a[j + 1]) as f32);
        let x = r * 0.00003125;
        let y = s * 0.00003125;
        z[i] = (x * x + y * y).sqrt();
    }
}
#[inline(never)]
fn pack_rounded_channels(a: &[f32], b: &[f32], z: &mut [i16]) {
    for i in 0usize..a.len() {
        let x = (a[i] * 32767.0).round_ties_even();
        let y = (b[i] * 32767.0).round_ties_even();
        z[2 * i] = ((x) as i16);
        z[2 * i + 1] = ((y) as i16);
    }
}
#[inline(never)]
fn round_dot(a: &[f32], b: &[f32], z: &mut [i16]) {
    let mut sum = 0.0f32;
    for i in 0usize..a.len() {
        sum += a[i] * b[i];
    }
    let y = (sum).round_ties_even();
    z[0] = ((y) as i16);
}
#[inline(never)]
fn byte_conjugate_sat(a: &[i8], b: &[i8], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: f32 = ((a[j]) as f32);
        let y: f32 = ((a[j + 1]) as f32);
        let p: f32 = ((b[j]) as f32);
        let r: f32 = ((b[j + 1]) as f32);
        let real = x * p + y * r;
        let imag = y * p - x * r;
        let clipped = if real > 32767.0 { 32767.0 } else { real };
        z[j] = ((clipped) as i16);
        z[j + 1] = ((imag) as i16);
    }
}
#[inline(never)]
fn byte_conjugate_scaled(a: &[i8], b: &[i8], z: &mut [f32]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: f32 = ((a[j]) as f32);
        let y: f32 = ((a[j + 1]) as f32);
        let p: f32 = ((b[j]) as f32);
        let r: f32 = ((b[j + 1]) as f32);
        let real = x * p + y * r;
        let imag = y * p - x * r;
        z[j] = real * 0.00390625;
        z[j + 1] = imag * 0.00390625;
    }
}
#[inline(never)]
fn complex_short_product(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let p: i64 = ((b[j]) as i64);
        let r: i64 = ((b[j + 1]) as i64);
        let re: i16 = ((x * p - y * r) as i16);
        let im: i16 = ((x * r + y * p) as i16);
        z[j] = re;
        z[j + 1] = im;
    }
}
#[inline(never)]
fn complex_short_dot(a: &[i16], b: &[i16], z: &mut [i16]) {
    let mut real = 0i16;
    let mut imag = 0i16;
    for i in 0usize..a.len() / 2 {
        let j = 2 * i;
        let x: i64 = ((a[j]) as i64);
        let y: i64 = ((a[j + 1]) as i64);
        let p: i64 = ((b[j]) as i64);
        let r: i64 = ((b[j + 1]) as i64);
        let re: i16 = ((x * p - y * r) as i16);
        let im: i16 = ((x * r + y * p) as i16);
        let dr: i32 = ((re) as i32);
        let di: i32 = ((im) as i32);
        let sr: i32 = ((real) as i32);
        let si: i32 = ((imag) as i32);
        real = sat16(sr + dr);
        imag = sat16(si + di);
    }
    z[0] = real;
    z[1] = imag;
}
#[inline(never)]
fn phase_difference(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    let mut previous = 0.0f32;
    for i in 0usize..a.len() {
        let d = a[i] - previous;
        let x = if d > 1.0 { d - 2.0 } else { d };
        z[i] = if x < -1.0 { x + 2.0 } else { x };
        previous = a[i];
    }
    v[0] = previous;
}
#[inline(never)]
fn known_mean_std(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i] * a[i];
    }
    z[0] = (total / 16384.0 - 0.125 * 0.125).sqrt();
}
#[inline(never)]
fn short_complex_dot(a: &[i16], b: &[f32], z: &mut [f32]) {
    let mut re = 0.0f32;
    let mut im = 0.0f32;
    let mut x0 = 0.0f32;
    let mut y0 = 0.0f32;
    let mut x1 = 0.0f32;
    let mut y1 = 0.0f32;
    let mut x2 = 0.0f32;
    let mut y2 = 0.0f32;
    let mut x3 = 0.0f32;
    let mut y3 = 0.0f32;
    for i in 0usize..a.len() / 4 {
        let v0: f32 = ((a[i * 4 + 0]) as f32);
        x0 += b[i * 8 + 0] * v0;
        y0 += b[i * 8 + 1] * v0;
        let v1: f32 = ((a[i * 4 + 1]) as f32);
        x1 += b[i * 8 + 2] * v1;
        y1 += b[i * 8 + 3] * v1;
        let v2: f32 = ((a[i * 4 + 2]) as f32);
        x2 += b[i * 8 + 4] * v2;
        y2 += b[i * 8 + 5] * v2;
        let v3: f32 = ((a[i * 4 + 3]) as f32);
        x3 += b[i * 8 + 6] * v3;
        y3 += b[i * 8 + 7] * v3;
    }
    re = x0 + x1 + x2 + x3;
    im = y0 + y1 + y2 + y3;
    z[0] = re;
    z[1] = im;
}
#[inline(never)]
fn last_argmax(a: &[f32], z: &mut [i32]) {
    let mut pos = 0i32;
    let mut best = a[0];
    for i in 1usize..a.len() {
        if a[i] >= best {
            best = a[i];
            pos = ((i) as i32);
        }
    }
    z[0] = pos;
}
#[inline(never)]
fn center_variance(a: &[f32], z: &mut [f32], v: &mut [f64]) {
    let mut sum = 0.0f64;
    for i in 0usize..a.len() {
        let d = a[i] - 0.125;
        z[i] = d;
        sum += ((d * d) as f64);
    }
    v[0] = sum / 16384.0;
}
#[inline(never)]
fn gated_relu(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = if a[i] > 0.0 { a[i] * b[i] } else { 0.0 };
    }
}
#[inline(never)]
fn inplace_acc1(z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] += 0.125;
    }
}
#[inline(never)]
fn inplace_acc(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] += a[i];
    }
}
#[inline(never)]
fn inplace_mad(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] += a[i] * 0.75;
    }
}
#[inline(never)]
fn inplace_scale(z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] *= -1.0;
    }
}
#[inline(never)]
fn clamped_add(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = clip_unit(a[i] + b[i]);
    }
}
#[inline(never)]
fn clamped_mul(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = clip_unit(a[i] * b[i]);
    }
}
#[inline(never)]
fn rsum_scaled(a: &[f32], z: &mut [f32]) {
    let mut sum = 0.0f32;
    for i in 0usize..a.len() {
        sum += a[i];
    }
    z[0] += sum * 0.125;
}
#[inline(never)]
fn rsum2_scaled(a: &[f32], z: &mut [f32]) {
    let mut sum = 0.0f32;
    for i in 0usize..a.len() {
        sum += a[i] * a[i];
    }
    z[0] += sum * 0.125;
}
#[inline(never)]
fn reduce_min_u8(a: &[u8], z: &mut [u8]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        if a[i] < best {
            best = a[i]
        }
    }
    z[0] = best;
}
#[inline(never)]
fn reduce_max_u8(a: &[u8], z: &mut [u8]) {
    let mut best = a[0];
    for i in 1usize..a.len() {
        if a[i] > best {
            best = a[i]
        }
    }
    z[0] = best;
}
#[inline(never)]
fn range_reduce_f32(a: &[f32], z: &mut [f32]) {
    let mut lo = a[0];
    let mut hi = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < lo {
            lo = x
        }
        if x > hi {
            hi = x
        }
    }
    z[0] = lo;
    z[1] = hi;
}
#[inline(never)]
fn column_min_f32(a: &[f32], z: &mut [f32]) {
    for col in 0usize..128 {
        let mut best = a[col];
        for row in 1usize..128 {
            let x = a[row * 128 + col];
            if x < best {
                best = x
            }
        }
        z[col] = best;
    }
}
#[inline(never)]
fn column_max_f32(a: &[f32], z: &mut [f32]) {
    for col in 0usize..128 {
        let mut best = a[col];
        for row in 1usize..128 {
            let x = a[row * 128 + col];
            if x > best {
                best = x
            }
        }
        z[col] = best;
    }
}
#[inline(never)]
fn range_reduce_i8(a: &[i8], z: &mut [i8]) {
    let mut lo = a[0];
    let mut hi = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < lo {
            lo = x
        }
        if x > hi {
            hi = x
        }
    }
    z[0] = lo;
    z[1] = hi;
}
#[inline(never)]
fn column_min_i8(a: &[i8], z: &mut [i8]) {
    for col in 0usize..128 {
        let mut best = a[col];
        for row in 1usize..128 {
            let x = a[row * 128 + col];
            if x < best {
                best = x
            }
        }
        z[col] = best;
    }
}
#[inline(never)]
fn column_max_i8(a: &[i8], z: &mut [i8]) {
    for col in 0usize..128 {
        let mut best = a[col];
        for row in 1usize..128 {
            let x = a[row * 128 + col];
            if x > best {
                best = x
            }
        }
        z[col] = best;
    }
}
#[inline(never)]
fn range_reduce_u8(a: &[u8], z: &mut [u8]) {
    let mut lo = a[0];
    let mut hi = a[0];
    for i in 1usize..a.len() {
        let x = a[i];
        if x < lo {
            lo = x
        }
        if x > hi {
            hi = x
        }
    }
    z[0] = lo;
    z[1] = hi;
}
#[inline(never)]
fn column_min_u8(a: &[u8], z: &mut [u8]) {
    for col in 0usize..128 {
        let mut best = a[col];
        for row in 1usize..128 {
            let x = a[row * 128 + col];
            if x < best {
                best = x
            }
        }
        z[col] = best;
    }
}
#[inline(never)]
fn column_max_u8(a: &[u8], z: &mut [u8]) {
    for col in 0usize..128 {
        let mut best = a[col];
        for row in 1usize..128 {
            let x = a[row * 128 + col];
            if x > best {
                best = x
            }
        }
        z[col] = best;
    }
}
#[inline(never)]
fn prelu_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x < 0.0 { x * b[i] } else { x };
    }
}
#[inline(never)]
fn preluc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if x < 0.0 { x * 0.125 } else { x };
    }
}
#[inline(never)]
fn rpreluc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        z[i] = if -0.25f32 < 0.0 { -0.25 * x } else { -0.25 };
    }
}
#[inline(never)]
fn copysign_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0..z.len() {
        z[i] = (a[i]).copysign(b[i]);
    }
}
#[inline(never)]
fn copysignc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0..z.len() {
        z[i] = (a[i]).copysign(-1.0f32);
    }
}
#[inline(never)]
fn rcopysignc_f32(a: &[f32], z: &mut [f32]) {
    for i in 0..z.len() {
        z[i] = (0.5f32).copysign(a[i]);
    }
}
#[inline(never)]
fn offset_sums_i32(a: &[i8], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let mut sum = 0i32;
        for j in 0usize..64 {
            sum += ((a[i * 64 + j]) as i32);
        }
        z[i] = sum * 3;
    }
}
#[inline(never)]
fn offset_sums_i64(a: &[i8], z: &mut [i64]) {
    for i in 0usize..z.len() {
        let mut sum = 0i64;
        for j in 0usize..64 {
            sum += ((a[i * 64 + j]) as i64);
        }
        z[i] = sum * 3;
    }
}
#[inline(never)]
fn radix2_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        for stage in 0usize..4 {
            let span = 8usize >> stage;
            for column in 0usize..span {
                let tw = 2 * column * (8 / span);
                let c = b[tw];
                let s = b[tw + 1];
                for group in 0usize..8 / span {
                    let left = base + 2 * (column + group * 2 * span);
                    let right = left + 2 * span;
                    let x = z[left];
                    let y = z[left + 1];
                    let u = z[right];
                    let v = z[right + 1];
                    let dr = x - u;
                    let di = y - v;
                    z[left] = x + u;
                    z[left + 1] = y + v;
                    z[right] = dr * c + di * s;
                    z[right + 1] = di * c - dr * s;
                }
            }
        }
    }
}
#[inline(never)]
fn radix2_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        for stage in 0usize..4 {
            let span = 8usize >> stage;
            for column in 0usize..span {
                let tw = 2 * column * (8 / span);
                let c: i32 = ((b[tw]) as i32);
                let s: i32 = ((b[tw + 1]) as i32);
                for group in 0usize..8 / span {
                    let left = base + 2 * (column + group * 2 * span);
                    let right = left + 2 * span;
                    let x_in: i32 = ((z[left]) as i32);
                    let x = if stage == 0 { x_in >> 1 } else { x_in };
                    let y_in: i32 = ((z[left + 1]) as i32);
                    let y = if stage == 0 { y_in >> 1 } else { y_in };
                    let u_in: i32 = ((z[right]) as i32);
                    let u = if stage == 0 { u_in >> 1 } else { u_in };
                    let v_in: i32 = ((z[right + 1]) as i32);
                    let v = if stage == 0 { v_in >> 1 } else { v_in };
                    let dr = x - u;
                    let di = y - v;
                    if stage == 3 {
                        z[left] = ((x + u) as i16);
                        z[left + 1] = ((y + v) as i16);
                        z[right] = ((dr) as i16);
                        z[right + 1] = ((di) as i16);
                    } else {
                        let re = (x + u) >> 1;
                        let im = (y + v) >> 1;
                        z[left] = ((re) as i16);
                        z[left + 1] = ((im) as i16);
                        let rot_re = ((dr * c) >> 16) + ((di * s) >> 16);
                        let rot_im = ((di * c) >> 16) - ((dr * s) >> 16);
                        z[right] = ((rot_re) as i16);
                        z[right + 1] = ((rot_im) as i16);
                    }
                }
            }
        }
    }
}
#[inline(never)]
fn radix2_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        for stage in 0usize..4 {
            let span = 8usize >> stage;
            for column in 0usize..span {
                let tw = 2 * column * (8 / span);
                let c: i64 = ((b[tw]) as i64);
                let s: i64 = ((b[tw + 1]) as i64);
                for group in 0usize..8 / span {
                    let left = base + 2 * (column + group * 2 * span);
                    let right = left + 2 * span;
                    let x_in: i64 = ((z[left]) as i64);
                    let x = if stage == 0 { x_in >> 1 } else { x_in };
                    let y_in: i64 = ((z[left + 1]) as i64);
                    let y = if stage == 0 { y_in >> 1 } else { y_in };
                    let u_in: i64 = ((z[right]) as i64);
                    let u = if stage == 0 { u_in >> 1 } else { u_in };
                    let v_in: i64 = ((z[right + 1]) as i64);
                    let v = if stage == 0 { v_in >> 1 } else { v_in };
                    let dr = x - u;
                    let di = y - v;
                    if stage == 3 {
                        z[left] = ((x + u) as i32);
                        z[left + 1] = ((y + v) as i32);
                        z[right] = ((dr) as i32);
                        z[right + 1] = ((di) as i32);
                    } else {
                        let re = (x + u) >> 1;
                        let im = (y + v) >> 1;
                        z[left] = ((re) as i32);
                        z[left + 1] = ((im) as i32);
                        let rot_re = ((dr * c + 2147483648) >> 32) + ((di * s + 2147483648) >> 32);
                        let rot_im = ((di * c + 2147483648) >> 32) + ((2147483648 - dr * s) >> 32);
                        z[right] = ((rot_re) as i32);
                        z[right + 1] = ((rot_im) as i32);
                    }
                }
            }
        }
    }
}
#[inline(never)]
fn radix4_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        for stage in 0usize..2 {
            let gap = if stage == 0 { 4usize } else { 1usize };
            for index in 0usize..4 {
                let start = 32 * block + 2 * (index / gap * gap * 4 + index % gap);
                let tw = 2 * (index % gap);
                let second = start + 2 * gap;
                let third = start + 4 * gap;
                let fourth = start + 6 * gap;
                let even_re = z[start] + z[third];
                let even_im = z[start + 1] + z[third + 1];
                let odd_re = z[second] + z[fourth];
                let odd_im = z[second + 1] + z[fourth + 1];
                let dx = z[start] - z[third];
                let dy = z[start + 1] - z[third + 1];
                let du = z[second] - z[fourth];
                let dv = z[second + 1] - z[fourth + 1];
                z[start] = even_re + odd_re;
                z[start + 1] = even_im + odd_im;
                let re1 = dx + dv;
                let im1 = dy - du;
                z[third] = re1 * b[tw * 1] + im1 * b[tw * 1 + 1];
                z[third + 1] = im1 * b[tw * 1] - re1 * b[tw * 1 + 1];
                let re2 = even_re - odd_re;
                let im2 = even_im - odd_im;
                z[second] = re2 * b[tw * 2] + im2 * b[tw * 2 + 1];
                z[second + 1] = im2 * b[tw * 2] - re2 * b[tw * 2 + 1];
                let re3 = dx - dv;
                let im3 = dy + du;
                z[fourth] = re3 * b[tw * 3] + im3 * b[tw * 3 + 1];
                z[fourth + 1] = im3 * b[tw * 3] - re3 * b[tw * 3 + 1];
            }
        }
    }
}
#[inline(never)]
fn solve_lower_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for col in 0usize..16 {
        for step in 0usize..32 {
            let i = step;
            let mut x = b[i * 16 + col];
            for j in 0usize..step {
                let k = j;
                x -= a[i * 32 + k] * z[k * 16 + col];
            }
            z[i * 16 + col] = x / a[i * 32 + i];
        }
    }
}
#[inline(never)]
fn solve_upper_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for col in 0usize..16 {
        for step in 0usize..32 {
            let i = 31 - step;
            let mut x = b[i * 16 + col];
            for j in 0usize..step {
                let k = 31 - j;
                x -= a[i * 32 + k] * z[k * 16 + col];
            }
            z[i * 16 + col] = x / a[i * 32 + i];
        }
    }
}
#[inline(never)]
fn cholesky_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..32 {
        for j in i..32 {
            let mut x = a[32 * j + i];
            for k in 0usize..i {
                x -= z[32 * i + k] * z[32 * j + k];
            }
            z[32 * j + i] = x;
        }
        let scale = 1.0 / (z[i * 32 + i]).sqrt();
        for j in i..32 {
            z[j * 32 + i] *= scale;
        }
    }
}
#[inline(never)]
fn solve_lower_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for col in 0usize..16 {
        for step in 0usize..32 {
            let i = step;
            let mut x = b[i * 16 + col];
            for j in 0usize..step {
                let k = j;
                x -= a[i * 32 + k] * z[k * 16 + col];
            }
            z[i * 16 + col] = x / a[i * 32 + i];
        }
    }
}
#[inline(never)]
fn solve_upper_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for col in 0usize..16 {
        for step in 0usize..32 {
            let i = 31 - step;
            let mut x = b[i * 16 + col];
            for j in 0usize..step {
                let k = 31 - j;
                x -= a[i * 32 + k] * z[k * 16 + col];
            }
            z[i * 16 + col] = x / a[i * 32 + i];
        }
    }
}
#[inline(never)]
fn cholesky_f64(a: &[f64], z: &mut [f64]) {
    for i in 0usize..32 {
        for j in i..32 {
            let mut x = a[32 * j + i];
            for k in 0usize..i {
                x -= z[32 * i + k] * z[32 * j + k];
            }
            z[32 * j + i] = x;
        }
        let scale = 1.0 / (z[i * 32 + i]).sqrt();
        for j in i..32 {
            z[j * 32 + i] *= scale;
        }
    }
}
#[inline(never)]
fn weighted_average(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut sum = 0.0f32;
    let mut weight = 0.0f32;
    for i in 0usize..a.len() {
        sum += a[i] * b[i];
        weight += b[i];
    }
    z[0] = sum / weight;
}
#[inline(never)]
fn barycenter(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..z.len() {
        z[i] = 0.0;
    }
    for i in 0usize..b.len() {
        let weight = b[i];
        total += weight;
        for j in 0usize..64 {
            z[j] += a[i * 64 + j] * weight;
        }
    }
    for j in 0usize..z.len() {
        z[j] /= total;
    }
}
#[inline(never)]
fn circular_read_i8(a: &[i8], z: &mut [i8], v: &mut [u32]) {
    let mut offset = 123usize;
    for i in 0usize..a.len() {
        z[i] = a[offset];
        offset += 3;
        if offset >= 16384 {
            offset -= 16384
        }
    }
    v[0] = ((offset) as u32);
}
#[inline(never)]
fn circular_write_i8(a: &[i8], z: &mut [i8], v: &mut [u32]) {
    let mut offset = 123usize;
    for i in 0usize..a.len() {
        z[offset] = a[i];
        offset += 3;
        if offset >= 16384 {
            offset -= 16384
        }
    }
    v[0] = ((offset) as u32);
}
#[inline(never)]
fn circular_read_i16(a: &[i16], z: &mut [i16], v: &mut [u32]) {
    let mut offset = 123usize;
    for i in 0usize..a.len() {
        z[i] = a[offset];
        offset += 3;
        if offset >= 16384 {
            offset -= 16384
        }
    }
    v[0] = ((offset) as u32);
}
#[inline(never)]
fn circular_write_i16(a: &[i16], z: &mut [i16], v: &mut [u32]) {
    let mut offset = 123usize;
    for i in 0usize..a.len() {
        z[offset] = a[i];
        offset += 3;
        if offset >= 16384 {
            offset -= 16384
        }
    }
    v[0] = ((offset) as u32);
}
#[inline(never)]
fn circular_read_i32(a: &[i32], z: &mut [i32], v: &mut [u32]) {
    let mut offset = 123usize;
    for i in 0usize..a.len() {
        z[i] = a[offset];
        offset += 3;
        if offset >= 16384 {
            offset -= 16384
        }
    }
    v[0] = ((offset) as u32);
}
#[inline(never)]
fn circular_write_i32(a: &[i32], z: &mut [i32], v: &mut [u32]) {
    let mut offset = 123usize;
    for i in 0usize..a.len() {
        z[offset] = a[i];
        offset += 3;
        if offset >= 16384 {
            offset -= 16384
        }
    }
    v[0] = ((offset) as u32);
}
#[inline(never)]
fn biquad_df1_f32(a: &[f32], z: &mut [f32]) {
    let mut x1 = 0.0f32;
    let mut x2 = 0.0f32;
    let mut y1 = 0.0f32;
    let mut y2 = 0.0f32;
    for i in 0usize..a.len() {
        let x = a[i];
        let y = 0.125 * x + 0.25 * x1 + 0.125 * x2 + 0.125 * y1 - 0.0625 * y2;
        z[i] = y;
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
    }
}
#[inline(never)]
fn biquad_df1_q15(a: &[i16], z: &mut [i16]) {
    let mut x1 = 0i64;
    let mut x2 = 0i64;
    let mut y1 = 0i64;
    let mut y2 = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let acc = x * 4096 + x1 * 8192 + x2 * 4096 + y1 * 4096 + y2 * -2048;
        let y = acc >> 15;
        z[i] = ((y) as i16);
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
    }
}
#[inline(never)]
fn biquad_df1_q31(a: &[i32], z: &mut [i32]) {
    let mut x1 = 0i64;
    let mut x2 = 0i64;
    let mut y1 = 0i64;
    let mut y2 = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let acc =
            x * 268435456 + x1 * 536870912 + x2 * 268435456 + y1 * 268435456 + y2 * -134217728;
        let y = acc >> 31;
        z[i] = ((y) as i32);
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
    }
}
#[inline(never)]
fn biquad_df1_fast_q15(a: &[i16], z: &mut [i16]) {
    let mut x1 = 0i32;
    let mut x2 = 0i32;
    let mut y1 = 0i32;
    let mut y2 = 0i32;
    for i in 0usize..a.len() {
        let x: i32 = ((a[i]) as i32);
        let acc = x * 4096 + x1 * 8192 + x2 * 4096 + y1 * 4096 + y2 * -2048;
        let y = acc >> 15;
        z[i] = ((y) as i16);
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
    }
}
#[inline(never)]
fn biquad_df1_fast_q31(a: &[i32], z: &mut [i32]) {
    let mut x1 = 0i64;
    let mut x2 = 0i64;
    let mut y1 = 0i64;
    let mut y2 = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let acc = ((x * 268435456 + 2147483648) >> 32)
            + ((x1 * 536870912 + 2147483648) >> 32)
            + ((x2 * 268435456 + 2147483648) >> 32)
            + ((y1 * 268435456 + 2147483648) >> 32)
            + ((y2 * -134217728 + 2147483648) >> 32);
        let y = acc * 2;
        z[i] = ((y) as i32);
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
    }
}
#[inline(never)]
fn tan_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = (a[i]).tan();
    }
}
#[inline(never)]
fn atan_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = (a[i]).atan();
    }
}
#[inline(never)]
fn tanh_f32(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = (a[i]).tanh();
    }
}
#[inline(never)]
fn elu_f32(a: &[f32], z: &mut [f32]) {
    for (dst, &x) in z.iter_mut().zip(a) {
        *dst = if x > 0.0 { x } else { x.exp_m1() }
    }
}
#[inline(never)]
fn inverse_root(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = (1.0 / a[i]).sqrt();
    }
}
#[inline(never)]
fn quantized_add_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let p = shrink((x + 3) * 65536);
        let q = shrink((y - 5) * 65536);
        z[i] = sat8(shrink(p + q) + 2);
    }
}
#[inline(never)]
fn quantized_add_i16(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let p = shrink(x * 32768);
        let q = shrink(y * 32768);
        z[i] = sat16(shrink(p + q));
    }
}
#[inline(never)]
fn narrow_product(a: &[i16], b: &[i16], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat8(shrink(x * y) + 4);
    }
}
#[inline(never)]
fn add_product(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let old: i32 = ((z[i]) as i32);
        z[i] = sat16(shrink(x * y) + old);
    }
}
#[inline(never)]
fn filter_3_packed(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for inner in 0usize..8 {
            for tap in 0usize..3 {
                let src = (pixel + tap) * 8 + inner;
                let pos = (tap * 8 + inner) * 8 + channel;
                sum += a[src] * b[pos];
            }
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn filter_3_nhwc(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for inner in 0usize..8 {
            for tap in 0usize..3 {
                let src = (pixel + tap) * 8 + inner;
                let pos = (channel * 3 + tap) * 8 + inner;
                sum += a[src] * b[pos];
            }
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn filter_5_packed(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for inner in 0usize..8 {
            for tap in 0usize..5 {
                let src = (pixel + tap) * 8 + inner;
                let pos = (tap * 8 + inner) * 8 + channel;
                sum += a[src] * b[pos];
            }
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn filter_5_nhwc(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 8;
        let pixel = i / 8;
        let mut sum = 0.0f32;
        for inner in 0usize..8 {
            for tap in 0usize..5 {
                let src = (pixel + tap) * 8 + inner;
                let pos = (channel * 5 + tap) * 8 + inner;
                sum += a[src] * b[pos];
            }
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn channel_filter_three(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let c = i % 8;
        let mut sum = 0.0f32;
        for j in 0usize..3 {
            sum += a[i + j * 8] * b[c + j * 8];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn pack_patch_f32(a: &[f32], z: &mut [f32]) {
    for row in 0usize..16 {
        for col in 0usize..16 {
            let start = (row * 16 + col) * 72;
            for y in 0usize..3 {
                for x in 0usize..3 {
                    let src = ((row + y) * 18 + col + x) * 8;
                    for c in 0usize..8 {
                        z[start + y * 24 + x * 8 + c] = a[src + c];
                    }
                }
            }
        }
    }
}
#[inline(never)]
fn pack_patch_u16(a: &[u16], z: &mut [u16]) {
    for row in 0usize..16 {
        for col in 0usize..16 {
            let start = (row * 16 + col) * 72;
            for y in 0usize..3 {
                for x in 0usize..3 {
                    let src = ((row + y) * 18 + col + x) * 8;
                    for c in 0usize..8 {
                        z[start + y * 24 + x * 8 + c] = a[src + c];
                    }
                }
            }
        }
    }
}
#[inline(never)]
fn dense_transposed(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..64 {
        for col in 0usize..16 {
            let mut sum = 0.0f32;
            for j in 0usize..32 {
                sum += a[row * 32 + j] * b[col * 32 + j];
            }
            z[row * 16 + col] = clip_unit(sum);
        }
    }
}
#[inline(never)]
fn dense_blocked(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..64 {
        for col in 0usize..16 {
            let mut sum = 0.0f32;
            for j in 0usize..32 {
                sum += a[row * 32 + j] * b[col / 4 * 128 + j * 4 + col % 4];
            }
            z[row * 16 + col] = clip_unit(sum);
        }
    }
}
#[inline(never)]
fn channel_dot(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..64 {
        for col in 0usize..16 {
            let mut sum = 0.0f32;
            for j in 0usize..9 {
                sum += a[row * 144 + j * 16 + col] * b[j * 16 + col];
            }
            z[row * 16 + col] = clip_unit(sum);
        }
    }
}
#[inline(never)]
fn transpose_conv_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = 0.0;
    }
    for pixel in 0usize..256 {
        let origin = (pixel / 16 * 18 + pixel % 16) * 4;
        for c in 0usize..4 {
            let x = a[4 * pixel + c];
            for tap in 0usize..9 {
                let dst = origin + (tap / 3 * 18 + tap % 3) * 4;
                for lane in 0usize..4 {
                    z[dst + lane] += x * b[lane * 36 + tap * 4 + c];
                }
            }
        }
    }
    for i in 0usize..z.len() {
        z[i] = clip_unit(z[i]);
    }
}
#[inline(never)]
fn transpose_conv_s8(a: &[i8], b: &[i8], z: &mut [i8], v: &mut [i32]) {
    for i in 0usize..z.len() {
        v[i] = 0;
    }
    for pixel in 0usize..256 {
        let origin = (pixel / 16 * 18 + pixel % 16) * 4;
        for c in 0usize..4 {
            let x: i32 = ((a[4 * pixel + c]) as i32);
            for tap in 0usize..9 {
                let dst = origin + (tap / 3 * 18 + tap % 3) * 4;
                for lane in 0usize..4 {
                    let y: i32 = ((b[lane * 36 + tap * 4 + c]) as i32);
                    v[dst + lane] += (x + 3) * y;
                }
            }
        }
    }
    for i in 0usize..z.len() {
        z[i] = sat8(shrink(v[i]) - 2);
    }
}
#[inline(never)]
fn rescale_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = sat8((16384 + x * 24576) >> 15);
    }
}
#[inline(never)]
fn dequantize_i8(a: &[i8], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let raw: i32 = ((a[i]) as i32);
        let x: f32 = ((raw - 0) as f32);
        z[i] = x * 0.0078125;
    }
}
#[inline(never)]
fn quantize_i8(a: &[f32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x = a[i] * 175.0;
        let bounded = if x < -128.0 {
            -128.0
        } else if x > 127.0 {
            127.0
        } else {
            x
        };
        let y = (bounded).round_ties_even();
        let v: i32 = ((y) as i32);
        z[i] = ((v + 0) as i8);
    }
}
#[inline(never)]
fn leaky_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let raw: i32 = ((a[i]) as i32);
        let x = raw - 0;
        let slope = if x < 0 { 32i32 } else { 256i32 };
        z[i] = sat8((128 + slope * x) >> 8);
    }
}
#[inline(never)]
fn weighted_add_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = sat8(((128 + x * 192 + y * 128) >> 8) + 0);
    }
}
#[inline(never)]
fn weighted_mul_fp32_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let product = (x - 0) * (y - 0);
        let v: f32 = ((product) as f32);
        let rounded = (v * 0.015625).round_ties_even();
        let vout: i32 = ((rounded) as i32);
        z[i] = sat8(vout + 0);
    }
}
#[inline(never)]
fn weighted_mul_rndnu_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let product = (x - 0) * (y - 0);
        let vout = (product + 32) >> 6;
        z[i] = sat8(vout + 0);
    }
}
#[inline(never)]
fn weighted_addc_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y = 31i32;
        z[i] = sat8(((128 + x * 192 + y * 128) >> 8) + 0);
    }
}
#[inline(never)]
fn weighted_mulc_fp32_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y = 31i32;
        let product = (x - 0) * (y - 0);
        let v: f32 = ((product) as f32);
        let rounded = (v * 0.015625).round_ties_even();
        let vout: i32 = ((rounded) as i32);
        z[i] = sat8(vout + 0);
    }
}
#[inline(never)]
fn weighted_mulc_rndnu_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y = 31i32;
        let product = (x - 0) * (y - 0);
        let vout = (product + 32) >> 6;
        z[i] = sat8(vout + 0);
    }
}
#[inline(never)]
fn prelu_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let first: i32 = ((a[i]) as i32);
        let second: i32 = ((b[i]) as i32);
        let x = first - 0;
        let slope = second - 0;
        let product = if x < 0 { x * slope } else { x };
        let scale = if x < 0 { 0.0078125f32 } else { 1.0f32 };
        let v: f32 = ((product) as f32);
        let rounded = (v * scale).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = sat8(y + 0);
    }
}
#[inline(never)]
fn preluc_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let first: i32 = ((a[i]) as i32);
        let x = first - 0;
        let slope = 16i32;
        let product = if x < 0 { x * slope } else { x };
        let scale = if x < 0 { 0.0078125f32 } else { 1.0f32 };
        let v: f32 = ((product) as f32);
        let rounded = (v * scale).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = sat8(y + 0);
    }
}
#[inline(never)]
fn rpreluc_i8(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let first: i32 = ((a[i]) as i32);
        let x = -17i32;
        let slope = first - 0;
        let product = if x < 0 { x * slope } else { x };
        let scale = if x < 0 { 0.0078125f32 } else { 1.0f32 };
        let v: f32 = ((product) as f32);
        let rounded = (v * scale).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = sat8(y + 0);
    }
}
#[inline(never)]
fn sum_i8(a: &[i8], z: &mut [i32]) {
    let mut total = 0i32;
    for i in 0usize..a.len() {
        total += ((a[i]) as i32);
    }
    z[0] = total;
}
fn unsigned_byte(x: i32) -> u8 {
    x.clamp(0, 255) as u8
}
#[inline(never)]
fn rescale_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = unsigned_byte((1064960 + x * 24576) >> 15);
    }
}
#[inline(never)]
fn dequantize_u8(a: &[u8], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let raw: i32 = ((a[i]) as i32);
        let x: f32 = ((raw - 128) as f32);
        z[i] = x * 0.0078125;
    }
}
#[inline(never)]
fn quantize_u8(a: &[f32], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x = a[i] * 175.0;
        let bounded = if x < -128.0 {
            -128.0
        } else if x > 127.0 {
            127.0
        } else {
            x
        };
        let y = (bounded).round_ties_even();
        let v: i32 = ((y) as i32);
        z[i] = ((v + 128) as u8);
    }
}
#[inline(never)]
fn leaky_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let raw: i32 = ((a[i]) as i32);
        let x = raw - 128;
        let slope = if x < 0 { 32i32 } else { 256i32 };
        z[i] = unsigned_byte((32896 + slope * x) >> 8);
    }
}
#[inline(never)]
fn weighted_add_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        z[i] = unsigned_byte(((-40832 + x * 192 + y * 128) >> 8) + 128);
    }
}
#[inline(never)]
fn weighted_mul_fp32_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let product = (x - 128) * (y - 128);
        let v: f32 = ((product) as f32);
        let rounded = (v * 0.015625).round_ties_even();
        let vout: i32 = ((rounded) as i32);
        z[i] = unsigned_byte(vout + 128);
    }
}
#[inline(never)]
fn weighted_mul_rndnu_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y: i32 = ((b[i]) as i32);
        let product = (x - 128) * (y - 128);
        let vout = (product + 32) >> 6;
        z[i] = unsigned_byte(vout + 128);
    }
}
#[inline(never)]
fn weighted_addc_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y = 159i32;
        z[i] = unsigned_byte(((-40832 + x * 192 + y * 128) >> 8) + 128);
    }
}
#[inline(never)]
fn weighted_mulc_fp32_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y = 159i32;
        let product = (x - 128) * (y - 128);
        let v: f32 = ((product) as f32);
        let rounded = (v * 0.015625).round_ties_even();
        let vout: i32 = ((rounded) as i32);
        z[i] = unsigned_byte(vout + 128);
    }
}
#[inline(never)]
fn weighted_mulc_rndnu_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        let y = 159i32;
        let product = (x - 128) * (y - 128);
        let vout = (product + 32) >> 6;
        z[i] = unsigned_byte(vout + 128);
    }
}
#[inline(never)]
fn prelu_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let first: i32 = ((a[i]) as i32);
        let second: i32 = ((b[i]) as i32);
        let x = first - 128;
        let slope = second - 128;
        let product = if x < 0 { x * slope } else { x };
        let scale = if x < 0 { 0.0078125f32 } else { 1.0f32 };
        let v: f32 = ((product) as f32);
        let rounded = (v * scale).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = unsigned_byte(y + 128);
    }
}
#[inline(never)]
fn preluc_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let first: i32 = ((a[i]) as i32);
        let x = first - 128;
        let slope = 16i32;
        let product = if x < 0 { x * slope } else { x };
        let scale = if x < 0 { 0.0078125f32 } else { 1.0f32 };
        let v: f32 = ((product) as f32);
        let rounded = (v * scale).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = unsigned_byte(y + 128);
    }
}
#[inline(never)]
fn rpreluc_u8(a: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let first: i32 = ((a[i]) as i32);
        let x = -17i32;
        let slope = first - 128;
        let product = if x < 0 { x * slope } else { x };
        let scale = if x < 0 { 0.0078125f32 } else { 1.0f32 };
        let v: f32 = ((product) as f32);
        let rounded = (v * scale).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = unsigned_byte(y + 128);
    }
}
#[inline(never)]
fn sum_u8(a: &[u8], z: &mut [i32]) {
    let mut total = 0i32;
    for i in 0usize..a.len() {
        total += ((a[i]) as i32);
    }
    z[0] = total;
}
#[inline(never)]
fn affine_hard_swish(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let v = a[i] * 0.16666666666666666 + 0.5;
        let gate = if v < 0.0 {
            0.0
        } else if v > 1.0 {
            1.0
        } else {
            v
        };
        z[i] = gate * a[i];
    }
}
#[inline(never)]
fn reciprocal_root(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = 1.0 / (a[i]).sqrt();
    }
}
#[inline(never)]
fn channel_affine(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let j = 2 * (i % 64);
        z[i] = clip_unit(a[i] * b[j] + b[j + 1]);
    }
}
#[inline(never)]
fn pack_affine_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..1024 {
        for lane in 0usize..8 {
            z[tile * 16 + lane] = a[tile * 8 + lane];
            z[tile * 16 + 8 + lane] = b[tile * 8 + lane];
        }
    }
}
#[inline(never)]
fn pack_chw_ghw_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for ch in 0usize..1024 {
        z[ch * 10] = b[ch];
        for k in 0usize..9 {
            z[ch * 10 + k + 1] = a[ch * 9 + k];
        }
    }
}
#[inline(never)]
fn pack_chw_hwg_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for ch in 0usize..1024 {
        z[ch * 10] = b[ch];
        for k in 0usize..9 {
            z[ch * 10 + k + 1] = a[k * 1024 + ch];
        }
    }
}
#[inline(never)]
fn pack_affine_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..1024 {
        for lane in 0usize..8 {
            z[tile * 16 + lane] = a[tile * 8 + lane];
            z[tile * 16 + 8 + lane] = b[tile * 8 + lane];
        }
    }
}
#[inline(never)]
fn pack_chw_ghw_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for ch in 0usize..1024 {
        z[ch * 10] = b[ch];
        for k in 0usize..9 {
            z[ch * 10 + k + 1] = a[ch * 9 + k];
        }
    }
}
#[inline(never)]
fn pack_chw_hwg_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for ch in 0usize..1024 {
        z[ch * 10] = b[ch];
        for k in 0usize..9 {
            z[ch * 10 + k + 1] = a[k * 1024 + ch];
        }
    }
}
#[inline(never)]
fn transpose_u8(a: &[u8], z: &mut [u8]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            z[col * 128 + row] = a[row * 128 + col];
        }
    }
}
#[inline(never)]
fn transpose_u16(a: &[u16], z: &mut [u16]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            z[col * 128 + row] = a[row * 128 + col];
        }
    }
}
#[inline(never)]
fn transpose_u32(a: &[u32], z: &mut [u32]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            z[col * 128 + row] = a[row * 128 + col];
        }
    }
}
#[inline(never)]
fn transpose_u64(a: &[u64], z: &mut [u64]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            z[col * 128 + row] = a[row * 128 + col];
        }
    }
}
#[inline(never)]
fn transpose_triples(a: &[u8], z: &mut [u8]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            for j in 0usize..3 {
                z[(col * 128 + row) * 3 + j] = a[(row * 128 + col) * 3 + j];
            }
        }
    }
}
#[inline(never)]
fn rgb_stride_two_interleaved(a: &[f32], b: &[f32], z: &mut [f32]) {
    for y in 0usize..16 {
        for x in 0usize..16 {
            for oc in 0usize..4 {
                let mut sum = b[oc];
                for dx in 0usize..3 {
                    for c in 0usize..3 {
                        for dy in 0usize..3 {
                            let iy = y * 2 + dy;
                            let ix = x * 2 + dx;
                            if iy > 0 && ix > 0 {
                                let sample = a[((iy - 1) * 32 + ix - 1) * 3 + c];
                                let weight = b[4 + ((dx * 3 + c) * 3 + dy) * 4 + oc];
                                sum += sample * weight;
                            }
                        }
                    }
                }
                z[(y * 16 + x) * 4 + oc] = clip_unit(sum);
            }
        }
    }
}
#[inline(never)]
fn rgb_stride_two_planar(a: &[f32], b: &[f32], z: &mut [f32]) {
    for y in 0usize..16 {
        for x in 0usize..16 {
            for oc in 0usize..4 {
                let mut sum = b[oc];
                for dx in 0usize..3 {
                    for c in 0usize..3 {
                        for dy in 0usize..3 {
                            let iy = y * 2 + dy;
                            let ix = x * 2 + dx;
                            if iy > 0 && ix > 0 {
                                let sample = a[((iy - 1) * 32 + ix - 1) * 3 + c];
                                let weight = b[4 + ((dx * 3 + c) * 3 + dy) * 4 + oc];
                                sum += sample * weight;
                            }
                        }
                    }
                }
                z[oc * 256 + y * 16 + x] = clip_unit(sum);
            }
        }
    }
}
#[inline(never)]
fn planar_filter(a: &[f32], b: &[f32], z: &mut [f32]) {
    for y in 0usize..64 {
        for x in 0usize..64 {
            let mut sum = b[0];
            for dx in 0usize..3 {
                for dy in 0usize..3 {
                    let col = x + dx;
                    let row = y + dy;
                    if row > 0 && col > 0 && row <= 64 && col <= 64 {
                        sum += a[(row - 1) * 64 + col - 1] * b[1 + dy * 3 + dx];
                    }
                }
            }
            z[y * 64 + x] = clip_unit(sum);
        }
    }
}
#[inline(never)]
fn window_dot(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = b[channel * 10];
        for j in 0usize..9 {
            sum += a[start + 16 * j] * b[channel * 10 + 1 + j];
        }
        z[i] = sum;
    }
}
#[inline(never)]
fn direct_gemm(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..128 {
        for tile in 0usize..4 {
            for lane in 0usize..4 {
                let base = tile * 132 + lane;
                let mut sum = b[base];
                for j in 0usize..32 {
                    sum += a[row * 32 + j] * b[base + 4 + j * 4];
                }
                z[row * 16 + tile * 4 + lane] = sum;
            }
        }
    }
}
#[inline(never)]
fn indirect_gemm(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..128 {
        for tile in 0usize..4 {
            for lane in 0usize..4 {
                let base = tile * 132 + lane;
                let mut sum = b[base];
                for j in 0usize..32 {
                    sum += a[(row * 4 + j / 8) * 16 + j % 8] * b[base + 4 + j * 4];
                }
                z[row * 16 + tile * 4 + lane] = sum;
            }
        }
    }
}
#[inline(never)]
fn window_dot_clipped(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = b[channel * 10];
        for j in 0usize..9 {
            sum += a[start + 16 * j] * b[channel * 10 + 1 + j];
        }
        z[i] = clip_unit(sum);
    }
}
#[inline(never)]
fn direct_gemm_clipped(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..128 {
        for tile in 0usize..4 {
            for lane in 0usize..4 {
                let base = tile * 132 + lane;
                let mut sum = b[base];
                for j in 0usize..32 {
                    sum += a[row * 32 + j] * b[base + 4 + j * 4];
                }
                z[row * 16 + tile * 4 + lane] = clip_unit(sum);
            }
        }
    }
}
#[inline(never)]
fn indirect_gemm_clipped(a: &[f32], b: &[f32], z: &mut [f32]) {
    for row in 0usize..128 {
        for tile in 0usize..4 {
            for lane in 0usize..4 {
                let base = tile * 132 + lane;
                let mut sum = b[base];
                for j in 0usize..32 {
                    sum += a[(row * 4 + j / 8) * 16 + j % 8] * b[base + 4 + j * 4];
                }
                z[row * 16 + tile * 4 + lane] = clip_unit(sum);
            }
        }
    }
}
#[inline(never)]
fn window_fp32_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let x: i32 = ((a[start + 16 * j]) as i32);
            let w: i32 = ((b[channel * 9 + j]) as i32);
            sum += x * (w - 0);
        }
        let acc: f32 = ((sum) as f32);
        let scaled = acc * 0.0029296875;
        let rounded = (scaled).round_ties_even();
        let out: i32 = ((rounded) as i32);
        z[i] = sat8(out);
    }
}
#[inline(never)]
fn window_rndnu_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let x: i32 = ((a[start + 16 * j]) as i32);
            let w: i32 = ((b[channel * 9 + j]) as i32);
            sum += x * (w - 0);
        }
        let acc: i64 = ((sum) as i64);
        let scaled = (acc * 12582912 + 2147483648) >> 32;
        let out: i32 = ((scaled) as i32);
        z[i] = sat8(out);
    }
}
#[inline(never)]
fn window_qc8w_i8(a: &[i8], b: &[i8], c: &[f32], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let x: i32 = ((a[start + 16 * j]) as i32);
            let w: i32 = ((b[channel * 9 + j]) as i32);
            sum += x * (w - 0);
        }
        let acc: f32 = ((sum) as f32);
        let scaled = acc * c[channel];
        let rounded = (scaled).round_ties_even();
        let out: i32 = ((rounded) as i32);
        z[i] = sat8(out);
    }
}
#[inline(never)]
fn window_fp32_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let x: i32 = ((a[start + 16 * j]) as i32);
            let w: i32 = ((b[channel * 9 + j]) as i32);
            sum += x * (w - 128);
        }
        let acc: f32 = ((sum) as f32);
        let scaled = acc * 0.0029296875;
        let rounded = (scaled).round_ties_even();
        let out: i32 = ((rounded) as i32);
        z[i] = unsigned_byte(out + 128);
    }
}
#[inline(never)]
fn window_rndnu_u8(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let channel = i % 16;
        let start = i / 16 * 144 + channel;
        let mut sum = 0i32;
        for j in 0usize..9 {
            let x: i32 = ((a[start + 16 * j]) as i32);
            let w: i32 = ((b[channel * 9 + j]) as i32);
            sum += x * (w - 128);
        }
        let acc: i64 = ((sum) as i64);
        let scaled = (acc * 12582912 + 2147483648) >> 32;
        let out: i32 = ((scaled) as i32);
        z[i] = unsigned_byte(out + 128);
    }
}
#[inline(never)]
fn column_sum(a: &[f32], z: &mut [f32]) {
    for col in 0usize..64 {
        let mut sum = 0.0f32;
        for row in 0usize..256 {
            let x = a[row * 64 + col];
            sum += x;
        }
        z[col] += sum * 0.125;
    }
}
#[inline(never)]
fn column_energy(a: &[f32], z: &mut [f32]) {
    for col in 0usize..64 {
        let mut sum = 0.0f32;
        for row in 0usize..256 {
            let x = a[row * 64 + col];
            sum += x * x;
        }
        z[col] += sum * 0.125;
    }
}
#[inline(never)]
fn pack_conv_kgo_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..16 {
        let base = tile * 80;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for j in 0usize..9 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + j * 8 + lane] = a[j * 128 + channel];
            }
        }
    }
}
#[inline(never)]
fn pack_dconv_oki_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for tile in 0usize..16 {
        let base = tile * 224;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for j in 0usize..27 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + j * 8 + lane] = a[channel * 27 + (j % 3 * 3 + j / 9) * 3 + j / 3 % 3];
            }
        }
    }
}
#[inline(never)]
fn pack_deconv_goki_u16(a: &[u16], b: &[u16], z: &mut [u16]) {
    for phase in 0usize..4 {
        for tile in 0usize..16 {
            let base = tile * 136 + phase * 2176;
            for lane in 0usize..8 {
                z[base + lane] = b[tile * 8 + lane];
            }
            for j in 0usize..16 {
                for lane in 0usize..8 {
                    let channel = tile * 8 + lane;
                    z[base + 8 + j * 8 + lane] = a[channel * 64
                        + ((j / 8 * 2 + phase / 2) * 4 + (j / 4 % 2) * 2 + phase % 2) * 4
                        + j % 4];
                }
            }
        }
    }
}
#[inline(never)]
fn pack_conv_kgo_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..16 {
        let base = tile * 80;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for j in 0usize..9 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + j * 8 + lane] = a[j * 128 + channel];
            }
        }
    }
}
#[inline(never)]
fn pack_dconv_oki_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..16 {
        let base = tile * 224;
        for lane in 0usize..8 {
            z[base + lane] = b[tile * 8 + lane];
        }
        for j in 0usize..27 {
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                z[base + 8 + j * 8 + lane] = a[channel * 27 + (j % 3 * 3 + j / 9) * 3 + j / 3 % 3];
            }
        }
    }
}
#[inline(never)]
fn pack_deconv_goki_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for phase in 0usize..4 {
        for tile in 0usize..16 {
            let base = tile * 136 + phase * 2176;
            for lane in 0usize..8 {
                z[base + lane] = b[tile * 8 + lane];
            }
            for j in 0usize..16 {
                for lane in 0usize..8 {
                    let channel = tile * 8 + lane;
                    z[base + 8 + j * 8 + lane] = a[channel * 64
                        + ((j / 8 * 2 + phase / 2) * 4 + (j / 4 % 2) * 2 + phase % 2) * 4
                        + j % 4];
                }
            }
        }
    }
}
#[inline(never)]
fn pack_gemm_goi_qs8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..64 {
                let weight = a[channel * 64 + j];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 3 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_gemm_gio_qs8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..64 {
                let weight = a[j * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 3 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_conv_goki_qs8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 608;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..72 {
                let weight = a[channel * 72 + j];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 3 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_conv_kgo_qs8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[j * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 3 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_dwconv_ghw_qs8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[channel * 9 + j % 3 * 3 + j / 3];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 3 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_dwconv_hwg_qs8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[(j % 3 * 3 + j / 3) * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 3 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_deconv_goki_qs8(a: &[i8], z: &mut [u8]) {
    for phase in 0usize..4 {
        for tile in 0usize..16 {
            let base = tile * 160 + phase * 2560;
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                let mut correction = 0i32;
                for j in 0usize..16 {
                    let weight = a[channel * 64
                        + ((j / 8 * 2 + phase / 2) * 4 + (j / 4 % 2) * 2 + phase % 2) * 4
                        + j % 4];
                    let value: i32 = ((weight) as i32);
                    correction += value - 0;
                    z[base + 32 + j * 8 + lane] = ((weight) as u8);
                }
                let bias = 3 * -correction;
                let bits: u32 = ((bias) as u32);
                z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
            }
        }
    }
}
#[inline(never)]
fn pack_gemm_goi_qu8(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..64 {
                let weight = a[channel * 64 + j];
                let value: i32 = ((weight) as i32);
                correction += value - 128;
                z[base + 32 + j * 8 + lane] = weight;
            }
            let bias = 129 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_gemm_gio_qu8(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..64 {
                let weight = a[j * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 128;
                z[base + 32 + j * 8 + lane] = weight;
            }
            let bias = 129 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_conv_goki_qu8(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 608;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..72 {
                let weight = a[channel * 72 + j];
                let value: i32 = ((weight) as i32);
                correction += value - 128;
                z[base + 32 + j * 8 + lane] = weight;
            }
            let bias = 129 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_conv_kgo_qu8(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[j * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 128;
                z[base + 32 + j * 8 + lane] = weight;
            }
            let bias = 129 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_dwconv_ghw_qu8(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[channel * 9 + j % 3 * 3 + j / 3];
                let value: i32 = ((weight) as i32);
                correction += value - 128;
                z[base + 32 + j * 8 + lane] = weight;
            }
            let bias = 129 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_dwconv_hwg_qu8(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[(j % 3 * 3 + j / 3) * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 128;
                z[base + 32 + j * 8 + lane] = weight;
            }
            let bias = 129 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_deconv_goki_qu8(a: &[u8], z: &mut [u8]) {
    for phase in 0usize..4 {
        for tile in 0usize..16 {
            let base = tile * 160 + phase * 2560;
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                let mut correction = 0i32;
                for j in 0usize..16 {
                    let weight = a[channel * 64
                        + ((j / 8 * 2 + phase / 2) * 4 + (j / 4 % 2) * 2 + phase % 2) * 4
                        + j % 4];
                    let value: i32 = ((weight) as i32);
                    correction += value - 128;
                    z[base + 32 + j * 8 + lane] = weight;
                }
                let bias = 129 * -correction;
                let bits: u32 = ((bias) as u32);
                z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
            }
        }
    }
}
#[inline(never)]
fn pack_gemm_goi_qs8_to_qu8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..64 {
                let weight = a[channel * 64 + j];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 131 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_gemm_gio_qs8_to_qu8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..64 {
                let weight = a[j * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 131 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_conv_goki_qs8_to_qu8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 608;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..72 {
                let weight = a[channel * 72 + j];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 131 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_conv_kgo_qs8_to_qu8(a: &[i8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 104;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..9 {
                let weight = a[j * 128 + channel];
                let value: i32 = ((weight) as i32);
                correction += value - 0;
                z[base + 32 + j * 8 + lane] = ((weight) as u8);
            }
            let bias = 131 * -correction;
            let bits: u32 = ((bias) as u32);
            z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn pack_deconv_goki_qs8_to_qu8(a: &[i8], z: &mut [u8]) {
    for phase in 0usize..4 {
        for tile in 0usize..16 {
            let base = tile * 160 + phase * 2560;
            for lane in 0usize..8 {
                let channel = tile * 8 + lane;
                let mut correction = 0i32;
                for j in 0usize..16 {
                    let weight = a[channel * 64
                        + ((j / 8 * 2 + phase / 2) * 4 + (j / 4 % 2) * 2 + phase % 2) * 4
                        + j % 4];
                    let value: i32 = ((weight) as i32);
                    correction += value - 0;
                    z[base + 32 + j * 8 + lane] = ((weight) as u8);
                }
                let bias = 131 * -correction;
                let bits: u32 = ((bias) as u32);
                z[base + 4 * lane..base + 4 * lane + 4].copy_from_slice(&bits.to_le_bytes());
            }
        }
    }
}
#[inline(never)]
fn pack_rows(a: &[f32], z: &mut [f32]) {
    for tile in 0usize..32 {
        for col in 0usize..128 {
            for lane in 0usize..4 {
                z[tile * 512 + col * 4 + lane] = a[(tile * 4 + lane) * 128 + col];
            }
        }
    }
}
#[inline(never)]
fn bias_tiles(a: &[f32], z: &mut [f32]) {
    for tile in 0usize..1024 {
        for lane in 0usize..4 {
            z[tile * 16 + lane] = a[tile * 4 + lane];
        }
    }
}
#[inline(never)]
fn block_dot_4_centered(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let code: i32 = ((a[block * 16 + j]) as i32);
            let x: i32 = ((b[block * 32 + j]) as i32);
            let y: i32 = ((b[block * 32 + 16 + j]) as i32);
            let low = code & 15;
            let high = code >> 4;
            sum += (low - 8) * x + (high - 8) * y;
        }
        let value: f32 = ((sum) as f32);
        total += value * c[block * 2] * c[block * 2 + 1];
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_4_affine(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let code: i32 = ((a[block * 16 + j]) as i32);
            let x: i32 = ((b[block * 32 + j]) as i32);
            let y: i32 = ((b[block * 32 + 16 + j]) as i32);
            let low = code & 15;
            let high = code >> 4;
            sum += (low - 0) * x + (high - 0) * y;
        }
        let value: f32 = ((sum) as f32);
        total += c[block * 4] * c[block * 4 + 1] * value + c[block * 4 + 2] * c[block * 4 + 3];
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_5_centered(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let code: i32 = ((a[block * 20 + j]) as i32);
            let x: i32 = ((b[block * 32 + j]) as i32);
            let y: i32 = ((b[block * 32 + 16 + j]) as i32);
            let first: i32 = ((a[block * 20 + 16 + j / 8]) as i32);
            let second: i32 = ((a[block * 20 + 18 + j / 8]) as i32);
            let shift: i32 = ((j % 8) as i32);
            let low = (code & 15) + (((first >> shift) & 1) * 16);
            let high = (code >> 4) + (((second >> shift) & 1) * 16);
            sum += (low - 16) * x + (high - 16) * y;
        }
        let value: f32 = ((sum) as f32);
        total += value * (c[block * 2] * c[block * 2 + 1]);
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_5_affine(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let code: i32 = ((a[block * 20 + j]) as i32);
            let x: i32 = ((b[block * 32 + j]) as i32);
            let y: i32 = ((b[block * 32 + 16 + j]) as i32);
            let first: i32 = ((a[block * 20 + 16 + j / 8]) as i32);
            let second: i32 = ((a[block * 20 + 18 + j / 8]) as i32);
            let shift: i32 = ((j % 8) as i32);
            let low = (code & 15) + (((first >> shift) & 1) * 16);
            let high = (code >> 4) + (((second >> shift) & 1) * 16);
            sum += (low - 0) * x + (high - 0) * y;
        }
        let value: f32 = ((sum) as f32);
        total += c[block * 4] * c[block * 4 + 1] * value + c[block * 4 + 2] * c[block * 4 + 3];
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_8_centered(a: &[i8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[block * 32 + j]) as i32);
            let y: i32 = ((b[block * 32 + j]) as i32);
            sum += x * y;
        }
        let value: f32 = ((sum) as f32);
        total += value * (c[block * 2] * c[block * 2 + 1]);
    }
    z[0] = total;
}
#[inline(never)]
fn rounded_product_sat(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        let product = x * y;
        let adjustment = if product < 0 {
            -1073741823i64
        } else {
            1073741824i64
        };
        z[i] = sat32((product + adjustment) / 2147483648);
    }
}
#[inline(never)]
fn rounded_product(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[i]) as i64);
        let y: i64 = ((b[i]) as i64);
        let high = (x * y + 1073741824) >> 31;
        z[i] = ((high) as i32);
    }
}
#[inline(never)]
fn rounded_shift(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let limit = if x < 0 { 128i32 } else { 127i32 };
        z[i] = (x >> 8) + if (x & 255) > limit { 1i32 } else { 0i32 }
    }
}
#[inline(never)]
fn requant_wide(a: &[i64], z: &mut [i32]) {
    for i in 0usize..z.len() {
        z[i] = shrink_wide(a[i] >> 18);
    }
}
#[inline(never)]
fn requant_high_half(a: &[i32], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let value: i64 = ((a[i]) as i64);
        let rounded = (value + 4194304) >> 23;
        let shifted: i32 = ((rounded) as i32);
        let half = sat16(shifted);
        let lane: i32 = ((half) as i32);
        let scaled = ((lane * 24576 + 16384) >> 15) + 129;
        let clipped = if scaled < 0 {
            0
        } else if scaled > 255 {
            255
        } else {
            scaled
        };
        z[i] = ((clipped) as u8);
    }
}
#[inline(never)]
fn floor_to_integer(a: &[f32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let n: i32 = ((x) as i32);
        let y: f32 = ((n) as f32);
        z[i] = if x < y { n - 1 } else { n };
    }
}
#[inline(never)]
fn channel_normalize(a: &[f32], b: &[f32], c: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = a[i] * b[i % 32] + c[i % 32];
    }
}
#[inline(never)]
fn concat_x_f32(a: &[f32], z: &mut [f32]) {
    for (dst, src) in z.chunks_exact_mut(32).zip(a.chunks_exact(16)) {
        dst[16..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_y_f32(a: &[f32], z: &mut [f32]) {
    for (dst, src) in z.chunks_exact_mut(256).zip(a.chunks_exact(128)) {
        dst[128..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_z_f32(a: &[f32], z: &mut [f32]) {
    for (dst, src) in z.chunks_exact_mut(2048).zip(a.chunks_exact(1024)) {
        dst[1024..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_w_f32(a: &[f32], z: &mut [f32]) {
    z[16384..].copy_from_slice(a);
}
#[inline(never)]
fn pad_border_f32(a: &[f32], z: &mut [f32]) {
    for row in 0usize..66 {
        for col in 0usize..66 {
            for c in 0usize..4 {
                let i = (row * 66 + col) * 4 + c;
                if row == 0 || col == 0 || row == 65 || col == 65 {
                    z[i] = 0.0f32;
                } else {
                    z[i] = a[((row - 1) * 64 + col - 1) * 4 + c];
                }
            }
        }
    }
}
#[inline(never)]
fn concat_x_i8(a: &[i8], z: &mut [i8]) {
    for (dst, src) in z.chunks_exact_mut(32).zip(a.chunks_exact(16)) {
        dst[16..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_y_i8(a: &[i8], z: &mut [i8]) {
    for (dst, src) in z.chunks_exact_mut(256).zip(a.chunks_exact(128)) {
        dst[128..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_z_i8(a: &[i8], z: &mut [i8]) {
    for (dst, src) in z.chunks_exact_mut(2048).zip(a.chunks_exact(1024)) {
        dst[1024..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_w_i8(a: &[i8], z: &mut [i8]) {
    z[16384..].copy_from_slice(a);
}
#[inline(never)]
fn pad_border_i8(a: &[i8], z: &mut [i8]) {
    for row in 0usize..66 {
        for col in 0usize..66 {
            for c in 0usize..4 {
                let i = (row * 66 + col) * 4 + c;
                if row == 0 || col == 0 || row == 65 || col == 65 {
                    z[i] = 0i8;
                } else {
                    z[i] = a[((row - 1) * 64 + col - 1) * 4 + c];
                }
            }
        }
    }
}
#[inline(never)]
fn concat_x_u16(a: &[u16], z: &mut [u16]) {
    for (dst, src) in z.chunks_exact_mut(32).zip(a.chunks_exact(16)) {
        dst[16..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_y_u16(a: &[u16], z: &mut [u16]) {
    for (dst, src) in z.chunks_exact_mut(256).zip(a.chunks_exact(128)) {
        dst[128..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_z_u16(a: &[u16], z: &mut [u16]) {
    for (dst, src) in z.chunks_exact_mut(2048).zip(a.chunks_exact(1024)) {
        dst[1024..].copy_from_slice(src);
    }
}
#[inline(never)]
fn concat_w_u16(a: &[u16], z: &mut [u16]) {
    z[16384..].copy_from_slice(a);
}
#[inline(never)]
fn pad_border_u16(a: &[u16], z: &mut [u16]) {
    for row in 0usize..66 {
        for col in 0usize..66 {
            for c in 0usize..4 {
                let i = (row * 66 + col) * 4 + c;
                if row == 0 || col == 0 || row == 65 || col == 65 {
                    z[i] = 0u16;
                } else {
                    z[i] = a[((row - 1) * 64 + col - 1) * 4 + c];
                }
            }
        }
    }
}
#[inline(never)]
fn batch_product_i8(a: &[i8], b: &[i8], z: &mut [i8]) {
    for batch in 0usize..8 {
        for row in 0usize..16 {
            for col in 0usize..16 {
                let mut sum = 0i32;
                for j in 0usize..32 {
                    let x = a[(batch * 16 + row) * 32 + j];
                    let y = b[(batch * 16 + col) * 32 + j];
                    let left: i32 = ((x) as i32);
                    let right: i32 = ((y) as i32);
                    sum += left * right;
                }
                z[(batch * 16 + row) * 16 + col] = sat8(shrink(sum));
            }
        }
    }
}
#[inline(never)]
fn batch_product_i16(a: &[i16], b: &[i16], z: &mut [i16]) {
    for batch in 0usize..8 {
        for row in 0usize..16 {
            for col in 0usize..16 {
                let mut sum = 0i64;
                for j in 0usize..32 {
                    let x = a[(batch * 16 + row) * 32 + j];
                    let y = b[(batch * 16 + col) * 32 + j];
                    let left: i64 = ((x) as i64);
                    let right: i64 = ((y) as i64);
                    sum += left * right;
                }
                z[(batch * 16 + row) * 16 + col] = sat16(shrink_wide(sum));
            }
        }
    }
}
#[inline(never)]
fn batch_product_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for batch in 0usize..8 {
        for row in 0usize..16 {
            for col in 0usize..16 {
                let mut sum = 0.0f32;
                for j in 0usize..32 {
                    let x = a[(batch * 16 + row) * 32 + j];
                    let y = b[(batch * 16 + col) * 32 + j];
                    sum += x * y;
                }
                z[(batch * 16 + row) * 16 + col] = sum;
            }
        }
    }
}
#[inline(never)]
fn projection_s4_s16(a: &[i16], b: &[i8], z: &mut [i8]) {
    for i in 0usize..1024 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[i / 16 * 32 + j]) as i32);
            let pos = i % 16 * 32 + j;
            let y: i32 = nibble(b[pos / 2], pos);
            sum += x * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn projection_s8_s16(a: &[i16], b: &[i8], z: &mut [i8]) {
    for i in 0usize..1024 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[i / 16 * 32 + j]) as i32);
            let pos = i % 16 * 32 + j;
            let y: i32 = ((b[pos]) as i32);
            sum += x * y;
        }
        z[i] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn projection_row_offset_s8_s16(a: &[i16], b: &[i8], z: &mut [i8]) {
    for i in 0usize..1024 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[i / 16 * 32 + j]) as i32);
            let pos = i % 16 * 32 + j;
            let y: i32 = ((b[pos]) as i32);
            sum += x * y;
        }
        z[i / 16 * 32 + i % 16] = sat8(shrink(sum) - 2);
    }
}
#[inline(never)]
fn projection_s8_s32(a: &[i8], b: &[i8], c: &[i32], z: &mut [i32]) {
    for i in 0usize..1024 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[i / 16 * 32 + j]) as i32);
            let pos = i % 16 * 32 + j;
            let y: i32 = ((b[pos]) as i32);
            sum += x * y;
        }
        z[i] = sum + c[i];
    }
}
#[inline(never)]
fn projection_s16_s16(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..1024 {
        let mut sum = 0i64;
        for j in 0usize..32 {
            let x: i64 = ((a[i / 16 * 32 + j]) as i64);
            let pos = i % 16 * 32 + j;
            let y: i64 = ((b[pos]) as i64);
            sum += x * y;
        }
        z[i] = sat16(shrink_wide(sum));
    }
}
#[inline(never)]
fn projection_acc_s16(a: &[i16], b: &[i8], c: &[i16], z: &mut [i16]) {
    for i in 0usize..1024 {
        let mut sum = 0i64;
        for j in 0usize..32 {
            let x: i64 = ((a[i / 16 * 32 + j]) as i64);
            let pos = i % 16 * 32 + j;
            let y: i64 = ((b[pos]) as i64);
            sum += x * y;
        }
        let previous: i32 = ((c[i]) as i32);
        z[i] = sat16(shrink_wide(sum) + previous);
    }
}
#[inline(never)]
fn projection_acc_s8_s16(a: &[i8], b: &[i8], c: &[i16], z: &mut [i16]) {
    for i in 0usize..1024 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[i / 16 * 32 + j]) as i32);
            let pos = i % 16 * 32 + j;
            let y: i32 = ((b[pos]) as i32);
            sum += x * y;
        }
        let previous: i32 = ((c[i]) as i32);
        z[i] = sat16(shrink(sum) + previous);
    }
}
#[inline(never)]
fn projection_svdf_s8(a: &[i8], b: &[i8], z: &mut [i16]) {
    for i in 0usize..1024 {
        let mut sum = 0i32;
        for j in 0usize..32 {
            let x: i32 = ((a[i / 16 * 32 + j]) as i32);
            let pos = i % 16 * 32 + j;
            let y: i32 = ((b[pos]) as i32);
            sum += x * y;
        }
        z[i * 2] = sat16(shrink(sum));
    }
}
fn exponent_field(n: i32) -> f32 {
    f32::from_bits(((n.clamp(-126, 127) + 127) as u32) << 23)
}
fn exp_series(x: f32) -> f32 {
    let bounded = x.clamp(-80.0, 80.0);
    let scale = bounded * std::f32::consts::LOG2_E;
    let n = if scale >= 0.0 {
        scale + 0.5
    } else {
        scale - 0.5
    } as i32;
    let r = bounded - (n as f32) * std::f32::consts::LN_2;
    let square = r * r;
    let fourth = square * square;
    let sixth = fourth * square;
    let low = 0.5 + (1.0 / 6.0) * r;
    let high = (1.0 / 24.0) + (1.0 / 120.0) * r;
    (1.0 + r + low * square + high * fourth + (1.0 / 720.0) * sixth) * exponent_field(n)
}
#[inline(never)]
fn integer_exponential(a: &[i32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = exponent_field(a[i] >> 23);
    }
}
#[inline(never)]
fn series_exponential(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = exp_series(a[i]);
    }
}
#[inline(never)]
fn normalize_logits(a: &[f32], z: &mut [f32]) {
    for row in 0usize..256 {
        let start = row * 64;
        let mut peak = a[start];
        for j in 1usize..64 {
            let x = a[start + j];
            if x > peak {
                peak = x
            }
        }
        let mut sum = 0.0f32;
        for j in 0usize..64 {
            let y = exp_series(a[start + j] - peak);
            z[start + j] = y;
            sum += y;
        }
        let gain = 1.0f32 / sum;
        for j in 0usize..64 {
            z[start + j] *= gain;
        }
    }
}
#[inline(never)]
fn normalize_pairs(a: &[f32], z: &mut [f32]) {
    for pair in 0usize..8192 {
        let x = a[pair * 2];
        let y = a[pair * 2 + 1];
        let first = if x >= y { 1.0f32 } else { exp_series(x - y) };
        let second = if x >= y { exp_series(y - x) } else { 1.0f32 };
        let sum = first + second;
        z[pair * 2] = first / sum;
        z[pair * 2 + 1] = second / sum;
    }
}
#[inline(never)]
fn column_sum_i8(a: &[i8], z: &mut [i32]) {
    for col in 0usize..64 {
        let mut sum = 0i32;
        for row in 0usize..252 {
            sum += ((a[row * 64 + col]) as i32);
        }
        z[col] += sum;
    }
}
#[inline(never)]
fn column_sum_u8(a: &[u8], z: &mut [u32]) {
    for col in 0usize..64 {
        let mut sum = 0u32;
        for row in 0usize..252 {
            sum += ((a[row * 64 + col]) as u32);
        }
        z[col] += sum;
    }
}
#[inline(never)]
fn normalize_lookup(a: &[u8], b: &[u32], z: &mut [u8]) {
    for (src, dst) in a.chunks_exact(128).zip(z.chunks_exact_mut(128)) {
        let sum: u32 = src.iter().map(|&x| b[x as usize]).sum();
        for (out, &x) in dst.iter_mut().zip(src) {
            *out = ((b[x as usize] * 256 + sum / 2) / sum).min(255) as u8;
        }
    }
}
#[inline(never)]
fn direct_f32_qc4w_clamp(a: &[f32], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0.0f32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 2 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let bits = if j % 2 == 0 {
                code & 15
            } else {
                (code >> 4) & 15
            };
            let weight = bits - 8;
            let value: f32 = ((weight) as f32);
            sum += sample * value;
        }
        let scaled = sum * c[channel];
        z[i] = clip_unit(scaled);
    }
}
#[inline(never)]
fn direct_f32_qc8w_linear(a: &[f32], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0.0f32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code;
            let value: f32 = ((weight) as f32);
            sum += sample * value;
        }
        let scaled = sum * c[channel];
        z[i] = scaled;
    }
}
#[inline(never)]
fn direct_f32_qc8w_clamp(a: &[f32], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0.0f32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code;
            let value: f32 = ((weight) as f32);
            sum += sample * value;
        }
        let scaled = sum * c[channel];
        z[i] = clip_unit(scaled);
    }
}
#[inline(never)]
fn direct_qd8_f32_qc2w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        let mut row_sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 4 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let shift: i32 = ((j % 4 * 2) as i32);
            let bits = (code >> shift) & 3;
            let weight = bits;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
            row_sum += value;
        }
        let value: f32 = ((sum) as f32);
        let correction: f32 = ((row_sum) as f32);
        z[i] = clip_unit((value - 2.0 * correction) * 0.00390625 * c[channel]);
    }
}
#[inline(never)]
fn direct_qd8_f32_qc4w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 2 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let bits = if j % 2 == 0 {
                code & 15
            } else {
                (code >> 4) & 15
            };
            let weight = ((bits ^ 8) - 8) * 16;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let shifted = sum >> 4;
        let value: f32 = ((shifted) as f32);
        z[i] = clip_unit(value * 0.00390625 * c[channel]);
    }
}
#[inline(never)]
fn direct_qd8_f32_qc8w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        z[i] = clip_unit(value * 0.00390625 * c[channel]);
    }
}
#[inline(never)]
fn indirect_qd8_f32_qc8w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + (3 - j / 8) * 8 + j % 8];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        z[i] = clip_unit(value * 0.00390625 * c[channel]);
    }
}
#[inline(never)]
fn direct_qs8_qc2w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [i8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 4 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let shift: i32 = ((j % 4 * 2) as i32);
            let bits = (code >> shift) & 3;
            let weight = (bits ^ 2) - 2;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        let scaled = value * c[channel];
        let limited = if scaled < -128.0 {
            -128.0
        } else if scaled > 127.0 {
            127.0
        } else {
            scaled
        };
        let rounded = (limited).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y) as i8);
    }
}
#[inline(never)]
fn direct_qs8_qc4w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [i8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 2 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let bits = if j % 2 == 0 {
                code & 15
            } else {
                (code >> 4) & 15
            };
            let weight = ((bits ^ 8) - 8) * 16;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let shifted = sum >> 4;
        let value: f32 = ((shifted) as f32);
        let scaled = value * c[channel];
        let limited = if scaled < -128.0 {
            -128.0
        } else if scaled > 127.0 {
            127.0
        } else {
            scaled
        };
        let rounded = (limited).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y) as i8);
    }
}
#[inline(never)]
fn direct_qs8_qc8w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [i8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        let scaled = value * c[channel];
        let limited = if scaled < -128.0 {
            -128.0
        } else if scaled > 127.0 {
            127.0
        } else {
            scaled
        };
        let rounded = (limited).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y) as i8);
    }
}
#[inline(never)]
fn indirect_qs8_qc8w_clamp(a: &[i8], b: &[i8], c: &[f32], z: &mut [i8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + (3 - j / 8) * 8 + j % 8];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        let scaled = value * c[channel];
        let limited = if scaled < -128.0 {
            -128.0
        } else if scaled > 127.0 {
            127.0
        } else {
            scaled
        };
        let rounded = (limited).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y) as i8);
    }
}
#[inline(never)]
fn direct_qu8_clamp(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code - 128;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        let scaled = value * 0.00146484375;
        let limited = if scaled < -128.0 {
            -128.0
        } else if scaled > 127.0 {
            127.0
        } else {
            scaled
        };
        let rounded = (limited).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y + 128) as u8);
    }
}
#[inline(never)]
fn direct_qu8_fixed(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + j];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code - 128;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let y = ((sum * 3 + 1024) >> 11) + 128;
        let limited = if y < 0 {
            0
        } else if y > 255 {
            255
        } else {
            y
        };
        z[i] = ((limited) as u8);
    }
}
#[inline(never)]
fn indirect_qu8_clamp(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + (3 - j / 8) * 8 + j % 8];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code - 128;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let value: f32 = ((sum) as f32);
        let scaled = value * 0.00146484375;
        let limited = if scaled < -128.0 {
            -128.0
        } else if scaled > 127.0 {
            127.0
        } else {
            scaled
        };
        let rounded = (limited).round_ties_even();
        let y: i32 = ((rounded) as i32);
        z[i] = ((y + 128) as u8);
    }
}
#[inline(never)]
fn indirect_qu8_fixed(a: &[u8], b: &[u8], z: &mut [u8]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut sum = 0i32;
        for j in 0usize..32 {
            let sample = a[row * 32 + (3 - j / 8) * 8 + j % 8];
            let packed = b[j / 1 * 16 + channel];
            let code: i32 = ((packed) as i32);
            let weight = code - 128;
            let value: i32 = ((sample) as i32);
            sum += value * weight;
        }
        let y = ((sum * 3 + 1024) >> 11) + 128;
        let limited = if y < 0 {
            0
        } else if y > 255 {
            255
        } else {
            y
        };
        z[i] = ((limited) as u8);
    }
}
#[inline(never)]
fn bias_gemm_goi(a: &[u16], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 1056;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..64 {
                let word = a[channel * 64 + j];
                let dest = base + 32 + (j * 8 + lane) * 2;
                z[dest] = ((word) as u8);
                z[dest + 1] = ((word >> 8) as u8);
            }
        }
    }
}
#[inline(never)]
fn bias_gemm_gio(a: &[u16], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 1056;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..64 {
                let word = a[j * 128 + channel];
                let dest = base + 32 + (j * 8 + lane) * 2;
                z[dest] = ((word) as u8);
                z[dest + 1] = ((word >> 8) as u8);
            }
        }
    }
}
#[inline(never)]
fn bias_conv_goki(a: &[u16], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 1184;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..72 {
                let word = a[channel * 72 + j];
                let dest = base + 32 + (j * 8 + lane) * 2;
                z[dest] = ((word) as u8);
                z[dest + 1] = ((word >> 8) as u8);
            }
        }
    }
}
#[inline(never)]
fn bias_conv_kgo(a: &[u16], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 176;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..9 {
                let word = a[j * 128 + channel];
                let dest = base + 32 + (j * 8 + lane) * 2;
                z[dest] = ((word) as u8);
                z[dest + 1] = ((word >> 8) as u8);
            }
        }
    }
}
#[inline(never)]
fn bias_dwconv_ghw(a: &[u16], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 176;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..9 {
                let word = a[channel * 9 + j % 3 * 3 + j / 3];
                let dest = base + 32 + (j * 8 + lane) * 2;
                z[dest] = ((word) as u8);
                z[dest + 1] = ((word >> 8) as u8);
            }
        }
    }
}
#[inline(never)]
fn bias_dwconv_hwg(a: &[u16], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 176;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..9 {
                let word = a[(j % 3 * 3 + j / 3) * 128 + channel];
                let dest = base + 32 + (j * 8 + lane) * 2;
                z[dest] = ((word) as u8);
                z[dest + 1] = ((word >> 8) as u8);
            }
        }
    }
}
#[inline(never)]
fn bias_byte_goi(a: &[u8], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..64 {
                let word = a[channel * 64 + j];
                let dest = base + 32 + (j * 8 + lane) * 1;
                z[dest] = word;
            }
        }
    }
}
#[inline(never)]
fn bias_byte_gio(a: &[u8], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 544;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..64 {
                let word = a[j * 128 + channel];
                let dest = base + 32 + (j * 8 + lane) * 1;
                z[dest] = word;
            }
        }
    }
}
#[inline(never)]
fn bias_pair_goi(a: &[u8], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let bits = (b[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            for j in 0usize..32 {
                let word = a[channel * 32 + j];
                let dest = base + 32 + (j * 8 + lane) * 1;
                z[dest] = word;
            }
        }
    }
}
#[inline(never)]
fn tile_qs8_qc2w_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 160;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..16 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..4 {
                    let col = j * 4 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 4]) as i32);
                    let from_bit: i32 = ((pos % 4 * 2) as i32);
                    let to_bit: i32 = ((part * 2) as i32);
                    let raw = (value >> from_bit) & 3;
                    packed = packed | (raw << to_bit);
                    sum += ((raw ^ 2) - 2);
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 0) as u8);
                correction -= sum * 3;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qd8_qc2w_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 192;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..16 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..4 {
                    let col = j * 4 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 4]) as i32);
                    let from_bit: i32 = ((pos % 4 * 2) as i32);
                    let to_bit: i32 = ((part * 2) as i32);
                    let raw = (value >> from_bit) & 3;
                    packed = packed | (raw << to_bit);
                    sum += ((raw ^ 2) - 2);
                }
                z[base + 64 + j * 8 + lane] = ((packed ^ 170) as u8);
                correction -= sum * 3;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            let origin = 0u32;
            z[base + 32 + 4 * lane..(base + 32 + 4 * lane) + 4]
                .copy_from_slice(&origin.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_to_qu8_qc2w_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 160;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..16 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..4 {
                    let col = j * 4 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 4]) as i32);
                    let from_bit: i32 = ((pos % 4 * 2) as i32);
                    let to_bit: i32 = ((part * 2) as i32);
                    let raw = (value >> from_bit) & 3;
                    packed = packed | (raw << to_bit);
                    sum += ((raw ^ 2) - 2);
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 170) as u8);
                correction -= sum * 131;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qc4w_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 136) as u8);
                correction -= sum * 48;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qc4uw_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 0) as u8);
                correction -= sum * 3;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_to_qu8_qc4w_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 136) as u8);
                correction -= sum * 2096;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_to_qu8_qc4uw_goi(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 0) as u8);
                correction -= sum * 131;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qb4w_goi(a: &[u8], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0.0f32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = channel * 64 + col;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 136) as u8);
                let value: f32 = ((sum) as f32);
                let scale = b[channel * 2 + j / 16];
                correction -= value * 3.0 * scale;
            }
            let bits = (correction).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qc2w_gio(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 160;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..16 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..4 {
                    let col = j * 4 + part;
                    let pos = col * 128 + channel;
                    let value: i32 = ((a[pos / 4]) as i32);
                    let from_bit: i32 = ((pos % 4 * 2) as i32);
                    let to_bit: i32 = ((part * 2) as i32);
                    let raw = (value >> from_bit) & 3;
                    packed = packed | (raw << to_bit);
                    sum += ((raw ^ 2) - 2);
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 0) as u8);
                correction -= sum * 3;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qd8_qc2w_gio(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 192;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..16 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..4 {
                    let col = j * 4 + part;
                    let pos = col * 128 + channel;
                    let value: i32 = ((a[pos / 4]) as i32);
                    let from_bit: i32 = ((pos % 4 * 2) as i32);
                    let to_bit: i32 = ((part * 2) as i32);
                    let raw = (value >> from_bit) & 3;
                    packed = packed | (raw << to_bit);
                    sum += ((raw ^ 2) - 2);
                }
                z[base + 64 + j * 8 + lane] = ((packed ^ 170) as u8);
                correction -= sum * 3;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
            let origin = 0u32;
            z[base + 32 + 4 * lane..(base + 32 + 4 * lane) + 4]
                .copy_from_slice(&origin.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qc4w_gio(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = col * 128 + channel;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 136) as u8);
                correction -= sum * 48;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qc4uw_gio(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = col * 128 + channel;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 0) as u8);
                correction -= sum * 3;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_to_qu8_qc4uw_gio(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0i32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = col * 128 + channel;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 0) as u8);
                correction -= sum * 131;
            }
            let bits: u32 = ((correction) as u32);
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn tile_qs8_qb4w_gio(a: &[u8], b: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0.0f32;
            for j in 0usize..32 {
                let mut packed = 0i32;
                let mut sum = 0i32;
                for part in 0usize..2 {
                    let col = j * 2 + part;
                    let pos = col * 128 + channel;
                    let value: i32 = ((a[pos / 2]) as i32);
                    let from_bit: i32 = ((pos % 2 * 4) as i32);
                    let to_bit: i32 = ((part * 4) as i32);
                    let raw = (value >> from_bit) & 15;
                    packed = packed | (raw << to_bit);
                    sum += raw - 8;
                }
                z[base + 32 + j * 8 + lane] = ((packed ^ 136) as u8);
                let value: f32 = ((sum) as f32);
                let scale = b[channel * 2 + j / 16];
                correction -= value * 3.0 * scale;
            }
            let bits = (correction).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn adjacent_channel_pairs(a: &[u8], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 288;
        for pair in 0usize..4 {
            let start = (tile * 8 + pair * 2) * 32;
            let mut first = 0i32;
            let mut second = 0i32;
            for j in 0usize..64 {
                let shift: i32 = ((j % 2 * 4) as i32);
                let x: i32 = ((a[start + j / 2]) as i32);
                let y: i32 = ((a[start + 32 + j / 2]) as i32);
                let low = (x >> shift) & 15;
                let high = (y >> shift) & 15;
                let packed = (low | (high << 4)) ^ 136;
                z[base + 32 + j * 4 + pair] = ((packed) as u8);
                first -= (low - 8) * 48;
                second -= (high - 8) * 48;
            }
            let x_bits: u32 = ((first) as u32);
            let y_bits: u32 = ((second) as u32);
            z[base + pair * 8..(base + pair * 8) + 4].copy_from_slice(&x_bits.to_le_bytes());
            z[base + pair * 8 + 4..(base + pair * 8 + 4) + 4]
                .copy_from_slice(&y_bits.to_le_bytes());
        }
    }
}
#[inline(never)]
fn dynamic_row_tiles(a: &[f32], z: &mut [u8]) {
    for row in 0usize..128 {
        let start = row * 128;
        let mut lo = 0.0f32;
        let mut hi = 0.0f32;
        for j in 0usize..128 {
            let x = a[start + j];
            if x < lo {
                lo = x
            }
            if x > hi {
                hi = x
            }
        }
        let factor = if hi > lo {
            255.0f32 / (hi - lo)
        } else {
            1.0f32
        };
        let min_scaled = lo * factor;
        let max_scaled = hi * factor;
        let err = (-128.0f32 + min_scaled) + (127.0f32 + max_scaled);
        let offset = if err > 0.0 {
            -128.0f32 - min_scaled
        } else {
            127.0f32 - max_scaled
        };
        let point = if offset < -128.0 {
            -128.0
        } else if offset > 127.0 {
            127.0
        } else {
            offset
        };
        let rounded = (point).round_ties_even();
        let origin: i32 = ((rounded) as i32);
        let base = row / 4 * 544;
        let lane = row % 4;
        for j in 0usize..128 {
            let rounded_sample = (a[start + j] * factor).round();
            let value: i32 = ((rounded_sample) as i32);
            let code = sat8(value + origin);
            z[base + j / 4 * 16 + lane * 4 + j % 4] = ((code) as u8);
        }
        let origin_bits: u32 = ((-origin) as u32);
        let scale_bits = (1.0f32 / factor).to_bits();
        z[base + 512 + lane * 4..(base + 512 + lane * 4) + 4]
            .copy_from_slice(&origin_bits.to_le_bytes());
        z[base + 528 + lane * 4..(base + 528 + lane * 4) + 4]
            .copy_from_slice(&scale_bits.to_le_bytes());
    }
}
#[inline(never)]
fn block_dequant_product(a: &[i8], b: &[i8], c: &[f32], z: &mut [f32]) {
    for i in 0usize..1024 {
        let channel = i % 16;
        let row = i / 16;
        let mut total = 0.0f32;
        for block in 0usize..2 {
            let mut sum = 0i32;
            for j in 0usize..32 {
                let pos = block * 32 + j;
                let x: i32 = ((a[row * 64 + pos]) as i32);
                let y = nibble(b[pos / 2 * 16 + channel], pos) * 16;
                sum += x * y;
            }
            let value: f32 = ((sum) as f32);
            total += value * c[block * 16 + channel];
        }
        z[i] = clip_unit(total * 0.00390625);
    }
}
#[inline(never)]
fn pattern_fill_rows(z: &mut [u32]) {
    for row in 0usize..256 {
        for j in 0usize..64 {
            z[row * 68 + j] = 3432431936u32;
        }
    }
}
#[inline(never)]
fn pattern_pad_rows(a: &[u32], z: &mut [u32]) {
    for row in 0usize..256 {
        for j in 0usize..72 {
            z[row * 72 + j] = if j < 4 || j >= 68 {
                3432431936u32
            } else {
                a[row * 64 + j - 4]
            };
        }
    }
}
fn small_angle(x: f32) -> f32 {
    let square = x * x;
    let third = square.mul_add(0.06505632400512695, 0.07148892432451248);
    let second = square.mul_add(third, 0.16685158014297485);
    x * square.mul_add(second, 0.9999985098838806)
}
fn inverse_sine(x: f32) -> f32 {
    if x.abs() <= 0.5 {
        return small_angle(x);
    }
    let half = ((1.0 - x.abs()) * 0.5).sqrt();
    (std::f32::consts::FRAC_PI_2 - 2.0 * small_angle(half)).copysign(x)
}
#[inline(never)]
fn asin_approx(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = inverse_sine(a[i]);
    }
}
#[inline(never)]
fn acos_approx(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        z[i] = 1.5707963267948966f32 - inverse_sine(a[i]);
    }
}
#[inline(never)]
fn angle_scaled(a: &[f32], z: &mut [f32]) {
    for (dst, p) in z.iter_mut().zip(a.chunks_exact(2)) {
        *dst = p[1].atan2(p[0]) * 0.25;
    }
}
#[inline(never)]
fn short_magnitude(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: f32 = ((a[2 * i]) as f32);
        let y: f32 = ((a[2 * i + 1]) as f32);
        let re = x / 32767.0;
        let im = y / 32767.0;
        let magnitude = (re * re + im * im).sqrt();
        let rounded = (magnitude * 32767.0).round_ties_even();
        z[i] = ((rounded) as i16);
    }
}
#[inline(never)]
fn noise_floor(a: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        total += a[i];
    }
    let threshold = total / 16384.0 + 0.125;
    let mut kept = 0u32;
    let mut selected = 0.0f32;
    for i in 0usize..a.len() {
        if a[i] <= threshold {
            selected += a[i];
            kept += 1;
        }
    }
    let count: f32 = ((kept) as f32);
    z[0] = if kept == 0 {
        threshold
    } else {
        selected / count
    };
}
#[inline(never)]
fn reduce_interval(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let steps = ((x).abs() - 0.25) / 0.5;
        let count: i32 = ((steps) as i32);
        let times: f32 = ((count + 1) as f32);
        let shift = times * 0.5;
        z[i] = if x < -0.25 {
            x + shift
        } else if x > 0.25 {
            x - shift
        } else {
            x
        };
    }
}
#[inline(never)]
fn paired_deviation(a: &[f32], z: &mut [f32]) {
    let mut even = a[0];
    let mut odd = a[1];
    let mut left = 0.0f32;
    let mut right = 0.0f32;
    for i in 1usize..8192 {
        let x = a[i * 2];
        let y = a[i * 2 + 1];
        even += x;
        odd += y;
        let n: f32 = ((i) as f32);
        let next_n = n + 1.0;
        let gain = 1.0f32 / (n * next_n);
        let dx = next_n * x - even;
        let dy = next_n * y - odd;
        left += gain * (dx * dx);
        right += gain * (dy * dy);
    }
    let gap: f64 = ((even - odd) as f64);
    let first: f64 = ((left) as f64);
    let second: f64 = ((right) as f64);
    let combined = first + (second + (0.5f64 / 8192.0) * (gap * gap));
    let energy: f32 = ((combined) as f32);
    z[0] = (energy / 16384.0).sqrt();
    z[1] = (even + odd) / 16384.0;
}
#[inline(never)]
fn quartic_sum(a: &[f32], b: &[f32], z: &mut [f32]) {
    let mut sums = [0.0f32; 8];
    for block in 0usize..2048 {
        for lane in 0usize..8 {
            let v = a[8 * block + lane];
            let x = if v < -0.5 { -0.5f32 } else { v };
            let square = x * x;
            let cube = x * square;
            let fourth = x * cube;
            sums[lane] += b[0] * x + b[1] * square;
            sums[lane] += b[2] * cube + b[3] * fourth;
        }
    }
    let low = (sums[0] + sums[1]) + (sums[2] + sums[3]);
    let high = low + (sums[4] + sums[5]) + (sums[6] + sums[7]);
    z[0] = high + 16384.0 * b[4];
}
#[inline(never)]
fn rotate_samples(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    let mut re = 1.0f32;
    let mut im = 0.0f32;
    for block in 0usize..16 {
        for j in 0usize..512 {
            let i = (block * 512 + j) * 2;
            let x = a[i];
            let y = a[i + 1];
            z[i] = x * re - y * im;
            z[i + 1] = x * im + y * re;
            let next_re = re * 0.8 - im * 0.6;
            im = re * 0.6 + im * 0.8;
            re = next_re;
        }
        let magnitude = re.hypot(im);
        re /= magnitude;
        im /= magnitude;
    }
    v[0] = re;
    v[1] = im;
}
#[inline(never)]
fn complex_quotient(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..8192 {
        let x: f64 = ((a[2 * i]) as f64);
        let y: f64 = ((a[2 * i + 1]) as f64);
        let u: f64 = ((b[2 * i]) as f64);
        let v: f64 = ((b[2 * i + 1]) as f64);
        let denominator = u * u + v * v;
        let real = (x * u + y * v) / denominator;
        let imag = (y * u - x * v) / denominator;
        z[2 * i] = ((real) as f32);
        z[2 * i + 1] = ((imag) as f32);
    }
}
fn choose_modular(x: i16, y: i16) -> i16 {
    if x.wrapping_sub(y) > 0 {
        x
    } else {
        y
    }
}
#[inline(never)]
fn quad_modular_max(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let left = choose_modular(a[i], a[i + 4096]);
        let right = choose_modular(a[i + 8192], a[i + 12288]);
        z[i] = choose_modular(left, right);
    }
}
#[inline(never)]
fn quad_sum(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..4096 {
        for channel in 0usize..4 {
            let j = channel * 4096 + i;
            z[j] = a[i].wrapping_add(b[j]);
        }
    }
}
#[inline(never)]
fn gather_masked_sum(a: &[i16], b: &[u16], c: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let pos: usize = ((b[i] & 4095) as usize);
        let x: i32 = ((a[pos]) as i32);
        let p: i32 = ((c[i] & 211) as i32);
        let q: i32 = ((c[i + 4096] & 123) as i32);
        let r: i32 = ((c[i + 8192] & 313) as i32);
        let s: i32 = ((c[i + 12288] & 387) as i32);
        let sum = x + p + q + r + s;
        z[i] = ((sum) as i16);
    }
}
#[inline(never)]
fn branch_metrics(a: &[i16], b: &[u8], c: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let state = i / 8;
        let index: usize = ((b[2 * i] & 14) as usize);
        let x: i32 = ((a[index / 2]) as i32);
        let p = if state % 2 == 0 { 211i32 } else { 0i32 };
        let q = if state < 2 { 123i32 } else { 0i32 };
        let r: i32 = ((c[i] & 313) as i32);
        let s: i32 = ((c[i + 32] & 387) as i32);
        let sum = x + p + q + r + s;
        z[i] = ((sum) as i16);
    }
}
#[inline(never)]
fn polar_frame(a: &[u8], z: &mut [u8], v: &mut [u8]) {
    for i in 0usize..1024 {
        v[i] = a[i];
    }
    let mut stride = 512usize;
    let mut branches = 1usize;
    for _ in 0usize..10 {
        for branch in 0usize..branches {
            let base = 2 * branch * stride;
            for bit in 0usize..stride {
                let first = v[base + 2 * bit];
                let second = v[base + 2 * bit + 1];
                z[base + bit] = first ^ second;
                z[base + bit + stride] = second;
            }
        }
        for i in 0usize..1024 {
            v[i] = z[i];
        }
        branches *= 2;
        stride /= 2;
    }
}
#[inline(never)]
fn polar_interleaved(a: &[u8], b: &[u8], c: &[u8], z: &mut [u8], v: &mut [u8]) {
    let mut left = 0usize;
    let mut right = 0usize;
    for i in 0usize..1024 {
        if a[i] & 1 == 1 {
            v[i] = b[left];
            left += 1;
        } else {
            v[i] = c[right];
            right += 1;
        }
    }
    let mut stride = 512usize;
    let mut branches = 1usize;
    for _ in 0usize..10 {
        for branch in 0usize..branches {
            let base = 2 * branch * stride;
            for bit in 0usize..stride {
                let first = v[base + 2 * bit];
                let second = v[base + 2 * bit + 1];
                z[base + bit] = first ^ second;
                z[base + bit + stride] = second;
            }
        }
        for i in 0usize..1024 {
            v[i] = z[i];
        }
        branches *= 2;
        stride /= 2;
    }
}
#[inline(never)]
fn update_trellis(a: &[u8], b: &[u8], z: &mut [u32], v: &mut [u8]) {
    for i in 0usize..64 {
        v[i] = 31;
    }
    for step in 0usize..256 {
        let source = step % 2 * 64;
        let dest = 64 - source;
        let mut best = 255u8;
        for half in 0usize..2 {
            let mut decisions = 0u32;
            for bit in 0usize..16 {
                let state = 16 * half + bit;
                let a0 = b[state] ^ a[2 * step];
                let a1 = b[state + 32] ^ a[2 * step + 1];
                let p: u16 = ((a0) as u16);
                let q: u16 = ((a1) as u16);
                let total = 1u16 + p + q;
                let metric: u8 = ((total >> 3) as u8);
                let other = 63u8 - metric;
                let x = v[source + state];
                let y = v[source + state + 32];
                let first = x.wrapping_add(metric);
                let second = y.wrapping_add(other);
                let third = x.wrapping_add(other);
                let fourth = y.wrapping_add(metric);
                let low = if first < second { first } else { second };
                let high = if third < fourth { third } else { fourth };
                v[dest + state * 2] = low;
                v[dest + state * 2 + 1] = high;
                if low < best {
                    best = low
                }
                if high < best {
                    best = high
                }
                let lo = if first < second { 0u32 } else { 1u32 };
                let hi = if third < fourth { 0u32 } else { 2u32 };
                let shift: u32 = ((bit * 2) as u32);
                decisions = decisions | ((lo | hi) << shift);
            }
            z[step * 2 + half] = decisions;
        }
        for i in 0usize..64 {
            v[dest + i] -= best;
        }
    }
}
#[inline(never)]
fn trace_trellis(a: &[u8], b: &[u8], z: &mut [u32], v: &mut [u8], w: &mut [u8]) {
    for i in 0usize..64 {
        v[i] = 31;
    }
    for step in 0usize..256 {
        let source = step % 2 * 64;
        let dest = 64 - source;
        let mut best = 255u8;
        for half in 0usize..2 {
            let mut decisions = 0u32;
            for bit in 0usize..16 {
                let state = 16 * half + bit;
                let a0 = b[state] ^ a[2 * step];
                let a1 = b[state + 32] ^ a[2 * step + 1];
                let p: u16 = ((a0) as u16);
                let q: u16 = ((a1) as u16);
                let total = 1u16 + p + q;
                let metric: u8 = ((total >> 3) as u8);
                let other = 63u8 - metric;
                let x = v[source + state];
                let y = v[source + state + 32];
                let first = x.wrapping_add(metric);
                let second = y.wrapping_add(other);
                let third = x.wrapping_add(other);
                let fourth = y.wrapping_add(metric);
                let low = if first < second { first } else { second };
                let high = if third < fourth { third } else { fourth };
                v[dest + state * 2] = low;
                v[dest + state * 2 + 1] = high;
                if low < best {
                    best = low
                }
                if high < best {
                    best = high
                }
                let lo = if first < second { 0u32 } else { 1u32 };
                let hi = if third < fourth { 0u32 } else { 2u32 };
                let shift: u32 = ((bit * 2) as u32);
                decisions = decisions | ((lo | hi) << shift);
            }
            z[step * 2 + half] = decisions;
        }
        for i in 0usize..64 {
            v[dest + i] -= best;
        }
    }
    let mut state = 0usize;
    for i in 1usize..64 {
        if v[i] < v[state] {
            state = i
        }
    }
    for j in 0usize..250 {
        let index = 249 - j;
        let word = z[(index + 6) * 2 + state / 32];
        let shift: u32 = ((state % 32) as u32);
        let decision = (word >> shift) & 1;
        w[index] = ((decision) as u8);
        let upper: usize = ((decision) as usize);
        state = state / 2 + upper * 32;
    }
}
#[inline(never)]
fn sparse_pack_f32(a: &[f32], b: &[f32], z: &mut [f32], v: &mut [i32], w: &mut [u32]) {
    let mut pos = 0usize;
    let mut first = 0i32;
    let mut last = 0i32;
    for row in 0usize..128 {
        let mut count = 0u32;
        z[pos + row] = b[row];
        for col in 0usize..128 {
            let value = a[row * 128 + col];
            if (value).abs() > 0.0 {
                let channel: i32 = ((col) as i32);
                if pos == 0 {
                    first = channel;
                } else {
                    v[pos - 1] = (channel - last) * 4;
                }
                last = channel;
                z[pos + row + 1] = value;
                count += 1;
                pos += 1;
            }
        }
        w[row] = count;
    }
    if pos != 0 {
        v[pos - 1] = (first - last) * 4;
    }
    w[128] = ((first) as u32);
}
#[inline(never)]
fn sparse_pack_u16(a: &[u16], b: &[u16], z: &mut [u16], v: &mut [i32], w: &mut [u32]) {
    let mut pos = 0usize;
    let mut first = 0i32;
    let mut last = 0i32;
    for row in 0usize..128 {
        let mut count = 0u32;
        z[pos + row] = b[row];
        for col in 0usize..128 {
            let value = a[row * 128 + col];
            if (value & 32767) != 0 {
                let channel: i32 = ((col) as i32);
                if pos == 0 {
                    first = channel;
                } else {
                    v[pos - 1] = (channel - last) * 2;
                }
                last = channel;
                z[pos + row + 1] = value;
                count += 1;
                pos += 1;
            }
        }
        w[row] = count;
    }
    if pos != 0 {
        v[pos - 1] = (first - last) * 2;
    }
    w[128] = ((first) as u32);
}
#[inline(never)]
fn sparse_gather_product(a: &[f32], b: &[f32], c: &[i32], z: &mut [f32]) {
    for point in 0usize..32 {
        let mut channel = 0i32;
        for row in 0usize..64 {
            let mut sum = b[row * 17];
            for j in 0usize..16 {
                let address: u32 = ((channel) as u32);
                let index: usize = ((address) as usize);
                sum += a[index * 32 + point] * b[row * 17 + 1 + j];
                channel += c[row * 16 + j];
            }
            z[row * 32 + point] = clip_unit(sum);
        }
    }
}
#[inline(never)]
fn tile_qs8_qb4w_metadata(a: &[u8], b: &[f32], c: &[f32], z: &mut [u8]) {
    for tile in 0usize..16 {
        let base = tile * 352;
        for lane in 0usize..8 {
            let channel = tile * 8 + lane;
            let mut correction = 0.0f32;
            for block in 0usize..2 {
                let scale = b[channel * 2 + block];
                let start = base + 32 + 144 * block;
                for j in 0usize..16 {
                    let code = a[channel * 32 + block * 16 + j];
                    let low: i32 = ((code & 15) as i32);
                    let high: i32 = ((code >> 4) as i32);
                    let value: f32 = ((low + high - 16) as f32);
                    correction -= value * 3.0 * scale;
                    z[start + j * 8 + lane] = code ^ 136;
                }
                let bits = (scale / 16.0).to_bits();
                z[start + 128 + lane * 2] = ((bits >> 16) as u8);
                z[start + 129 + lane * 2] = ((bits >> 24) as u8);
            }
            let adjustment = (correction).to_bits();
            let bias = (c[channel]).to_bits();
            z[base + 4 * lane..(base + 4 * lane) + 4].copy_from_slice(&adjustment.to_le_bytes());
            z[base + 320 + 4 * lane..(base + 320 + 4 * lane) + 4]
                .copy_from_slice(&bias.to_le_bytes());
        }
    }
}
fn fixed_root_15(x: i64, table: &[i64]) -> i64 {
    if x <= 0 {
        return 0;
    }
    let amount = (x.leading_zeros() - 49) & 62;
    let shift: i64 = ((amount) as i64);
    let normalized = x << shift;
    let slot: usize = ((normalized >> 11) as usize);
    let mut estimate = table[slot - 4];
    for _ in 0usize..3 {
        let square = (estimate * estimate) >> 12;
        let correction = 12288i64 - ((normalized * square) >> 15);
        estimate = (estimate * correction) >> 13;
    }
    ((normalized * estimate) >> 12) >> (shift / 2)
}
fn fixed_root_31(x: i64, table: &[i64]) -> i64 {
    if x <= 0 {
        return 0;
    }
    let amount = (x.leading_zeros() - 33) & 62;
    let shift: i64 = ((amount) as i64);
    let normalized = x << shift;
    let slot: usize = ((normalized >> 26) as usize);
    let mut estimate = table[slot - 8];
    for _ in 0usize..3 {
        let square = (estimate * estimate) >> 28;
        let correction = 805306368i64 - ((normalized * square) >> 31);
        estimate = (estimate * correction) >> 29;
    }
    ((normalized * estimate) >> 28) >> (shift / 2)
}
#[inline(never)]
fn fixed_magnitude_q15(a: &[i16], b: &[i64], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[2 * i]) as i64);
        let y: i64 = ((a[2 * i + 1]) as i64);
        let power = (x * x + y * y) >> 1;
        let length = fixed_root_31(power, b);
        z[i] = ((length >> 16) as i16);
    }
}
#[inline(never)]
fn fixed_magnitude_q31(a: &[i32], b: &[i64], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[2 * i]) as i64);
        let y: i64 = ((a[2 * i + 1]) as i64);
        let power = (x * x >> 33) + (y * y >> 33);
        let length = fixed_root_31(power, b);
        z[i] = ((length) as i32);
    }
}
#[inline(never)]
fn fixed_magnitude_fast_q15(a: &[i16], b: &[i64], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i64 = ((a[2 * i]) as i64);
        let y: i64 = ((a[2 * i + 1]) as i64);
        let power = (x * x + y * y) >> 17;
        let length = fixed_root_15(power, b);
        z[i] = ((length) as i16);
    }
}
#[inline(never)]
fn fixed_rms_q15(a: &[i16], b: &[i64], z: &mut [i16]) {
    let mut squares = 0i64;
    for i in 0usize..a.len() {
        let value: i64 = ((a[i]) as i64);
        let x = value;
        squares += x * x;
    }
    let power = (squares / 16384) >> 15;
    let length = fixed_root_15(power, b);
    z[0] = ((length) as i16);
}
#[inline(never)]
fn fixed_std_q15(a: &[i16], b: &[i64], z: &mut [i16]) {
    let mut sum = 0i64;
    let mut squares = 0i64;
    for i in 0usize..a.len() {
        let value: i64 = ((a[i]) as i64);
        let x = value;
        squares += x * x;
        sum += x;
    }
    let variance = squares / 16383 - sum * sum / 268419072;
    let power = variance >> 15;
    let length = fixed_root_15(power, b);
    z[0] = ((length) as i16);
}
#[inline(never)]
fn fixed_rms_q31(a: &[i32], b: &[i64], z: &mut [i32]) {
    let mut squares = 0i64;
    for i in 0usize..a.len() {
        let value: i64 = ((a[i]) as i64);
        let x = value;
        squares += x * x;
    }
    let power = (squares / 256) >> 31;
    let length = fixed_root_31(power, b);
    z[0] = ((length) as i32);
}
#[inline(never)]
fn fixed_std_q31(a: &[i32], b: &[i64], z: &mut [i32]) {
    let mut sum = 0i64;
    let mut squares = 0i64;
    for i in 0usize..a.len() {
        let value: i64 = ((a[i]) as i64);
        let x = value >> 8;
        squares += x * x;
        sum += x;
    }
    let variance = squares / 255 - sum * sum / 65280;
    let power = variance >> 15;
    let length = fixed_root_31(power, b);
    z[0] = ((length) as i32);
}
#[inline(never)]
fn sparse_filter_f32(a: &[f32], b: &[f32], c: &[u8], z: &mut [f32]) {
    for i in 0usize..4096 {
        let mut total = 0.0f32;
        for j in 0usize..8 {
            let delay: usize = ((c[j] & 63) as usize);
            let sample = a[i + 63 - delay];
            total += sample * b[j];
        }
        z[i] = total;
    }
}
#[inline(never)]
fn fir_lattice_f32(a: &[f32], b: &[f32], z: &mut [f32], v: &mut [f32]) {
    for j in 0usize..8 {
        v[j] = 0.0f32;
    }
    for i in 0usize..a.len() {
        let mut forward = a[i];
        let mut delayed = forward;
        for stage in 0usize..8 {
            let saved = v[stage];
            let reflection = b[stage];
            let residual = forward + saved * reflection;
            let backward = saved + forward * reflection;
            v[stage] = delayed;
            delayed = backward;
            forward = residual;
        }
        z[i] = forward;
    }
}
#[inline(never)]
fn iir_lattice_f32(a: &[f32], b: &[f32], z: &mut [f32], v: &mut [f32]) {
    for j in 0usize..8 {
        v[j] = 0.0f32;
    }
    for i in 0usize..a.len() {
        let mut forward = a[i];
        let mut sum = 0.0f32;
        for stage in 0usize..8 {
            let saved = v[stage];
            let reflection = b[stage];
            let residual = forward - saved * reflection;
            let backward = saved + residual * reflection;
            if stage > 0 {
                v[stage - 1] = backward
            }
            sum += backward * b[8 + stage];
            forward = residual;
        }
        v[7] = forward;
        z[i] = sum + forward * b[16];
    }
}
#[inline(never)]
fn sparse_filter_q15(a: &[i16], b: &[i16], c: &[u8], z: &mut [i16]) {
    for i in 0usize..4096 {
        let mut total = 0i32;
        for j in 0usize..8 {
            let delay: usize = ((c[j] & 63) as usize);
            let sample = a[i + 63 - delay];
            let x: i32 = ((sample) as i32);
            let y: i32 = ((b[j]) as i32);
            total += x * y;
        }
        z[i] = sat16(total >> 15);
    }
}
#[inline(never)]
fn fir_lattice_q15(a: &[i16], b: &[i16], z: &mut [i16], v: &mut [i16]) {
    for j in 0usize..8 {
        v[j] = 0i16;
    }
    for i in 0usize..a.len() {
        let mut forward = a[i];
        let mut delayed = forward;
        for stage in 0usize..8 {
            let saved = v[stage];
            let reflection = b[stage];
            let f: i32 = ((forward) as i32);
            let g: i32 = ((saved) as i32);
            let k: i32 = ((reflection) as i32);
            let residual = sat16(f + ((g * k) >> 15));
            let backward = sat16(g + ((f * k) >> 15));
            v[stage] = delayed;
            delayed = backward;
            forward = residual;
        }
        z[i] = forward;
    }
}
#[inline(never)]
fn iir_lattice_q15(a: &[i16], b: &[i16], z: &mut [i16], v: &mut [i16]) {
    for j in 0usize..8 {
        v[j] = 0i16;
    }
    for i in 0usize..a.len() {
        let mut forward = a[i];
        let mut sum = 0i64;
        for stage in 0usize..8 {
            let saved = v[stage];
            let reflection = b[stage];
            let f: i32 = ((forward) as i32);
            let g: i32 = ((saved) as i32);
            let k: i32 = ((reflection) as i32);
            let residual = sat16(f - ((g * k) >> 15));
            let updated: i32 = ((residual) as i32);
            let backward = sat16(g + ((updated * k) >> 15));
            if stage > 0 {
                v[stage - 1] = backward
            }
            let x: i64 = ((backward) as i64);
            let y: i64 = ((b[8 + stage]) as i64);
            sum += x * y;
            forward = residual;
        }
        v[7] = forward;
        let last: i64 = ((forward) as i64);
        let tap: i64 = ((b[16]) as i64);
        let shifted = (sum + last * tap) >> 15;
        let value: i32 = ((shifted) as i32);
        z[i] = sat16(value);
    }
}
#[inline(never)]
fn sparse_filter_q31(a: &[i32], b: &[i32], c: &[u8], z: &mut [i32]) {
    for i in 0usize..4096 {
        let mut total = 0i64;
        for j in 0usize..8 {
            let delay: usize = ((c[j] & 63) as usize);
            let sample = a[i + 63 - delay];
            let x: i64 = ((sample) as i64);
            let y: i64 = ((b[j]) as i64);
            total += x * y >> 32;
        }
        z[i] = ((total * 2) as i32);
    }
}
#[inline(never)]
fn fir_lattice_q31(a: &[i32], b: &[i32], z: &mut [i32], v: &mut [i32]) {
    for j in 0usize..8 {
        v[j] = 0i32;
    }
    for i in 0usize..a.len() {
        let mut forward = a[i];
        let mut delayed = forward;
        for stage in 0usize..8 {
            let saved = v[stage];
            let reflection = b[stage];
            let f: i64 = ((forward) as i64);
            let g: i64 = ((saved) as i64);
            let k: i64 = ((reflection) as i64);
            let next_f = f + (g * k >> 32) * 2;
            let next_g = g + (f * k >> 32) * 2;
            let residual: i32 = ((next_f) as i32);
            let backward: i32 = ((next_g) as i32);
            v[stage] = delayed;
            delayed = backward;
            forward = residual;
        }
        z[i] = forward;
    }
}
#[inline(never)]
fn iir_lattice_q31(a: &[i32], b: &[i32], z: &mut [i32], v: &mut [i32]) {
    for j in 0usize..8 {
        v[j] = 0i32;
    }
    for i in 0usize..a.len() {
        let mut forward = a[i];
        let mut sum = 0i64;
        for stage in 0usize..8 {
            let saved = v[stage];
            let reflection = b[stage];
            let f: i64 = ((forward) as i64);
            let g: i64 = ((saved) as i64);
            let k: i64 = ((reflection) as i64);
            let residual = sat32(f - ((g * k) >> 31));
            let updated: i64 = ((residual) as i64);
            let backward = sat32(g + ((updated * k) >> 31));
            if stage > 0 {
                v[stage - 1] = backward
            }
            let x: i64 = ((backward) as i64);
            let y: i64 = ((b[8 + stage]) as i64);
            sum += x * y;
            forward = residual;
        }
        v[7] = forward;
        let last: i64 = ((forward) as i64);
        let tap: i64 = ((b[16]) as i64);
        let shifted = (sum + last * tap) >> 31;
        let value: i32 = ((shifted) as i32);
        z[i] = value;
    }
}
#[inline(never)]
fn sparse_filter_q7(a: &[i8], b: &[i8], c: &[u8], z: &mut [i8]) {
    for i in 0usize..4096 {
        let mut total = 0i32;
        for j in 0usize..8 {
            let delay: usize = ((c[j] & 63) as usize);
            let sample = a[i + 63 - delay];
            let x: i32 = ((sample) as i32);
            let y: i32 = ((b[j]) as i32);
            total += x * y;
        }
        z[i] = sat8(total >> 7);
    }
}
#[inline(never)]
fn adaptive_f32(a: &[f32], b: &[f32], z: &mut [f32], v: &mut [f32], w: &mut [f32]) {
    for j in 0usize..8 {
        w[j] = 0.0f32;
    }
    for i in 0usize..1024 {
        let mut sum = 0.0f32;
        for j in 0usize..8 {
            sum += a[i + j] * w[j];
        }
        z[i] = sum;
        let error = b[i] - sum;
        v[i] = error;
        let gain = error * 0.03125;
        for j in 0usize..8 {
            w[j] += gain * a[i + j];
        }
    }
}
#[inline(never)]
fn adaptive_q15(a: &[i16], b: &[i16], z: &mut [i16], v: &mut [i16], w: &mut [i16]) {
    for j in 0usize..8 {
        w[j] = 0i16;
    }
    for i in 0usize..1024 {
        let mut sum = 0i64;
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((w[j]) as i64);
            sum += x * y;
        }
        let prediction: i32 = ((sum >> 15) as i32);
        z[i] = sat16(prediction);
        let error = b[i].wrapping_sub(z[i]);
        v[i] = error;
        let delta: i64 = ((error) as i64);
        let gain = delta >> 5;
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((w[j]) as i64);
            let updated = y + ((gain * x) >> 15);
            let value: i32 = ((updated) as i32);
            w[j] = sat16(value);
        }
    }
}
#[inline(never)]
fn adaptive_q31(a: &[i32], b: &[i32], z: &mut [i32], v: &mut [i32], w: &mut [i32]) {
    for j in 0usize..8 {
        w[j] = 0i32;
    }
    for i in 0usize..1024 {
        let mut sum = 0i64;
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((w[j]) as i64);
            sum += x * y;
        }
        let prediction: i32 = ((sum >> 31) as i32);
        z[i] = prediction;
        let error = b[i].wrapping_sub(z[i]);
        v[i] = error;
        let delta: i64 = ((error) as i64);
        let gain = delta >> 5;
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((w[j]) as i64);
            w[j] = sat32(y + ((gain * x) >> 32) * 2);
        }
    }
}
#[inline(never)]
fn adaptive_norm_f32(a: &[f32], b: &[f32], z: &mut [f32], v: &mut [f32], w: &mut [f32]) {
    for j in 0usize..8 {
        w[j] = 0.0f32;
    }
    let mut energy = 0.0f32;
    for i in 0usize..1024 {
        let leaving = if i == 0 { 0.0f32 } else { a[i - 1] };
        energy -= leaving * leaving;
        energy += a[i + 7] * a[i + 7];
        let mut sum = 0.0f32;
        for j in 0usize..8 {
            sum += a[i + j] * w[j];
        }
        z[i] = sum;
        let error = b[i] - sum;
        v[i] = error;
        let gain = error * 0.03125 / (energy + 0.000000119209289);
        for j in 0usize..8 {
            w[j] += gain * a[i + j];
        }
    }
}
#[inline(never)]
fn prediction_coefficients(a: &[f32], z: &mut [f32]) {
    z[0] = a[1] / a[0];
    let mut error = a[0] - a[1] * z[0];
    for p in 1usize..64 {
        let mut left = 0.0f32;
        let mut right = 0.0f32;
        for j in 0usize..p {
            left += z[j] * a[p - j];
            right += z[j] * a[j + 1];
        }
        let reflection = (a[p + 1] - left) / (a[0] - right);
        for j in 0usize..(p + 1) / 2 {
            let opposite = p - 1 - j;
            let x = z[j];
            let y = z[opposite];
            z[j] = x - reflection * y;
            z[opposite] = y - reflection * x;
        }
        z[p] = reflection;
        error *= 1.0 - reflection * reflection;
    }
    z[64] = error;
}
#[inline(never)]
fn mat_trans_half_bits(a: &[u16], z: &mut [u16]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            let src = (row * 128 + col) * 1;
            let dst = (col * 128 + row) * 1;
            z[dst] = a[src];
        }
    }
}
#[inline(never)]
fn mat_cmplx_trans_half_bits(a: &[u16], z: &mut [u16]) {
    for row in 0usize..128 {
        for col in 0usize..128 {
            let src = (row * 128 + col) * 2;
            let dst = (col * 128 + row) * 2;
            z[dst] = a[src];
            z[dst + 1] = a[src + 1];
        }
    }
}
#[inline(never)]
fn reflection_f32(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    let mut tail = 0.0f32;
    for i in 1usize..a.len() {
        z[i] = a[i];
        tail += a[i] * a[i];
    }
    if tail <= 0.0000001 {
        v[0] = 0.0;
        for i in 0usize..z.len() {
            z[i] = 0.0;
        }
    } else {
        let alpha = a[0];
        let length = (alpha * alpha + tail).sqrt();
        let beta = if alpha > 0.0 { -length } else { length };
        let gain = 1.0f32 / (alpha - beta);
        z[0] = 1.0;
        for i in 1usize..z.len() {
            z[i] *= gain;
        }
        v[0] = (beta - alpha) / beta;
    }
}
#[inline(never)]
fn inverse_matrix_f32(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    for i in 0usize..1024 {
        v[i] = a[i];
        z[i] = if i % 33 == 0 { 1.0f32 } else { 0.0 };
    }
    for k in 0usize..32 {
        let mut pivot = k;
        for row in k + 1..32 {
            let candidate = (v[row * 32 + k]).abs();
            let current = (v[pivot * 32 + k]).abs();
            if candidate > current {
                pivot = row
            }
        }
        if pivot != k {
            for j in k..32 {
                let swap = v[k * 32 + j];
                v[k * 32 + j] = v[pivot * 32 + j];
                v[pivot * 32 + j] = swap;
            }
            for j in 0usize..32 {
                let swap = z[k * 32 + j];
                z[k * 32 + j] = z[pivot * 32 + j];
                z[pivot * 32 + j] = swap;
            }
        }
        let gain = 1.0f32 / v[k * 33];
        for j in k..32 {
            v[k * 32 + j] *= gain;
        }
        for j in 0usize..32 {
            z[k * 32 + j] *= gain;
        }
        for row in 0usize..32 {
            if row != k {
                let multiplier = v[row * 32 + k];
                for j in k..32 {
                    v[row * 32 + j] -= multiplier * v[k * 32 + j];
                }
                for j in 0usize..32 {
                    z[row * 32 + j] -= multiplier * z[k * 32 + j];
                }
            }
        }
    }
}
#[inline(never)]
fn pivot_factor_f32(a: &[f32], z: &mut [f32], v: &mut [f32], w: &mut [u16]) {
    for i in 0usize..1024 {
        z[i] = a[i];
        v[i] = 0.0;
    }
    for k in 0usize..32 {
        let mut pivot = k;
        for row in k + 1..32 {
            if z[row * 33] > z[pivot * 33] {
                pivot = row
            }
        }
        w[k] = ((pivot) as u16);
        if pivot != k {
            for j in 0usize..32 {
                let swap = z[k * 32 + j];
                z[k * 32 + j] = z[pivot * 32 + j];
                z[pivot * 32 + j] = swap;
            }
            for j in 0usize..32 {
                let swap = z[j * 32 + k];
                z[j * 32 + k] = z[j * 32 + pivot];
                z[j * 32 + pivot] = swap;
            }
        }
        let diagonal = z[k * 33];
        for row in k + 1..32 {
            let value = z[row * 32 + k];
            for col in k + 1..32 {
                z[row * 32 + col] -= value * z[col * 32 + k] / diagonal;
            }
        }
        for row in k + 1..32 {
            z[row * 32 + k] /= diagonal;
        }
    }
    for row in 0usize..32 {
        for col in row + 1..32 {
            z[row * 32 + col] = 0.0;
        }
        v[row * 33] = z[row * 33];
        z[row * 33] = 1.0;
    }
}
#[inline(never)]
fn reflection_f64(a: &[f64], z: &mut [f64], v: &mut [f64]) {
    let mut tail = 0.0f64;
    for i in 1usize..a.len() {
        z[i] = a[i];
        tail += a[i] * a[i];
    }
    if tail <= 0.0000001 {
        v[0] = 0.0;
        for i in 0usize..z.len() {
            z[i] = 0.0;
        }
    } else {
        let alpha = a[0];
        let length = (alpha * alpha + tail).sqrt();
        let beta = if alpha > 0.0 { -length } else { length };
        let gain = 1.0f64 / (alpha - beta);
        z[0] = 1.0;
        for i in 1usize..z.len() {
            z[i] *= gain;
        }
        v[0] = (beta - alpha) / beta;
    }
}
#[inline(never)]
fn inverse_matrix_f64(a: &[f64], z: &mut [f64], v: &mut [f64]) {
    for i in 0usize..1024 {
        v[i] = a[i];
        z[i] = if i % 33 == 0 { 1.0f64 } else { 0.0 };
    }
    for k in 0usize..32 {
        let mut pivot = k;
        for row in k + 1..32 {
            let candidate = (v[row * 32 + k]).abs();
            let current = (v[pivot * 32 + k]).abs();
            if candidate > current {
                pivot = row
            }
        }
        if pivot != k {
            for j in k..32 {
                let swap = v[k * 32 + j];
                v[k * 32 + j] = v[pivot * 32 + j];
                v[pivot * 32 + j] = swap;
            }
            for j in 0usize..32 {
                let swap = z[k * 32 + j];
                z[k * 32 + j] = z[pivot * 32 + j];
                z[pivot * 32 + j] = swap;
            }
        }
        let gain = 1.0f64 / v[k * 33];
        for j in k..32 {
            v[k * 32 + j] *= gain;
        }
        for j in 0usize..32 {
            z[k * 32 + j] *= gain;
        }
        for row in 0usize..32 {
            if row != k {
                let multiplier = v[row * 32 + k];
                for j in k..32 {
                    v[row * 32 + j] -= multiplier * v[k * 32 + j];
                }
                for j in 0usize..32 {
                    z[row * 32 + j] -= multiplier * z[k * 32 + j];
                }
            }
        }
    }
}
#[inline(never)]
fn pivot_factor_f64(a: &[f64], z: &mut [f64], v: &mut [f64], w: &mut [u16]) {
    for i in 0usize..1024 {
        z[i] = a[i];
        v[i] = 0.0;
    }
    for k in 0usize..32 {
        let mut pivot = k;
        for row in k + 1..32 {
            if z[row * 33] > z[pivot * 33] {
                pivot = row
            }
        }
        w[k] = ((pivot) as u16);
        if pivot != k {
            for j in 0usize..32 {
                let swap = z[k * 32 + j];
                z[k * 32 + j] = z[pivot * 32 + j];
                z[pivot * 32 + j] = swap;
            }
            for j in 0usize..32 {
                let swap = z[j * 32 + k];
                z[j * 32 + k] = z[j * 32 + pivot];
                z[j * 32 + pivot] = swap;
            }
        }
        let diagonal = z[k * 33];
        for row in k + 1..32 {
            let value = z[row * 32 + k];
            for col in k + 1..32 {
                z[row * 32 + col] -= value * z[col * 32 + k] / diagonal;
            }
        }
        for row in k + 1..32 {
            z[row * 32 + k] /= diagonal;
        }
    }
    for row in 0usize..32 {
        for col in row + 1..32 {
            z[row * 32 + col] = 0.0;
        }
        v[row * 33] = z[row * 33];
        z[row * 33] = 1.0;
    }
}
#[inline(never)]
fn insertion_order(a: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for i in 1usize..z.len() {
        let mut j = i;
        while j > 0 && z[j] < z[j - 1] {
            let value = z[j];
            z[j] = z[j - 1];
            z[j - 1] = value;
            j -= 1;
        }
    }
}
#[inline(never)]
fn merge_order(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    let mut width = 1usize;
    for _ in 0usize..12 {
        for block in 0usize..2048 / width {
            let start = block * 2 * width;
            let mid = start + width;
            let end = mid + width;
            let mut left = start;
            let mut right = mid;
            for i in start..end {
                let mut j = right;
                if left < mid && (right >= end || z[left] <= z[right]) {
                    j = left;
                    left += 1;
                } else {
                    right += 1;
                }
                v[i] = z[j];
            }
        }
        for i in 0usize..4096 {
            z[i] = v[i];
        }
        width *= 2;
    }
}
#[inline(never)]
fn radix4_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        for stage in 0usize..2 {
            let gap = if stage == 0 { 4usize } else { 1usize };
            for index in 0usize..4 {
                let start = 32 * block + 2 * (index / gap * gap * 4 + index % gap);
                let tw = 2 * (index % gap);
                let second = start + 2 * gap;
                let third = start + 4 * gap;
                let fourth = start + 6 * gap;
                let even_re = z[start] + z[third];
                let even_im = z[start + 1] + z[third + 1];
                let odd_re = z[second] + z[fourth];
                let odd_im = z[second + 1] + z[fourth + 1];
                let dx = z[start] - z[third];
                let dy = z[start + 1] - z[third + 1];
                let du = z[second] - z[fourth];
                let dv = z[second + 1] - z[fourth + 1];
                z[start] = even_re + odd_re;
                z[start + 1] = even_im + odd_im;
                let re1 = dx + dv;
                let im1 = dy - du;
                z[third] = re1 * b[tw * 1] + im1 * b[tw * 1 + 1];
                z[third + 1] = im1 * b[tw * 1] - re1 * b[tw * 1 + 1];
                let re2 = even_re - odd_re;
                let im2 = even_im - odd_im;
                z[second] = re2 * b[tw * 2] + im2 * b[tw * 2 + 1];
                z[second + 1] = im2 * b[tw * 2] - re2 * b[tw * 2 + 1];
                let re3 = dx - dv;
                let im3 = dy + du;
                z[fourth] = re3 * b[tw * 3] + im3 * b[tw * 3 + 1];
                z[fourth + 1] = im3 * b[tw * 3] - re3 * b[tw * 3 + 1];
            }
        }
    }
}
#[inline(never)]
fn entropy_f64(a: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        let p = a[i];
        total += p * (p).ln();
    }
    z[0] = -total;
}
#[inline(never)]
fn kullback_leibler_f64(a: &[f64], b: &[f64], z: &mut [f64]) {
    let mut total = 0.0f64;
    for i in 0usize..a.len() {
        let p = a[i];
        total += p * (b[i] / p).ln();
    }
    z[0] = -total;
}
#[inline(never)]
fn interpolated_exponential(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..a.len() {
        let x = a[i];
        let scaled = x * 1.4426950408889634;
        let floor = (scaled).floor();
        let power: i32 = ((floor) as i32);
        let position = (scaled - floor) * 256.0;
        let raw: i32 = ((position) as i32);
        let index = if raw > 255 { 255i32 } else { raw };
        let unsigned: u32 = ((index) as u32);
        let j: usize = ((unsigned) as usize);
        let whole: f32 = ((index) as f32);
        let fraction = position - whole;
        z[i] = (b[j] + (b[j + 1] - b[j]) * fraction) * exponent_field(power);
    }
}
#[inline(never)]
fn block_dot_binary(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..128 {
        let mut subtotal = 0.0f32;
        for group in 0usize..4 {
            let base = block * 4 + group;
            let mut sum = 0i32;
            for j in 0usize..32 {
                let word: i32 = ((a[base * 4 + j / 8]) as i32);
                let shift: i32 = ((j % 8 * 1) as i32);
                let x: i32 = ((b[base * 32 + j]) as i32);
                sum += if ((word >> shift) & 1) == 1 { x } else { -x };
            }
            let value: f32 = ((sum) as f32);
            subtotal += c[base] * value;
        }
        total += c[512 + block] * subtotal;
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_two_bit(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..256 {
        let mut subtotal = 0.0f32;
        for group in 0usize..2 {
            let base = block * 2 + group;
            let mut sum = 0i32;
            for j in 0usize..32 {
                let word: i32 = ((a[base * 8 + j / 4]) as i32);
                let shift: i32 = ((j % 4 * 2) as i32);
                let x: i32 = ((b[base * 32 + j]) as i32);
                sum += (((word >> shift) & 3) - 1) * x;
            }
            let value: f32 = ((sum) as f32);
            subtotal += c[base] * value;
        }
        total += c[512 + block] * subtotal;
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_ternary_split(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..128 {
        let mut offset = 0usize;
        let mut digits = [0i32; 128];
        let mut factor0 = 1i32;
        for _ in 0usize..5 {
            for lane in 0usize..16 {
                let code: i32 = ((a[block * 26 + 0 + lane]) as i32);
                let digit = (((code * factor0) & 255) * 3 >> 8) - 1;
                digits[offset] = digit;
                offset += 1;
            }
            factor0 *= 3;
        }
        let mut factor1 = 1i32;
        for _ in 0usize..5 {
            for lane in 0usize..8 {
                let code: i32 = ((a[block * 26 + 16 + lane]) as i32);
                let digit = (((code * factor1) & 255) * 3 >> 8) - 1;
                digits[offset] = digit;
                offset += 1;
            }
            factor1 *= 3;
        }
        let mut factor2 = 1i32;
        for _ in 0usize..4 {
            for lane in 0usize..2 {
                let code: i32 = ((a[block * 26 + 24 + lane]) as i32);
                let digit = (((code * factor2) & 255) * 3 >> 8) - 1;
                digits[offset] = digit;
                offset += 1;
            }
            factor2 *= 3;
        }
        let mut mid = 0.0f32;
        for j in 0usize..4 {
            let mut sum = 0i32;
            for k in 0usize..32 {
                let value: i32 = ((b[block * 128 + j * 32 + k]) as i32);
                sum += digits[j * 32 + k] * value;
            }
            let subtotal: f32 = ((sum) as f32);
            mid += c[block * 4 + j] * subtotal;
        }
        total += c[512 + block] * mid;
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_ternary(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let mut offset = 0usize;
        let mut sum = 0i32;
        let mut factor0 = 1i32;
        for _ in 0usize..5 {
            for lane in 0usize..32 {
                let code: i32 = ((a[block * 52 + 0 + lane]) as i32);
                let digit = (((code * factor0) & 255) * 3 >> 8) - 1;
                let value: i32 = ((b[block * 256 + offset]) as i32);
                sum += digit * value;
                offset += 1;
            }
            factor0 *= 3;
        }
        let mut factor1 = 1i32;
        for _ in 0usize..5 {
            for lane in 0usize..16 {
                let code: i32 = ((a[block * 52 + 32 + lane]) as i32);
                let digit = (((code * factor1) & 255) * 3 >> 8) - 1;
                let value: i32 = ((b[block * 256 + offset]) as i32);
                sum += digit * value;
                offset += 1;
            }
            factor1 *= 3;
        }
        let mut factor2 = 1i32;
        for _ in 0usize..4 {
            for lane in 0usize..4 {
                let code: i32 = ((a[block * 52 + 48 + lane]) as i32);
                let digit = (((code * factor2) & 255) * 3 >> 8) - 1;
                let value: i32 = ((b[block * 256 + offset]) as i32);
                sum += digit * value;
                offset += 1;
            }
            factor2 *= 3;
        }
        let subtotal: f32 = ((sum) as f32);
        total += subtotal * (c[block] * c[64 + block]);
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_ternary_pairs(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let mut sum = 0i32;
        for group in 0usize..2 {
            for plane in 0usize..4 {
                let shift: i32 = ((plane * 2) as i32);
                for lane in 0usize..32 {
                    let code: i32 = ((a[block * 64 + group * 32 + lane]) as i32);
                    let value: i32 = ((b[block * 256 + group * 128 + plane * 32 + lane]) as i32);
                    sum += value * (((code >> shift) & 3) - 1);
                }
            }
        }
        let subtotal: f32 = ((sum) as f32);
        total += subtotal * (c[block] * c[64 + block]);
    }
    z[0] = total;
}
fn twice_minifloat(code: i32) -> i32 {
    let fraction = code & 1;
    let exponent = (code >> 1) & 3;
    let magnitude = if exponent == 0 {
        fraction
    } else {
        (2 + fraction) << (exponent - 1)
    };
    if code & 8 == 0 {
        magnitude
    } else {
        -magnitude
    }
}
#[inline(never)]
fn block_dot_minifloat_16(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..1024 {
        let mut low = 0i32;
        let mut high = 0i32;
        for j in 0usize..8 {
            let byte: i32 = ((a[block * 8 + j]) as i32);
            let first: i32 = ((b[block * 16 + j]) as i32);
            let second: i32 = ((b[block * 16 + j + 8]) as i32);
            low += first * twice_minifloat(byte & 15);
            high += second * twice_minifloat(byte >> 4);
        }
        let sum: f32 = ((low + high) as f32);
        total += c[block / 2] * c[512 + block] * sum;
    }
    z[0] = total;
}
#[inline(never)]
fn block_dot_minifloat_32(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..512 {
        let mut low = 0i32;
        let mut high = 0i32;
        for j in 0usize..16 {
            let byte: i32 = ((a[block * 16 + j]) as i32);
            let first: i32 = ((b[block * 32 + j]) as i32);
            let second: i32 = ((b[block * 32 + j + 16]) as i32);
            low += first * twice_minifloat(byte & 15);
            high += second * twice_minifloat(byte >> 4);
        }
        let sum: f32 = ((low + high) as f32);
        total += c[block / 1] * c[512 + block] * sum;
    }
    z[0] = total;
}
#[inline(never)]
fn quantize_groups(a: &[f32], z: &mut [i8], v: &mut [i16], w: &mut [f32]) {
    for block in 0usize..64 {
        let base = block * 256;
        let mut peak = 0.0f32;
        for j in 0usize..256 {
            let x = a[base + j];
            let abs_x = (x).abs();
            let abs_peak = (peak).abs();
            if abs_x > abs_peak {
                peak = x
            }
        }
        let scale = -127.0f32 / peak;
        for j in 0usize..256 {
            let rounded = (a[base + j] * scale).round_ties_even();
            let code: i32 = ((rounded) as i32);
            z[base + j] = sat8(code);
        }
        for j in 0usize..16 {
            let mut subtotal = 0i32;
            for k in 0usize..16 {
                subtotal += ((z[base + 16 * j + k]) as i32);
            }
            v[16 * block + j] = ((subtotal) as i16);
        }
        w[block] = 1.0f32 / scale;
    }
}
#[inline(never)]
fn pack_float8(a: &[f32], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let bits = (x).to_bits();
        let sign: u8 = ((bits >> 24) as u8);
        let magnitude = (x).abs();
        let mut code = 126u32;
        if magnitude < 0.015625 {
            let scaled = (magnitude * 512.0).round_ties_even();
            code = ((scaled) as u32);
        } else if magnitude < 448.0 {
            let exponent = ((bits >> 23) & 255) - 120;
            let mantissa = bits & 8388607;
            let upper = mantissa >> 20;
            let remainder = mantissa & 1048575;
            let increment = if remainder > 524288 || (remainder == 524288 && (upper & 1) == 1) {
                1u32
            } else {
                0u32
            };
            code = exponent * 8 + upper + increment;
        }
        let value: u8 = ((code) as u8);
        z[i] = (sign & 128) | value;
    }
}
#[inline(never)]
fn float8_dot(a: &[u8], b: &[f32], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        let index: usize = ((a[i]) as usize);
        total += c[index] * b[i];
    }
    z[0] = total;
}
#[inline(never)]
fn rational_sin(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let turns = (a[i] * 0.15915494).round_ties_even();
        let reduced = (a[i] - turns * 6.28125) - turns * 0.0019353072;
        let phase = reduced;
        let right = 3.1415927f32 - phase;
        let upper = if phase < right { phase } else { right };
        let left = -3.1415927f32 - upper;
        let lower = if upper > left { upper } else { left };
        let reflected = 3.1415927f32 - lower;
        let x = if lower < reflected { lower } else { reflected };
        let square = x * x;
        let numerator = x * ((0.0032340581529f32 * square + -0.13314664364) * square + 1.0);
        let denominator = ((0.00048770775902f32 * square + 0.033519912511) * square + 1.0);
        z[i] = numerator / denominator;
    }
}
#[inline(never)]
fn rational_cos(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let turns = (a[i] * 0.15915494).round_ties_even();
        let reduced = (a[i] - turns * 6.28125) - turns * 0.0019353072;
        let phase = (1.5707963705f32 - reduced) - 0.000000043711388;
        let right = 3.1415927f32 - phase;
        let upper = if phase < right { phase } else { right };
        let left = -3.1415927f32 - upper;
        let lower = if upper > left { upper } else { left };
        let reflected = 3.1415927f32 - lower;
        let x = if lower < reflected { lower } else { reflected };
        let square = x * x;
        let numerator = x * ((0.0032340581529f32 * square + -0.13314664364) * square + 1.0);
        let denominator = ((0.00048770775902f32 * square + 0.033519912511) * square + 1.0);
        z[i] = numerator / denominator;
    }
}
#[inline(never)]
fn rational_gelu(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let raw = a[i];
        let x = if raw < -5.1158981323 {
            -5.1158981323f32
        } else if raw > 5.1158981323 {
            5.1158981323f32
        } else {
            raw
        };
        let square = x * x;
        let numerator = x
            * (((((0.000000045835321316f32 * square + 0.000012609783880) * square
                + 0.00032973114867)
                * square
                + 0.0093065137044)
                * square
                + 0.066972173750)
                * square
                + 0.79788452387);
        let denominator = (((((0.0000011988805682f32 * square + 0.000072267655923) * square
            + 0.0018622842617)
            * square
            + 0.028431978077)
            * square
            + 0.25060352683)
            * square
            + 1.0);
        z[i] = (raw * 0.5) * (numerator / denominator + 1.0);
    }
}
#[inline(never)]
fn rational_approxgelu(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let raw = a[i];
        let x = if raw < -4.86115026 {
            -4.86115026f32
        } else if raw > 4.86115026 {
            4.86115026f32
        } else {
            raw
        };
        let square = x * x;
        let numerator = x
            * (((((0.000000049544411240f32 * square + 0.000014302649106) * square
                + 0.00026887017884)
                * square
                + 0.0072898347862)
                * square
                + 0.060803253204)
                * square
                + 0.79788458347);
        let denominator = (((((0.0000013433452750f32 * square + 0.000076477612311) * square
            + 0.0013060354395)
            * square
            + 0.024381054565)
            * square
            + 0.24369759858)
            * square
            + 1.0);
        z[i] = (raw * 0.5) * (numerator / denominator + 1.0);
    }
}
#[inline(never)]
fn rational_tanh(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let raw = a[i];
        let x = if raw < -7.8522667885 {
            -7.8522667885f32
        } else if raw > 7.8522667885 {
            7.8522667885f32
        } else {
            raw
        };
        let square = x * x;
        let numerator = x
            * ((((0.000000014248920266f32 * square + 0.000021235626264) * square
                + 0.0035330520477)
                * square
                + 0.13412411511)
                * square
                + 1.0);
        let denominator = ((((0.00000081365948290f32 * square + 0.00033472978976) * square
            + 0.026018999517)
            * square
            + 0.46745735407)
            * square
            + 1.0);
        z[i] = numerator / denominator;
    }
}
#[inline(never)]
fn reduced_elu(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let argument = x;
        let encoded = argument * 1.4426950408889634 + 12583039.0;
        let bits = (encoded).to_bits();
        let factor = f32::from_bits(bits.wrapping_shl(23));
        let multiple = encoded - 12583039.0;
        let r = (multiple * -0.693147659301757812 + argument) + multiple * 0.0000004787418106388941;
        let p = ((((0.00138645200058817863f32 * r + 0.00836653169244527817) * r
            + 0.04166750237345695496)
            * r
            + 0.16666543483734130859)
            * r
            + 0.49999997019767761230);
        let scaled = r * factor;
        let negative = (p * r * scaled + scaled) + (factor - 1.0);
        z[i] = if x < 0.0 { negative } else { x };
    }
}
#[inline(never)]
fn reduced_sigmoid(a: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let x = a[i];
        let argument = (x).abs();
        let encoded = argument * -1.4426950408889634 + 12583039.0;
        let bits = (encoded).to_bits();
        let factor = f32::from_bits(bits.wrapping_shl(23));
        let multiple = encoded - 12583039.0;
        let r = (multiple * 0.693145751953125000 + argument) + multiple * 0.0000014286067653301870;
        let p = ((((-0.00828929059207439423f32 * r + 0.04189782217144966125) * r
            - 0.16667652130126953125)
            * r
            + 0.49999150633811950684)
            * r
            - 0.99999970197677612305);
        let scaled = r * factor;
        let e = scaled * p + factor;
        let low = e / (e + 1.0);
        z[i] = if x > 0.0 { 1.0 - low } else { low };
    }
}
fn rounded_high(x: i32, y: i32) -> i32 {
    sat32((x as i64 * y as i64 + 1073741824) >> 31)
}
fn divide_round(x: i32, shift: i32) -> i32 {
    ((x as i64 + (1i64 << (shift - 1)) - i64::from(x < 0)) >> shift) as i32
}
fn reciprocal_unit(x: i32) -> i32 {
    let half = ((x as i64 + 2147483648) / 2) as i32;
    let mut estimate = 1515870810 + rounded_high(half, -1010580540);
    for _ in 0..3 {
        let residual = 536870912 - rounded_high(half, estimate);
        estimate += rounded_high(estimate, residual).saturating_mul(4);
    }
    estimate.saturating_mul(2)
}
fn negative_exponential(x: i32) -> i32 {
    if x == 0 {
        return 2147483647;
    }
    let reduced = (x & 16777215) - 16777216;
    let remainder = reduced - x;
    let centered = reduced * 32 + 268435456;
    let square = rounded_high(centered, centered);
    let cube = rounded_high(square, centered);
    let fourth = rounded_high(square, square);
    let tail = rounded_high(divide_round(fourth, 2) + cube, 715827883);
    let adjustment = centered + divide_round(square + tail, 1);
    let mut estimate = 1895147668i32 + rounded_high(1895147668, adjustment);
    if (remainder & 16777216) != 0 {
        estimate = rounded_high(estimate, 1672461947)
    }
    if (remainder & 33554432) != 0 {
        estimate = rounded_high(estimate, 1302514674)
    }
    if (remainder & 67108864) != 0 {
        estimate = rounded_high(estimate, 790015084)
    }
    if (remainder & 134217728) != 0 {
        estimate = rounded_high(estimate, 290630308)
    }
    if (remainder & 268435456) != 0 {
        estimate = rounded_high(estimate, 39332535)
    }
    if (remainder & 536870912) != 0 {
        estimate = rounded_high(estimate, 720401)
    }
    if (remainder & 1073741824) != 0 {
        estimate = rounded_high(estimate, 242)
    }
    estimate
}
#[inline(never)]
fn fixed_exponential(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        z[i] = negative_exponential(a[i] | -2147483648i32);
    }
}
#[inline(never)]
fn fixed_reciprocal(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        z[i] = reciprocal_unit(a[i] & 2147483647);
    }
}
#[inline(never)]
fn probability_i8(a: &[i8], z: &mut [i8]) {
    for row in 0usize..256 {
        let base = row * 64;
        let mut best = a[base];
        for j in 1usize..64 {
            let x = a[base + j];
            if x > best {
                best = x
            }
        }
        let peak: i32 = ((best) as i32);
        let mut total = 0i32;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let delta = x - peak;
            if delta >= -128 {
                let power = rounded_high(delta * 4194304, 1610612736);
                total += divide_round(negative_exponential(power), 12);
            }
        }
        let leading = total.leading_zeros();
        let count: i32 = ((leading) as i32);
        let normalized = (total << count) & 2147483647;
        let gain = reciprocal_unit(normalized);
        let shift = 35 - count;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let delta = x - peak;
            if delta >= -128 {
                let power = rounded_high(delta * 4194304, 1610612736);
                let prob = divide_round(rounded_high(gain, negative_exponential(power)), shift);
                z[base + j] = sat8(prob - 128);
            } else {
                z[base + j] = -128;
            }
        }
    }
}
#[inline(never)]
fn probability_u8(a: &[u8], z: &mut [u8]) {
    for row in 0usize..256 {
        let base = row * 64;
        let mut best = a[base];
        for j in 1usize..64 {
            let x = a[base + j];
            if x > best {
                best = x
            }
        }
        let peak: i32 = ((best) as i32);
        let mut total = 0i32;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let delta = x - peak;
            if delta >= -128 {
                let power = rounded_high(delta * 4194304, 1610612736);
                total += divide_round(negative_exponential(power), 12);
            }
        }
        let leading = total.leading_zeros();
        let count: i32 = ((leading) as i32);
        let normalized = (total << count) & 2147483647;
        let gain = reciprocal_unit(normalized);
        let shift = 35 - count;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let delta = x - peak;
            if delta >= -128 {
                let power = rounded_high(delta * 4194304, 1610612736);
                let prob = divide_round(rounded_high(gain, negative_exponential(power)), shift);
                z[base + j] = if prob > 255 { 255u8 } else { ((prob) as u8) };
            } else {
                z[base + j] = 0;
            }
        }
    }
}
#[inline(never)]
fn probability_i16(a: &[i8], z: &mut [i16]) {
    for row in 0usize..256 {
        let base = row * 64;
        let mut best = a[base];
        for j in 1usize..64 {
            let x = a[base + j];
            if x > best {
                best = x
            }
        }
        let peak: i32 = ((best) as i32);
        let mut total = 0i32;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let delta = x - peak;
            if delta >= -128 {
                let power = rounded_high(delta * 4194304, 1610612736);
                total += divide_round(negative_exponential(power), 12);
            }
        }
        let leading = total.leading_zeros();
        let count: i32 = ((leading) as i32);
        let normalized = (total << count) & 2147483647;
        let gain = reciprocal_unit(normalized);
        let shift = 27 - count;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let delta = x - peak;
            if delta >= -128 {
                let power = rounded_high(delta * 4194304, 1610612736);
                let prob = divide_round(rounded_high(gain, negative_exponential(power)), shift);
                z[base + j] = sat16(prob - 32768);
            } else {
                z[base + j] = -32768;
            }
        }
    }
}
fn decode_node(z: &mut [f32], v: &mut [u8], stage: usize, bit: usize, row: usize) {
    let span = 1usize << stage;
    let block = row / (2 * span) * (2 * span);
    let left = block + 2 * (row % span);
    let next_plane = (stage + 1) * 256;
    let target = stage * 256 + row;
    if row & span != 0 {
        let choice = v[stage * 256 + (bit >> stage) - 1];
        let x = z[next_plane + left];
        let y = z[next_plane + left + 1];
        z[target] = if choice == 0 { y + x } else { y - x };
    } else {
        if stage < 7 {
            for side in 0usize..2 {
                for j in 0usize..(bit / 2) {
                    let index = stage * 256 + j * 2;
                    let other = v[index + 1];
                    v[next_plane + j] = if side == 0 { v[index] ^ other } else { other };
                }
                decode_node(z, v, stage + 1, bit, left + side);
            }
        }
        let x = z[next_plane + left];
        let y = z[next_plane + left + 1];
        let sign = 1.0f32.copysign(x) * 1.0f32.copysign(y);
        let ax = (x).abs();
        let ay = (y).abs();
        z[target] = sign * if ax > ay { ay } else { ax }
    }
}
#[inline(never)]
fn polar_decode(a: &[f32], z: &mut [f32], v: &mut [u8]) {
    for i in 0usize..256 {
        z[2048 + i] = a[i];
    }
    for i in 0usize..256 {
        decode_node(z, v, 0, i, i);
        v[i] = if z[i] > 0.0 { 0u8 } else { 1u8 };
    }
}
#[inline(never)]
fn polar_clean_frame(z: &mut [f32], v: &mut [u8]) {
    for i in 0usize..256 {
        z[2048 + i] = 1.0f32;
    }
    for i in 0usize..256 {
        decode_node(z, v, 0, i, i);
        v[i] = if z[i] > 0.0 { 0u8 } else { 1u8 };
    }
    for i in 256usize..2304 {
        z[i] = 0.0;
        v[i] = 0;
    }
}
fn gate_lookup(table: &[i32], x: i32, sigmoid: bool) -> i16 {
    let mag = x.abs();
    let divisor = if sigmoid { 512 } else { 256 };
    let j = (mag / divisor) as usize;
    let value = if j < 255 {
        table[j] * divisor + (mag % divisor) * (table[j + 1] - table[j])
    } else if sigmoid {
        33553408
    } else {
        16776960
    };
    if sigmoid {
        ((if x < 0 { 33554943 - value } else { value + 512 }) >> 10) as i16
    } else {
        ((if x < 0 {
            8388735 - value
        } else {
            value - 8388480
        }) >> 8) as i16
    }
}
#[inline(never)]
fn lookup_sigmoid(a: &[i16], b: &[i32], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = ((a[i]) as i32);
        z[i] = gate_lookup(b, 3 * x, true);
    }
}
fn interpolate_q15(table: &[i16], x: i16) -> i32 {
    let i = (256 + (x >> 7)) as usize;
    let start = table[i] as i32;
    start + (((table[i + 1] as i32 - start) * (x as i32 & 127) + 64) >> 7)
}
#[inline(never)]
fn lookup_probability(a: &[i16], b: &[i16], c: &[i16], z: &mut [i16]) {
    for row in 0usize..256 {
        let base = row * 64;
        let mut peak = a[base];
        for j in 1usize..64 {
            if a[base + j] > peak {
                peak = a[base + j]
            }
        }
        let maximum: i32 = ((peak) as i32);
        let mut total = 0i32;
        for j in 0usize..64 {
            let x: i32 = ((a[base + j]) as i32);
            let scaled = rounded_high(x - maximum, 1610612736);
            let y = interpolate_q15(b, sat16(scaled + 32767));
            z[base + j] = ((y) as i16);
            total += y;
        }
        let leading = total.leading_zeros();
        let count: i32 = ((leading) as i32);
        let wide: i64 = ((total) as i64);
        let shift: i64 = ((count) as i64);
        let normalized = ((wide << (shift - 1)) + 8192) >> 14;
        let index: i32 = ((normalized) as i32);
        let factor = interpolate_q15(c, sat16(index - 98304));
        for j in 0usize..64 {
            let y: i32 = ((z[base + j]) as i32);
            let scaled = (y * factor) >> (30 - count);
            z[base + j] = sat16((scaled + 1) >> 1);
        }
    }
}
#[inline(never)]
fn scatter_conv_row(a: &[i8], b: &[i8], z: &mut [i32]) {
    for i in 0usize..z.len() {
        z[i] = 0;
    }
    for x in 0usize..128 {
        for channel in 0usize..8 {
            for row in 0usize..3 {
                for col in 0usize..3 {
                    let base = (channel * 9 + row * 3 + col) * 16;
                    let mut sum = 0i32;
                    for j in 0usize..16 {
                        let sample: i32 = ((a[x * 16 + j]) as i32);
                        let weight: i32 = ((b[base + j]) as i32);
                        sum += (sample + 3) * weight;
                    }
                    z[((row + 2) % 3 * 130 + x + col) * 8 + channel] += sum;
                }
            }
        }
    }
}
#[inline(never)]
fn block_plane_2(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 80;
        let gain = c[block] * c[64 + block];
        let mut subtotal = 0i32;
        let mut adjustment = 0i32;
        for group in 0usize..16 {
            let tag: i32 = ((a[base + 64 + group]) as i32);
            let scale = tag & 15;
            let bias = tag >> 4;
            for j in 0usize..16 {
                let p = group * 16 + j;
                let sample: i32 = ((b[block * 256 + p]) as i32);
                let packed: i32 = ((a[base + p / 128 * 32 + p % 32]) as i32);
                let shift: i32 = ((p / 32 % 4 * 2) as i32);
                let low_bits = (packed >> shift) & 3;
                let value = low_bits;
                subtotal += scale * sample * value;
                adjustment += bias * sample;
            }
        }
        let correction: f32 = ((adjustment) as f32);
        let offset = c[128 + block] * c[64 + block] * correction;
        let main_sum: f32 = ((subtotal) as f32);
        total += gain * main_sum - offset;
    }
    z[0] = total;
}
#[inline(never)]
fn block_plane_3(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    let mut lanes = [0.0f32; 8];
    for block in 0usize..64 {
        let base = block * 108;
        let gain = c[block] * c[64 + block];
        let mut sums = [0i32; 8];
        for group in 0usize..16 {
            let low: i32 = ((a[base + 96 + group % 8]) as i32);
            let high: i32 = ((a[base + 104 + group % 4]) as i32);
            let shift_low: i32 = ((group / 8 * 4) as i32);
            let shift_high: i32 = ((group / 4 * 2) as i32);
            let scale = ((low >> shift_low) & 15) + ((high >> shift_high) & 3) * 16 - 32;
            for j in 0usize..16 {
                let p = group * 16 + j;
                let sample: i32 = ((b[block * 256 + p]) as i32);
                let packed: i32 = ((a[base + p / 128 * 32 + p % 32]) as i32);
                let shift: i32 = ((p / 32 % 4 * 2) as i32);
                let low_bits = (packed >> shift) & 3;
                let sign_plane: i32 = ((a[base + 64 + p % 32]) as i32);
                let bit: i32 = ((p / 32) as i32);
                let value = low_bits
                    - if (sign_plane >> bit) & 1 == 0 {
                        4i32
                    } else {
                        0i32
                    };
                sums[j % 8] += scale * sample * value;
            }
        }
        for j in 0usize..8 {
            let term: f32 = ((sums[j]) as f32);
            lanes[j] += gain * term;
        }
    }
    for j in 0usize..8 {
        total += lanes[j]
    }
    z[0] = total;
}
#[inline(never)]
fn block_plane_4(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    let mut lanes = [0.0f32; 8];
    for block in 0usize..64 {
        let base = block * 140;
        let gain = c[block] * c[64 + block];
        let mut sums = [0i32; 8];
        let mut adjustment = 0i32;
        for group in 0usize..8 {
            let meta = base + 128 + group % 4;
            let x: i32 = ((a[meta]) as i32);
            let y: i32 = ((a[meta + 4]) as i32);
            let pair: i32 = ((a[meta + 8]) as i32);
            let scale = if group < 4 {
                x & 63
            } else {
                (pair & 15) + (x >> 6) * 16
            };
            let bias = if group < 4 {
                y & 63
            } else {
                (pair >> 4) + (y >> 6) * 16
            };
            for j in 0usize..32 {
                let p = group * 32 + j;
                let sample: i32 = ((b[block * 256 + p]) as i32);
                let packed: i32 = ((a[base + p / 64 * 32 + j]) as i32);
                let shift: i32 = ((group % 2 * 4) as i32);
                let value = (packed >> shift) & 15;
                sums[j % 8] += scale * sample * value;
                adjustment += bias * sample;
            }
        }
        let correction: f32 = ((adjustment) as f32);
        let offset = c[128 + block] * c[64 + block] * correction;
        for j in 0usize..8 {
            let term: f32 = ((sums[j]) as f32);
            lanes[j] += gain * term;
        }
        total -= offset;
    }
    for j in 0usize..8 {
        total += lanes[j]
    }
    z[0] = total;
}
#[inline(never)]
fn block_plane_5(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    let mut lanes = [0.0f32; 8];
    for block in 0usize..64 {
        let base = block * 172;
        let gain = c[block] * c[64 + block];
        let mut sums = [0i32; 8];
        let mut adjustment = 0i32;
        for group in 0usize..8 {
            let meta = base + 160 + group % 4;
            let x: i32 = ((a[meta]) as i32);
            let y: i32 = ((a[meta + 4]) as i32);
            let pair: i32 = ((a[meta + 8]) as i32);
            let scale = if group < 4 {
                x & 63
            } else {
                (pair & 15) + (x >> 6) * 16
            };
            let bias = if group < 4 {
                y & 63
            } else {
                (pair >> 4) + (y >> 6) * 16
            };
            for j in 0usize..32 {
                let p = group * 32 + j;
                let sample: i32 = ((b[block * 256 + p]) as i32);
                let packed: i32 = ((a[base + p / 64 * 32 + j]) as i32);
                let shift: i32 = ((group % 2 * 4) as i32);
                let high: i32 = ((a[base + 128 + j]) as i32);
                let bit: i32 = ((group) as i32);
                let value = ((packed >> shift) & 15) + ((high >> bit) & 1) * 16;
                sums[j % 8] += scale * sample * value;
                adjustment += bias * sample;
            }
        }
        let correction: f32 = ((adjustment) as f32);
        let offset = c[128 + block] * c[64 + block] * correction;
        for j in 0usize..8 {
            let term: f32 = ((sums[j]) as f32);
            lanes[j] += gain * term;
        }
        total -= offset;
    }
    for j in 0usize..8 {
        total += lanes[j]
    }
    z[0] = total;
}
#[inline(never)]
fn block_plane_6(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    let mut lanes = [0.0f32; 8];
    for block in 0usize..64 {
        let base = block * 208;
        let gain = c[block] * c[64 + block];
        let mut sums = [0i32; 8];
        for group in 0usize..16 {
            let raw: i8 = ((a[base + 192 + group]) as i8);
            let scale: i32 = ((raw) as i32);
            for j in 0usize..16 {
                let p = group * 16 + j;
                let sample: i32 = ((b[block * 256 + p]) as i32);
                let packed: i32 = ((a[base + p / 128 * 64 + p % 64]) as i32);
                let high: i32 = ((a[base + 128 + p / 128 * 32 + p % 32]) as i32);
                let lo_shift: i32 = ((p / 64 % 2 * 4) as i32);
                let hi_shift: i32 = ((p / 32 % 4 * 2) as i32);
                let value = ((packed >> lo_shift) & 15) + ((high >> hi_shift) & 3) * 16 - 32;
                sums[j % 8] += scale * sample * value;
            }
        }
        for j in 0usize..8 {
            let term: f32 = ((sums[j]) as f32);
            lanes[j] += gain * term;
        }
    }
    for j in 0usize..8 {
        total += lanes[j]
    }
    z[0] = total;
}
#[inline(never)]
fn codebook_pairs(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for group in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let byte = a[group * 16 + j];
            let lo: usize = ((byte & 15) as usize);
            let hi: usize = ((byte >> 4) as usize);
            let x: i32 = ((b[group * 32 + j]) as i32);
            let y: i32 = ((b[group * 32 + j + 16]) as i32);
            let first: i32 = ((b[16384 + lo]) as i32);
            let second: i32 = ((b[16384 + hi]) as i32);
            sum += first * x + second * y;
        }
        let dot: f32 = ((sum) as f32);
        total += c[group] * c[512 + group] * dot;
    }
    z[0] = total;
}
#[inline(never)]
fn codebook_scaled_pairs(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for group in 0usize..512 {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let byte = a[group * 16 + j];
            let lo: usize = ((byte & 15) as usize);
            let hi: usize = ((byte >> 4) as usize);
            let x: i32 = ((b[group * 32 + j]) as i32);
            let y: i32 = ((b[group * 32 + j + 16]) as i32);
            let first: i32 = ((b[16384 + lo]) as i32);
            let second: i32 = ((b[16384 + hi]) as i32);
            sum += first * x + second * y;
        }
        let dot: f32 = ((sum) as f32);
        let low: i32 = ((a[8192 + group / 2]) as i32);
        let high: i32 = ((a[8448 + group / 4]) as i32);
        let shift: i32 = ((group % 2 * 4) as i32);
        let pair: i32 = ((group % 4 * 2) as i32);
        let scale = ((low >> shift) & 15) + ((high >> pair) & 3) * 16 - 32;
        let factor: f32 = ((scale) as f32);
        total += c[group / 8] * c[64 + group / 8] * factor * dot;
    }
    z[0] = total;
}
#[inline(never)]
fn codebook_1_s(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 48;
        let mut sum = 0i32;
        let mut correction = 0i32;
        for group in 0usize..8 {
            let low: i32 = ((a[base + 32 + group * 2]) as i32);
            let high: i32 = ((a[base + 33 + group * 2]) as i32);
            let tag = low + high * 256;
            let scale = ((tag >> 12) & 7) * 2 + 1;
            let offset_sign = if tag < 32768 { 1i32 } else { -1i32 };
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let shift: i32 = ((part * 3) as i32);
                let upper = (tag >> shift) & 7;
                for sub in 0usize..1 {
                    let low_code: u32 = ((a[base + segment]) as u32);
                    let high_code: u32 = ((upper) as u32);
                    let cell: usize = ((low_code + high_code * 256) as usize);
                    for j in 0usize..8 {
                        let lane = sub * 8 + j;
                        let weight: i32 = ((b[16384 + cell * 8 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        sum += scale * weight * sample;
                        correction += scale * offset_sign * sample;
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        let bias: f32 = ((correction) as f32);
        total += c[block] * c[64 + block] * (dot + 0.125 * bias);
    }
    z[0] = total;
}
#[inline(never)]
fn codebook_1_m(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 56;
        let mut sum = 0i32;
        let mut correction = 0i32;
        for group in 0usize..8 {
            let p = base + 48 + group / 2 * 2;
            let gain_lo: i32 = ((a[p]) as i32);
            let gain_hi: i32 = ((a[p + 1]) as i32);
            let gains = gain_lo + 256 * gain_hi;
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let shift: i32 = ((group % 2 * 6 + part / 2 * 3) as i32);
                let scale = ((gains >> shift) & 7) * 2 + 1;
                let tag: i32 = ((a[base + 32 + segment / 2]) as i32);
                let half: i32 = ((part % 2 * 4) as i32);
                let upper = (tag >> half) & 7;
                let offset_sign = if (tag >> half) & 8 == 0 { 1i32 } else { -1i32 };
                for sub in 0usize..1 {
                    let low_code: u32 = ((a[base + segment]) as u32);
                    let high_code: u32 = ((upper) as u32);
                    let cell: usize = ((low_code + high_code * 256) as usize);
                    for j in 0usize..8 {
                        let lane = sub * 8 + j;
                        let weight: i32 = ((b[16384 + cell * 8 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        sum += scale * weight * sample;
                        correction += scale * offset_sign * sample;
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        let bias: f32 = ((correction) as f32);
        total += c[block] * c[64 + block] * (dot + 0.125 * bias);
    }
    z[0] = total;
}
#[inline(never)]
fn codebook_2_xxs(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 64;
        let mut sum = 0i32;
        for group in 0usize..8 {
            let offset = base + group * 8 + 4;
            let b0: u32 = ((a[offset + 0]) as u32);
            let b1: u32 = ((a[offset + 1]) as u32);
            let b2: u32 = ((a[offset + 2]) as u32);
            let b3: u32 = ((a[offset + 3]) as u32);
            let tag = b0 | (b1 << 8) | (b2 << 16) | (b3 << 24);
            let gain: i32 = ((tag >> 28) as i32);
            let scale = gain * 2 + 1;
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let shift: u32 = ((part * 7) as u32);
                let pattern = (tag >> shift) & 127;
                let parity = pattern.count_ones() & 1;
                let signs = pattern | (parity << 7);
                for sub in 0usize..1 {
                    let low_code: u32 = ((a[base + group * 8 + part]) as u32);
                    let cell: usize = ((low_code) as usize);
                    for j in 0usize..8 {
                        let lane = sub * 8 + j;
                        let weight: i32 = ((b[16384 + cell * 8 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        let pos: u32 = ((lane) as u32);
                        let product = scale * weight * sample;
                        sum += if (signs >> pos) & 1 == 0 {
                            product
                        } else {
                            -product
                        };
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        total += c[block] * c[64 + block] * dot;
    }
    z[0] = total * 0.125;
}
#[inline(never)]
fn codebook_2_xs(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 72;
        let mut sum = 0i32;
        for group in 0usize..8 {
            let gains: i32 = ((a[base + 64 + group]) as i32);
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let half: i32 = ((part / 2 * 4) as i32);
                let scale = ((gains >> half) & 15) * 2 + 1;
                let second: u32 = ((a[base + segment * 2 + 1]) as u32);
                let pattern = second >> 1;
                let upper: i32 = ((second & 1) as i32);
                let parity = pattern.count_ones() & 1;
                let signs = pattern | (parity << 7);
                for sub in 0usize..1 {
                    let low_code: u32 = ((a[base + segment * 2]) as u32);
                    let high_code: u32 = ((upper) as u32);
                    let cell: usize = ((low_code + high_code * 256) as usize);
                    for j in 0usize..8 {
                        let lane = sub * 8 + j;
                        let weight: i32 = ((b[16384 + cell * 8 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        let pos: u32 = ((lane) as u32);
                        let product = scale * weight * sample;
                        sum += if (signs >> pos) & 1 == 0 {
                            product
                        } else {
                            -product
                        };
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        total += c[block] * c[64 + block] * dot;
    }
    z[0] = total * 0.125;
}
#[inline(never)]
fn codebook_2_s(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 80;
        let mut sum = 0i32;
        for group in 0usize..8 {
            let gains: i32 = ((a[base + 72 + group]) as i32);
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let half: i32 = ((part / 2 * 4) as i32);
                let scale = ((gains >> half) & 15) * 2 + 1;
                let signs: u32 = ((a[base + 32 + segment]) as u32);
                let extra: i32 = ((a[base + 64 + group]) as i32);
                let shift: i32 = ((part * 2) as i32);
                let upper = (extra >> shift) & 3;
                for sub in 0usize..1 {
                    let low_code: u32 = ((a[base + segment]) as u32);
                    let high_code: u32 = ((upper) as u32);
                    let cell: usize = ((low_code + high_code * 256) as usize);
                    for j in 0usize..8 {
                        let lane = sub * 8 + j;
                        let weight: i32 = ((b[16384 + cell * 8 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        let pos: u32 = ((lane) as u32);
                        let product = scale * weight * sample;
                        sum += if (signs >> pos) & 1 == 0 {
                            product
                        } else {
                            -product
                        };
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        total += c[block] * c[64 + block] * dot;
    }
    z[0] = total * 0.125;
}
#[inline(never)]
fn codebook_3_xxs(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 96;
        let mut sum = 0i32;
        for group in 0usize..8 {
            let offset = base + 64 + group * 4;
            let b0: u32 = ((a[offset + 0]) as u32);
            let b1: u32 = ((a[offset + 1]) as u32);
            let b2: u32 = ((a[offset + 2]) as u32);
            let b3: u32 = ((a[offset + 3]) as u32);
            let tag = b0 | (b1 << 8) | (b2 << 16) | (b3 << 24);
            let gain: i32 = ((tag >> 28) as i32);
            let scale = gain * 2 + 1;
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let shift: u32 = ((part * 7) as u32);
                let pattern = (tag >> shift) & 127;
                let parity = pattern.count_ones() & 1;
                let signs = pattern | (parity << 7);
                for sub in 0usize..2 {
                    let low_code: u32 = ((a[base + segment * 2 + sub]) as u32);
                    let cell: usize = ((low_code) as usize);
                    for j in 0usize..4 {
                        let lane = sub * 4 + j;
                        let weight: i32 = ((b[16384 + cell * 4 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        let pos: u32 = ((lane) as u32);
                        let product = scale * weight * sample;
                        sum += if (signs >> pos) & 1 == 0 {
                            product
                        } else {
                            -product
                        };
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        total += c[block] * c[64 + block] * dot;
    }
    z[0] = total * 0.25;
}
#[inline(never)]
fn codebook_3_s(a: &[u8], b: &[i8], c: &[f32], z: &mut [f32]) {
    let mut total = 0.0f32;
    for block in 0usize..64 {
        let base = block * 108;
        let mut sum = 0i32;
        for group in 0usize..8 {
            let gains: i32 = ((a[base + 104 + group / 2]) as i32);
            let half: i32 = ((group % 2 * 4) as i32);
            let scale = ((gains >> half) & 15) * 2 + 1;
            for part in 0usize..4 {
                let segment = group * 4 + part;
                let signs: u32 = ((a[base + 72 + segment]) as u32);
                let extra: i32 = ((a[base + 64 + group]) as i32);
                let shift: i32 = ((part * 2) as i32);
                for sub in 0usize..2 {
                    let bit: i32 = ((sub) as i32);
                    let upper = (extra >> (shift + bit)) & 1;
                    let low_code: u32 = ((a[base + segment * 2 + sub]) as u32);
                    let high_code: u32 = ((upper) as u32);
                    let cell: usize = ((low_code + high_code * 256) as usize);
                    for j in 0usize..4 {
                        let lane = sub * 4 + j;
                        let weight: i32 = ((b[16384 + cell * 4 + j]) as i32);
                        let sample: i32 = ((b[block * 256 + segment * 8 + lane]) as i32);
                        let pos: u32 = ((lane) as u32);
                        let product = scale * weight * sample;
                        sum += if (signs >> pos) & 1 == 0 {
                            product
                        } else {
                            -product
                        };
                    }
                }
            }
        }
        let dot: f32 = ((sum) as f32);
        total += c[block] * c[64 + block] * dot;
    }
    z[0] = total;
}
fn closest_minifloat(x: f32, gain: f32) -> u8 {
    let mut best = 0;
    let mut distance = x.abs();
    for i in 1..16 {
        let error = (twice_minifloat(i) as f32 * gain - x).abs();
        if error < distance {
            distance = error;
            best = i as u8;
        }
    }
    best
}
#[inline(never)]
fn encode_minifloat_16(a: &[f32], z: &mut [u8], v: &mut [u8]) {
    for block in 0usize..1024 {
        let base = block * 16;
        let mut peak = 0.0f32;
        for j in 0usize..16 {
            let magnitude = (a[base + j]).abs();
            if magnitude > peak {
                peak = magnitude
            }
        }
        let bits = (peak / 6.0).to_bits();
        let encoded = ((bits + 524288) >> 20) - 960;
        let gain = f32::from_bits((encoded + 952) << 20);
        v[block] = ((encoded) as u8);
        for j in 0usize..8 {
            let low = closest_minifloat(a[base + j], gain);
            let high = closest_minifloat(a[base + j + 8], gain);
            z[block * 8 + j] = low | (high << 4);
        }
    }
}
#[inline(never)]
fn encode_minifloat_32(a: &[f32], z: &mut [u8], v: &mut [u8]) {
    for block in 0usize..512 {
        let base = block * 32;
        let mut peak = 0.0f32;
        for j in 0usize..32 {
            let magnitude = (a[base + j]).abs();
            if magnitude > peak {
                peak = magnitude
            }
        }
        let bits = peak.to_bits();
        let encoded = (bits >> 23) - 2;
        let gain = f32::from_bits((encoded - 1) << 23);
        v[block] = ((encoded) as u8);
        for j in 0usize..16 {
            let low = closest_minifloat(a[base + j], gain);
            let high = closest_minifloat(a[base + j + 16], gain);
            z[block * 16 + j] = low | (high << 4);
        }
    }
}
fn memory_activation(table: &[f32], x: f32, sigmoid: bool) -> f32 {
    let mag = x.abs();
    if sigmoid {
        let decay = exp_series(-mag);
        if x >= 0.0 {
            1.0 / (1.0 + decay)
        } else {
            decay / (1.0 + decay)
        }
    } else if mag > 4.0 {
        x.signum()
    } else {
        let p = mag * 64.0;
        let i = (p as usize).min(255);
        let y = table[i] + (table[i + 1] - table[i]) * (p - i as f32);
        if x < 0.0 {
            -y
        } else {
            y
        }
    }
}
fn project_i8(
    input: &[i8],
    hidden: &[i8],
    weights: &[i8],
    table: &[i32],
    row: usize,
    prev: usize,
    offset: usize,
    recurrent: bool,
    sigmoid: bool,
) -> i16 {
    let mut sum = 0i32;
    for j in 0usize..16 {
        let x: i32 = ((input[row + j]) as i32);
        let y: i32 = ((weights[offset + 0 + j]) as i32);
        sum += x * y;
    }
    let first = sat16(divide_round(rounded_high(sum, 1073741824), 2));
    let mut second = 0i16;
    if recurrent {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i32 = ((hidden[prev + j]) as i32);
            let y: i32 = ((weights[offset + 16 + j]) as i32);
            sum += x * y;
        }
        second = sat16(divide_round(rounded_high(sum, 1073741824), 2));
    }
    let left: i32 = ((first) as i32);
    let right: i32 = ((second) as i32);
    let combined = sat16(left + right);
    let x: i32 = ((combined) as i32);
    gate_lookup(table, x * 3, sigmoid)
}
#[inline(never)]
fn gate_project_i8(a: &[i8], b: &[i8], c: &[i32], z: &mut [i16]) {
    for i in 0usize..1024 {
        let row = i / 16 * 32;
        z[i] = project_i8(a, a, b, c, row, row + 16, i % 16 * 32, true, true);
    }
}
#[inline(never)]
fn memory_step_i8(a: &[i8], b: &[i8], c: &[i32], z: &mut [i8], v: &mut [i16]) {
    for j in 0usize..1024 {
        v[j] = 0i16;
    }
    for step in 0usize..64 {
        let row = step * 16;
        for j in 0usize..16 {
            let state = row + j;
            let forget = project_i8(a, a, b, c, row, 1024 + row, 0 + j * 32, true, true);
            let write_gate = project_i8(a, a, b, c, row, 1024 + row, 512 + j * 32, true, true);
            let candidate = project_i8(a, a, b, c, row, 1024 + row, 1024 + j * 32, true, false);
            let read_gate = project_i8(a, a, b, c, row, 1024 + row, 1536 + j * 32, true, true);
            let f: i32 = ((forget) as i32);
            let g: i32 = ((write_gate) as i32);
            let x: i32 = ((candidate) as i32);
            let o: i32 = ((read_gate) as i32);
            let old: i32 = ((v[state]) as i32);
            let keep = divide_round(rounded_high(f * old, 1073741824), 14);
            let add = divide_round(rounded_high(g * x, 1073741824), 17);
            let new_cell = keep + add;
            let clipped = if new_cell < -32767 {
                -32767i32
            } else if new_cell > 32767 {
                32767i32
            } else {
                new_cell
            };
            v[state] = ((clipped) as i16);
            let active = gate_lookup(c, 3 * clipped, false);
            let response: i32 = ((active) as i32);
            z[row + j] = sat8(divide_round(rounded_high(o * response, 1073741824), 22));
        }
    }
}
#[inline(never)]
fn memory_sequence_i8(a: &[i8], b: &[i8], c: &[i32], z: &mut [i8], v: &mut [i16]) {
    for j in 0usize..16 {
        v[j] = 0i16;
    }
    for step in 0usize..64 {
        let row = step * 16;
        let prev = if step == 0 { 0usize } else { row - 16 };
        for j in 0usize..16 {
            let state = j;
            let forget = project_i8(a, z, b, c, row, prev, 0 + j * 32, step != 0, true);
            let write_gate = project_i8(a, z, b, c, row, prev, 512 + j * 32, step != 0, true);
            let candidate = project_i8(a, z, b, c, row, prev, 1024 + j * 32, step != 0, false);
            let read_gate = project_i8(a, z, b, c, row, prev, 1536 + j * 32, step != 0, true);
            let f: i32 = ((forget) as i32);
            let g: i32 = ((write_gate) as i32);
            let x: i32 = ((candidate) as i32);
            let o: i32 = ((read_gate) as i32);
            let old: i32 = ((v[state]) as i32);
            let keep = divide_round(rounded_high(f * old, 1073741824), 14);
            let add = divide_round(rounded_high(g * x, 1073741824), 17);
            let new_cell = keep + add;
            let clipped = if new_cell < -32767 {
                -32767i32
            } else if new_cell > 32767 {
                32767i32
            } else {
                new_cell
            };
            v[state] = ((clipped) as i16);
            let active = gate_lookup(c, 3 * clipped, false);
            let response: i32 = ((active) as i32);
            z[row + j] = sat8(divide_round(rounded_high(o * response, 1073741824), 22));
        }
    }
}
fn project_i16(
    input: &[i16],
    hidden: &[i16],
    weights: &[i8],
    table: &[i32],
    row: usize,
    prev: usize,
    offset: usize,
    recurrent: bool,
    sigmoid: bool,
) -> i16 {
    let mut sum = 0i32;
    for j in 0usize..16 {
        let x: i32 = ((input[row + j]) as i32);
        let y: i32 = ((weights[offset + 0 + j]) as i32);
        sum += x * y;
    }
    let first = sat16((sum + 1024) >> 11);
    let mut second = 0i16;
    if recurrent {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let x: i32 = ((hidden[prev + j]) as i32);
            let y: i32 = ((weights[offset + 16 + j]) as i32);
            sum += x * y;
        }
        second = sat16((sum + 1024) >> 11);
    }
    let left: i32 = ((first) as i32);
    let right: i32 = ((second) as i32);
    let combined = sat16(left + right);
    let x: i32 = ((combined) as i32);
    gate_lookup(table, x * 3, sigmoid)
}
#[inline(never)]
fn gate_project_i16(a: &[i16], b: &[i8], c: &[i32], z: &mut [i16]) {
    for i in 0usize..1024 {
        let row = i / 16 * 32;
        z[i] = project_i16(a, a, b, c, row, row + 16, i % 16 * 32, true, true);
    }
}
#[inline(never)]
fn memory_step_i16(a: &[i16], b: &[i8], c: &[i32], z: &mut [i16], v: &mut [i16]) {
    for j in 0usize..1024 {
        v[j] = 0i16;
    }
    for step in 0usize..64 {
        let row = step * 16;
        for j in 0usize..16 {
            let state = row + j;
            let forget = project_i16(a, a, b, c, row, 1024 + row, 0 + j * 32, true, true);
            let write_gate = project_i16(a, a, b, c, row, 1024 + row, 512 + j * 32, true, true);
            let candidate = project_i16(a, a, b, c, row, 1024 + row, 1024 + j * 32, true, false);
            let read_gate = project_i16(a, a, b, c, row, 1024 + row, 1536 + j * 32, true, true);
            let f: i32 = ((forget) as i32);
            let g: i32 = ((write_gate) as i32);
            let x: i32 = ((candidate) as i32);
            let o: i32 = ((read_gate) as i32);
            let old: i32 = ((v[state]) as i32);
            let keep = divide_round(rounded_high(f * old, 1073741824), 14);
            let add = divide_round(rounded_high(g * x, 1073741824), 17);
            let new_cell = keep + add;
            let clipped = if new_cell < -32767 {
                -32767i32
            } else if new_cell > 32767 {
                32767i32
            } else {
                new_cell
            };
            v[state] = ((clipped) as i16);
            let active = gate_lookup(c, 3 * clipped, false);
            let response: i32 = ((active) as i32);
            z[row + j] = sat16(divide_round(rounded_high(o * response, 1073741824), 14));
        }
    }
}
#[inline(never)]
fn memory_sequence_i16(a: &[i16], b: &[i8], c: &[i32], z: &mut [i16], v: &mut [i16]) {
    for j in 0usize..16 {
        v[j] = 0i16;
    }
    for step in 0usize..64 {
        let row = step * 16;
        let prev = if step == 0 { 0usize } else { row - 16 };
        for j in 0usize..16 {
            let state = j;
            let forget = project_i16(a, z, b, c, row, prev, 0 + j * 32, step != 0, true);
            let write_gate = project_i16(a, z, b, c, row, prev, 512 + j * 32, step != 0, true);
            let candidate = project_i16(a, z, b, c, row, prev, 1024 + j * 32, step != 0, false);
            let read_gate = project_i16(a, z, b, c, row, prev, 1536 + j * 32, step != 0, true);
            let f: i32 = ((forget) as i32);
            let g: i32 = ((write_gate) as i32);
            let x: i32 = ((candidate) as i32);
            let o: i32 = ((read_gate) as i32);
            let old: i32 = ((v[state]) as i32);
            let keep = divide_round(rounded_high(f * old, 1073741824), 14);
            let add = divide_round(rounded_high(g * x, 1073741824), 17);
            let new_cell = keep + add;
            let clipped = if new_cell < -32767 {
                -32767i32
            } else if new_cell > 32767 {
                32767i32
            } else {
                new_cell
            };
            v[state] = ((clipped) as i16);
            let active = gate_lookup(c, 3 * clipped, false);
            let response: i32 = ((active) as i32);
            z[row + j] = sat16(divide_round(rounded_high(o * response, 1073741824), 14));
        }
    }
}
fn project_f32(
    input: &[f32],
    hidden: &[f32],
    weights: &[f32],
    table: &[f32],
    row: usize,
    prev: usize,
    offset: usize,
    recurrent: bool,
    sigmoid: bool,
) -> f32 {
    let mut sum = 0.0f32;
    for j in 0usize..16 {
        sum += input[row + j] * weights[offset + 0 + j];
    }
    let first = sum;
    let mut second = 0.0f32;
    if recurrent {
        let mut sum = 0.0f32;
        for j in 0usize..16 {
            sum += hidden[prev + j] * weights[offset + 16 + j];
        }
        second = sum;
    }
    memory_activation(table, first + second, sigmoid)
}
#[inline(never)]
fn memory_step_f32(a: &[f32], b: &[f32], c: &[f32], z: &mut [f32], v: &mut [f32]) {
    for j in 0usize..1024 {
        v[j] = 0.0f32;
    }
    for step in 0usize..64 {
        let row = step * 16;
        for j in 0usize..16 {
            let state = row + j;
            let forget = project_f32(a, a, b, c, row, 1024 + row, 0 + j * 32, true, true);
            let write_gate = project_f32(a, a, b, c, row, 1024 + row, 512 + j * 32, true, true);
            let candidate = project_f32(a, a, b, c, row, 1024 + row, 1024 + j * 32, true, false);
            let read_gate = project_f32(a, a, b, c, row, 1024 + row, 1536 + j * 32, true, true);
            let updated = forget * v[state] + write_gate * candidate;
            v[state] = updated;
            z[row + j] = read_gate * memory_activation(c, updated, false);
        }
    }
}
#[inline(never)]
fn memory_sequence_f32(a: &[f32], b: &[f32], c: &[f32], z: &mut [f32], v: &mut [f32]) {
    for j in 0usize..16 {
        v[j] = 0.0f32;
    }
    for step in 0usize..64 {
        let row = step * 16;
        let prev = if step == 0 { 0usize } else { row - 16 };
        for j in 0usize..16 {
            let state = j;
            let forget = project_f32(a, z, b, c, row, prev, 0 + j * 32, step != 0, true);
            let write_gate = project_f32(a, z, b, c, row, prev, 512 + j * 32, step != 0, true);
            let candidate = project_f32(a, z, b, c, row, prev, 1024 + j * 32, step != 0, false);
            let read_gate = project_f32(a, z, b, c, row, prev, 1536 + j * 32, step != 0, true);
            let updated = forget * v[state] + write_gate * candidate;
            v[state] = updated;
            z[row + j] = read_gate * memory_activation(c, updated, false);
        }
    }
}
#[inline(never)]
fn time_filter_i8(a: &[i8], b: &[i8], c: &[i8], z: &mut [i8], v: &mut [i8]) {
    for batch in 0usize..32 {
        for unit in 0usize..16 {
            let mut total = 0i32;
            for rank in 0usize..2 {
                let feature = unit * 2 + rank;
                let start = (batch * 32 + feature) * 16;
                for j in 0usize..15 {
                    v[start + j] = c[start + j + 1];
                }
                let mut projected = 0i32;
                for j in 0usize..16 {
                    let sample: i32 = ((a[batch * 16 + j]) as i32);
                    let weight: i32 = ((b[feature * 16 + j]) as i32);
                    projected += sample * weight;
                }
                v[start + 15] = sat8(divide_round(rounded_high(projected, 1073741824), 8));
                let mut filtered = 0i32;
                for j in 0usize..16 {
                    let time: i32 = ((c[16384 + feature * 16 + j]) as i32);
                    let value: i32 = ((v[start + j]) as i32);
                    filtered += time * value;
                }
                total += filtered;
            }
            z[batch * 16 + unit] = sat8(divide_round(rounded_high(total, 1073741824), 8));
        }
    }
}
#[inline(never)]
fn time_filter_i16(a: &[i8], b: &[i8], c: &[i16], z: &mut [i8], v: &mut [i16]) {
    for batch in 0usize..32 {
        for unit in 0usize..16 {
            let mut total = 0i32;
            for rank in 0usize..2 {
                let feature = unit * 2 + rank;
                let start = (batch * 32 + feature) * 16;
                for j in 0usize..15 {
                    v[start + j] = c[start + j + 1];
                }
                let mut projected = 0i32;
                for j in 0usize..16 {
                    let sample: i32 = ((a[batch * 16 + j]) as i32);
                    let weight: i32 = ((b[feature * 16 + j]) as i32);
                    projected += sample * weight;
                }
                v[start + 15] = sat16(divide_round(rounded_high(projected, 1073741824), 2));
                let mut filtered = 0i32;
                for j in 0usize..16 {
                    let time: i32 = ((c[16384 + feature * 16 + j]) as i32);
                    let value: i32 = ((v[start + j]) as i32);
                    filtered += time * value;
                }
                total += filtered;
            }
            z[batch * 16 + unit] = sat8(divide_round(rounded_high(total, 1073741824), 18));
        }
    }
}
#[inline(never)]
fn time_filter_f32(a: &[f32], b: &[f32], c: &[f32], z: &mut [f32], v: &mut [f32]) {
    for batch in 0usize..32 {
        for unit in 0usize..16 {
            let mut total = 0.0f32;
            for rank in 0usize..2 {
                let feature = unit * 2 + rank;
                let start = (batch * 32 + feature) * 16;
                for j in 0usize..15 {
                    v[start + j] = c[start + j + 1];
                }
                let mut projected = 0.0f32;
                for j in 0usize..16 {
                    projected += a[batch * 16 + j] * b[feature * 16 + j];
                }
                v[start + 15] = if projected < -1.0 {
                    -1.0f32
                } else if projected > 1.0 {
                    1.0f32
                } else {
                    projected
                };
                let mut filtered = 0.0f32;
                for j in 0usize..16 {
                    filtered += c[16384 + feature * 16 + j] * v[start + j];
                }
                total += filtered;
            }
            z[batch * 16 + unit] = if total < -1.0 {
                -1.0f32
            } else if total > 1.0 {
                1.0f32
            } else {
                total
            };
        }
    }
}
#[inline(never)]
fn radix4_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        for stage in 0usize..2 {
            let gap = if stage == 0 { 4usize } else { 1usize };
            let shift = if stage == 0 { 2i64 } else { 0i64 };
            for index in 0usize..4 {
                let start = 32 * block + 2 * (index / gap * gap * 4 + index % gap);
                let second = start + 2 * gap;
                let third = start + 4 * gap;
                let fourth = start + 6 * gap;
                let xr: i64 = ((z[start + 0]) as i64);
                let xi: i64 = ((z[start + 1]) as i64);
                let yr: i64 = ((z[second + 0]) as i64);
                let yi: i64 = ((z[second + 1]) as i64);
                let ur: i64 = ((z[third + 0]) as i64);
                let ui: i64 = ((z[third + 1]) as i64);
                let vr: i64 = ((z[fourth + 0]) as i64);
                let vi: i64 = ((z[fourth + 1]) as i64);
                let even_r_wide = (xr >> shift) + (ur >> shift);
                let even_r_raw: i32 = ((even_r_wide) as i32);
                let even_r_sat = sat16(even_r_raw);
                let even_r: i64 = ((even_r_sat) as i64);
                let even_i_wide = (xi >> shift) + (ui >> shift);
                let even_i_raw: i32 = ((even_i_wide) as i32);
                let even_i_sat = sat16(even_i_raw);
                let even_i: i64 = ((even_i_sat) as i64);
                let odd_r_wide = (yr >> shift) + (vr >> shift);
                let odd_r_raw: i32 = ((odd_r_wide) as i32);
                let odd_r_sat = sat16(odd_r_raw);
                let odd_r: i64 = ((odd_r_sat) as i64);
                let odd_i_wide = (yi >> shift) + (vi >> shift);
                let odd_i_raw: i32 = ((odd_i_wide) as i32);
                let odd_i_sat = sat16(odd_i_raw);
                let odd_i: i64 = ((odd_i_sat) as i64);
                let diff_r_wide = (xr >> shift) - (ur >> shift);
                let diff_r_raw: i32 = ((diff_r_wide) as i32);
                let diff_r_sat = sat16(diff_r_raw);
                let diff_r: i64 = ((diff_r_sat) as i64);
                let diff_i_wide = (xi >> shift) - (ui >> shift);
                let diff_i_raw: i32 = ((diff_i_wide) as i32);
                let diff_i_sat = sat16(diff_i_raw);
                let diff_i: i64 = ((diff_i_sat) as i64);
                let cross_r_wide = (yr >> shift) - (vr >> shift);
                let cross_r_raw: i32 = ((cross_r_wide) as i32);
                let cross_r_sat = sat16(cross_r_raw);
                let cross_r: i64 = ((cross_r_sat) as i64);
                let cross_i_wide = (yi >> shift) - (vi >> shift);
                let cross_i_raw: i32 = ((cross_i_wide) as i32);
                let cross_i_sat = sat16(cross_i_raw);
                let cross_i: i64 = ((cross_i_sat) as i64);
                let dc0 = (even_r >> 1) + (odd_r >> 1);
                z[start + 0] = ((dc0) as i16);
                let dc1 = (even_i >> 1) + (odd_i >> 1);
                z[start + 1] = ((dc1) as i16);
                if stage == 0 {
                    let cos2: i64 = ((b[index * 4]) as i64);
                    let sin2: i64 = ((b[index * 4 + 1]) as i64);
                    let re2 = even_r - odd_r;
                    let im2 = even_i - odd_i;
                    let out_r2 = (re2 * cos2 + im2 * sin2) >> 16;
                    let out_i2 = (im2 * cos2 - re2 * sin2) >> 16;
                    z[second] = ((out_r2) as i16);
                    z[second + 1] = ((out_i2) as i16);
                    let cos1: i64 = ((b[index * 2]) as i64);
                    let sin1: i64 = ((b[index * 2 + 1]) as i64);
                    let re1 = diff_r + cross_i;
                    let im1 = diff_i - cross_r;
                    let out_r1 = (re1 * cos1 + im1 * sin1) >> 16;
                    let out_i1 = (im1 * cos1 - re1 * sin1) >> 16;
                    z[third] = ((out_r1) as i16);
                    z[third + 1] = ((out_i1) as i16);
                    let cos3: i64 = ((b[index * 6]) as i64);
                    let sin3: i64 = ((b[index * 6 + 1]) as i64);
                    let re3 = diff_r - cross_i;
                    let im3 = diff_i + cross_r;
                    let out_r3 = (re3 * cos3 + im3 * sin3) >> 16;
                    let out_i3 = (im3 * cos3 - re3 * sin3) >> 16;
                    z[fourth] = ((out_r3) as i16);
                    z[fourth + 1] = ((out_i3) as i16);
                } else {
                    let tail2_0 = (even_r >> 1) - (odd_r >> 1);
                    z[second + 0] = ((tail2_0) as i16);
                    let tail2_1 = (even_i >> 1) - (odd_i >> 1);
                    z[second + 1] = ((tail2_1) as i16);
                    let tail1_0 = (diff_r >> 1) + (cross_i >> 1);
                    z[third + 0] = ((tail1_0) as i16);
                    let tail1_1 = (diff_i >> 1) - (cross_r >> 1);
                    z[third + 1] = ((tail1_1) as i16);
                    let tail3_0 = (diff_r >> 1) - (cross_i >> 1);
                    z[fourth + 0] = ((tail3_0) as i16);
                    let tail3_1 = (diff_i >> 1) + (cross_r >> 1);
                    z[fourth + 1] = ((tail3_1) as i16);
                }
            }
        }
    }
}
#[inline(never)]
fn radix4_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    for block in 0usize..a.len() / 32 {
        for stage in 0usize..2 {
            let gap = if stage == 0 { 4usize } else { 1usize };
            let shift = if stage == 0 { 4i64 } else { 0i64 };
            for index in 0usize..4 {
                let start = 32 * block + 2 * (index / gap * gap * 4 + index % gap);
                let second = start + 2 * gap;
                let third = start + 4 * gap;
                let fourth = start + 6 * gap;
                let xr: i64 = ((z[start + 0]) as i64);
                let xi: i64 = ((z[start + 1]) as i64);
                let yr: i64 = ((z[second + 0]) as i64);
                let yi: i64 = ((z[second + 1]) as i64);
                let ur: i64 = ((z[third + 0]) as i64);
                let ui: i64 = ((z[third + 1]) as i64);
                let vr: i64 = ((z[fourth + 0]) as i64);
                let vi: i64 = ((z[fourth + 1]) as i64);
                let even_r = (xr >> shift) + (ur >> shift);
                let even_i = (xi >> shift) + (ui >> shift);
                let odd_r = (yr >> shift) + (vr >> shift);
                let odd_i = (yi >> shift) + (vi >> shift);
                let diff_r = (xr >> shift) - (ur >> shift);
                let diff_i = (xi >> shift) - (ui >> shift);
                let cross_r = (yr >> shift) - (vr >> shift);
                let cross_i = (yi >> shift) - (vi >> shift);
                let dc0 = even_r + odd_r;
                z[start + 0] = ((dc0) as i32);
                let dc1 = even_i + odd_i;
                z[start + 1] = ((dc1) as i32);
                if stage == 0 {
                    let cos2: i64 = ((b[index * 4]) as i64);
                    let sin2: i64 = ((b[index * 4 + 1]) as i64);
                    let re2 = even_r - odd_r;
                    let im2 = even_i - odd_i;
                    let out_r2 = ((re2 * cos2 >> 32) + (im2 * sin2 >> 32)) * 2;
                    let out_i2 = ((im2 * cos2 >> 32) - (re2 * sin2 >> 32)) * 2;
                    z[second] = ((out_r2) as i32);
                    z[second + 1] = ((out_i2) as i32);
                    let cos1: i64 = ((b[index * 2]) as i64);
                    let sin1: i64 = ((b[index * 2 + 1]) as i64);
                    let re1 = diff_r + cross_i;
                    let im1 = diff_i - cross_r;
                    let out_r1 = ((re1 * cos1 >> 32) + (im1 * sin1 >> 32)) * 2;
                    let out_i1 = ((im1 * cos1 >> 32) - (re1 * sin1 >> 32)) * 2;
                    z[third] = ((out_r1) as i32);
                    z[third + 1] = ((out_i1) as i32);
                    let cos3: i64 = ((b[index * 6]) as i64);
                    let sin3: i64 = ((b[index * 6 + 1]) as i64);
                    let re3 = diff_r - cross_i;
                    let im3 = diff_i + cross_r;
                    let out_r3 = ((re3 * cos3 >> 32) + (im3 * sin3 >> 32)) * 2;
                    let out_i3 = ((im3 * cos3 >> 32) - (re3 * sin3 >> 32)) * 2;
                    z[fourth] = ((out_r3) as i32);
                    z[fourth + 1] = ((out_i3) as i32);
                } else {
                    let tail2_0 = even_r - odd_r;
                    z[second + 0] = ((tail2_0) as i32);
                    let tail2_1 = even_i - odd_i;
                    z[second + 1] = ((tail2_1) as i32);
                    let tail1_0 = diff_r + cross_i;
                    z[third + 0] = ((tail1_0) as i32);
                    let tail1_1 = diff_i - cross_r;
                    z[third + 1] = ((tail1_1) as i32);
                    let tail3_0 = diff_r - cross_i;
                    z[fourth + 0] = ((tail3_0) as i32);
                    let tail3_1 = diff_i + cross_r;
                    z[fourth + 1] = ((tail3_1) as i32);
                }
            }
        }
    }
}
#[inline(never)]
fn radix8_pair(a: &[f32], b: &[f32], z: &mut [f32]) {
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        for j in 0usize..8 {
            let i = base + j * 2;
            let dx = a[i] - a[i + 16];
            let dy = a[i + 1] - a[i + 17];
            z[i] = a[i] + a[i + 16];
            z[i + 1] = a[i + 1] + a[i + 17];
            let tw = (j % 4) * 2;
            let cosine = b[tw];
            let sine = b[tw + 1];
            if j < 4 {
                z[i + 16] = dx * cosine + dy * sine;
                z[i + 17] = dy * cosine - dx * sine;
            } else {
                z[i + 16] = -dx * sine - -dy * cosine;
                z[i + 17] = -dy * sine + -dx * cosine;
            }
        }
        for half in 0usize..2 {
            let start = base + 16 * half;
            let sum_r0 = z[start + 0] + z[start + 8];
            let diff_r0 = z[start + 0] - z[start + 8];
            let sum_r1 = z[start + 2] + z[start + 10];
            let diff_r1 = z[start + 2] - z[start + 10];
            let sum_r2 = z[start + 4] + z[start + 12];
            let diff_r2 = z[start + 4] - z[start + 12];
            let sum_r3 = z[start + 6] + z[start + 14];
            let diff_r3 = z[start + 6] - z[start + 14];
            let even_r = sum_r0 + sum_r2;
            let odd_r = sum_r1 + sum_r3;
            let side_r = sum_r0 - sum_r2;
            let cross_r = sum_r1 - sum_r3;
            let lower_r = (diff_r1 - diff_r3) * 0.7071067811865476;
            let upper_r = (diff_r1 + diff_r3) * 0.7071067811865476;
            let sum_i0 = z[start + 1] + z[start + 9];
            let diff_i0 = z[start + 1] - z[start + 9];
            let sum_i1 = z[start + 3] + z[start + 11];
            let diff_i1 = z[start + 3] - z[start + 11];
            let sum_i2 = z[start + 5] + z[start + 13];
            let diff_i2 = z[start + 5] - z[start + 13];
            let sum_i3 = z[start + 7] + z[start + 15];
            let diff_i3 = z[start + 7] - z[start + 15];
            let even_i = sum_i0 + sum_i2;
            let odd_i = sum_i1 + sum_i3;
            let side_i = sum_i0 - sum_i2;
            let cross_i = sum_i1 - sum_i3;
            let lower_i = (diff_i1 - diff_i3) * 0.7071067811865476;
            let upper_i = (diff_i1 + diff_i3) * 0.7071067811865476;
            z[start + 0] = even_r + odd_r;
            z[start + 1] = even_i + odd_i;
            z[start + 2] = diff_r0 + lower_r + (diff_i2 + upper_i);
            z[start + 3] = diff_i0 + lower_i - (diff_r2 + upper_r);
            z[start + 4] = side_r + cross_i;
            z[start + 5] = side_i - cross_r;
            z[start + 6] = diff_r0 - lower_r - (diff_i2 - upper_i);
            z[start + 7] = diff_i0 - lower_i + (diff_r2 - upper_r);
            z[start + 8] = even_r - odd_r;
            z[start + 9] = even_i - odd_i;
            z[start + 10] = diff_r0 - lower_r + (diff_i2 - upper_i);
            z[start + 11] = diff_i0 - lower_i - (diff_r2 - upper_r);
            z[start + 12] = side_r - cross_i;
            z[start + 13] = side_i + cross_r;
            z[start + 14] = diff_r0 + lower_r - (diff_i2 + upper_i);
            z[start + 15] = diff_i0 + lower_i + (diff_r2 + upper_r);
        }
    }
}
#[inline(never)]
fn real_spectrum_q15(a: &[i16], b: &[i16], z: &mut [i16], v: &mut [i16]) {
    radix4_q15(a, b, v);
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        let dest = block * 64;
        let dc: i64 = ((v[base]) as i64);
        let edge: i64 = ((v[base + 1]) as i64);
        let low = (dc + edge) >> 1;
        let high = (dc - edge) >> 1;
        z[dest] = ((low) as i16);
        z[dest + 1] = 0;
        z[dest + 32] = ((high) as i16);
        z[dest + 33] = 0;
        for k in 1usize..16 {
            let mirror = 16 - k;
            let left = base + (k & 1) * 16 + (k & 2) * 4 + (k & 4) + (k >> 3) * 2;
            let right =
                base + (mirror & 1) * 16 + (mirror & 2) * 4 + (mirror & 4) + (mirror >> 3) * 2;
            let xr: i64 = ((v[left]) as i64);
            let xi: i64 = ((v[left + 1]) as i64);
            let yr: i64 = ((v[right]) as i64);
            let yi: i64 = ((v[right + 1]) as i64);
            let ar: i64 = ((b[24 + k * 4]) as i64);
            let ai: i64 = ((b[25 + k * 4]) as i64);
            let br: i64 = ((b[26 + k * 4]) as i64);
            let bi: i64 = ((b[27 + k * 4]) as i64);
            let real = (xr * ar - xi * ai + yr * br + yi * bi) >> 16;
            let imag = (yr * bi - yi * br + xi * ar + xr * ai) >> 16;
            z[dest + 2 * k] = ((real) as i16);
            z[dest + 2 * k + 1] = ((imag) as i16);
            z[dest + 64 - 2 * k] = ((real) as i16);
            z[dest + 65 - 2 * k] = ((-imag) as i16);
        }
    }
}
#[inline(never)]
fn real_spectrum_q31(a: &[i32], b: &[i32], z: &mut [i32], v: &mut [i32]) {
    radix4_q31(a, b, v);
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        let dest = block * 64;
        let dc: i64 = ((v[base]) as i64);
        let edge: i64 = ((v[base + 1]) as i64);
        let low = (dc + edge) >> 1;
        let high = (dc - edge) >> 1;
        z[dest] = ((low) as i32);
        z[dest + 1] = 0;
        z[dest + 32] = ((high) as i32);
        z[dest + 33] = 0;
        for k in 1usize..16 {
            let mirror = 16 - k;
            let left = base + (k & 1) * 16 + (k & 2) * 4 + (k & 4) + (k >> 3) * 2;
            let right =
                base + (mirror & 1) * 16 + (mirror & 2) * 4 + (mirror & 4) + (mirror >> 3) * 2;
            let xr: i64 = ((v[left]) as i64);
            let xi: i64 = ((v[left + 1]) as i64);
            let yr: i64 = ((v[right]) as i64);
            let yi: i64 = ((v[right + 1]) as i64);
            let ar: i64 = ((b[24 + k * 4]) as i64);
            let ai: i64 = ((b[25 + k * 4]) as i64);
            let br: i64 = ((b[26 + k * 4]) as i64);
            let real = ((xr * ar + 2147483648) >> 32)
                + ((-xi * ai + 2147483648) >> 32)
                + ((-yi * ai + 2147483648) >> 32)
                + ((yr * br + 2147483648) >> 32);
            let imag = ((xr * ai + 2147483648) >> 32)
                + ((xi * ar + 2147483648) >> 32)
                + ((-yi * br + 2147483648) >> 32)
                + ((-yr * ai + 2147483648) >> 32);
            z[dest + 2 * k] = ((real) as i32);
            z[dest + 2 * k + 1] = ((imag) as i32);
            z[dest + 64 - 2 * k] = ((real) as i32);
            z[dest + 65 - 2 * k] = ((-imag) as i32);
        }
    }
}
#[inline(never)]
fn real_spectrum_f32(a: &[f32], b: &[f32], z: &mut [f32], v: &mut [f32]) {
    radix8_pair(a, b, v);
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        let dest = block * 32;
        let dc = v[base] + v[base];
        let edge = v[base + 1] + v[base + 1];
        z[dest] = 0.5 * (dc + edge);
        z[dest + 1] = 0.5 * (dc - edge);
        for k in 1usize..16 {
            let mirror = 16 - k;
            let left = base + (k % 2) * 16 + (k / 2) * 2;
            let right = base + (mirror % 2) * 16 + (mirror / 2) * 2;
            let xr = v[left];
            let xi = v[left + 1];
            let yr = v[right];
            let yi = v[right + 1];
            let sine = b[24 + 2 * k];
            let cosine = b[25 + 2 * k];
            let dx = yr - xr;
            let dy = yi + xi;
            z[dest + 2 * k] = 0.5 * (xr + yr + sine * dx + cosine * dy);
            z[dest + 2 * k + 1] = 0.5 * (xi - yi + cosine * dx - sine * dy);
        }
    }
}
#[inline(never)]
fn real_spectrum_f64(a: &[f64], b: &[f64], z: &mut [f64], v: &mut [f64]) {
    radix4_f64(a, b, v);
    for block in 0usize..a.len() / 32 {
        let base = block * 32;
        let dest = block * 32;
        let dc = v[base] + v[base];
        let edge = v[base + 1] + v[base + 1];
        z[dest] = 0.5 * (dc + edge);
        z[dest + 1] = 0.5 * (dc - edge);
        for k in 1usize..16 {
            let mirror = 16 - k;
            let left = base + (k & 1) * 16 + (k & 2) * 4 + (k & 4) + (k >> 3) * 2;
            let right =
                base + (mirror & 1) * 16 + (mirror & 2) * 4 + (mirror & 4) + (mirror >> 3) * 2;
            let xr = v[left];
            let xi = v[left + 1];
            let yr = v[right];
            let yi = v[right + 1];
            let sine = b[24 + 2 * k];
            let cosine = b[25 + 2 * k];
            let dx = yr - xr;
            let dy = yi + xi;
            z[dest + 2 * k] = 0.5 * (xr + yr + sine * dx + cosine * dy);
            z[dest + 2 * k + 1] = 0.5 * (xi - yi + cosine * dx - sine * dy);
        }
    }
}
#[inline(never)]
fn compact_qr_f32(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    let mut reflector = [0.0f32; 32];
    let mut projected = [0.0f32; 24];
    for col in 0usize..24 {
        let mut tail = 0.0f32;
        let start = col + 1;
        for i in start..32 {
            let value = z[i * 24 + col];
            tail += value * value;
        }
        let alpha = z[col * 24 + col];
        if tail <= 0.0000001 {
            v[col] = 0.0;
            for i in start..32 {
                z[i * 24 + col] = 0.0;
            }
        } else {
            let length = (alpha * alpha + tail).sqrt();
            let beta = if alpha > 0.0 { -length } else { length };
            let gain = 1.0f32 / (alpha - beta);
            let tau = (beta - alpha) / beta;
            v[col] = tau;
            reflector[col] = 1.0;
            for i in start..32 {
                reflector[i] = z[i * 24 + col] * gain;
            }
            for j in col..24 {
                let mut sum = z[col * 24 + j];
                for i in start..32 {
                    sum += reflector[i] * z[i * 24 + j];
                }
                projected[j] = sum;
            }
            for i in col..32 {
                let factor = tau * reflector[i];
                for j in col..24 {
                    z[i * 24 + j] -= factor * projected[j];
                }
            }
            for i in start..32 {
                z[i * 24 + col] = reflector[i];
            }
        }
    }
}
#[inline(never)]
fn compact_qr_f64(a: &[f64], z: &mut [f64], v: &mut [f64]) {
    for i in 0usize..a.len() {
        z[i] = a[i];
    }
    let mut reflector = [0.0f64; 32];
    let mut projected = [0.0f64; 24];
    for col in 0usize..24 {
        let mut tail = 0.0f64;
        let start = col + 1;
        for i in start..32 {
            let value = z[i * 24 + col];
            tail += value * value;
        }
        let alpha = z[col * 24 + col];
        if tail <= 0.0000001 {
            v[col] = 0.0;
            for i in start..32 {
                z[i * 24 + col] = 0.0;
            }
        } else {
            let length = (alpha * alpha + tail).sqrt();
            let beta = if alpha > 0.0 { -length } else { length };
            let gain = 1.0f64 / (alpha - beta);
            let tau = (beta - alpha) / beta;
            v[col] = tau;
            reflector[col] = 1.0;
            for i in start..32 {
                reflector[i] = z[i * 24 + col] * gain;
            }
            for j in col..24 {
                let mut sum = z[col * 24 + j];
                for i in start..32 {
                    sum += reflector[i] * z[i * 24 + j];
                }
                projected[j] = sum;
            }
            for i in col..32 {
                let factor = tau * reflector[i];
                for j in col..24 {
                    z[i * 24 + j] -= factor * projected[j];
                }
            }
            for i in start..32 {
                z[i * 24 + col] = reflector[i];
            }
        }
    }
}
#[inline(never)]
fn biquad_long_state(a: &[i32], b: &[i32], z: &mut [i32]) {
    let mut x1 = 0i64;
    let mut x2 = 0i64;
    let mut y1 = 0i64;
    let mut y2 = 0i64;
    let b0: i64 = ((b[0] >> 4) as i64);
    let b1: i64 = ((b[1] >> 4) as i64);
    let b2: i64 = ((b[2] >> 4) as i64);
    let a1: i64 = ((b[3] >> 4) as i64);
    let a2: i64 = ((b[4] >> 4) as i64);
    for i in 0usize..a.len() {
        let x: i64 = ((a[i]) as i64);
        let feed = b0 * x + b1 * x1 + b2 * x2;
        let recent = (y1 >> 32) * a1 + (((y1 & 4294967295) * a1) >> 32);
        let earlier = (y2 >> 32) * a2 + (((y2 & 4294967295) * a2) >> 32);
        let next = (feed + recent + earlier) * 2;
        z[i] = ((next >> 32) as i32);
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = next;
    }
}
fn prediction_ratio(x: i64, d: i64) -> i64 {
    let inverse = 536838144 / (d >> 16);
    let residual = 2147483647 - ((d * inverse) >> 15);
    let corrected = (residual * inverse) >> 15;
    ((corrected * x) >> 31) * 4
}
#[inline(never)]
fn prediction_fixed(a: &[i32], z: &mut [i32], v: &mut [i32]) {
    let leading: i64 = ((a[0]) as i64);
    let mut error = leading;
    for order in 0usize..64 {
        let mut forward = 0i64;
        let mut backward = 0i64;
        for j in 0usize..order {
            let value: i64 = ((z[j]) as i64);
            let left: i64 = ((a[order - j]) as i64);
            let right: i64 = ((a[j + 1]) as i64);
            forward += value * left;
            backward += value * right;
        }
        let next: i64 = ((a[order + 1]) as i64);
        let coefficient = prediction_ratio(next - (forward >> 31), leading - (backward >> 31));
        for j in 0usize..((order + 1) / 2) {
            let opposite = order - 1 - j;
            let x: i64 = ((z[j]) as i64);
            let y: i64 = ((z[opposite]) as i64);
            let left = x - ((coefficient * y) >> 31);
            let right = y - ((coefficient * x) >> 31);
            z[j] = ((left) as i32);
            z[opposite] = ((right) as i32);
        }
        z[order] = ((coefficient) as i32);
        if order == 0 {
            error -= (next * coefficient) >> 31;
        } else {
            let decay = 2147483647i64 - ((coefficient * coefficient) >> 31);
            error = (error * decay) >> 31;
        }
    }
    v[0] = ((error) as i32);
}
#[inline(never)]
fn normalized_learning_i16(
    a: &[i16],
    b: &[i16],
    c: &[i64],
    z: &mut [i16],
    v: &mut [i16],
    w: &mut [i16],
) {
    for j in 0usize..8 {
        w[j] = 0;
    }
    let mut energy = 0i64;
    let mut outgoing = 0i64;
    for i in 0usize..z.len() {
        let incoming: i64 = ((a[i + 7]) as i64);
        energy -= (outgoing * outgoing) >> 15;
        energy += (incoming * incoming) >> 15;
        outgoing = ((a[i]) as i64);
        let mut dot = 0i64;
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((w[j]) as i64);
            dot += x * y;
        }
        let raw: i32 = ((dot >> 15) as i32);
        let output = sat16(raw);
        z[i] = output;
        let target: i64 = ((b[i] >> 4) as i64);
        let actual: i64 = ((output) as i64);
        let residual = target - actual;
        let error: i16 = ((residual) as i16);
        v[i] = error;
        let denominator = energy + 5;
        let count = denominator.leading_zeros() - 49;
        let shift: i64 = ((count) as i64);
        let normalized = denominator << shift;
        let index: usize = ((normalized >> 8) as usize);
        let mut inverse = c[index - 64];
        for _ in 0usize..2 {
            let factor = 32767i64 - ((normalized * inverse) >> 15);
            let update = (inverse * factor) >> 14;
            let bounded: i16 = ((update) as i16);
            inverse = ((bounded) as i64);
        }
        let e: i64 = ((error) as i64);
        let delta = ((e >> 6) * inverse) >> (14 - shift);
        let scaled: i32 = ((delta) as i32);
        let bounded = sat16(scaled);
        let gain: i64 = ((bounded) as i64);
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let old: i64 = ((w[j]) as i64);
            let delta_w = old + ((gain * x) >> 15);
            let updated: i32 = ((delta_w) as i32);
            w[j] = sat16(updated);
        }
    }
}
#[inline(never)]
fn normalized_learning_i32(
    a: &[i32],
    b: &[i32],
    c: &[i64],
    z: &mut [i32],
    v: &mut [i32],
    w: &mut [i32],
) {
    for j in 0usize..8 {
        w[j] = 0;
    }
    let mut energy = 0i64;
    let mut outgoing = 0i64;
    for i in 0usize..z.len() {
        let incoming: i64 = ((a[i + 7]) as i64);
        energy -= (outgoing * outgoing) >> 31;
        energy += (incoming * incoming) >> 31;
        outgoing = ((a[i]) as i64);
        let mut dot = 0i64;
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let y: i64 = ((w[j]) as i64);
            dot += x * y;
        }
        let output: i32 = ((dot >> 31) as i32);
        z[i] = output;
        let target: i64 = ((b[i] >> 4) as i64);
        let actual: i64 = ((output) as i64);
        let residual = target - actual;
        let error: i32 = ((residual) as i32);
        v[i] = error;
        let denominator = energy + 256;
        let count = denominator.leading_zeros() - 33;
        let shift: i64 = ((count) as i64);
        let normalized = denominator << shift;
        let index: usize = ((normalized >> 24) as usize);
        let mut inverse = c[index - 64];
        for _ in 0usize..2 {
            let factor = 2147483647i64 - ((normalized * inverse) >> 31);
            let update = (inverse * factor) >> 30;
            let bounded = sat32(update);
            inverse = ((bounded) as i64);
        }
        let e: i64 = ((error) as i64);
        let delta = ((e >> 6) * inverse) >> (30 - shift);
        let bounded = sat32(delta);
        let gain: i64 = ((bounded) as i64);
        for j in 0usize..8 {
            let x: i64 = ((a[i + j]) as i64);
            let old: i64 = ((w[j]) as i64);
            w[j] = sat32(old + ((gain * x) >> 32) * 2);
        }
    }
}
fn band_log(value: i64) -> i64 {
    let shift = (value.leading_zeros() - 32) as i64;
    let mut x = value << (shift - 1);
    let mut log = -shift * 67108864;
    let mut bit = 33554432i64;
    for _ in 0..31 {
        x = (x * x) >> 30;
        if x >= 2147483648 {
            log += bit;
            x >>= 1;
        }
        bit >>= 1;
    }
    ((log * 1488522235) >> 31) + 17 * 46516320
}
#[inline(never)]
fn mel_cepstrum_i16(a: &[i16], b: &[i16], c: &[i64], z: &mut [i16]) {
    let mut frame = vec![0i16; 2048];
    let mut work = vec![0i16; 2048];
    let mut spectrum = vec![0i16; 4096];
    let mut bands = vec![0i64; 8];
    let mut magnitude = vec![0i64; 17];
    for i in 0usize..a.len() {
        let sample: i64 = ((a[i]) as i64);
        let window: i64 = ((b[88 + i % 32]) as i64);
        let value = (sample * window) >> 15;
        frame[i] = ((value) as i16);
    }
    real_spectrum_q15(&frame, b, &mut spectrum, &mut work);
    for block in 0usize..64 {
        for j in 0usize..17 {
            let x: i64 = ((spectrum[block * 64 + 2 * j]) as i64);
            let y: i64 = ((spectrum[block * 64 + 2 * j + 1]) as i64);
            let power = (x * x + y * y) >> 1;
            magnitude[j] = fixed_root_31(power, c) >> 16;
        }
        for j in 0usize..8 {
            let mut energy = 0i64;
            for k in 0usize..3 {
                let weight: i64 = ((b[120 + 3 * j + k]) as i64);
                energy += weight * magnitude[j * 2 + k];
            }
            let scaled = (energy + 537) >> 10;
            bands[j] = band_log(scaled) >> 19;
        }
        for j in 0usize..4 {
            let mut sum = 0i64;
            for k in 0usize..8 {
                let weight: i64 = ((b[144 + j * 8 + k]) as i64);
                sum += weight * bands[k];
            }
            z[block * 4 + j] = ((sum >> 15) as i16);
        }
    }
}
#[inline(never)]
fn mel_cepstrum_i32(a: &[i32], b: &[i32], c: &[i64], z: &mut [i32]) {
    let mut frame = vec![0i32; 2048];
    let mut work = vec![0i32; 2048];
    let mut spectrum = vec![0i32; 4096];
    let mut bands = vec![0i64; 8];
    let mut magnitude = vec![0i64; 17];
    for i in 0usize..a.len() {
        let sample: i64 = ((a[i]) as i64);
        let window: i64 = ((b[88 + i % 32]) as i64);
        let value = ((sample * window) >> 32) * 2;
        frame[i] = ((value) as i32);
    }
    real_spectrum_q31(&frame, b, &mut spectrum, &mut work);
    for block in 0usize..64 {
        for j in 0usize..17 {
            let x: i64 = ((spectrum[block * 64 + 2 * j]) as i64);
            let y: i64 = ((spectrum[block * 64 + 2 * j + 1]) as i64);
            let power = (x * x >> 33) + (y * y >> 33);
            magnitude[j] = fixed_root_31(power, c);
        }
        for j in 0usize..8 {
            let mut energy = 0i64;
            for k in 0usize..3 {
                let weight: i64 = ((b[120 + 3 * j + k]) as i64);
                energy += (weight * magnitude[j * 2 + k]) >> 14;
            }
            let scaled = (energy + 140737488) >> 28;
            bands[j] = band_log(scaled) >> 3;
        }
        for j in 0usize..4 {
            let mut sum = 0i64;
            for k in 0usize..8 {
                let weight: i64 = ((b[144 + j * 8 + k]) as i64);
                sum += weight * bands[k];
            }
            z[block * 4 + j] = ((sum >> 31) as i32);
        }
    }
}
#[inline(never)]
fn indexed_pool(a: &[f32], z: &mut [f32], v: &mut [u32]) {
    for i in 0usize..z.len() {
        let base = i / 16 * 144 + i % 16;
        let mut best = a[base];
        let mut position = 0u32;
        for j in 1usize..9 {
            let value = a[base + 16 * j];
            if value > best {
                best = value;
                position = ((j) as u32);
            }
        }
        z[i] = best;
        v[i] = position;
    }
}
#[inline(never)]
fn scatter_pool(a: &[u32], b: &[u32], z: &mut [u32]) {
    z.fill(0);
    for (i, (&value, &index)) in a.iter().zip(b).enumerate() {
        let slot = (index & 15) as usize;
        if slot < 9 {
            z[i / 16 * 144 + slot * 16 + i % 16] = value;
        }
    }
}
#[inline(never)]
fn translate_bytes(a: &[u8], b: &[u8], z: &mut [u8]) {
    for (out, &code) in z.iter_mut().zip(a) {
        *out = b[code as usize];
    }
}
#[inline(never)]
fn bilinear_i8(a: &[i8], b: &[u16], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let pixel = i / 8;
        let start = pixel * 32 + i % 8;
        let nw: i32 = ((a[start + 0]) as i32);
        let ne: i32 = ((a[start + 8]) as i32);
        let sw: i32 = ((a[start + 16]) as i32);
        let se: i32 = ((a[start + 24]) as i32);
        let horizontal: i32 = ((b[pixel * 2] & 2047) as i32);
        let vertical: i32 = ((b[pixel * 2 + 1] & 2047) as i32);
        let top = nw * 2048 + (ne - nw) * horizontal;
        let bottom = sw * 2048 + (se - sw) * horizontal;
        let value = (top * 2048 + (bottom - top) * vertical + 2097152) >> 22;
        z[i] = ((value) as i8);
    }
}
#[inline(never)]
fn bilinear_u8(a: &[u8], b: &[u16], z: &mut [u8]) {
    for i in 0usize..z.len() {
        let pixel = i / 8;
        let start = pixel * 32 + i % 8;
        let nw: i32 = ((a[start + 0]) as i32);
        let ne: i32 = ((a[start + 8]) as i32);
        let sw: i32 = ((a[start + 16]) as i32);
        let se: i32 = ((a[start + 24]) as i32);
        let horizontal: i32 = ((b[pixel * 2] & 2047) as i32);
        let vertical: i32 = ((b[pixel * 2 + 1] & 2047) as i32);
        let top = nw * 2048 + (ne - nw) * horizontal;
        let bottom = sw * 2048 + (se - sw) * horizontal;
        let value = (top * 2048 + (bottom - top) * vertical + 2097152) >> 22;
        z[i] = ((value) as u8);
    }
}
#[inline(never)]
fn bilinear_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let pixel = i / 8;
        let start = pixel * 32 + i % 8;
        let nw = a[start + 0];
        let ne = a[start + 8];
        let sw = a[start + 16];
        let se = a[start + 24];
        let horizontal = (b[pixel * 2]).abs();
        let vertical = (b[pixel * 2 + 1]).abs();
        let top = nw + (ne - nw) * horizontal;
        let bottom = sw + (se - sw) * horizontal;
        z[i] = top + (bottom - top) * vertical;
    }
}
#[inline(never)]
fn bilinear_planar_f32(a: &[f32], b: &[f32], z: &mut [f32]) {
    for i in 0usize..z.len() {
        let pixel = i % 512;
        let start = i * 4;
        let nw = a[start + 0];
        let ne = a[start + 1];
        let sw = a[start + 2];
        let se = a[start + 3];
        let horizontal = (b[pixel * 2]).abs();
        let vertical = (b[pixel * 2 + 1]).abs();
        let top = nw + (ne - nw) * horizontal;
        let bottom = sw + (se - sw) * horizontal;
        z[i] = top + (bottom - top) * vertical;
    }
}
#[inline(never)]
fn packed_panel_product(a: &[f32], b: &[f32], z: &mut [f32]) {
    for tile in 0usize..128 {
        for row in 0usize..4 {
            for col in 0usize..4 {
                let mut sum = b[col];
                for k in 0usize..32 {
                    sum += a[tile * 128 + k * 4 + row] * b[4 + k * 4 + col];
                }
                z[tile * 16 + row * 4 + col] = if sum < -1.0 {
                    -1.0f32
                } else if sum > 1.0 {
                    1.0f32
                } else {
                    sum
                };
            }
        }
    }
}
#[inline(never)]
fn store_exponentials(a: &[f32], z: &mut [f32], v: &mut [f32]) {
    let mut total = 0.0f32;
    for i in 0usize..a.len() {
        let x = a[i] - 1.0;
        let encoded = x * 1.4426950408889634 + 12583039.0;
        let bits = (encoded).to_bits();
        let scale = f32::from_bits(bits.wrapping_shl(23));
        let multiple = encoded - 12583039.0;
        let r = (multiple * -0.693145751953125 + x) - multiple * 0.000001428606765330187;
        let p = ((((0.00828929059207439423f32 * r + 0.04189782217144966125) * r
            + 0.16667652130126953125)
            * r
            + 0.49999150633811950684)
            * r
            + 0.99999970197677612305);
        let value = r * scale * p + scale;
        z[i] = value;
        total += value;
    }
    v[0] = total;
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("abs_f32\t258\nabs_f64\t243\nabs_q15\t178\nabs_q31\t176\nabs_q7\t181\nabsmax_f32\t260\nabsmax_f64\t253\nabsmax_no_idx_f32\t392\nabsmax_no_idx_f64\t426\nabsmax_no_idx_q15\t130\nabsmax_no_idx_q31\t144\nabsmax_no_idx_q7\t133\nabsmax_q15\t111\nabsmax_q31\t121\nabsmax_q7\t125\nabsmin_f32\t230\nabsmin_f64\t253\nabsmin_no_idx_f32\t428\nabsmin_no_idx_f64\t423\nabsmin_no_idx_q15\t134\nabsmin_no_idx_q31\t140\nabsmin_no_idx_q7\t137\nabsmin_q15\t121\nabsmin_q31\t121\nabsmin_q7\t125\naccumulate_f32\t218\naccumulate_f64\t234\nacos_approx\t27\nadaptive_f32\t188\nadaptive_norm_f32\t172\nadaptive_q15\t150\nadaptive_q31\t165\nadd_f32\t476\nadd_f64\t273\nadd_product\t31\nadd_q15\t107\nadd_q31\t101\nadd_q7\t111\nadd_scaled_conjugate\t226\nadjacent_channel_pairs\t192\naffine_hard_swish\t161\nand_u16\t1769\nand_u32\t615\nand_u8\t3007\nangle_scaled\t10\nargmax_u16\t260\nargmax_u32\t260\nargmin_u16\t273\nargmin_u32\t260\nasin_approx\t29\natan_f32\t12\naverage_nine_f32\t292\naverage_nine_i8\t79\naverage_nine_u8\t84\navg_pool_f32\t83\navg_pool_i16\t41\navg_pool_i8\t55\nbarycenter\t849\nbatch_product_f32\t73\nbatch_product_i16\t46\nbatch_product_i8\t48\nbias_byte_gio\t449\nbias_byte_goi\t471\nbias_conv_goki\t296\nbias_conv_kgo\t1711\nbias_dwconv_ghw\t1414\nbias_dwconv_hwg\t1389\nbias_gemm_gio\t319\nbias_gemm_goi\t340\nbias_pair_goi\t995\nbias_round_u8\t63\nbias_tiles\t1919\nbilinear_f32\t168\nbilinear_i8\t128\nbilinear_planar_f32\t153\nbilinear_u8\t151\nbiquad_cascade_df2t_f32\t71\nbiquad_cascade_df2t_f64\t56\nbiquad_cascade_stereo_df2t_f32\t115\nbiquad_df1_f32\t77\nbiquad_df1_fast_q15\t129\nbiquad_df1_fast_q31\t84\nbiquad_df1_q15\t141\nbiquad_df1_q31\t141\nbiquad_long_state\t51\nbit_reverse\t112\nblock_dequant_product\t21\nblock_dot_4_affine\t216\nblock_dot_4_centered\t209\nblock_dot_5_affine\t125\nblock_dot_5_centered\t114\nblock_dot_8_centered\t212\nblock_dot_binary\t121\nblock_dot_minifloat_16\t31\nblock_dot_minifloat_32\t32\nblock_dot_ternary\t115\nblock_dot_ternary_pairs\t154\nblock_dot_ternary_split\t69\nblock_dot_two_bit\t127\nblock_plane_2\t50\nblock_plane_3\t32\nblock_plane_4\t46\nblock_plane_5\t38\nblock_plane_6\t31\nbranch_metrics\t4447\nbyte_conjugate_sat\t62\nbyte_conjugate_scaled\t73\ncenter_variance\t204\nchannel_affine\t64\nchannel_dot\t278\nchannel_filter_three\t117\nchannel_normalize\t223\ncholesky_f32\t359\ncholesky_f64\t564\ncircular_read_i16\t131\ncircular_read_i32\t127\ncircular_read_i8\t123\ncircular_write_i16\t139\ncircular_write_i32\t134\ncircular_write_i8\t130\nclamped_add\t53\nclamped_mul\t133\nclip_f32\t77\nclip_q15\t78\nclip_q31\t75\nclip_q7\t82\ncodebook_1_m\t65\ncodebook_1_s\t60\ncodebook_2_s\t51\ncodebook_2_xs\t50\ncodebook_2_xxs\t50\ncodebook_3_s\t48\ncodebook_3_xxs\t35\ncodebook_pairs\t106\ncodebook_scaled_pairs\t80\ncolumn_energy\t247\ncolumn_max_f32\t309\ncolumn_max_i8\t235\ncolumn_max_u8\t249\ncolumn_min_f32\t299\ncolumn_min_i8\t215\ncolumn_min_u8\t297\ncolumn_sum\t253\ncolumn_sum_i8\t246\ncolumn_sum_u8\t518\ncompact_qr_f32\t126\ncompact_qr_f64\t153\ncomplex_argmax_u16\t450\ncomplex_argmax_u32\t452\ncomplex_argmin_u16\t453\ncomplex_argmin_u32\t401\ncomplex_cast_i16\t291\ncomplex_dot_f32\t234\ncomplex_dot_q15\t6416\ncomplex_dot_q31\t145\ncomplex_gain_f32\t241\ncomplex_gain_q15\t180\ncomplex_gain_q31\t178\ncomplex_matrix_f32\t57\ncomplex_matrix_q15\t33\ncomplex_matrix_q31\t42\ncomplex_power_f32\t575\ncomplex_power_f64\t356\ncomplex_power_q15\t284\ncomplex_power_q31\t317\ncomplex_product_f32\t201\ncomplex_product_f64\t155\ncomplex_product_q15\t180\ncomplex_product_q31\t131\ncomplex_quotient\t93\ncomplex_real_dot\t450\ncomplex_round\t123\ncomplex_scale\t247\ncomplex_short_dot\t63\ncomplex_short_product\t239\ncomplex_sum\t450\nconcat_w_f32\t525\nconcat_w_i8\t4488\nconcat_w_u16\t2330\nconcat_x_f32\t346\nconcat_x_i8\t1296\nconcat_x_u16\t1433\nconcat_y_f32\t305\nconcat_y_i8\t3863\nconcat_y_u16\t2432\nconcat_z_f32\t329\nconcat_z_i8\t3863\nconcat_z_u16\t2321\nconjugate_dot\t343\nconjugate_f32\t422\nconjugate_q15\t323\nconjugate_q31\t244\nconv_f32\t62\nconv_fast_opt_q15\t54\nconv_fast_q15\t55\nconv_fast_q31\t53\nconv_opt_q15\t30\nconv_opt_q7\t28\nconv_partial_f32\t157\nconv_partial_fast_opt_q15\t139\nconv_partial_fast_q15\t150\nconv_partial_fast_q31\t130\nconv_partial_opt_q15\t115\nconv_partial_opt_q7\t107\nconv_partial_q15\t135\nconv_partial_q31\t147\nconv_partial_q7\t130\nconv_q15\t54\nconv_q31\t53\nconv_q7\t48\nconvolve_1_x_n_f32\t42\nconvolve_1_x_n_s4\t19\nconvolve_1_x_n_s8\t32\nconvolve_1x1_f32\t234\nconvolve_1x1_s4\t95\nconvolve_1x1_s8\t159\nconvolve_f32\t13\nconvolve_s16\t10\nconvolve_s4\t7\nconvolve_s8\t9\ncopy_f32\t1492\ncopy_f64\t277\ncopy_half_bits\t3963\ncopy_q15\t2384\ncopy_q31\t1511\ncopy_q7\t3655\ncopysign_f32\t222\ncopysignc_f32\t226\ncorrelate_f32\t57\ncorrelate_f64\t57\ncorrelate_fast_opt_q15\t45\ncorrelate_fast_q15\t52\ncorrelate_fast_q31\t46\ncorrelate_opt_q15\t30\ncorrelate_opt_q7\t28\ncorrelate_q15\t45\ncorrelate_q31\t52\ncorrelate_q7\t42\ndense_blocked\t101\ndense_transposed\t104\ndepthwise_conv_f32\t79\ndepthwise_conv_s16\t42\ndepthwise_conv_s4\t30\ndepthwise_conv_s8\t44\ndequantize_i8\t288\ndequantize_u8\t335\ndirect_f32_qc4w_clamp\t68\ndirect_f32_qc8w_clamp\t97\ndirect_f32_qc8w_linear\t113\ndirect_gemm\t30\ndirect_gemm_clipped\t50\ndirect_qd8_f32_qc2w_clamp\t51\ndirect_qd8_f32_qc4w_clamp\t47\ndirect_qd8_f32_qc8w_clamp\t86\ndirect_qs8_qc2w_clamp\t50\ndirect_qs8_qc4w_clamp\t45\ndirect_qs8_qc8w_clamp\t80\ndirect_qu8_clamp\t83\ndirect_qu8_fixed\t92\ndistance_squared\t253\ndiv_f32\t329\ndivc_f32\t585\ndot_prod_f32\t234\ndot_prod_f64\t244\ndot_prod_q31\t242\ndynamic_row_tiles\t45\nelu_f32\t16\nencode_minifloat_16\t3\nencode_minifloat_32\t3\nentropy_f64\t12\nf32_to_f64\t246\nf32_to_q15\t144\nf32_to_q31\t166\nf32_to_q7\t149\nf64_to_f32\t241\nf64_to_q15\t144\nf64_to_q31\t125\nf64_to_q7\t139\nfill_f32\t2762\nfill_f64\t1375\nfill_half_bits\t1982\nfill_q15\t3508\nfill_q31\t1744\nfill_q7\t392\nfilter_3_nhwc\t69\nfilter_3_packed\t77\nfilter_5_nhwc\t36\nfilter_5_packed\t45\nfir_decimate_f32\t42\nfir_decimate_f64\t39\nfir_decimate_fast_q15\t27\nfir_decimate_fast_q31\t46\nfir_decimate_q15\t41\nfir_decimate_q31\t50\nfir_f32\t94\nfir_f64\t91\nfir_fast_q15\t49\nfir_fast_q31\t51\nfir_interpolate_f32\t56\nfir_interpolate_q15\t40\nfir_interpolate_q31\t53\nfir_lattice_f32\t138\nfir_lattice_q15\t40\nfir_lattice_q31\t56\nfir_q15\t51\nfir_q31\t59\nfir_q7\t47\nfixed_exponential\t3\nfixed_magnitude_fast_q15\t43\nfixed_magnitude_q15\t42\nfixed_magnitude_q31\t43\nfixed_reciprocal\t8\nfixed_rms_q15\t287\nfixed_rms_q31\t4683\nfixed_std_q15\t230\nfixed_std_q31\t4383\nfloat8_dot\t229\nfloor_to_integer\t26\nfully_connected_f32\t94\nfully_connected_s16\t79\nfully_connected_s4\t45\nfully_connected_s8\t69\ngate_project_i16\t74\ngate_project_i8\t62\ngated_relu\t45\ngather_masked_sum\t261\nhardsigmoid_f32\t153\nhardswish_f32\t152\niir_lattice_f32\t87\niir_lattice_q15\t28\niir_lattice_q31\t28\nimag_f32\t885\nindexed_pool\t215\nindirect_gemm\t28\nindirect_gemm_clipped\t41\nindirect_qd8_f32_qc8w_clamp\t63\nindirect_qs8_qc8w_clamp\t60\nindirect_qu8_clamp\t64\nindirect_qu8_fixed\t67\ninplace_acc\t966\ninplace_acc1\t2586\ninplace_mad\t969\ninplace_scale\t1779\ninsertion_order\t76\ninteger_exponential\t71\ninterleave_f32\t490\ninterpolated_exponential\t23\ninverse_f32\t585\ninverse_matrix_f32\t149\ninverse_matrix_f64\t129\ninverse_root\t74\nknown_mean_std\t220\nkullback_leibler_f64\t16\nlast_argmax\t260\nleaky_i8\t145\nleaky_relu\t263\nleaky_u8\t134\nlookup_probability\t18\nlookup_sigmoid\t25\nmad1_f32\t1443\nmagnitude_f32\t279\nmagnitude_f64\t156\nmat_cmplx_trans_f32\t87\nmat_cmplx_trans_half_bits\t133\nmat_cmplx_trans_q15\t78\nmat_cmplx_trans_q31\t79\nmat_mult_f32\t140\nmat_mult_f64\t143\nmat_mult_fast_q15\t115\nmat_mult_fast_q31\t88\nmat_mult_q15\t80\nmat_mult_q31\t116\nmat_mult_q7\t74\nmat_trans_f32\t219\nmat_trans_f64\t92\nmat_trans_half_bits\t244\nmat_trans_q15\t249\nmat_trans_q31\t216\nmat_trans_q7\t265\nmat_vec_mult_f32\t235\nmat_vec_mult_q15\t168\nmat_vec_mult_q31\t184\nmat_vec_mult_q7\t17\nmax_f32\t253\nmax_f64\t260\nmax_no_idx_f32\t649\nmax_no_idx_f64\t645\nmax_no_idx_q15\t201\nmax_no_idx_q31\t222\nmax_no_idx_q7\t234\nmax_pool_2\t306\nmax_pool_2_clipped\t265\nmax_pool_3\t235\nmax_pool_f32\t170\nmax_pool_i16\t67\nmax_pool_i8\t73\nmax_q15\t223\nmax_q31\t213\nmax_q7\t223\nmaxc_f32\t383\nmaximum_nine_f32\t147\nmaximum_nine_i8\t81\nmaximum_nine_u8\t69\nmean_f32\t234\nmean_f64\t234\nmean_q15\t300\nmean_q31\t340\nmean_q7\t317\nmel_cepstrum_i16\t11\nmel_cepstrum_i32\t11\nmemory_sequence_f32\t17\nmemory_sequence_i16\t9\nmemory_sequence_i8\t11\nmemory_step_f32\t10\nmemory_step_i16\t9\nmemory_step_i8\t6\nmerge_order\t12\nmin_f32\t252\nmin_f64\t242\nmin_no_idx_f32\t643\nmin_no_idx_f64\t649\nmin_no_idx_q15\t234\nmin_no_idx_q31\t234\nmin_no_idx_q7\t234\nmin_q15\t213\nmin_q31\t210\nmin_q7\t223\nminc_f32\t385\nmixed_add\t284\nmixed_mult\t277\nmodular_max\t74\nmse_f32\t234\nmse_f64\t243\nmse_q15\t200\nmse_q31\t169\nmse_q7\t173\nmult_f32\t649\nmult_f64\t242\nmult_q31\t155\nmult_q7\t196\nmultiply_conjugate\t203\nnarrow_product\t32\nnegate_f32\t1453\nnegate_f64\t285\nnegate_q15\t232\nnegate_q31\t220\nnegate_q7\t232\nnoise_floor\t42\nnormalize_i16\t146\nnormalize_i32\t256\nnormalize_i8\t272\nnormalize_logits\t26\nnormalize_lookup\t44\nnormalize_pairs\t29\nnormalized_learning_i16\t18\nnormalized_learning_i32\t15\nnormalized_length\t238\nnot_u16\t2906\nnot_u32\t1471\nnot_u8\t6936\noffset_f32\t1047\noffset_f64\t286\noffset_q15\t253\noffset_q31\t230\noffset_q7\t256\noffset_sums_i32\t213\noffset_sums_i64\t221\nones_u32\t513\nones_u64\t234\nor_u16\t3448\nor_u32\t563\nor_u8\t5172\npack_affine_f32\t416\npack_affine_u16\t316\npack_chw_ghw_f32\t791\npack_chw_ghw_u16\t591\npack_chw_hwg_f32\t389\npack_chw_hwg_u16\t484\npack_conv_goki_qs8\t319\npack_conv_goki_qs8_to_qu8\t320\npack_conv_goki_qu8\t314\npack_conv_kgo_f32\t2527\npack_conv_kgo_qs8\t1811\npack_conv_kgo_qs8_to_qu8\t1799\npack_conv_kgo_qu8\t2073\npack_conv_kgo_u16\t3208\npack_dconv_oki_f32\t1021\npack_dconv_oki_u16\t1119\npack_deconv_goki_f32\t452\npack_deconv_goki_qs8\t180\npack_deconv_goki_qs8_to_qu8\t179\npack_deconv_goki_qu8\t178\npack_deconv_goki_u16\t561\npack_dwconv_ghw_qs8\t1496\npack_dwconv_ghw_qu8\t1429\npack_dwconv_hwg_qs8\t1394\npack_dwconv_hwg_qu8\t1372\npack_filters\t268\npack_float8\t39\npack_gemm_gio_qs8\t351\npack_gemm_gio_qs8_to_qu8\t353\npack_gemm_gio_qu8\t349\npack_gemm_goi_qs8\t364\npack_gemm_goi_qs8_to_qu8\t354\npack_gemm_goi_qu8\t360\npack_ghw_f32\t859\npack_ghw_u16\t848\npack_gio_f32\t614\npack_gio_u16\t707\npack_goi_f32\t745\npack_goi_u16\t581\npack_goki_f32\t619\npack_goki_u16\t753\npack_hwg_f32\t962\npack_hwg_u16\t618\npack_patch_f32\t343\npack_patch_u16\t350\npack_rounded_channels\t72\npack_rows\t390\npacked_panel_product\t44\npad_border_f32\t167\npad_border_i8\t181\npad_border_u16\t152\npair_max_f32\t567\npair_max_f64\t276\npair_max_i8\t253\npair_min_f32\t653\npair_min_f64\t245\npair_min_i8\t203\npair_modular_max\t364\npaired_complex_dot\t350\npaired_deviation\t161\npattern_fill_rows\t778\npattern_pad_rows\t230\nphase_difference\t42\npivot_factor_f32\t173\npivot_factor_f64\t168\nplanar_filter\t47\npolar_clean_frame\t19\npolar_decode\t16\npolar_frame\t243\npolar_interleaved\t201\npower_f32\t231\npower_f64\t221\npower_q15\t307\npower_q31\t254\npower_q7\t266\nprediction_coefficients\t675\nprediction_fixed\t383\nprefix_f32\t48\nprelu_f32\t42\nprelu_i8\t35\nprelu_u8\t34\npreluc_f32\t44\npreluc_i8\t60\npreluc_u8\t52\nprobability_i16\t3\nprobability_i8\t3\nprobability_u8\t3\nprojection_acc_s16\t98\nprojection_acc_s8_s16\t97\nprojection_row_offset_s8_s16\t85\nprojection_s16_s16\t92\nprojection_s4_s16\t49\nprojection_s8_s16\t80\nprojection_s8_s32\t79\nprojection_svdf_s8\t99\nq15_to_f32\t257\nq15_to_f64\t282\nq15_to_q31\t371\nq15_to_q7\t369\nq31_to_f32\t232\nq31_to_f64\t229\nq31_to_q15\t369\nq31_to_q7\t369\nq7_to_f32\t257\nq7_to_f64\t287\nq7_to_q15\t348\nq7_to_q31\t370\nquad_modular_max\t356\nquad_sum\t377\nquantize_groups\t32\nquantize_i8\t70\nquantize_u8\t62\nquantized_add_i16\t29\nquantized_add_i8\t26\nquantized_mul_i16\t33\nquantized_mul_i8\t63\nquartic_sum\t86\nradix2_f32\t41\nradix2_q15\t26\nradix2_q31\t24\nradix4_f32\t60\nradix4_f64\t66\nradix4_q15\t16\nradix4_q31\t20\nradix8_pair\t18\nrange_i8\t110\nrange_reduce_f32\t550\nrange_reduce_i8\t233\nrange_reduce_u8\t243\nrange_u8\t115\nrational_approxgelu\t36\nrational_cos\t13\nrational_gelu\t36\nrational_sin\t14\nrational_tanh\t52\nrcopysignc_f32\t337\nrdivc_f32\t552\nreal_bias\t320\nreal_f32\t892\nreal_f64\t463\nreal_high_i16\t513\nreal_i16\t657\nreal_i8\t665\nreal_normalize_i16\t495\nreal_normalize_i8\t495\nreal_scaled_i8\t573\nreal_spectrum_f32\t16\nreal_spectrum_f64\t14\nreal_spectrum_q15\t6\nreal_spectrum_q31\t11\nreciprocal_root\t75\nreduce_interval\t25\nreduce_max_u8\t230\nreduce_min_u8\t365\nreduced_elu\t15\nreduced_sigmoid\t11\nreflection_f32\t199\nreflection_f64\t119\nrelu6_i8\t51\nrelu_f32\t354\nrelu_q15\t271\nrelu_q7\t260\nrequant_fp32_i8\t48\nrequant_fp32_u8\t47\nrequant_high_half\t67\nrequant_rndnu_i8\t78\nrequant_rndnu_u8\t80\nrequant_wide\t181\nrescale_i8\t206\nrescale_u8\t301\nrgb_stride_two_interleaved\t79\nrgb_stride_two_planar\t80\nrms_f32\t234\nrndd_f32\t331\nrndne_f32\t303\nrndu_f32\t331\nrndz_f32\t330\nrotate_samples\t73\nround_dot\t244\nround_sat_i16\t38\nround_sat_i32\t35\nround_sat_i8\t38\nrounded_product\t233\nrounded_product_sat\t94\nrounded_shift\t158\nrpreluc_f32\t303\nrpreluc_i8\t74\nrpreluc_u8\t59\nrsubc_f32\t1467\nrsum2_scaled\t234\nrsum_scaled\t226\nsat_add_u16\t263\nsat_add_u8\t275\nscale_f32\t1450\nscale_f64\t261\nscale_q15\t84\nscale_q31\t79\nscale_q7\t90\nscaled_deinterleave_real\t257\nscaled_distance_squared\t408\nscaled_magnitude\t171\nscatter_conv_row\t10\nscatter_pool\t390\nseries_exponential\t19\nsgn_f32\t45\nshift_q15\t51\nshift_q31\t51\nshift_q7\t52\nshort_complex_dot\t436\nshort_magnitude\t95\nslice_i32\t288\nslice_i8\t289\nsolve_lower_f32\t387\nsolve_lower_f64\t422\nsolve_upper_f32\t346\nsolve_upper_f64\t361\nsparse_filter_f32\t104\nsparse_filter_q15\t84\nsparse_filter_q31\t75\nsparse_filter_q7\t86\nsparse_gather_product\t60\nsparse_pack_f32\t146\nsparse_pack_u16\t159\nsplit_f32\t361\nsplit_f64\t239\nsplit_i16\t318\nsplit_normalize_i16\t157\nsplit_normalize_i8\t287\nsplit_scaled_i8\t302\nsqr_f32\t833\nsqrdiff_f32\t560\nsqrdiffc_f32\t1102\nsqrt_f32\t137\nstd_f32\t116\nstd_f64\t115\nstep_f32\t278\nstore_exponentials\t15\nsub_f32\t556\nsub_f64\t280\nsub_q15\t96\nsub_q31\t91\nsub_q7\t108\nsubc_f32\t1436\nsum_i8\t336\nsum_u8\t360\nswap_u16\t522\nswap_u32\t523\nswap_u64\t254\ntan_f32\t7\ntanh_f32\t8\ntile_qd8_qc2w_gio\t228\ntile_qd8_qc2w_goi\t266\ntile_qs8_qb4w_gio\t222\ntile_qs8_qb4w_goi\t239\ntile_qs8_qb4w_metadata\t477\ntile_qs8_qc2w_gio\t219\ntile_qs8_qc2w_goi\t272\ntile_qs8_qc4uw_gio\t207\ntile_qs8_qc4uw_goi\t236\ntile_qs8_qc4w_gio\t214\ntile_qs8_qc4w_goi\t227\ntile_qs8_to_qu8_qc2w_goi\t266\ntile_qs8_to_qu8_qc4uw_gio\t212\ntile_qs8_to_qu8_qc4uw_goi\t250\ntile_qs8_to_qu8_qc4w_goi\t226\ntime_filter_f32\t15\ntime_filter_i16\t60\ntime_filter_i8\t18\ntrace_trellis\t56\ntranslate_bytes\t430\ntranspose_conv_f32\t72\ntranspose_conv_s8\t64\ntranspose_triples\t112\ntranspose_u16\t270\ntranspose_u32\t217\ntranspose_u64\t87\ntranspose_u8\t285\nupdate_trellis\t58\nvar_f32\t117\nvar_f64\t119\nvar_q15\t235\nvar_q31\t4086\nweighted_add_i8\t119\nweighted_add_u8\t134\nweighted_addc_i8\t166\nweighted_addc_u8\t166\nweighted_average\t182\nweighted_mul_fp32_i8\t51\nweighted_mul_fp32_u8\t45\nweighted_mul_rndnu_i8\t108\nweighted_mul_rndnu_u8\t109\nweighted_mulc_fp32_i8\t72\nweighted_mulc_fp32_u8\t56\nweighted_mulc_rndnu_i8\t202\nweighted_mulc_rndnu_u8\t154\nwide_dot_f32\t214\nwide_norm_f32\t223\nwide_norm_inv_f32\t212\nwide_sum_f32\t216\nwide_sum_f32_ggf\t236\nwindow_dot\t121\nwindow_dot_clipped\t148\nwindow_fp32_i8\t105\nwindow_fp32_u8\t95\nwindow_qc8w_i8\t103\nwindow_rndnu_i8\t127\nwindow_rndnu_u8\t128\nxor_u16\t3488\nxor_u32\t660\nxor_u8\t5172\n");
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
        "acos_approx" => run_f32_to_f32(name, rounds, acos_approx),
        "adaptive_f32" => {
            run_f32_f32_to_f32_f32_f32_1031_1024_1024_1024_8_1024(name, rounds, adaptive_f32)
        }
        "adaptive_norm_f32" => {
            run_f32_f32_to_f32_f32_f32_1031_1024_1024_1024_8_1024(name, rounds, adaptive_norm_f32)
        }
        "adaptive_q15" => {
            run_i16_i16_to_i16_i16_i16_1031_1024_1024_1024_8_1024(name, rounds, adaptive_q15)
        }
        "adaptive_q31" => {
            run_i32_i32_to_i32_i32_i32_1031_1024_1024_1024_8_1024(name, rounds, adaptive_q31)
        }
        "add_f32" => run_f32_f32_to_f32(name, rounds, add_f32),
        "add_f64" => run_f64_f64_to_f64(name, rounds, add_f64),
        "add_product" => run_i16_i16_to_i16(name, rounds, add_product),
        "add_q15" => run_i16_i16_to_i16(name, rounds, add_q15),
        "add_q31" => run_i32_i32_to_i32(name, rounds, add_q31),
        "add_q7" => run_i8_i8_to_i8(name, rounds, add_q7),
        "add_scaled_conjugate" => {
            run_f32_f32_to_f32_16384_16384_16384_8192(name, rounds, add_scaled_conjugate)
        }
        "adjacent_channel_pairs" => {
            run_u8_to_u8_4096_4608_4608(name, rounds, adjacent_channel_pairs)
        }
        "affine_hard_swish" => run_f32_to_f32(name, rounds, affine_hard_swish),
        "and_u16" => run_u16_u16_to_u16(name, rounds, and_u16),
        "and_u32" => run_u32_u32_to_u32(name, rounds, and_u32),
        "and_u8" => run_u8_u8_to_u8(name, rounds, and_u8),
        "angle_scaled" => run_f32_to_f32_16384_8192_8192(name, rounds, angle_scaled),
        "argmax_u16" => run_f32_to_u16_16384_1_16384(name, rounds, argmax_u16),
        "argmax_u32" => run_f32_to_u32_16384_1_16384(name, rounds, argmax_u32),
        "argmin_u16" => run_f32_to_u16_16384_1_16384(name, rounds, argmin_u16),
        "argmin_u32" => run_f32_to_u32_16384_1_16384(name, rounds, argmin_u32),
        "asin_approx" => run_f32_to_f32(name, rounds, asin_approx),
        "atan_f32" => run_f32_to_f32(name, rounds, atan_f32),
        "average_nine_f32" => run_f32_to_f32_36864_4096_4096(name, rounds, average_nine_f32),
        "average_nine_i8" => run_i8_to_i8_36864_4096_4096(name, rounds, average_nine_i8),
        "average_nine_u8" => run_u8_to_u8_36864_4096_4096(name, rounds, average_nine_u8),
        "avg_pool_f32" => run_f32_to_f32_32768_8192_8192(name, rounds, avg_pool_f32),
        "avg_pool_i16" => run_i16_to_i16_32768_8192_8192(name, rounds, avg_pool_i16),
        "avg_pool_i8" => run_i8_to_i8_32768_8192_8192(name, rounds, avg_pool_i8),
        "barycenter" => run_f32_f32_to_f32_16384_256_64_16384(name, rounds, barycenter),
        "batch_product_f32" => {
            run_f32_f32_to_f32_4096_4096_2048_2048(name, rounds, batch_product_f32)
        }
        "batch_product_i16" => {
            run_i16_i16_to_i16_4096_4096_2048_2048(name, rounds, batch_product_i16)
        }
        "batch_product_i8" => run_i8_i8_to_i8_4096_4096_2048_2048(name, rounds, batch_product_i8),
        "bias_byte_gio" => run_u8_f32_to_u8_8192_128_8704_8704(name, rounds, bias_byte_gio),
        "bias_byte_goi" => run_u8_f32_to_u8_8192_128_8704_8704(name, rounds, bias_byte_goi),
        "bias_conv_goki" => run_u16_f32_to_u8_9216_128_18944_18944(name, rounds, bias_conv_goki),
        "bias_conv_kgo" => run_u16_f32_to_u8_1152_128_2816_2816(name, rounds, bias_conv_kgo),
        "bias_dwconv_ghw" => run_u16_f32_to_u8_1152_128_2816_2816(name, rounds, bias_dwconv_ghw),
        "bias_dwconv_hwg" => run_u16_f32_to_u8_1152_128_2816_2816(name, rounds, bias_dwconv_hwg),
        "bias_gemm_gio" => run_u16_f32_to_u8_8192_128_16896_16896(name, rounds, bias_gemm_gio),
        "bias_gemm_goi" => run_u16_f32_to_u8_8192_128_16896_16896(name, rounds, bias_gemm_goi),
        "bias_pair_goi" => run_u8_f32_to_u8_4096_128_4608_4608(name, rounds, bias_pair_goi),
        "bias_round_u8" => run_f32_to_u8(name, rounds, bias_round_u8),
        "bias_tiles" => run_f32_to_f32_4096_16384_4096(name, rounds, bias_tiles),
        "bilinear_f32" => run_f32_f32_to_f32_16384_1024_4096_4096(name, rounds, bilinear_f32),
        "bilinear_i8" => run_i8_u16_to_i8_16384_1024_4096_4096(name, rounds, bilinear_i8),
        "bilinear_planar_f32" => {
            run_f32_f32_to_f32_16384_1024_4096_4096(name, rounds, bilinear_planar_f32)
        }
        "bilinear_u8" => run_u8_u16_to_u8_16384_1024_4096_4096(name, rounds, bilinear_u8),
        "biquad_cascade_df2t_f32" => run_f32_to_f32(name, rounds, biquad_cascade_df2t_f32),
        "biquad_cascade_df2t_f64" => run_f64_to_f64(name, rounds, biquad_cascade_df2t_f64),
        "biquad_cascade_stereo_df2t_f32" => {
            run_f32_to_f32(name, rounds, biquad_cascade_stereo_df2t_f32)
        }
        "biquad_df1_f32" => run_f32_to_f32(name, rounds, biquad_df1_f32),
        "biquad_df1_fast_q15" => run_i16_to_i16(name, rounds, biquad_df1_fast_q15),
        "biquad_df1_fast_q31" => run_i32_to_i32(name, rounds, biquad_df1_fast_q31),
        "biquad_df1_q15" => run_i16_to_i16(name, rounds, biquad_df1_q15),
        "biquad_df1_q31" => run_i32_to_i32(name, rounds, biquad_df1_q31),
        "biquad_long_state" => {
            run_i32_i32_to_i32_16384_5_16384_16384(name, rounds, biquad_long_state)
        }
        "bit_reverse" => run_u32_to_u32(name, rounds, bit_reverse),
        "block_dequant_product" => {
            run_i8_i8_f32_to_f32_4096_512_32_1024_1024(name, rounds, block_dequant_product)
        }
        "block_dot_4_affine" => {
            run_u8_i8_f32_to_f32_8192_16384_2048_1_16384(name, rounds, block_dot_4_affine)
        }
        "block_dot_4_centered" => {
            run_u8_i8_f32_to_f32_8192_16384_1024_1_16384(name, rounds, block_dot_4_centered)
        }
        "block_dot_5_affine" => {
            run_u8_i8_f32_to_f32_10240_16384_2048_1_16384(name, rounds, block_dot_5_affine)
        }
        "block_dot_5_centered" => {
            run_u8_i8_f32_to_f32_10240_16384_1024_1_16384(name, rounds, block_dot_5_centered)
        }
        "block_dot_8_centered" => {
            run_i8_i8_f32_to_f32_16384_16384_1024_1_16384(name, rounds, block_dot_8_centered)
        }
        "block_dot_binary" => {
            run_u8_i8_f32_to_f32_2048_16384_640_1_16384(name, rounds, block_dot_binary)
        }
        "block_dot_minifloat_16" => {
            run_u8_i8_f32_to_f32_8192_16384_1536_1_16384(name, rounds, block_dot_minifloat_16)
        }
        "block_dot_minifloat_32" => {
            run_u8_i8_f32_to_f32_8192_16384_1024_1_16384(name, rounds, block_dot_minifloat_32)
        }
        "block_dot_ternary" => {
            run_u8_i8_f32_to_f32_3328_16384_128_1_16384(name, rounds, block_dot_ternary)
        }
        "block_dot_ternary_pairs" => {
            run_u8_i8_f32_to_f32_4096_16384_128_1_16384(name, rounds, block_dot_ternary_pairs)
        }
        "block_dot_ternary_split" => {
            run_u8_i8_f32_to_f32_3328_16384_640_1_16384(name, rounds, block_dot_ternary_split)
        }
        "block_dot_two_bit" => {
            run_u8_i8_f32_to_f32_4096_16384_768_1_16384(name, rounds, block_dot_two_bit)
        }
        "block_plane_2" => run_u8_i8_f32_to_f32_5120_16384_192_1_16384(name, rounds, block_plane_2),
        "block_plane_3" => run_u8_i8_f32_to_f32_6912_16384_128_1_16384(name, rounds, block_plane_3),
        "block_plane_4" => run_u8_i8_f32_to_f32_8960_16384_192_1_16384(name, rounds, block_plane_4),
        "block_plane_5" => {
            run_u8_i8_f32_to_f32_11008_16384_192_1_16384(name, rounds, block_plane_5)
        }
        "block_plane_6" => {
            run_u8_i8_f32_to_f32_13312_16384_128_1_16384(name, rounds, block_plane_6)
        }
        "branch_metrics" => run_i16_u8_i16_to_i16_8_64_64_32_32(name, rounds, branch_metrics),
        "byte_conjugate_sat" => {
            run_i8_i8_to_i16_16384_16384_16384_8192(name, rounds, byte_conjugate_sat)
        }
        "byte_conjugate_scaled" => {
            run_i8_i8_to_f32_16384_16384_16384_8192(name, rounds, byte_conjugate_scaled)
        }
        "center_variance" => run_f32_to_f32_f64_16384_16384_1_16384(name, rounds, center_variance),
        "channel_affine" => run_f32_f32_to_f32_16384_128_16384_16384(name, rounds, channel_affine),
        "channel_dot" => run_f32_f32_to_f32_9216_144_1024_1024(name, rounds, channel_dot),
        "channel_filter_three" => {
            run_f32_f32_to_f32_16400_24_16384_16384(name, rounds, channel_filter_three)
        }
        "channel_normalize" => {
            run_f32_f32_f32_to_f32_16384_32_32_16384_16384(name, rounds, channel_normalize)
        }
        "cholesky_f32" => run_f32_to_f32_1024_1024_1024(name, rounds, cholesky_f32),
        "cholesky_f64" => run_f64_to_f64_1024_1024_1024(name, rounds, cholesky_f64),
        "circular_read_i16" => {
            run_i16_to_i16_u32_16384_16384_1_16384(name, rounds, circular_read_i16)
        }
        "circular_read_i32" => {
            run_i32_to_i32_u32_16384_16384_1_16384(name, rounds, circular_read_i32)
        }
        "circular_read_i8" => run_i8_to_i8_u32_16384_16384_1_16384(name, rounds, circular_read_i8),
        "circular_write_i16" => {
            run_i16_to_i16_u32_16384_16384_1_16384(name, rounds, circular_write_i16)
        }
        "circular_write_i32" => {
            run_i32_to_i32_u32_16384_16384_1_16384(name, rounds, circular_write_i32)
        }
        "circular_write_i8" => {
            run_i8_to_i8_u32_16384_16384_1_16384(name, rounds, circular_write_i8)
        }
        "clamped_add" => run_f32_f32_to_f32(name, rounds, clamped_add),
        "clamped_mul" => run_f32_f32_to_f32(name, rounds, clamped_mul),
        "clip_f32" => run_f32_to_f32(name, rounds, clip_f32),
        "clip_q15" => run_i16_to_i16(name, rounds, clip_q15),
        "clip_q31" => run_i32_to_i32(name, rounds, clip_q31),
        "clip_q7" => run_i8_to_i8(name, rounds, clip_q7),
        "codebook_1_m" => run_u8_i8_f32_to_f32_3584_32768_128_1_16384(name, rounds, codebook_1_m),
        "codebook_1_s" => run_u8_i8_f32_to_f32_3072_32768_128_1_16384(name, rounds, codebook_1_s),
        "codebook_2_s" => run_u8_i8_f32_to_f32_5120_24576_128_1_16384(name, rounds, codebook_2_s),
        "codebook_2_xs" => run_u8_i8_f32_to_f32_4608_20480_128_1_16384(name, rounds, codebook_2_xs),
        "codebook_2_xxs" => {
            run_u8_i8_f32_to_f32_4096_18432_128_1_16384(name, rounds, codebook_2_xxs)
        }
        "codebook_3_s" => run_u8_i8_f32_to_f32_6912_18432_128_1_16384(name, rounds, codebook_3_s),
        "codebook_3_xxs" => {
            run_u8_i8_f32_to_f32_6144_17408_128_1_16384(name, rounds, codebook_3_xxs)
        }
        "codebook_pairs" => {
            run_u8_i8_f32_to_f32_8192_16400_1024_1_16384(name, rounds, codebook_pairs)
        }
        "codebook_scaled_pairs" => {
            run_u8_i8_f32_to_f32_8576_16400_128_1_16384(name, rounds, codebook_scaled_pairs)
        }
        "column_energy" => run_f32_to_f32_16384_64_16384(name, rounds, column_energy),
        "column_max_f32" => run_f32_to_f32_16384_128_16384(name, rounds, column_max_f32),
        "column_max_i8" => run_i8_to_i8_16384_128_16384(name, rounds, column_max_i8),
        "column_max_u8" => run_u8_to_u8_16384_128_16384(name, rounds, column_max_u8),
        "column_min_f32" => run_f32_to_f32_16384_128_16384(name, rounds, column_min_f32),
        "column_min_i8" => run_i8_to_i8_16384_128_16384(name, rounds, column_min_i8),
        "column_min_u8" => run_u8_to_u8_16384_128_16384(name, rounds, column_min_u8),
        "column_sum" => run_f32_to_f32_16384_64_16384(name, rounds, column_sum),
        "column_sum_i8" => run_i8_to_i32_16128_64_16128(name, rounds, column_sum_i8),
        "column_sum_u8" => run_u8_to_u32_16128_64_16128(name, rounds, column_sum_u8),
        "compact_qr_f32" => run_f32_to_f32_f32_768_768_24_768(name, rounds, compact_qr_f32),
        "compact_qr_f64" => run_f64_to_f64_f64_768_768_24_768(name, rounds, compact_qr_f64),
        "complex_argmax_u16" => run_f32_to_u16_16384_1_8192(name, rounds, complex_argmax_u16),
        "complex_argmax_u32" => run_f32_to_u32_16384_1_8192(name, rounds, complex_argmax_u32),
        "complex_argmin_u16" => run_f32_to_u16_16384_1_8192(name, rounds, complex_argmin_u16),
        "complex_argmin_u32" => run_f32_to_u32_16384_1_8192(name, rounds, complex_argmin_u32),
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
        "complex_quotient" => {
            run_f32_f32_to_f32_16384_16384_16384_8192(name, rounds, complex_quotient)
        }
        "complex_real_dot" => run_f32_f32_to_f32_16384_8192_2_8192(name, rounds, complex_real_dot),
        "complex_round" => run_f32_to_i16(name, rounds, complex_round),
        "complex_scale" => run_f32_to_f32_16384_16384_8192(name, rounds, complex_scale),
        "complex_short_dot" => {
            run_i16_i16_to_i16_16384_16384_2_8192(name, rounds, complex_short_dot)
        }
        "complex_short_product" => {
            run_i16_i16_to_i16_16384_16384_16384_8192(name, rounds, complex_short_product)
        }
        "complex_sum" => run_f32_to_f32_16384_2_8192(name, rounds, complex_sum),
        "concat_w_f32" => run_f32_to_f32_16384_32768_16384(name, rounds, concat_w_f32),
        "concat_w_i8" => run_i8_to_i8_16384_32768_16384(name, rounds, concat_w_i8),
        "concat_w_u16" => run_u16_to_u16_16384_32768_16384(name, rounds, concat_w_u16),
        "concat_x_f32" => run_f32_to_f32_16384_32768_16384(name, rounds, concat_x_f32),
        "concat_x_i8" => run_i8_to_i8_16384_32768_16384(name, rounds, concat_x_i8),
        "concat_x_u16" => run_u16_to_u16_16384_32768_16384(name, rounds, concat_x_u16),
        "concat_y_f32" => run_f32_to_f32_16384_32768_16384(name, rounds, concat_y_f32),
        "concat_y_i8" => run_i8_to_i8_16384_32768_16384(name, rounds, concat_y_i8),
        "concat_y_u16" => run_u16_to_u16_16384_32768_16384(name, rounds, concat_y_u16),
        "concat_z_f32" => run_f32_to_f32_16384_32768_16384(name, rounds, concat_z_f32),
        "concat_z_i8" => run_i8_to_i8_16384_32768_16384(name, rounds, concat_z_i8),
        "concat_z_u16" => run_u16_to_u16_16384_32768_16384(name, rounds, concat_z_u16),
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
        "convolve_1_x_n_f32" => {
            run_f32_f32_to_f32_2080_320_2048_2048(name, rounds, convolve_1_x_n_f32)
        }
        "convolve_1_x_n_s4" => run_i8_i8_to_i8_2080_160_2048_2048(name, rounds, convolve_1_x_n_s4),
        "convolve_1_x_n_s8" => run_i8_i8_to_i8_2080_320_2048_2048(name, rounds, convolve_1_x_n_s8),
        "convolve_1x1_f32" => run_f32_f32_to_f32_2048_64_2048_2048(name, rounds, convolve_1x1_f32),
        "convolve_1x1_s4" => run_i8_i8_to_i8_2048_32_2048_2048(name, rounds, convolve_1x1_s4),
        "convolve_1x1_s8" => run_i8_i8_to_i8_2048_64_2048_2048(name, rounds, convolve_1x1_s8),
        "convolve_f32" => run_f32_f32_to_f32_2592_576_2048_2048(name, rounds, convolve_f32),
        "convolve_s16" => run_i16_i8_to_i16_2592_576_2048_2048(name, rounds, convolve_s16),
        "convolve_s4" => run_i8_i8_to_i8_2592_288_2048_2048(name, rounds, convolve_s4),
        "convolve_s8" => run_i8_i8_to_i8_2592_576_2048_2048(name, rounds, convolve_s8),
        "copy_f32" => run_f32_to_f32(name, rounds, copy_f32),
        "copy_f64" => run_f64_to_f64(name, rounds, copy_f64),
        "copy_half_bits" => run_u16_to_u16(name, rounds, copy_half_bits),
        "copy_q15" => run_i16_to_i16(name, rounds, copy_q15),
        "copy_q31" => run_i32_to_i32(name, rounds, copy_q31),
        "copy_q7" => run_i8_to_i8(name, rounds, copy_q7),
        "copysign_f32" => run_f32_f32_to_f32(name, rounds, copysign_f32),
        "copysignc_f32" => run_f32_to_f32(name, rounds, copysignc_f32),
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
        "dense_blocked" => run_f32_f32_to_f32_2048_512_1024_1024(name, rounds, dense_blocked),
        "dense_transposed" => run_f32_f32_to_f32_2048_512_1024_1024(name, rounds, dense_transposed),
        "depthwise_conv_f32" => {
            run_f32_f32_to_f32_2592_72_2048_2048(name, rounds, depthwise_conv_f32)
        }
        "depthwise_conv_s16" => {
            run_i16_i8_to_i16_2592_72_2048_2048(name, rounds, depthwise_conv_s16)
        }
        "depthwise_conv_s4" => run_i8_i8_to_i8_2592_36_2048_2048(name, rounds, depthwise_conv_s4),
        "depthwise_conv_s8" => run_i8_i8_to_i8_2592_72_2048_2048(name, rounds, depthwise_conv_s8),
        "dequantize_i8" => run_i8_to_f32(name, rounds, dequantize_i8),
        "dequantize_u8" => run_u8_to_f32(name, rounds, dequantize_u8),
        "direct_f32_qc4w_clamp" => {
            run_f32_i8_f32_to_f32_2048_256_16_1024_1024(name, rounds, direct_f32_qc4w_clamp)
        }
        "direct_f32_qc8w_clamp" => {
            run_f32_i8_f32_to_f32_2048_512_16_1024_1024(name, rounds, direct_f32_qc8w_clamp)
        }
        "direct_f32_qc8w_linear" => {
            run_f32_i8_f32_to_f32_2048_512_16_1024_1024(name, rounds, direct_f32_qc8w_linear)
        }
        "direct_gemm" => run_f32_f32_to_f32_4096_528_2048_2048(name, rounds, direct_gemm),
        "direct_gemm_clipped" => {
            run_f32_f32_to_f32_4096_528_2048_2048(name, rounds, direct_gemm_clipped)
        }
        "direct_qd8_f32_qc2w_clamp" => {
            run_i8_i8_f32_to_f32_2048_128_16_1024_1024(name, rounds, direct_qd8_f32_qc2w_clamp)
        }
        "direct_qd8_f32_qc4w_clamp" => {
            run_i8_i8_f32_to_f32_2048_256_16_1024_1024(name, rounds, direct_qd8_f32_qc4w_clamp)
        }
        "direct_qd8_f32_qc8w_clamp" => {
            run_i8_i8_f32_to_f32_2048_512_16_1024_1024(name, rounds, direct_qd8_f32_qc8w_clamp)
        }
        "direct_qs8_qc2w_clamp" => {
            run_i8_i8_f32_to_i8_2048_128_16_1024_1024(name, rounds, direct_qs8_qc2w_clamp)
        }
        "direct_qs8_qc4w_clamp" => {
            run_i8_i8_f32_to_i8_2048_256_16_1024_1024(name, rounds, direct_qs8_qc4w_clamp)
        }
        "direct_qs8_qc8w_clamp" => {
            run_i8_i8_f32_to_i8_2048_512_16_1024_1024(name, rounds, direct_qs8_qc8w_clamp)
        }
        "direct_qu8_clamp" => run_u8_u8_to_u8_2048_512_1024_1024(name, rounds, direct_qu8_clamp),
        "direct_qu8_fixed" => run_u8_u8_to_u8_2048_512_1024_1024(name, rounds, direct_qu8_fixed),
        "distance_squared" => {
            run_f32_f32_to_f32_16384_16384_8192_8192(name, rounds, distance_squared)
        }
        "div_f32" => run_f32_f32_to_f32(name, rounds, div_f32),
        "divc_f32" => run_f32_to_f32(name, rounds, divc_f32),
        "dot_prod_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, dot_prod_f32),
        "dot_prod_f64" => run_f64_f64_to_f64_16384_16384_1_16384(name, rounds, dot_prod_f64),
        "dot_prod_q31" => run_i32_i32_to_i64_16384_16384_1_16384(name, rounds, dot_prod_q31),
        "dynamic_row_tiles" => run_f32_to_u8_16384_17408_16384(name, rounds, dynamic_row_tiles),
        "elu_f32" => run_f32_to_f32(name, rounds, elu_f32),
        "encode_minifloat_16" => {
            run_f32_to_u8_u8_16384_8192_1024_16384(name, rounds, encode_minifloat_16)
        }
        "encode_minifloat_32" => {
            run_f32_to_u8_u8_16384_8192_512_16384(name, rounds, encode_minifloat_32)
        }
        "entropy_f64" => run_f64_to_f64_16384_1_16384(name, rounds, entropy_f64),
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
        "filter_3_nhwc" => run_f32_f32_to_f32_2064_192_2048_2048(name, rounds, filter_3_nhwc),
        "filter_3_packed" => run_f32_f32_to_f32_2064_192_2048_2048(name, rounds, filter_3_packed),
        "filter_5_nhwc" => run_f32_f32_to_f32_2080_320_2048_2048(name, rounds, filter_5_nhwc),
        "filter_5_packed" => run_f32_f32_to_f32_2080_320_2048_2048(name, rounds, filter_5_packed),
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
        "fir_lattice_f32" => {
            run_f32_f32_to_f32_f32_4096_8_4096_8_4096(name, rounds, fir_lattice_f32)
        }
        "fir_lattice_q15" => {
            run_i16_i16_to_i16_i16_4096_8_4096_8_4096(name, rounds, fir_lattice_q15)
        }
        "fir_lattice_q31" => {
            run_i32_i32_to_i32_i32_4096_8_4096_8_4096(name, rounds, fir_lattice_q31)
        }
        "fir_q15" => run_i16_i16_to_i16_4111_16_4096_4096(name, rounds, fir_q15),
        "fir_q31" => run_i32_i32_to_i32_4111_16_4096_4096(name, rounds, fir_q31),
        "fir_q7" => run_i8_i8_to_i8_4111_16_4096_4096(name, rounds, fir_q7),
        "fixed_exponential" => run_i32_to_i32(name, rounds, fixed_exponential),
        "fixed_magnitude_fast_q15" => {
            run_i16_i64_to_i16_16384_16_8192_8192(name, rounds, fixed_magnitude_fast_q15)
        }
        "fixed_magnitude_q15" => {
            run_i16_i64_to_i16_16384_32_8192_8192(name, rounds, fixed_magnitude_q15)
        }
        "fixed_magnitude_q31" => {
            run_i32_i64_to_i32_16384_32_8192_8192(name, rounds, fixed_magnitude_q31)
        }
        "fixed_reciprocal" => run_i32_to_i32(name, rounds, fixed_reciprocal),
        "fixed_rms_q15" => run_i16_i64_to_i16_16384_16_1_16384(name, rounds, fixed_rms_q15),
        "fixed_rms_q31" => run_i32_i64_to_i32_256_32_1_256(name, rounds, fixed_rms_q31),
        "fixed_std_q15" => run_i16_i64_to_i16_16384_16_1_16384(name, rounds, fixed_std_q15),
        "fixed_std_q31" => run_i32_i64_to_i32_256_32_1_256(name, rounds, fixed_std_q31),
        "float8_dot" => run_u8_f32_f32_to_f32_16384_16384_256_1_16384(name, rounds, float8_dot),
        "floor_to_integer" => run_f32_to_i32(name, rounds, floor_to_integer),
        "fully_connected_f32" => {
            run_f32_f32_to_f32_2048_512_1024_1024(name, rounds, fully_connected_f32)
        }
        "fully_connected_s16" => {
            run_i16_i8_to_i16_2048_512_1024_1024(name, rounds, fully_connected_s16)
        }
        "fully_connected_s4" => {
            run_i8_i8_to_i8_2048_256_1024_1024(name, rounds, fully_connected_s4)
        }
        "fully_connected_s8" => {
            run_i8_i8_to_i8_2048_512_1024_1024(name, rounds, fully_connected_s8)
        }
        "gate_project_i16" => {
            run_i16_i8_i32_to_i16_2048_512_256_1024_1024(name, rounds, gate_project_i16)
        }
        "gate_project_i8" => {
            run_i8_i8_i32_to_i16_2048_512_256_1024_1024(name, rounds, gate_project_i8)
        }
        "gated_relu" => run_f32_f32_to_f32(name, rounds, gated_relu),
        "gather_masked_sum" => {
            run_i16_u16_i16_to_i16_4096_4096_16384_4096_4096(name, rounds, gather_masked_sum)
        }
        "hardsigmoid_f32" => run_f32_to_f32(name, rounds, hardsigmoid_f32),
        "hardswish_f32" => run_f32_to_f32(name, rounds, hardswish_f32),
        "iir_lattice_f32" => {
            run_f32_f32_to_f32_f32_4096_17_4096_8_4096(name, rounds, iir_lattice_f32)
        }
        "iir_lattice_q15" => {
            run_i16_i16_to_i16_i16_4096_17_4096_8_4096(name, rounds, iir_lattice_q15)
        }
        "iir_lattice_q31" => {
            run_i32_i32_to_i32_i32_4096_17_4096_8_4096(name, rounds, iir_lattice_q31)
        }
        "imag_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, imag_f32),
        "indexed_pool" => run_f32_to_f32_u32_18432_2048_2048_2048(name, rounds, indexed_pool),
        "indirect_gemm" => run_f32_f32_to_f32_8192_528_2048_2048(name, rounds, indirect_gemm),
        "indirect_gemm_clipped" => {
            run_f32_f32_to_f32_8192_528_2048_2048(name, rounds, indirect_gemm_clipped)
        }
        "indirect_qd8_f32_qc8w_clamp" => {
            run_i8_i8_f32_to_f32_2048_512_16_1024_1024(name, rounds, indirect_qd8_f32_qc8w_clamp)
        }
        "indirect_qs8_qc8w_clamp" => {
            run_i8_i8_f32_to_i8_2048_512_16_1024_1024(name, rounds, indirect_qs8_qc8w_clamp)
        }
        "indirect_qu8_clamp" => {
            run_u8_u8_to_u8_2048_512_1024_1024(name, rounds, indirect_qu8_clamp)
        }
        "indirect_qu8_fixed" => {
            run_u8_u8_to_u8_2048_512_1024_1024(name, rounds, indirect_qu8_fixed)
        }
        "inplace_acc" => run_f32_to_f32(name, rounds, inplace_acc),
        "inplace_acc1" => run__to_f32(name, rounds, inplace_acc1),
        "inplace_mad" => run_f32_to_f32(name, rounds, inplace_mad),
        "inplace_scale" => run__to_f32(name, rounds, inplace_scale),
        "insertion_order" => run_f32_to_f32_256_256_256(name, rounds, insertion_order),
        "integer_exponential" => run_i32_to_f32(name, rounds, integer_exponential),
        "interleave_f32" => run_f32_f32_to_f32_8192_8192_16384_8192(name, rounds, interleave_f32),
        "interpolated_exponential" => {
            run_f32_f32_to_f32_16384_257_16384_16384(name, rounds, interpolated_exponential)
        }
        "inverse_f32" => run_f32_to_f32(name, rounds, inverse_f32),
        "inverse_matrix_f32" => {
            run_f32_to_f32_f32_1024_1024_1024_1024(name, rounds, inverse_matrix_f32)
        }
        "inverse_matrix_f64" => {
            run_f64_to_f64_f64_1024_1024_1024_1024(name, rounds, inverse_matrix_f64)
        }
        "inverse_root" => run_f32_to_f32(name, rounds, inverse_root),
        "known_mean_std" => run_f32_to_f32_16384_1_16384(name, rounds, known_mean_std),
        "kullback_leibler_f64" => {
            run_f64_f64_to_f64_16384_16384_1_16384(name, rounds, kullback_leibler_f64)
        }
        "last_argmax" => run_f32_to_i32_16384_1_16384(name, rounds, last_argmax),
        "leaky_i8" => run_i8_to_i8(name, rounds, leaky_i8),
        "leaky_relu" => run_f32_to_f32(name, rounds, leaky_relu),
        "leaky_u8" => run_u8_to_u8(name, rounds, leaky_u8),
        "lookup_probability" => {
            run_i16_i16_i16_to_i16_16384_513_513_16384_16384(name, rounds, lookup_probability)
        }
        "lookup_sigmoid" => run_i16_i32_to_i16_16384_256_16384_16384(name, rounds, lookup_sigmoid),
        "mad1_f32" => run_f32_to_f32(name, rounds, mad1_f32),
        "magnitude_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, magnitude_f32),
        "magnitude_f64" => run_f64_to_f64_16384_8192_8192(name, rounds, magnitude_f64),
        "mat_cmplx_trans_f32" => {
            run_f32_to_f32_32768_32768_16384(name, rounds, mat_cmplx_trans_f32)
        }
        "mat_cmplx_trans_half_bits" => {
            run_u16_to_u16_32768_32768_16384(name, rounds, mat_cmplx_trans_half_bits)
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
        "mat_trans_half_bits" => run_u16_to_u16(name, rounds, mat_trans_half_bits),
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
        "max_pool_2" => run_f32_to_f32_16384_8192_8192(name, rounds, max_pool_2),
        "max_pool_2_clipped" => run_f32_to_f32_16384_8192_8192(name, rounds, max_pool_2_clipped),
        "max_pool_3" => run_f32_to_f32_24576_8192_8192(name, rounds, max_pool_3),
        "max_pool_f32" => run_f32_to_f32_32768_8192_8192(name, rounds, max_pool_f32),
        "max_pool_i16" => run_i16_to_i16_32768_8192_8192(name, rounds, max_pool_i16),
        "max_pool_i8" => run_i8_to_i8_32768_8192_8192(name, rounds, max_pool_i8),
        "max_q15" => run_i16_to_i16_u32_16384_1_1_16384(name, rounds, max_q15),
        "max_q31" => run_i32_to_i32_u32_16384_1_1_16384(name, rounds, max_q31),
        "max_q7" => run_i8_to_i8_u32_16384_1_1_16384(name, rounds, max_q7),
        "maxc_f32" => run_f32_to_f32(name, rounds, maxc_f32),
        "maximum_nine_f32" => run_f32_to_f32_36864_4096_4096(name, rounds, maximum_nine_f32),
        "maximum_nine_i8" => run_i8_to_i8_36864_4096_4096(name, rounds, maximum_nine_i8),
        "maximum_nine_u8" => run_u8_to_u8_36864_4096_4096(name, rounds, maximum_nine_u8),
        "mean_f32" => run_f32_to_f32_16384_1_16384(name, rounds, mean_f32),
        "mean_f64" => run_f64_to_f64_16384_1_16384(name, rounds, mean_f64),
        "mean_q15" => run_i16_to_i16_16384_1_16384(name, rounds, mean_q15),
        "mean_q31" => run_i32_to_i32_16384_1_16384(name, rounds, mean_q31),
        "mean_q7" => run_i8_to_i8_16384_1_16384(name, rounds, mean_q7),
        "mel_cepstrum_i16" => {
            run_i16_i16_i64_to_i16_2048_176_32_256_2048(name, rounds, mel_cepstrum_i16)
        }
        "mel_cepstrum_i32" => {
            run_i32_i32_i64_to_i32_2048_176_32_256_2048(name, rounds, mel_cepstrum_i32)
        }
        "memory_sequence_f32" => {
            run_f32_f32_f32_to_f32_f32_1024_2048_257_1024_16_1024(name, rounds, memory_sequence_f32)
        }
        "memory_sequence_i16" => {
            run_i16_i8_i32_to_i16_i16_1024_2048_256_1024_16_1024(name, rounds, memory_sequence_i16)
        }
        "memory_sequence_i8" => {
            run_i8_i8_i32_to_i8_i16_1024_2048_256_1024_16_1024(name, rounds, memory_sequence_i8)
        }
        "memory_step_f32" => {
            run_f32_f32_f32_to_f32_f32_2048_2048_257_1024_1024_1024(name, rounds, memory_step_f32)
        }
        "memory_step_i16" => {
            run_i16_i8_i32_to_i16_i16_2048_2048_256_1024_1024_1024(name, rounds, memory_step_i16)
        }
        "memory_step_i8" => {
            run_i8_i8_i32_to_i8_i16_2048_2048_256_1024_1024_1024(name, rounds, memory_step_i8)
        }
        "merge_order" => run_f32_to_f32_f32_4096_4096_4096_4096(name, rounds, merge_order),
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
        "modular_max" => run_i16_to_i16_16384_1_16384(name, rounds, modular_max),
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
        "narrow_product" => run_i16_i16_to_i8(name, rounds, narrow_product),
        "negate_f32" => run_f32_to_f32(name, rounds, negate_f32),
        "negate_f64" => run_f64_to_f64(name, rounds, negate_f64),
        "negate_q15" => run_i16_to_i16(name, rounds, negate_q15),
        "negate_q31" => run_i32_to_i32(name, rounds, negate_q31),
        "negate_q7" => run_i8_to_i8(name, rounds, negate_q7),
        "noise_floor" => run_f32_to_f32_16384_1_16384(name, rounds, noise_floor),
        "normalize_i16" => run_i16_to_f32(name, rounds, normalize_i16),
        "normalize_i32" => run_i32_to_f32(name, rounds, normalize_i32),
        "normalize_i8" => run_i8_to_f32(name, rounds, normalize_i8),
        "normalize_logits" => run_f32_to_f32(name, rounds, normalize_logits),
        "normalize_lookup" => {
            run_u8_u32_to_u8_16384_256_16384_16384(name, rounds, normalize_lookup)
        }
        "normalize_pairs" => run_f32_to_f32(name, rounds, normalize_pairs),
        "normalized_learning_i16" => run_i16_i16_i64_to_i16_i16_i16_2055_2048_64_2048_2048_8_2048(
            name,
            rounds,
            normalized_learning_i16,
        ),
        "normalized_learning_i32" => run_i32_i32_i64_to_i32_i32_i32_2055_2048_64_2048_2048_8_2048(
            name,
            rounds,
            normalized_learning_i32,
        ),
        "normalized_length" => run_i16_to_f32_16384_8192_8192(name, rounds, normalized_length),
        "not_u16" => run_u16_to_u16(name, rounds, not_u16),
        "not_u32" => run_u32_to_u32(name, rounds, not_u32),
        "not_u8" => run_u8_to_u8(name, rounds, not_u8),
        "offset_f32" => run_f32_to_f32(name, rounds, offset_f32),
        "offset_f64" => run_f64_to_f64(name, rounds, offset_f64),
        "offset_q15" => run_i16_to_i16(name, rounds, offset_q15),
        "offset_q31" => run_i32_to_i32(name, rounds, offset_q31),
        "offset_q7" => run_i8_to_i8(name, rounds, offset_q7),
        "offset_sums_i32" => run_i8_to_i32_16384_256_16384(name, rounds, offset_sums_i32),
        "offset_sums_i64" => run_i8_to_i64_16384_256_16384(name, rounds, offset_sums_i64),
        "ones_u32" => run_u32_to_u32(name, rounds, ones_u32),
        "ones_u64" => run_u64_to_u64(name, rounds, ones_u64),
        "or_u16" => run_u16_u16_to_u16(name, rounds, or_u16),
        "or_u32" => run_u32_u32_to_u32(name, rounds, or_u32),
        "or_u8" => run_u8_u8_to_u8(name, rounds, or_u8),
        "pack_affine_f32" => run_f32_f32_to_f32_8192_8192_16384_8192(name, rounds, pack_affine_f32),
        "pack_affine_u16" => run_u16_u16_to_u16_8192_8192_16384_8192(name, rounds, pack_affine_u16),
        "pack_chw_ghw_f32" => {
            run_f32_f32_to_f32_9216_1024_10240_10240(name, rounds, pack_chw_ghw_f32)
        }
        "pack_chw_ghw_u16" => {
            run_u16_u16_to_u16_9216_1024_10240_10240(name, rounds, pack_chw_ghw_u16)
        }
        "pack_chw_hwg_f32" => {
            run_f32_f32_to_f32_9216_1024_10240_10240(name, rounds, pack_chw_hwg_f32)
        }
        "pack_chw_hwg_u16" => {
            run_u16_u16_to_u16_9216_1024_10240_10240(name, rounds, pack_chw_hwg_u16)
        }
        "pack_conv_goki_qs8" => run_i8_to_u8_9216_9728_9728(name, rounds, pack_conv_goki_qs8),
        "pack_conv_goki_qs8_to_qu8" => {
            run_i8_to_u8_9216_9728_9728(name, rounds, pack_conv_goki_qs8_to_qu8)
        }
        "pack_conv_goki_qu8" => run_u8_to_u8_9216_9728_9728(name, rounds, pack_conv_goki_qu8),
        "pack_conv_kgo_f32" => {
            run_f32_f32_to_f32_1152_128_1280_1280(name, rounds, pack_conv_kgo_f32)
        }
        "pack_conv_kgo_qs8" => run_i8_to_u8_1152_1664_1664(name, rounds, pack_conv_kgo_qs8),
        "pack_conv_kgo_qs8_to_qu8" => {
            run_i8_to_u8_1152_1664_1664(name, rounds, pack_conv_kgo_qs8_to_qu8)
        }
        "pack_conv_kgo_qu8" => run_u8_to_u8_1152_1664_1664(name, rounds, pack_conv_kgo_qu8),
        "pack_conv_kgo_u16" => {
            run_u16_u16_to_u16_1152_128_1280_1280(name, rounds, pack_conv_kgo_u16)
        }
        "pack_dconv_oki_f32" => {
            run_f32_f32_to_f32_3456_128_3584_3584(name, rounds, pack_dconv_oki_f32)
        }
        "pack_dconv_oki_u16" => {
            run_u16_u16_to_u16_3456_128_3584_3584(name, rounds, pack_dconv_oki_u16)
        }
        "pack_deconv_goki_f32" => {
            run_f32_f32_to_f32_8192_128_8704_8704(name, rounds, pack_deconv_goki_f32)
        }
        "pack_deconv_goki_qs8" => run_i8_to_u8_8192_10240_10240(name, rounds, pack_deconv_goki_qs8),
        "pack_deconv_goki_qs8_to_qu8" => {
            run_i8_to_u8_8192_10240_10240(name, rounds, pack_deconv_goki_qs8_to_qu8)
        }
        "pack_deconv_goki_qu8" => run_u8_to_u8_8192_10240_10240(name, rounds, pack_deconv_goki_qu8),
        "pack_deconv_goki_u16" => {
            run_u16_u16_to_u16_8192_128_8704_8704(name, rounds, pack_deconv_goki_u16)
        }
        "pack_dwconv_ghw_qs8" => run_i8_to_u8_1152_1664_1664(name, rounds, pack_dwconv_ghw_qs8),
        "pack_dwconv_ghw_qu8" => run_u8_to_u8_1152_1664_1664(name, rounds, pack_dwconv_ghw_qu8),
        "pack_dwconv_hwg_qs8" => run_i8_to_u8_1152_1664_1664(name, rounds, pack_dwconv_hwg_qs8),
        "pack_dwconv_hwg_qu8" => run_u8_to_u8_1152_1664_1664(name, rounds, pack_dwconv_hwg_qu8),
        "pack_filters" => run_i8_to_i8_7749_8192_8192(name, rounds, pack_filters),
        "pack_float8" => run_f32_to_u8(name, rounds, pack_float8),
        "pack_gemm_gio_qs8" => run_i8_to_u8_8192_8704_8704(name, rounds, pack_gemm_gio_qs8),
        "pack_gemm_gio_qs8_to_qu8" => {
            run_i8_to_u8_8192_8704_8704(name, rounds, pack_gemm_gio_qs8_to_qu8)
        }
        "pack_gemm_gio_qu8" => run_u8_to_u8_8192_8704_8704(name, rounds, pack_gemm_gio_qu8),
        "pack_gemm_goi_qs8" => run_i8_to_u8_8192_8704_8704(name, rounds, pack_gemm_goi_qs8),
        "pack_gemm_goi_qs8_to_qu8" => {
            run_i8_to_u8_8192_8704_8704(name, rounds, pack_gemm_goi_qs8_to_qu8)
        }
        "pack_gemm_goi_qu8" => run_u8_to_u8_8192_8704_8704(name, rounds, pack_gemm_goi_qu8),
        "pack_ghw_f32" => run_f32_f32_to_f32_4608_512_5120_5120(name, rounds, pack_ghw_f32),
        "pack_ghw_u16" => run_u16_u16_to_u16_4608_512_5120_5120(name, rounds, pack_ghw_u16),
        "pack_gio_f32" => run_f32_f32_to_f32_8192_128_8320_8320(name, rounds, pack_gio_f32),
        "pack_gio_u16" => run_u16_u16_to_u16_8192_128_8320_8320(name, rounds, pack_gio_u16),
        "pack_goi_f32" => run_f32_f32_to_f32_8192_128_8320_8320(name, rounds, pack_goi_f32),
        "pack_goi_u16" => run_u16_u16_to_u16_8192_128_8320_8320(name, rounds, pack_goi_u16),
        "pack_goki_f32" => run_f32_f32_to_f32_9216_128_9344_9344(name, rounds, pack_goki_f32),
        "pack_goki_u16" => run_u16_u16_to_u16_9216_128_9344_9344(name, rounds, pack_goki_u16),
        "pack_hwg_f32" => run_f32_f32_to_f32_4608_512_5120_5120(name, rounds, pack_hwg_f32),
        "pack_hwg_u16" => run_u16_u16_to_u16_4608_512_5120_5120(name, rounds, pack_hwg_u16),
        "pack_patch_f32" => run_f32_to_f32_2592_18432_18432(name, rounds, pack_patch_f32),
        "pack_patch_u16" => run_u16_to_u16_2592_18432_18432(name, rounds, pack_patch_u16),
        "pack_rounded_channels" => {
            run_f32_f32_to_i16_8192_8192_16384_8192(name, rounds, pack_rounded_channels)
        }
        "pack_rows" => run_f32_to_f32(name, rounds, pack_rows),
        "packed_panel_product" => {
            run_f32_f32_to_f32_16384_132_2048_2048(name, rounds, packed_panel_product)
        }
        "pad_border_f32" => run_f32_to_f32_16384_17424_17424(name, rounds, pad_border_f32),
        "pad_border_i8" => run_i8_to_i8_16384_17424_17424(name, rounds, pad_border_i8),
        "pad_border_u16" => run_u16_to_u16_16384_17424_17424(name, rounds, pad_border_u16),
        "pair_max_f32" => run_f32_f32_to_f32(name, rounds, pair_max_f32),
        "pair_max_f64" => run_f64_f64_to_f64(name, rounds, pair_max_f64),
        "pair_max_i8" => run_i8_i8_to_i8(name, rounds, pair_max_i8),
        "pair_min_f32" => run_f32_f32_to_f32(name, rounds, pair_min_f32),
        "pair_min_f64" => run_f64_f64_to_f64(name, rounds, pair_min_f64),
        "pair_min_i8" => run_i8_i8_to_i8(name, rounds, pair_min_i8),
        "pair_modular_max" => run_i16_to_i16_16384_8192_8192(name, rounds, pair_modular_max),
        "paired_complex_dot" => {
            run_f32_f32_to_f32_16384_16384_2_8192(name, rounds, paired_complex_dot)
        }
        "paired_deviation" => run_f32_to_f32_16384_2_16384(name, rounds, paired_deviation),
        "pattern_fill_rows" => run__to_u32_17408_16384(name, rounds, pattern_fill_rows),
        "pattern_pad_rows" => run_u32_to_u32_16384_18432_18432(name, rounds, pattern_pad_rows),
        "phase_difference" => {
            run_f32_to_f32_f32_16384_16384_1_16384(name, rounds, phase_difference)
        }
        "pivot_factor_f32" => {
            run_f32_to_f32_f32_u16_1024_1024_1024_32_1024(name, rounds, pivot_factor_f32)
        }
        "pivot_factor_f64" => {
            run_f64_to_f64_f64_u16_1024_1024_1024_32_1024(name, rounds, pivot_factor_f64)
        }
        "planar_filter" => run_f32_f32_to_f32_4096_10_4096_4096(name, rounds, planar_filter),
        "polar_clean_frame" => run__to_f32_u8_2304_2304_256(name, rounds, polar_clean_frame),
        "polar_decode" => run_f32_to_f32_u8_256_2304_2304_256(name, rounds, polar_decode),
        "polar_frame" => run_u8_to_u8_u8_1024_1024_1024_1024(name, rounds, polar_frame),
        "polar_interleaved" => {
            run_u8_u8_u8_to_u8_u8_1024_1024_1024_1024_1024_1024(name, rounds, polar_interleaved)
        }
        "power_f32" => run_f32_to_f32_16384_1_16384(name, rounds, power_f32),
        "power_f64" => run_f64_to_f64_16384_1_16384(name, rounds, power_f64),
        "power_q15" => run_i16_to_i64_16384_1_16384(name, rounds, power_q15),
        "power_q31" => run_i32_to_i64_16384_1_16384(name, rounds, power_q31),
        "power_q7" => run_i8_to_i32_16384_1_16384(name, rounds, power_q7),
        "prediction_coefficients" => run_f32_to_f32_65_65_64(name, rounds, prediction_coefficients),
        "prediction_fixed" => run_i32_to_i32_i32_65_64_1_64(name, rounds, prediction_fixed),
        "prefix_f32" => run_f32_to_f32(name, rounds, prefix_f32),
        "prelu_f32" => run_f32_f32_to_f32(name, rounds, prelu_f32),
        "prelu_i8" => run_i8_i8_to_i8(name, rounds, prelu_i8),
        "prelu_u8" => run_u8_u8_to_u8(name, rounds, prelu_u8),
        "preluc_f32" => run_f32_to_f32(name, rounds, preluc_f32),
        "preluc_i8" => run_i8_to_i8(name, rounds, preluc_i8),
        "preluc_u8" => run_u8_to_u8(name, rounds, preluc_u8),
        "probability_i16" => run_i8_to_i16(name, rounds, probability_i16),
        "probability_i8" => run_i8_to_i8(name, rounds, probability_i8),
        "probability_u8" => run_u8_to_u8(name, rounds, probability_u8),
        "projection_acc_s16" => {
            run_i16_i8_i16_to_i16_2048_512_1024_1024_1024(name, rounds, projection_acc_s16)
        }
        "projection_acc_s8_s16" => {
            run_i8_i8_i16_to_i16_2048_512_1024_1024_1024(name, rounds, projection_acc_s8_s16)
        }
        "projection_row_offset_s8_s16" => {
            run_i16_i8_to_i8_2048_512_2048_1024(name, rounds, projection_row_offset_s8_s16)
        }
        "projection_s16_s16" => {
            run_i16_i16_to_i16_2048_512_1024_1024(name, rounds, projection_s16_s16)
        }
        "projection_s4_s16" => run_i16_i8_to_i8_2048_256_1024_1024(name, rounds, projection_s4_s16),
        "projection_s8_s16" => run_i16_i8_to_i8_2048_512_1024_1024(name, rounds, projection_s8_s16),
        "projection_s8_s32" => {
            run_i8_i8_i32_to_i32_2048_512_1024_1024_1024(name, rounds, projection_s8_s32)
        }
        "projection_svdf_s8" => {
            run_i8_i8_to_i16_2048_512_2048_1024(name, rounds, projection_svdf_s8)
        }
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
        "quad_modular_max" => run_i16_to_i16_16384_4096_4096(name, rounds, quad_modular_max),
        "quad_sum" => run_i16_i16_to_i16_4096_16384_16384_16384(name, rounds, quad_sum),
        "quantize_groups" => {
            run_f32_to_i8_i16_f32_16384_16384_1024_64_16384(name, rounds, quantize_groups)
        }
        "quantize_i8" => run_f32_to_i8(name, rounds, quantize_i8),
        "quantize_u8" => run_f32_to_u8(name, rounds, quantize_u8),
        "quantized_add_i16" => run_i16_i16_to_i16(name, rounds, quantized_add_i16),
        "quantized_add_i8" => run_i8_i8_to_i8(name, rounds, quantized_add_i8),
        "quantized_mul_i16" => run_i16_i16_to_i16(name, rounds, quantized_mul_i16),
        "quantized_mul_i8" => run_i8_i8_to_i8(name, rounds, quantized_mul_i8),
        "quartic_sum" => run_f32_f32_to_f32_16384_5_1_16384(name, rounds, quartic_sum),
        "radix2_f32" => run_f32_f32_to_f32_16384_24_16384_8192(name, rounds, radix2_f32),
        "radix2_q15" => run_i16_i16_to_i16_16384_24_16384_8192(name, rounds, radix2_q15),
        "radix2_q31" => run_i32_i32_to_i32_16384_24_16384_8192(name, rounds, radix2_q31),
        "radix4_f32" => run_f32_f32_to_f32_16384_24_16384_8192(name, rounds, radix4_f32),
        "radix4_f64" => run_f64_f64_to_f64_16384_24_16384_8192(name, rounds, radix4_f64),
        "radix4_q15" => run_i16_i16_to_i16_16384_24_16384_8192(name, rounds, radix4_q15),
        "radix4_q31" => run_i32_i32_to_i32_16384_24_16384_8192(name, rounds, radix4_q31),
        "radix8_pair" => run_f32_f32_to_f32_16384_24_16384_8192(name, rounds, radix8_pair),
        "range_i8" => run_i8_to_i8(name, rounds, range_i8),
        "range_reduce_f32" => run_f32_to_f32_16384_2_16384(name, rounds, range_reduce_f32),
        "range_reduce_i8" => run_i8_to_i8_16384_2_16384(name, rounds, range_reduce_i8),
        "range_reduce_u8" => run_u8_to_u8_16384_2_16384(name, rounds, range_reduce_u8),
        "range_u8" => run_u8_to_u8(name, rounds, range_u8),
        "rational_approxgelu" => run_f32_to_f32(name, rounds, rational_approxgelu),
        "rational_cos" => run_f32_to_f32(name, rounds, rational_cos),
        "rational_gelu" => run_f32_to_f32(name, rounds, rational_gelu),
        "rational_sin" => run_f32_to_f32(name, rounds, rational_sin),
        "rational_tanh" => run_f32_to_f32(name, rounds, rational_tanh),
        "rcopysignc_f32" => run_f32_to_f32(name, rounds, rcopysignc_f32),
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
        "real_spectrum_f32" => {
            run_f32_f32_to_f32_f32_16384_56_16384_16384_16384(name, rounds, real_spectrum_f32)
        }
        "real_spectrum_f64" => {
            run_f64_f64_to_f64_f64_16384_56_16384_16384_16384(name, rounds, real_spectrum_f64)
        }
        "real_spectrum_q15" => {
            run_i16_i16_to_i16_i16_16384_88_32768_16384_16384(name, rounds, real_spectrum_q15)
        }
        "real_spectrum_q31" => {
            run_i32_i32_to_i32_i32_16384_88_32768_16384_16384(name, rounds, real_spectrum_q31)
        }
        "reciprocal_root" => run_f32_to_f32(name, rounds, reciprocal_root),
        "reduce_interval" => run_f32_to_f32(name, rounds, reduce_interval),
        "reduce_max_u8" => run_u8_to_u8_16384_1_16384(name, rounds, reduce_max_u8),
        "reduce_min_u8" => run_u8_to_u8_16384_1_16384(name, rounds, reduce_min_u8),
        "reduced_elu" => run_f32_to_f32(name, rounds, reduced_elu),
        "reduced_sigmoid" => run_f32_to_f32(name, rounds, reduced_sigmoid),
        "reflection_f32" => run_f32_to_f32_f32_16384_16384_1_16384(name, rounds, reflection_f32),
        "reflection_f64" => run_f64_to_f64_f64_16384_16384_1_16384(name, rounds, reflection_f64),
        "relu6_i8" => run_i8_to_i8(name, rounds, relu6_i8),
        "relu_f32" => run_f32_to_f32(name, rounds, relu_f32),
        "relu_q15" => run_i16_to_i16(name, rounds, relu_q15),
        "relu_q7" => run_i8_to_i8(name, rounds, relu_q7),
        "requant_fp32_i8" => run_i32_to_i8(name, rounds, requant_fp32_i8),
        "requant_fp32_u8" => run_i32_to_u8(name, rounds, requant_fp32_u8),
        "requant_high_half" => run_i32_to_u8(name, rounds, requant_high_half),
        "requant_rndnu_i8" => run_i32_to_i8(name, rounds, requant_rndnu_i8),
        "requant_rndnu_u8" => run_i32_to_u8(name, rounds, requant_rndnu_u8),
        "requant_wide" => run_i64_to_i32(name, rounds, requant_wide),
        "rescale_i8" => run_i8_to_i8(name, rounds, rescale_i8),
        "rescale_u8" => run_u8_to_u8(name, rounds, rescale_u8),
        "rgb_stride_two_interleaved" => {
            run_f32_f32_to_f32_3072_112_1024_1024(name, rounds, rgb_stride_two_interleaved)
        }
        "rgb_stride_two_planar" => {
            run_f32_f32_to_f32_3072_112_1024_1024(name, rounds, rgb_stride_two_planar)
        }
        "rms_f32" => run_f32_to_f32_16384_1_16384(name, rounds, rms_f32),
        "rndd_f32" => run_f32_to_f32(name, rounds, rndd_f32),
        "rndne_f32" => run_f32_to_f32(name, rounds, rndne_f32),
        "rndu_f32" => run_f32_to_f32(name, rounds, rndu_f32),
        "rndz_f32" => run_f32_to_f32(name, rounds, rndz_f32),
        "rotate_samples" => run_f32_to_f32_f32_16384_16384_2_8192(name, rounds, rotate_samples),
        "round_dot" => run_f32_f32_to_i16_16384_16384_1_16384(name, rounds, round_dot),
        "round_sat_i16" => run_f32_to_i16(name, rounds, round_sat_i16),
        "round_sat_i32" => run_f32_to_i32(name, rounds, round_sat_i32),
        "round_sat_i8" => run_f32_to_i8(name, rounds, round_sat_i8),
        "rounded_product" => run_i32_i32_to_i32(name, rounds, rounded_product),
        "rounded_product_sat" => run_i32_i32_to_i32(name, rounds, rounded_product_sat),
        "rounded_shift" => run_i32_to_i32(name, rounds, rounded_shift),
        "rpreluc_f32" => run_f32_to_f32(name, rounds, rpreluc_f32),
        "rpreluc_i8" => run_i8_to_i8(name, rounds, rpreluc_i8),
        "rpreluc_u8" => run_u8_to_u8(name, rounds, rpreluc_u8),
        "rsubc_f32" => run_f32_to_f32(name, rounds, rsubc_f32),
        "rsum2_scaled" => run_f32_to_f32_16384_1_16384(name, rounds, rsum2_scaled),
        "rsum_scaled" => run_f32_to_f32_16384_1_16384(name, rounds, rsum_scaled),
        "sat_add_u16" => run_u16_u16_to_u16(name, rounds, sat_add_u16),
        "sat_add_u8" => run_u8_u8_to_u8(name, rounds, sat_add_u8),
        "scale_f32" => run_f32_to_f32(name, rounds, scale_f32),
        "scale_f64" => run_f64_to_f64(name, rounds, scale_f64),
        "scale_q15" => run_i16_to_i16(name, rounds, scale_q15),
        "scale_q31" => run_i32_to_i32(name, rounds, scale_q31),
        "scale_q7" => run_i8_to_i8(name, rounds, scale_q7),
        "scaled_deinterleave_real" => {
            run_f32_to_i16_16384_8192_8192(name, rounds, scaled_deinterleave_real)
        }
        "scaled_distance_squared" => {
            run_f32_f32_to_f32_16384_16384_8192_8192(name, rounds, scaled_distance_squared)
        }
        "scaled_magnitude" => run_f32_to_i16_16384_8192_8192(name, rounds, scaled_magnitude),
        "scatter_conv_row" => run_i8_i8_to_i32_2048_1152_3120_2048(name, rounds, scatter_conv_row),
        "scatter_pool" => run_u32_u32_to_u32_2048_2048_18432_2048(name, rounds, scatter_pool),
        "series_exponential" => run_f32_to_f32(name, rounds, series_exponential),
        "sgn_f32" => run_f32_to_f32(name, rounds, sgn_f32),
        "shift_q15" => run_i16_to_i16(name, rounds, shift_q15),
        "shift_q31" => run_i32_to_i32(name, rounds, shift_q31),
        "shift_q7" => run_i8_to_i8(name, rounds, shift_q7),
        "short_complex_dot" => {
            run_i16_f32_to_f32_8192_16384_2_8192(name, rounds, short_complex_dot)
        }
        "short_magnitude" => run_i16_to_i16_16384_8192_8192(name, rounds, short_magnitude),
        "slice_i32" => run_f32_to_i32(name, rounds, slice_i32),
        "slice_i8" => run_f32_to_i8(name, rounds, slice_i8),
        "solve_lower_f32" => run_f32_f32_to_f32_1024_512_512_512(name, rounds, solve_lower_f32),
        "solve_lower_f64" => run_f64_f64_to_f64_1024_512_512_512(name, rounds, solve_lower_f64),
        "solve_upper_f32" => run_f32_f32_to_f32_1024_512_512_512(name, rounds, solve_upper_f32),
        "solve_upper_f64" => run_f64_f64_to_f64_1024_512_512_512(name, rounds, solve_upper_f64),
        "sparse_filter_f32" => {
            run_f32_f32_u8_to_f32_4159_8_8_4096_4096(name, rounds, sparse_filter_f32)
        }
        "sparse_filter_q15" => {
            run_i16_i16_u8_to_i16_4159_8_8_4096_4096(name, rounds, sparse_filter_q15)
        }
        "sparse_filter_q31" => {
            run_i32_i32_u8_to_i32_4159_8_8_4096_4096(name, rounds, sparse_filter_q31)
        }
        "sparse_filter_q7" => run_i8_i8_u8_to_i8_4159_8_8_4096_4096(name, rounds, sparse_filter_q7),
        "sparse_gather_product" => {
            run_f32_f32_i32_to_f32_4096_1088_1024_2048_2048(name, rounds, sparse_gather_product)
        }
        "sparse_pack_f32" => run_f32_f32_to_f32_i32_u32_16384_128_16512_16384_129_16384(
            name,
            rounds,
            sparse_pack_f32,
        ),
        "sparse_pack_u16" => run_u16_u16_to_u16_i32_u32_16384_128_16512_16384_129_16384(
            name,
            rounds,
            sparse_pack_u16,
        ),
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
        "store_exponentials" => {
            run_f32_to_f32_f32_16384_16384_1_16384(name, rounds, store_exponentials)
        }
        "sub_f32" => run_f32_f32_to_f32(name, rounds, sub_f32),
        "sub_f64" => run_f64_f64_to_f64(name, rounds, sub_f64),
        "sub_q15" => run_i16_i16_to_i16(name, rounds, sub_q15),
        "sub_q31" => run_i32_i32_to_i32(name, rounds, sub_q31),
        "sub_q7" => run_i8_i8_to_i8(name, rounds, sub_q7),
        "subc_f32" => run_f32_to_f32(name, rounds, subc_f32),
        "sum_i8" => run_i8_to_i32_16384_1_16384(name, rounds, sum_i8),
        "sum_u8" => run_u8_to_i32_16384_1_16384(name, rounds, sum_u8),
        "swap_u16" => run_u16_to_u16(name, rounds, swap_u16),
        "swap_u32" => run_u32_to_u32(name, rounds, swap_u32),
        "swap_u64" => run_u64_to_u64(name, rounds, swap_u64),
        "tan_f32" => run_f32_to_f32(name, rounds, tan_f32),
        "tanh_f32" => run_f32_to_f32(name, rounds, tanh_f32),
        "tile_qd8_qc2w_gio" => run_u8_to_u8_2048_3072_3072(name, rounds, tile_qd8_qc2w_gio),
        "tile_qd8_qc2w_goi" => run_u8_to_u8_2048_3072_3072(name, rounds, tile_qd8_qc2w_goi),
        "tile_qs8_qb4w_gio" => run_u8_f32_to_u8_4096_256_4608_4608(name, rounds, tile_qs8_qb4w_gio),
        "tile_qs8_qb4w_goi" => run_u8_f32_to_u8_4096_256_4608_4608(name, rounds, tile_qs8_qb4w_goi),
        "tile_qs8_qb4w_metadata" => {
            run_u8_f32_f32_to_u8_4096_256_128_5632_5632(name, rounds, tile_qs8_qb4w_metadata)
        }
        "tile_qs8_qc2w_gio" => run_u8_to_u8_2048_2560_2560(name, rounds, tile_qs8_qc2w_gio),
        "tile_qs8_qc2w_goi" => run_u8_to_u8_2048_2560_2560(name, rounds, tile_qs8_qc2w_goi),
        "tile_qs8_qc4uw_gio" => run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_qc4uw_gio),
        "tile_qs8_qc4uw_goi" => run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_qc4uw_goi),
        "tile_qs8_qc4w_gio" => run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_qc4w_gio),
        "tile_qs8_qc4w_goi" => run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_qc4w_goi),
        "tile_qs8_to_qu8_qc2w_goi" => {
            run_u8_to_u8_2048_2560_2560(name, rounds, tile_qs8_to_qu8_qc2w_goi)
        }
        "tile_qs8_to_qu8_qc4uw_gio" => {
            run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_to_qu8_qc4uw_gio)
        }
        "tile_qs8_to_qu8_qc4uw_goi" => {
            run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_to_qu8_qc4uw_goi)
        }
        "tile_qs8_to_qu8_qc4w_goi" => {
            run_u8_to_u8_4096_4608_4608(name, rounds, tile_qs8_to_qu8_qc4w_goi)
        }
        "time_filter_f32" => {
            run_f32_f32_f32_to_f32_f32_512_512_16896_512_16384_16384(name, rounds, time_filter_f32)
        }
        "time_filter_i16" => {
            run_i8_i8_i16_to_i8_i16_512_512_16896_512_16384_16384(name, rounds, time_filter_i16)
        }
        "time_filter_i8" => {
            run_i8_i8_i8_to_i8_i8_512_512_16896_512_16384_16384(name, rounds, time_filter_i8)
        }
        "trace_trellis" => {
            run_u8_u8_to_u32_u8_u8_512_64_512_128_250_256(name, rounds, trace_trellis)
        }
        "translate_bytes" => run_u8_u8_to_u8_16384_256_16384_16384(name, rounds, translate_bytes),
        "transpose_conv_f32" => {
            run_f32_f32_to_f32_1024_144_1296_1296(name, rounds, transpose_conv_f32)
        }
        "transpose_conv_s8" => {
            run_i8_i8_to_i8_i32_1024_144_1296_1296_1296(name, rounds, transpose_conv_s8)
        }
        "transpose_triples" => run_u8_to_u8_49152_49152_16384(name, rounds, transpose_triples),
        "transpose_u16" => run_u16_to_u16(name, rounds, transpose_u16),
        "transpose_u32" => run_u32_to_u32(name, rounds, transpose_u32),
        "transpose_u64" => run_u64_to_u64(name, rounds, transpose_u64),
        "transpose_u8" => run_u8_to_u8(name, rounds, transpose_u8),
        "update_trellis" => run_u8_u8_to_u32_u8_512_64_512_128_256(name, rounds, update_trellis),
        "var_f32" => run_f32_to_f32_16384_1_16384(name, rounds, var_f32),
        "var_f64" => run_f64_to_f64_16384_1_16384(name, rounds, var_f64),
        "var_q15" => run_i16_to_i16_16384_1_16384(name, rounds, var_q15),
        "var_q31" => run_i32_to_i32_256_1_256(name, rounds, var_q31),
        "weighted_add_i8" => run_i8_i8_to_i8(name, rounds, weighted_add_i8),
        "weighted_add_u8" => run_u8_u8_to_u8(name, rounds, weighted_add_u8),
        "weighted_addc_i8" => run_i8_to_i8(name, rounds, weighted_addc_i8),
        "weighted_addc_u8" => run_u8_to_u8(name, rounds, weighted_addc_u8),
        "weighted_average" => {
            run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, weighted_average)
        }
        "weighted_mul_fp32_i8" => run_i8_i8_to_i8(name, rounds, weighted_mul_fp32_i8),
        "weighted_mul_fp32_u8" => run_u8_u8_to_u8(name, rounds, weighted_mul_fp32_u8),
        "weighted_mul_rndnu_i8" => run_i8_i8_to_i8(name, rounds, weighted_mul_rndnu_i8),
        "weighted_mul_rndnu_u8" => run_u8_u8_to_u8(name, rounds, weighted_mul_rndnu_u8),
        "weighted_mulc_fp32_i8" => run_i8_to_i8(name, rounds, weighted_mulc_fp32_i8),
        "weighted_mulc_fp32_u8" => run_u8_to_u8(name, rounds, weighted_mulc_fp32_u8),
        "weighted_mulc_rndnu_i8" => run_i8_to_i8(name, rounds, weighted_mulc_rndnu_i8),
        "weighted_mulc_rndnu_u8" => run_u8_to_u8(name, rounds, weighted_mulc_rndnu_u8),
        "wide_dot_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, wide_dot_f32),
        "wide_norm_f32" => run_f32_to_f32_16384_1_16384(name, rounds, wide_norm_f32),
        "wide_norm_inv_f32" => run_f32_to_f32_16384_1_16384(name, rounds, wide_norm_inv_f32),
        "wide_sum_f32" => run_f32_to_f32_16384_1_16384(name, rounds, wide_sum_f32),
        "wide_sum_f32_ggf" => run_f32_to_f64_16384_1_16384(name, rounds, wide_sum_f32_ggf),
        "window_dot" => run_f32_f32_to_f32_18432_160_2048_2048(name, rounds, window_dot),
        "window_dot_clipped" => {
            run_f32_f32_to_f32_18432_160_2048_2048(name, rounds, window_dot_clipped)
        }
        "window_fp32_i8" => run_i8_i8_to_i8_18432_144_2048_2048(name, rounds, window_fp32_i8),
        "window_fp32_u8" => run_u8_u8_to_u8_18432_144_2048_2048(name, rounds, window_fp32_u8),
        "window_qc8w_i8" => {
            run_i8_i8_f32_to_i8_18432_144_16_2048_2048(name, rounds, window_qc8w_i8)
        }
        "window_rndnu_i8" => run_i8_i8_to_i8_18432_144_2048_2048(name, rounds, window_rndnu_i8),
        "window_rndnu_u8" => run_u8_u8_to_u8_18432_144_2048_2048(name, rounds, window_rndnu_u8),
        "xor_u16" => run_u16_u16_to_u16(name, rounds, xor_u16),
        "xor_u32" => run_u32_u32_to_u32(name, rounds, xor_u32),
        "xor_u8" => run_u8_u8_to_u8(name, rounds, xor_u8),
        _ => std::process::exit(2),
    }
}
