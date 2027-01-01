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
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("abs_f32\t269\nabs_f64\t210\nabs_q15\t188\nabs_q31\t187\nabs_q7\t175\nabsmax_f32\t267\nabsmax_f64\t267\nabsmax_no_idx_f32\t465\nabsmax_no_idx_f64\t439\nabsmax_no_idx_q15\t88\nabsmax_no_idx_q31\t80\nabsmax_no_idx_q7\t74\nabsmax_q15\t110\nabsmax_q31\t76\nabsmax_q7\t81\nabsmin_f32\t173\nabsmin_f64\t175\nabsmin_no_idx_f32\t282\nabsmin_no_idx_f64\t243\nabsmin_no_idx_q15\t92\nabsmin_no_idx_q31\t81\nabsmin_no_idx_q7\t86\nabsmin_q15\t66\nabsmin_q31\t86\nabsmin_q7\t86\naccumulate_f32\t220\naccumulate_f64\t233\nadd_f32\t264\nadd_f64\t181\nadd_q15\t85\nadd_q31\t78\nadd_q7\t77\nadd_scaled_conjugate\t115\nand_u16\t2014\nand_u32\t396\nand_u8\t3247\naverage_nine_f32\t150\naverage_nine_i8\t47\naverage_nine_u8\t49\navg_pool_f32\t85\navg_pool_i16\t42\navg_pool_i8\t43\nbiquad_cascade_df2t_f32\t70\nbiquad_cascade_df2t_f64\t55\nbiquad_cascade_stereo_df2t_f32\t38\nclip_f32\t68\nclip_q15\t67\nclip_q31\t59\nclip_q7\t67\ncomplex_cast_i16\t226\ncomplex_dot_f32\t189\ncomplex_dot_q15\t4077\ncomplex_dot_q31\t110\ncomplex_gain_f32\t168\ncomplex_gain_q15\t132\ncomplex_gain_q31\t132\ncomplex_matrix_f32\t36\ncomplex_matrix_q15\t23\ncomplex_matrix_q31\t29\ncomplex_power_f32\t309\ncomplex_power_f64\t277\ncomplex_power_q15\t283\ncomplex_power_q31\t231\ncomplex_product_f32\t142\ncomplex_product_f64\t108\ncomplex_product_q15\t136\ncomplex_product_q31\t119\ncomplex_real_dot\t343\ncomplex_scale\t138\ncomplex_sum\t475\nconjugate_dot\t194\nconjugate_f32\t299\nconjugate_q15\t225\nconjugate_q31\t229\nconv_f32\t41\nconv_fast_opt_q15\t39\nconv_fast_q15\t39\nconv_fast_q31\t41\nconv_opt_q15\t23\nconv_opt_q7\t21\nconv_partial_f32\t106\nconv_partial_fast_opt_q15\t103\nconv_partial_fast_q15\t105\nconv_partial_fast_q31\t102\nconv_partial_opt_q15\t89\nconv_partial_opt_q7\t87\nconv_partial_q15\t110\nconv_partial_q31\t115\nconv_partial_q7\t89\nconv_q15\t37\nconv_q31\t42\nconv_q7\t35\nconvolve_1_x_n_f32\t34\nconvolve_1_x_n_s4\t14\nconvolve_1_x_n_s8\t23\nconvolve_1x1_f32\t133\nconvolve_1x1_s4\t63\nconvolve_1x1_s8\t103\nconvolve_f32\t8\nconvolve_s16\t7\nconvolve_s4\t5\nconvolve_s8\t7\ncopy_f32\t1061\ncopy_f64\t214\ncopy_half_bits\t1867\ncopy_q15\t2090\ncopy_q31\t1231\ncopy_q7\t3264\ncorrelate_f32\t35\ncorrelate_f64\t39\ncorrelate_fast_opt_q15\t35\ncorrelate_fast_q15\t41\ncorrelate_fast_q31\t35\ncorrelate_opt_q15\t23\ncorrelate_opt_q7\t20\ncorrelate_q15\t33\ncorrelate_q31\t39\ncorrelate_q7\t6\ndepthwise_conv_f32\t48\ndepthwise_conv_s16\t47\ndepthwise_conv_s4\t37\ndepthwise_conv_s8\t45\ndistance_squared\t263\ndiv_f32\t298\ndivc_f32\t596\ndot_prod_f32\t236\ndot_prod_f64\t219\ndot_prod_q31\t187\nf32_to_f64\t192\nf32_to_q15\t109\nf32_to_q31\t81\nf32_to_q7\t108\nf64_to_f32\t185\nf64_to_q15\t105\nf64_to_q31\t90\nf64_to_q7\t111\nfill_f32\t1092\nfill_f64\t860\nfill_half_bits\t2312\nfill_q15\t3448\nfill_q31\t1769\nfill_q7\t356\nfir_decimate_f32\t37\nfir_decimate_f64\t39\nfir_decimate_fast_q15\t32\nfir_decimate_fast_q31\t33\nfir_decimate_q15\t41\nfir_decimate_q31\t50\nfir_f32\t88\nfir_f64\t91\nfir_fast_q15\t49\nfir_fast_q31\t51\nfir_interpolate_f32\t55\nfir_interpolate_q15\t39\nfir_interpolate_q31\t53\nfir_q15\t51\nfir_q31\t62\nfir_q7\t47\nfully_connected_f32\t95\nfully_connected_s16\t76\nfully_connected_s4\t45\nfully_connected_s8\t67\nhardsigmoid_f32\t162\nhardswish_f32\t154\nimag_f32\t968\ninterleave_f32\t550\nleaky_relu\t273\nmad1_f32\t1636\nmagnitude_f32\t292\nmagnitude_f64\t180\nmat_cmplx_trans_f32\t89\nmat_cmplx_trans_q15\t124\nmat_cmplx_trans_q31\t80\nmat_mult_f32\t140\nmat_mult_f64\t141\nmat_mult_fast_q15\t111\nmat_mult_fast_q31\t88\nmat_mult_q15\t58\nmat_mult_q31\t78\nmat_mult_q7\t56\nmat_trans_f32\t158\nmat_trans_f64\t91\nmat_trans_q15\t139\nmat_trans_q31\t158\nmat_trans_q7\t193\nmat_vec_mult_f32\t152\nmat_vec_mult_q15\t109\nmat_vec_mult_q31\t133\nmat_vec_mult_q7\t97\nmax_f32\t183\nmax_f64\t182\nmax_no_idx_f32\t284\nmax_no_idx_f64\t336\nmax_no_idx_q15\t230\nmax_no_idx_q31\t222\nmax_no_idx_q7\t226\nmax_pool_2\t207\nmax_pool_2_clipped\t165\nmax_pool_3\t149\nmax_pool_f32\t91\nmax_pool_i16\t48\nmax_pool_i8\t53\nmax_q15\t173\nmax_q31\t194\nmax_q7\t187\nmaxc_f32\t275\nmaximum_nine_f32\t83\nmaximum_nine_i8\t51\nmaximum_nine_u8\t49\nmean_f32\t242\nmean_f64\t236\nmean_q15\t259\nmean_q31\t266\nmean_q7\t231\nmin_f32\t194\nmin_f64\t199\nmin_no_idx_f32\t340\nmin_no_idx_f64\t299\nmin_no_idx_q15\t228\nmin_no_idx_q31\t220\nmin_no_idx_q7\t227\nmin_q15\t174\nmin_q31\t188\nmin_q7\t207\nminc_f32\t254\nmixed_add\t160\nmixed_mult\t164\nmse_f32\t213\nmse_f64\t229\nmse_q15\t151\nmse_q31\t135\nmse_q7\t144\nmult_f32\t427\nmult_f64\t207\nmult_q31\t102\nmult_q7\t145\nmultiply_conjugate\t131\nnegate_f32\t1181\nnegate_f64\t201\nnegate_q15\t161\nnegate_q31\t171\nnegate_q7\t184\nnormalize_i16\t145\nnormalize_i32\t183\nnormalize_i8\t180\nnot_u16\t2575\nnot_u32\t1393\nnot_u8\t4695\noffset_f32\t1336\noffset_f64\t207\noffset_q15\t214\noffset_q31\t172\noffset_q7\t192\nor_u16\t2021\nor_u32\t407\nor_u8\t3528\npack_filters\t266\npack_ghw_f32\t532\npack_ghw_u16\t666\npack_gio_f32\t420\npack_gio_u16\t485\npack_goi_f32\t589\npack_goi_u16\t602\npack_goki_f32\t425\npack_goki_u16\t503\npack_hwg_f32\t582\npack_hwg_u16\t540\npair_max_f32\t383\npair_max_f64\t196\npair_max_i8\t196\npair_min_f32\t367\npair_min_f64\t188\npair_min_i8\t204\npaired_complex_dot\t168\npower_f32\t234\npower_f64\t237\npower_q15\t201\npower_q31\t174\npower_q7\t212\nprefix_f32\t47\nq15_to_f32\t158\nq15_to_f64\t193\nq15_to_q31\t301\nq15_to_q7\t300\nq31_to_f32\t173\nq31_to_f64\t196\nq31_to_q15\t209\nq31_to_q7\t250\nq7_to_f32\t168\nq7_to_f64\t206\nq7_to_q15\t306\nq7_to_q31\t283\nquantized_mul_i16\t22\nquantized_mul_i8\t43\nrange_i8\t78\nrange_u8\t86\nrdivc_f32\t585\nreal_bias\t210\nreal_f32\t618\nreal_f64\t326\nreal_high_i16\t491\nreal_i16\t559\nreal_i8\t539\nreal_normalize_i16\t218\nreal_normalize_i8\t212\nreal_scaled_i8\t429\nrelu6_i8\t43\nrelu_f32\t265\nrelu_q15\t177\nrelu_q7\t207\nrequant_fp32_i8\t35\nrequant_fp32_u8\t34\nrequant_rndnu_i8\t61\nrequant_rndnu_u8\t62\nrms_f32\t242\nrndd_f32\t281\nrndne_f32\t293\nrndu_f32\t262\nrndz_f32\t300\nround_sat_i16\t32\nround_sat_i32\t32\nround_sat_i8\t32\nrsubc_f32\t1209\nsat_add_u16\t198\nsat_add_u8\t163\nscale_f32\t1201\nscale_f64\t193\nscale_q15\t59\nscale_q31\t60\nscale_q7\t70\nscaled_distance_squared\t235\nsgn_f32\t41\nshift_q15\t44\nshift_q31\t44\nshift_q7\t45\nsplit_f32\t394\nsplit_f64\t189\nsplit_i16\t285\nsplit_normalize_i16\t136\nsplit_normalize_i8\t178\nsplit_scaled_i8\t208\nsqr_f32\t758\nsqrdiff_f32\t459\nsqrdiffc_f32\t900\nsqrt_f32\t136\nstd_f32\t120\nstd_f64\t119\nstep_f32\t245\nsub_f32\t328\nsub_f64\t205\nsub_q15\t85\nsub_q31\t80\nsub_q7\t86\nsubc_f32\t1145\nvar_f32\t122\nvar_f64\t111\nvar_q15\t239\nvar_q31\t6318\nwide_dot_f32\t209\nwide_norm_f32\t224\nwide_norm_inv_f32\t228\nwide_sum_f32\t243\nwide_sum_f32_ggf\t234\nxor_u16\t3391\nxor_u32\t649\nxor_u8\t3372\n");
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
        "average_nine_f32" => run_f32_to_f32_36864_4096_4096(name, rounds, average_nine_f32),
        "average_nine_i8" => run_i8_to_i8_36864_4096_4096(name, rounds, average_nine_i8),
        "average_nine_u8" => run_u8_to_u8_36864_4096_4096(name, rounds, average_nine_u8),
        "avg_pool_f32" => run_f32_to_f32_32768_8192_8192(name, rounds, avg_pool_f32),
        "avg_pool_i16" => run_i16_to_i16_32768_8192_8192(name, rounds, avg_pool_i16),
        "avg_pool_i8" => run_i8_to_i8_32768_8192_8192(name, rounds, avg_pool_i8),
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
        "depthwise_conv_f32" => {
            run_f32_f32_to_f32_2592_72_2048_2048(name, rounds, depthwise_conv_f32)
        }
        "depthwise_conv_s16" => {
            run_i16_i8_to_i16_2592_72_2048_2048(name, rounds, depthwise_conv_s16)
        }
        "depthwise_conv_s4" => run_i8_i8_to_i8_2592_36_2048_2048(name, rounds, depthwise_conv_s4),
        "depthwise_conv_s8" => run_i8_i8_to_i8_2592_72_2048_2048(name, rounds, depthwise_conv_s8),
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
        "pack_filters" => run_i8_to_i8_7749_8192_8192(name, rounds, pack_filters),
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
        "quantized_mul_i16" => run_i16_i16_to_i16(name, rounds, quantized_mul_i16),
        "quantized_mul_i8" => run_i8_i8_to_i8(name, rounds, quantized_mul_i8),
        "range_i8" => run_i8_to_i8(name, rounds, range_i8),
        "range_u8" => run_u8_to_u8(name, rounds, range_u8),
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
        "requant_fp32_i8" => run_i32_to_i8(name, rounds, requant_fp32_i8),
        "requant_fp32_u8" => run_i32_to_u8(name, rounds, requant_fp32_u8),
        "requant_rndnu_i8" => run_i32_to_i8(name, rounds, requant_rndnu_i8),
        "requant_rndnu_u8" => run_i32_to_u8(name, rounds, requant_rndnu_u8),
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
