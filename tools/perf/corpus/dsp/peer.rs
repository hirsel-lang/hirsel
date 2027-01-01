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
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("abs_f32\t258\nabs_f64\t243\nabs_q15\t178\nabs_q31\t176\nabs_q7\t181\nabsmax_f32\t260\nabsmax_f64\t253\nabsmax_no_idx_f32\t392\nabsmax_no_idx_f64\t426\nabsmax_no_idx_q15\t130\nabsmax_no_idx_q31\t144\nabsmax_no_idx_q7\t133\nabsmax_q15\t111\nabsmax_q31\t121\nabsmax_q7\t125\nabsmin_f32\t230\nabsmin_f64\t253\nabsmin_no_idx_f32\t428\nabsmin_no_idx_f64\t423\nabsmin_no_idx_q15\t134\nabsmin_no_idx_q31\t140\nabsmin_no_idx_q7\t137\nabsmin_q15\t121\nabsmin_q31\t121\nabsmin_q7\t125\naccumulate_f32\t218\naccumulate_f64\t234\nadd_f32\t476\nadd_f64\t273\nadd_q15\t107\nadd_q31\t101\nadd_q7\t111\nadd_scaled_conjugate\t226\nand_u16\t1769\nand_u32\t615\nand_u8\t3007\nargmax_u16\t260\nargmax_u32\t260\nargmin_u16\t273\nargmin_u32\t260\naverage_nine_f32\t292\naverage_nine_i8\t79\naverage_nine_u8\t84\navg_pool_f32\t83\navg_pool_i16\t41\navg_pool_i8\t55\nbias_round_u8\t63\nbiquad_cascade_df2t_f32\t71\nbiquad_cascade_df2t_f64\t56\nbiquad_cascade_stereo_df2t_f32\t115\nbit_reverse\t112\nbyte_conjugate_sat\t62\nbyte_conjugate_scaled\t73\ncenter_variance\t204\nclamped_add\t53\nclamped_mul\t133\nclip_f32\t77\nclip_q15\t78\nclip_q31\t75\nclip_q7\t82\ncolumn_max_f32\t309\ncolumn_max_i8\t235\ncolumn_max_u8\t249\ncolumn_min_f32\t299\ncolumn_min_i8\t215\ncolumn_min_u8\t297\ncomplex_argmax_u16\t450\ncomplex_argmax_u32\t452\ncomplex_argmin_u16\t453\ncomplex_argmin_u32\t401\ncomplex_cast_i16\t291\ncomplex_dot_f32\t234\ncomplex_dot_q15\t6416\ncomplex_dot_q31\t145\ncomplex_gain_f32\t241\ncomplex_gain_q15\t180\ncomplex_gain_q31\t178\ncomplex_matrix_f32\t57\ncomplex_matrix_q15\t33\ncomplex_matrix_q31\t42\ncomplex_power_f32\t575\ncomplex_power_f64\t356\ncomplex_power_q15\t284\ncomplex_power_q31\t317\ncomplex_product_f32\t201\ncomplex_product_f64\t155\ncomplex_product_q15\t180\ncomplex_product_q31\t131\ncomplex_real_dot\t450\ncomplex_round\t123\ncomplex_scale\t247\ncomplex_short_dot\t63\ncomplex_short_product\t239\ncomplex_sum\t450\nconjugate_dot\t343\nconjugate_f32\t422\nconjugate_q15\t323\nconjugate_q31\t244\nconv_f32\t62\nconv_fast_opt_q15\t54\nconv_fast_q15\t55\nconv_fast_q31\t53\nconv_opt_q15\t30\nconv_opt_q7\t28\nconv_partial_f32\t157\nconv_partial_fast_opt_q15\t139\nconv_partial_fast_q15\t150\nconv_partial_fast_q31\t130\nconv_partial_opt_q15\t115\nconv_partial_opt_q7\t107\nconv_partial_q15\t135\nconv_partial_q31\t147\nconv_partial_q7\t130\nconv_q15\t54\nconv_q31\t53\nconv_q7\t48\nconvolve_1_x_n_f32\t42\nconvolve_1_x_n_s4\t19\nconvolve_1_x_n_s8\t32\nconvolve_1x1_f32\t234\nconvolve_1x1_s4\t95\nconvolve_1x1_s8\t159\nconvolve_f32\t13\nconvolve_s16\t10\nconvolve_s4\t7\nconvolve_s8\t9\ncopy_f32\t1492\ncopy_f64\t277\ncopy_half_bits\t3963\ncopy_q15\t2384\ncopy_q31\t1511\ncopy_q7\t3655\ncopysign_f32\t222\ncopysignc_f32\t226\ncorrelate_f32\t57\ncorrelate_f64\t57\ncorrelate_fast_opt_q15\t45\ncorrelate_fast_q15\t52\ncorrelate_fast_q31\t46\ncorrelate_opt_q15\t30\ncorrelate_opt_q7\t28\ncorrelate_q15\t45\ncorrelate_q31\t52\ncorrelate_q7\t42\ndepthwise_conv_f32\t79\ndepthwise_conv_s16\t42\ndepthwise_conv_s4\t30\ndepthwise_conv_s8\t44\ndistance_squared\t253\ndiv_f32\t329\ndivc_f32\t585\ndot_prod_f32\t234\ndot_prod_f64\t244\ndot_prod_q31\t242\nf32_to_f64\t246\nf32_to_q15\t144\nf32_to_q31\t166\nf32_to_q7\t149\nf64_to_f32\t241\nf64_to_q15\t144\nf64_to_q31\t125\nf64_to_q7\t139\nfill_f32\t2762\nfill_f64\t1375\nfill_half_bits\t1982\nfill_q15\t3508\nfill_q31\t1744\nfill_q7\t392\nfir_decimate_f32\t42\nfir_decimate_f64\t39\nfir_decimate_fast_q15\t27\nfir_decimate_fast_q31\t46\nfir_decimate_q15\t41\nfir_decimate_q31\t50\nfir_f32\t94\nfir_f64\t91\nfir_fast_q15\t49\nfir_fast_q31\t51\nfir_interpolate_f32\t56\nfir_interpolate_q15\t40\nfir_interpolate_q31\t53\nfir_q15\t51\nfir_q31\t59\nfir_q7\t47\nfully_connected_f32\t94\nfully_connected_s16\t79\nfully_connected_s4\t45\nfully_connected_s8\t69\ngated_relu\t45\nhardsigmoid_f32\t153\nhardswish_f32\t152\nimag_f32\t885\ninplace_acc\t966\ninplace_acc1\t2586\ninplace_mad\t969\ninplace_scale\t1779\ninterleave_f32\t490\ninverse_f32\t585\nknown_mean_std\t220\nlast_argmax\t260\nleaky_relu\t263\nmad1_f32\t1443\nmagnitude_f32\t279\nmagnitude_f64\t156\nmat_cmplx_trans_f32\t87\nmat_cmplx_trans_q15\t78\nmat_cmplx_trans_q31\t79\nmat_mult_f32\t140\nmat_mult_f64\t143\nmat_mult_fast_q15\t115\nmat_mult_fast_q31\t88\nmat_mult_q15\t80\nmat_mult_q31\t116\nmat_mult_q7\t74\nmat_trans_f32\t219\nmat_trans_f64\t92\nmat_trans_q15\t249\nmat_trans_q31\t216\nmat_trans_q7\t265\nmat_vec_mult_f32\t235\nmat_vec_mult_q15\t168\nmat_vec_mult_q31\t184\nmat_vec_mult_q7\t17\nmax_f32\t253\nmax_f64\t260\nmax_no_idx_f32\t649\nmax_no_idx_f64\t645\nmax_no_idx_q15\t201\nmax_no_idx_q31\t222\nmax_no_idx_q7\t234\nmax_pool_2\t306\nmax_pool_2_clipped\t265\nmax_pool_3\t235\nmax_pool_f32\t170\nmax_pool_i16\t67\nmax_pool_i8\t73\nmax_q15\t223\nmax_q31\t213\nmax_q7\t223\nmaxc_f32\t383\nmaximum_nine_f32\t147\nmaximum_nine_i8\t81\nmaximum_nine_u8\t69\nmean_f32\t234\nmean_f64\t234\nmean_q15\t300\nmean_q31\t340\nmean_q7\t317\nmin_f32\t252\nmin_f64\t242\nmin_no_idx_f32\t643\nmin_no_idx_f64\t649\nmin_no_idx_q15\t234\nmin_no_idx_q31\t234\nmin_no_idx_q7\t234\nmin_q15\t213\nmin_q31\t210\nmin_q7\t223\nminc_f32\t385\nmixed_add\t284\nmixed_mult\t277\nmodular_max\t74\nmse_f32\t234\nmse_f64\t243\nmse_q15\t200\nmse_q31\t169\nmse_q7\t173\nmult_f32\t649\nmult_f64\t242\nmult_q31\t155\nmult_q7\t196\nmultiply_conjugate\t203\nnegate_f32\t1453\nnegate_f64\t285\nnegate_q15\t232\nnegate_q31\t220\nnegate_q7\t232\nnormalize_i16\t146\nnormalize_i32\t256\nnormalize_i8\t272\nnormalized_length\t238\nnot_u16\t2906\nnot_u32\t1471\nnot_u8\t6936\noffset_f32\t1047\noffset_f64\t286\noffset_q15\t253\noffset_q31\t230\noffset_q7\t256\noffset_sums_i32\t213\noffset_sums_i64\t221\nones_u32\t513\nones_u64\t234\nor_u16\t3448\nor_u32\t563\nor_u8\t5172\npack_filters\t268\npack_ghw_f32\t859\npack_ghw_u16\t848\npack_gio_f32\t614\npack_gio_u16\t707\npack_goi_f32\t745\npack_goi_u16\t581\npack_goki_f32\t619\npack_goki_u16\t753\npack_hwg_f32\t962\npack_hwg_u16\t618\npack_rounded_channels\t72\npair_max_f32\t567\npair_max_f64\t276\npair_max_i8\t253\npair_min_f32\t653\npair_min_f64\t245\npair_min_i8\t203\npair_modular_max\t364\npaired_complex_dot\t350\nphase_difference\t42\npower_f32\t231\npower_f64\t221\npower_q15\t307\npower_q31\t254\npower_q7\t266\nprefix_f32\t48\nprelu_f32\t42\npreluc_f32\t44\nq15_to_f32\t257\nq15_to_f64\t282\nq15_to_q31\t371\nq15_to_q7\t369\nq31_to_f32\t232\nq31_to_f64\t229\nq31_to_q15\t369\nq31_to_q7\t369\nq7_to_f32\t257\nq7_to_f64\t287\nq7_to_q15\t348\nq7_to_q31\t370\nquantized_mul_i16\t33\nquantized_mul_i8\t63\nrange_i8\t110\nrange_reduce_f32\t550\nrange_reduce_i8\t233\nrange_reduce_u8\t243\nrange_u8\t115\nrcopysignc_f32\t337\nrdivc_f32\t552\nreal_bias\t320\nreal_f32\t892\nreal_f64\t463\nreal_high_i16\t513\nreal_i16\t657\nreal_i8\t665\nreal_normalize_i16\t495\nreal_normalize_i8\t495\nreal_scaled_i8\t573\nreduce_max_u8\t230\nreduce_min_u8\t365\nrelu6_i8\t51\nrelu_f32\t354\nrelu_q15\t271\nrelu_q7\t260\nrequant_fp32_i8\t48\nrequant_fp32_u8\t47\nrequant_rndnu_i8\t78\nrequant_rndnu_u8\t80\nrms_f32\t234\nrndd_f32\t331\nrndne_f32\t303\nrndu_f32\t331\nrndz_f32\t330\nround_dot\t244\nround_sat_i16\t38\nround_sat_i32\t35\nround_sat_i8\t38\nrpreluc_f32\t303\nrsubc_f32\t1467\nrsum2_scaled\t234\nrsum_scaled\t226\nsat_add_u16\t263\nsat_add_u8\t275\nscale_f32\t1450\nscale_f64\t261\nscale_q15\t84\nscale_q31\t79\nscale_q7\t90\nscaled_deinterleave_real\t257\nscaled_distance_squared\t408\nscaled_magnitude\t171\nsgn_f32\t45\nshift_q15\t51\nshift_q31\t51\nshift_q7\t52\nshort_complex_dot\t436\nslice_i32\t288\nslice_i8\t289\nsplit_f32\t361\nsplit_f64\t239\nsplit_i16\t318\nsplit_normalize_i16\t157\nsplit_normalize_i8\t287\nsplit_scaled_i8\t302\nsqr_f32\t833\nsqrdiff_f32\t560\nsqrdiffc_f32\t1102\nsqrt_f32\t137\nstd_f32\t116\nstd_f64\t115\nstep_f32\t278\nsub_f32\t556\nsub_f64\t280\nsub_q15\t96\nsub_q31\t91\nsub_q7\t108\nsubc_f32\t1436\nswap_u16\t522\nswap_u32\t523\nswap_u64\t254\nvar_f32\t117\nvar_f64\t119\nvar_q15\t235\nvar_q31\t4086\nwide_dot_f32\t214\nwide_norm_f32\t223\nwide_norm_inv_f32\t212\nwide_sum_f32\t216\nwide_sum_f32_ggf\t236\nxor_u16\t3488\nxor_u32\t660\nxor_u8\t5172\n");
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
        "argmax_u16" => run_f32_to_u16_16384_1_16384(name, rounds, argmax_u16),
        "argmax_u32" => run_f32_to_u32_16384_1_16384(name, rounds, argmax_u32),
        "argmin_u16" => run_f32_to_u16_16384_1_16384(name, rounds, argmin_u16),
        "argmin_u32" => run_f32_to_u32_16384_1_16384(name, rounds, argmin_u32),
        "average_nine_f32" => run_f32_to_f32_36864_4096_4096(name, rounds, average_nine_f32),
        "average_nine_i8" => run_i8_to_i8_36864_4096_4096(name, rounds, average_nine_i8),
        "average_nine_u8" => run_u8_to_u8_36864_4096_4096(name, rounds, average_nine_u8),
        "avg_pool_f32" => run_f32_to_f32_32768_8192_8192(name, rounds, avg_pool_f32),
        "avg_pool_i16" => run_i16_to_i16_32768_8192_8192(name, rounds, avg_pool_i16),
        "avg_pool_i8" => run_i8_to_i8_32768_8192_8192(name, rounds, avg_pool_i8),
        "bias_round_u8" => run_f32_to_u8(name, rounds, bias_round_u8),
        "biquad_cascade_df2t_f32" => run_f32_to_f32(name, rounds, biquad_cascade_df2t_f32),
        "biquad_cascade_df2t_f64" => run_f64_to_f64(name, rounds, biquad_cascade_df2t_f64),
        "biquad_cascade_stereo_df2t_f32" => {
            run_f32_to_f32(name, rounds, biquad_cascade_stereo_df2t_f32)
        }
        "bit_reverse" => run_u32_to_u32(name, rounds, bit_reverse),
        "byte_conjugate_sat" => {
            run_i8_i8_to_i16_16384_16384_16384_8192(name, rounds, byte_conjugate_sat)
        }
        "byte_conjugate_scaled" => {
            run_i8_i8_to_f32_16384_16384_16384_8192(name, rounds, byte_conjugate_scaled)
        }
        "center_variance" => run_f32_to_f32_f64_16384_16384_1_16384(name, rounds, center_variance),
        "clamped_add" => run_f32_f32_to_f32(name, rounds, clamped_add),
        "clamped_mul" => run_f32_f32_to_f32(name, rounds, clamped_mul),
        "clip_f32" => run_f32_to_f32(name, rounds, clip_f32),
        "clip_q15" => run_i16_to_i16(name, rounds, clip_q15),
        "clip_q31" => run_i32_to_i32(name, rounds, clip_q31),
        "clip_q7" => run_i8_to_i8(name, rounds, clip_q7),
        "column_max_f32" => run_f32_to_f32_16384_128_16384(name, rounds, column_max_f32),
        "column_max_i8" => run_i8_to_i8_16384_128_16384(name, rounds, column_max_i8),
        "column_max_u8" => run_u8_to_u8_16384_128_16384(name, rounds, column_max_u8),
        "column_min_f32" => run_f32_to_f32_16384_128_16384(name, rounds, column_min_f32),
        "column_min_i8" => run_i8_to_i8_16384_128_16384(name, rounds, column_min_i8),
        "column_min_u8" => run_u8_to_u8_16384_128_16384(name, rounds, column_min_u8),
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
        "gated_relu" => run_f32_f32_to_f32(name, rounds, gated_relu),
        "hardsigmoid_f32" => run_f32_to_f32(name, rounds, hardsigmoid_f32),
        "hardswish_f32" => run_f32_to_f32(name, rounds, hardswish_f32),
        "imag_f32" => run_f32_to_f32_16384_8192_8192(name, rounds, imag_f32),
        "inplace_acc" => run_f32_to_f32(name, rounds, inplace_acc),
        "inplace_acc1" => run__to_f32(name, rounds, inplace_acc1),
        "inplace_mad" => run_f32_to_f32(name, rounds, inplace_mad),
        "inplace_scale" => run__to_f32(name, rounds, inplace_scale),
        "interleave_f32" => run_f32_f32_to_f32_8192_8192_16384_8192(name, rounds, interleave_f32),
        "inverse_f32" => run_f32_to_f32(name, rounds, inverse_f32),
        "known_mean_std" => run_f32_to_f32_16384_1_16384(name, rounds, known_mean_std),
        "last_argmax" => run_f32_to_i32_16384_1_16384(name, rounds, last_argmax),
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
        "negate_f32" => run_f32_to_f32(name, rounds, negate_f32),
        "negate_f64" => run_f64_to_f64(name, rounds, negate_f64),
        "negate_q15" => run_i16_to_i16(name, rounds, negate_q15),
        "negate_q31" => run_i32_to_i32(name, rounds, negate_q31),
        "negate_q7" => run_i8_to_i8(name, rounds, negate_q7),
        "normalize_i16" => run_i16_to_f32(name, rounds, normalize_i16),
        "normalize_i32" => run_i32_to_f32(name, rounds, normalize_i32),
        "normalize_i8" => run_i8_to_f32(name, rounds, normalize_i8),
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
        "pack_rounded_channels" => {
            run_f32_f32_to_i16_8192_8192_16384_8192(name, rounds, pack_rounded_channels)
        }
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
        "phase_difference" => {
            run_f32_to_f32_f32_16384_16384_1_16384(name, rounds, phase_difference)
        }
        "power_f32" => run_f32_to_f32_16384_1_16384(name, rounds, power_f32),
        "power_f64" => run_f64_to_f64_16384_1_16384(name, rounds, power_f64),
        "power_q15" => run_i16_to_i64_16384_1_16384(name, rounds, power_q15),
        "power_q31" => run_i32_to_i64_16384_1_16384(name, rounds, power_q31),
        "power_q7" => run_i8_to_i32_16384_1_16384(name, rounds, power_q7),
        "prefix_f32" => run_f32_to_f32(name, rounds, prefix_f32),
        "prelu_f32" => run_f32_f32_to_f32(name, rounds, prelu_f32),
        "preluc_f32" => run_f32_to_f32(name, rounds, preluc_f32),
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
        "range_reduce_f32" => run_f32_to_f32_16384_2_16384(name, rounds, range_reduce_f32),
        "range_reduce_i8" => run_i8_to_i8_16384_2_16384(name, rounds, range_reduce_i8),
        "range_reduce_u8" => run_u8_to_u8_16384_2_16384(name, rounds, range_reduce_u8),
        "range_u8" => run_u8_to_u8(name, rounds, range_u8),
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
        "reduce_max_u8" => run_u8_to_u8_16384_1_16384(name, rounds, reduce_max_u8),
        "reduce_min_u8" => run_u8_to_u8_16384_1_16384(name, rounds, reduce_min_u8),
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
        "round_dot" => run_f32_f32_to_i16_16384_16384_1_16384(name, rounds, round_dot),
        "round_sat_i16" => run_f32_to_i16(name, rounds, round_sat_i16),
        "round_sat_i32" => run_f32_to_i32(name, rounds, round_sat_i32),
        "round_sat_i8" => run_f32_to_i8(name, rounds, round_sat_i8),
        "rpreluc_f32" => run_f32_to_f32(name, rounds, rpreluc_f32),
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
        "sgn_f32" => run_f32_to_f32(name, rounds, sgn_f32),
        "shift_q15" => run_i16_to_i16(name, rounds, shift_q15),
        "shift_q31" => run_i32_to_i32(name, rounds, shift_q31),
        "shift_q7" => run_i8_to_i8(name, rounds, shift_q7),
        "short_complex_dot" => {
            run_i16_f32_to_f32_8192_16384_2_8192(name, rounds, short_complex_dot)
        }
        "slice_i32" => run_f32_to_i32(name, rounds, slice_i32),
        "slice_i8" => run_f32_to_i8(name, rounds, slice_i8),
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
        "swap_u16" => run_u16_to_u16(name, rounds, swap_u16),
        "swap_u32" => run_u32_to_u32(name, rounds, swap_u32),
        "swap_u64" => run_u64_to_u64(name, rounds, swap_u64),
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
