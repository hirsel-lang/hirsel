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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &b, &mut z);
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
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = a[r as usize % 16384];
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&mut z);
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
        work(&mut z);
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
        work(&mut z);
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
        work(&mut z);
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
        work(&mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z, &mut v);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z, &mut v);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z, &mut v);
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
        work(&a, &mut z);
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
        work(&a, &b, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z, &mut v);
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
        work(&a, &mut z);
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
        work(&a, &mut z, &mut v);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&a, &mut z);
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
        work(&mut z);
    }
    let elapsed = start.elapsed().as_nanos();
    report(
        name,
        rounds * 16384,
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
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("abs_f32\t212\nabs_f64\t220\nabs_q15\t129\nabs_q31\t142\nabs_q7\t148\nabsmax_f32\t184\nabsmax_f64\t191\nabsmax_no_idx_f32\t307\nabsmax_no_idx_f64\t349\nabsmax_no_idx_q15\t109\nabsmax_no_idx_q31\t117\nabsmax_no_idx_q7\t98\nabsmax_q15\t90\nabsmax_q31\t92\nabsmax_q7\t89\nabsmin_f32\t222\nabsmin_f64\t169\nabsmin_no_idx_f32\t297\nabsmin_no_idx_f64\t460\nabsmin_no_idx_q15\t133\nabsmin_no_idx_q31\t143\nabsmin_no_idx_q7\t140\nabsmin_q15\t125\nabsmin_q31\t121\nabsmin_q7\t125\naccumulate_f32\t234\naccumulate_f64\t222\nadd_f32\t438\nadd_f64\t200\nadd_q15\t94\nadd_q31\t87\nadd_q7\t83\nand_u16\t2172\nand_u32\t447\nand_u8\t3633\nclip_f32\t72\nclip_q15\t68\nclip_q31\t62\nclip_q7\t70\ncopy_f32\t1478\ncopy_f64\t210\ncopy_half_bits\t2866\ncopy_q15\t2879\ncopy_q31\t1423\ncopy_q7\t4883\ndot_prod_f32\t243\ndot_prod_f64\t241\ndot_prod_q31\t191\nf32_to_f64\t190\nf32_to_q15\t110\nf32_to_q31\t98\nf32_to_q7\t113\nf64_to_f32\t185\nf64_to_q15\t108\nf64_to_q31\t94\nf64_to_q7\t112\nfill_f32\t1995\nfill_f64\t882\nfill_half_bits\t3989\nfill_q15\t3744\nfill_q31\t1282\nfill_q7\t364\nmax_f32\t184\nmax_f64\t240\nmax_no_idx_f32\t362\nmax_no_idx_f64\t357\nmax_no_idx_q15\t210\nmax_no_idx_q31\t238\nmax_no_idx_q7\t238\nmax_q15\t198\nmax_q31\t204\nmax_q7\t199\nmean_f32\t243\nmean_f64\t242\nmean_q15\t293\nmean_q31\t367\nmean_q7\t288\nmin_f32\t249\nmin_f64\t188\nmin_no_idx_f32\t723\nmin_no_idx_f64\t725\nmin_no_idx_q15\t231\nmin_no_idx_q31\t244\nmin_no_idx_q7\t244\nmin_q15\t223\nmin_q31\t223\nmin_q7\t223\nmse_f32\t244\nmse_f64\t243\nmse_q15\t200\nmse_q31\t183\nmse_q7\t187\nmult_f32\t552\nmult_f64\t270\nmult_q31\t140\nmult_q7\t191\nnegate_f32\t1913\nnegate_f64\t214\nnegate_q15\t174\nnegate_q31\t155\nnegate_q7\t180\nnot_u16\t2501\nnot_u32\t902\nnot_u8\t5354\noffset_f32\t1330\noffset_f64\t193\noffset_q15\t200\noffset_q31\t180\noffset_q7\t197\nor_u16\t2127\nor_u32\t469\nor_u8\t3130\npower_f32\t218\npower_f64\t242\npower_q15\t258\npower_q31\t237\npower_q7\t205\nprefix_f32\t47\nq15_to_f32\t192\nq15_to_f64\t193\nq15_to_q31\t317\nq15_to_q7\t291\nq31_to_f32\t191\nq31_to_f64\t184\nq31_to_q15\t312\nq31_to_q7\t295\nq7_to_f32\t201\nq7_to_f64\t227\nq7_to_q15\t374\nq7_to_q31\t371\nrms_f32\t229\nscale_f32\t1925\nscale_f64\t280\nscale_q15\t88\nscale_q31\t81\nscale_q7\t97\nshift_q15\t51\nshift_q31\t44\nshift_q7\t44\nstd_f32\t121\nstd_f64\t116\nsub_f32\t380\nsub_f64\t194\nsub_q15\t80\nsub_q31\t82\nsub_q7\t72\nvar_f32\t117\nvar_f64\t106\nvar_q15\t206\nvar_q31\t9116\nwide_dot_f32\t224\nwide_norm_f32\t210\nwide_norm_inv_f32\t207\nwide_sum_f32\t229\nwide_sum_f32_ggf\t225\nxor_u16\t2554\nxor_u32\t573\nxor_u8\t5129\n");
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
        "and_u16" => run_u16_u16_to_u16(name, rounds, and_u16),
        "and_u32" => run_u32_u32_to_u32(name, rounds, and_u32),
        "and_u8" => run_u8_u8_to_u8(name, rounds, and_u8),
        "clip_f32" => run_f32_to_f32(name, rounds, clip_f32),
        "clip_q15" => run_i16_to_i16(name, rounds, clip_q15),
        "clip_q31" => run_i32_to_i32(name, rounds, clip_q31),
        "clip_q7" => run_i8_to_i8(name, rounds, clip_q7),
        "copy_f32" => run_f32_to_f32(name, rounds, copy_f32),
        "copy_f64" => run_f64_to_f64(name, rounds, copy_f64),
        "copy_half_bits" => run_u16_to_u16(name, rounds, copy_half_bits),
        "copy_q15" => run_i16_to_i16(name, rounds, copy_q15),
        "copy_q31" => run_i32_to_i32(name, rounds, copy_q31),
        "copy_q7" => run_i8_to_i8(name, rounds, copy_q7),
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
        "mse_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, mse_f32),
        "mse_f64" => run_f64_f64_to_f64_16384_16384_1_16384(name, rounds, mse_f64),
        "mse_q15" => run_i16_i16_to_i16_16384_16384_1_16384(name, rounds, mse_q15),
        "mse_q31" => run_i32_i32_to_i32_16384_16384_1_16384(name, rounds, mse_q31),
        "mse_q7" => run_i8_i8_to_i8_16384_16384_1_16384(name, rounds, mse_q7),
        "mult_f32" => run_f32_f32_to_f32(name, rounds, mult_f32),
        "mult_f64" => run_f64_f64_to_f64(name, rounds, mult_f64),
        "mult_q31" => run_i32_i32_to_i32(name, rounds, mult_q31),
        "mult_q7" => run_i8_i8_to_i8(name, rounds, mult_q7),
        "negate_f32" => run_f32_to_f32(name, rounds, negate_f32),
        "negate_f64" => run_f64_to_f64(name, rounds, negate_f64),
        "negate_q15" => run_i16_to_i16(name, rounds, negate_q15),
        "negate_q31" => run_i32_to_i32(name, rounds, negate_q31),
        "negate_q7" => run_i8_to_i8(name, rounds, negate_q7),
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
        "rms_f32" => run_f32_to_f32_16384_1_16384(name, rounds, rms_f32),
        "scale_f32" => run_f32_to_f32(name, rounds, scale_f32),
        "scale_f64" => run_f64_to_f64(name, rounds, scale_f64),
        "scale_q15" => run_i16_to_i16(name, rounds, scale_q15),
        "scale_q31" => run_i32_to_i32(name, rounds, scale_q31),
        "scale_q7" => run_i8_to_i8(name, rounds, scale_q7),
        "shift_q15" => run_i16_to_i16(name, rounds, shift_q15),
        "shift_q31" => run_i32_to_i32(name, rounds, shift_q31),
        "shift_q7" => run_i8_to_i8(name, rounds, shift_q7),
        "std_f32" => run_f32_to_f32_16384_1_16384(name, rounds, std_f32),
        "std_f64" => run_f64_to_f64_16384_1_16384(name, rounds, std_f64),
        "sub_f32" => run_f32_f32_to_f32(name, rounds, sub_f32),
        "sub_f64" => run_f64_f64_to_f64(name, rounds, sub_f64),
        "sub_q15" => run_i16_i16_to_i16(name, rounds, sub_q15),
        "sub_q31" => run_i32_i32_to_i32(name, rounds, sub_q31),
        "sub_q7" => run_i8_i8_to_i8(name, rounds, sub_q7),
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
