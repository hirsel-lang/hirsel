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
        let x: i32 = (a[i] as i32);
        let y: i32 = (b[i] as i32);
        z[i] = sat8(x + y);
    }
}
#[inline(never)]
fn sub_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        let y: i32 = (b[i] as i32);
        z[i] = sat8(x - y);
    }
}
#[inline(never)]
fn mult_q7(a: &[i8], b: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        let y: i32 = (b[i] as i32);
        z[i] = sat8((x * y) >> 7);
    }
}
#[inline(never)]
fn negate_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        z[i] = sat8(-x);
    }
}
#[inline(never)]
fn abs_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        z[i] = sat8(if x < 0 { -x } else { x });
    }
}
#[inline(never)]
fn offset_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        z[i] = sat8(x + 16);
    }
}
#[inline(never)]
fn scale_q7(a: &[i8], z: &mut [i8]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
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
        let x: i32 = (a[i] as i32);
        z[i] = sat8(x * 4);
    }
}
#[inline(never)]
fn add_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        let y: i32 = (b[i] as i32);
        z[i] = sat16(x + y);
    }
}
#[inline(never)]
fn sub_q15(a: &[i16], b: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        let y: i32 = (b[i] as i32);
        z[i] = sat16(x - y);
    }
}
#[inline(never)]
fn negate_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        z[i] = sat16(-x);
    }
}
#[inline(never)]
fn abs_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        z[i] = sat16(if x < 0 { -x } else { x });
    }
}
#[inline(never)]
fn offset_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
        z[i] = sat16(x + 4096);
    }
}
#[inline(never)]
fn scale_q15(a: &[i16], z: &mut [i16]) {
    for i in 0usize..z.len() {
        let x: i32 = (a[i] as i32);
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
        let x: i32 = (a[i] as i32);
        z[i] = sat16(x * 4);
    }
}
#[inline(never)]
fn add_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
        let y: i64 = (b[i] as i64);
        z[i] = sat32(x + y);
    }
}
#[inline(never)]
fn sub_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
        let y: i64 = (b[i] as i64);
        z[i] = sat32(x - y);
    }
}
#[inline(never)]
fn mult_q31(a: &[i32], b: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
        let y: i64 = (b[i] as i64);
        let high = (x * y) >> 32;
        let scaled = if high > 1073741823 {
            2147483646
        } else {
            high * 2
        };
        z[i] = (scaled as i32);
    }
}
#[inline(never)]
fn negate_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
        z[i] = sat32(-x);
    }
}
#[inline(never)]
fn abs_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
        z[i] = sat32(if x < 0 { -x } else { x });
    }
}
#[inline(never)]
fn offset_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
        z[i] = sat32(x + 268435456);
    }
}
#[inline(never)]
fn scale_q31(a: &[i32], z: &mut [i32]) {
    for i in 0usize..z.len() {
        let x: i64 = (a[i] as i64);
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
        let x: i64 = (a[i] as i64);
        z[i] = sat32(x * 4);
    }
}
#[inline(never)]
fn dot_prod_q31(a: &[i32], b: &[i32], z: &mut [i64]) {
    let mut total = 0i64;
    for i in 0usize..a.len() {
        let x: i64 = (a[i] as i64);
        let y: i64 = (b[i] as i64);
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
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args[1] == "list" {
        print!("abs_f32\t269\nabs_f64\t259\nabs_q15\t191\nabs_q31\t181\nabs_q7\t195\nadd_f32\t632\nadd_f64\t270\nadd_q15\t113\nadd_q31\t106\nadd_q7\t109\nand_u16\t3468\nand_u32\t571\nand_u8\t5129\nclip_f32\t80\nclip_q15\t76\nclip_q31\t75\nclip_q7\t88\ncopy_f32\t1982\ncopy_f64\t282\ncopy_q15\t3963\ncopy_q31\t1589\ncopy_q7\t8846\ndot_prod_f32\t243\ndot_prod_f64\t228\ndot_prod_q31\t242\nfill_f32\t2826\nfill_f64\t1403\nfill_q15\t5651\nfill_q31\t2826\nfill_q7\t729\nmult_f32\t646\nmult_f64\t272\nmult_q31\t150\nmult_q7\t190\nnegate_f32\t1938\nnegate_f64\t286\nnegate_q15\t253\nnegate_q31\t229\nnegate_q7\t242\nnot_u16\t3963\nnot_u32\t2001\nnot_u8\t9248\noffset_f32\t1925\noffset_f64\t273\noffset_q15\t247\noffset_q31\t239\noffset_q7\t267\nor_u16\t3468\nor_u32\t582\nor_u8\t5172\nscale_f32\t1919\nscale_f64\t287\nscale_q15\t90\nscale_q31\t82\nscale_q7\t90\nshift_q15\t52\nshift_q31\t51\nshift_q7\t52\nsub_f32\t631\nsub_f64\t275\nsub_q15\t106\nsub_q31\t107\nsub_q7\t108\nxor_u16\t3488\nxor_u32\t636\nxor_u8\t5217\n");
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
        "copy_q15" => run_i16_to_i16(name, rounds, copy_q15),
        "copy_q31" => run_i32_to_i32(name, rounds, copy_q31),
        "copy_q7" => run_i8_to_i8(name, rounds, copy_q7),
        "dot_prod_f32" => run_f32_f32_to_f32_16384_16384_1_16384(name, rounds, dot_prod_f32),
        "dot_prod_f64" => run_f64_f64_to_f64_16384_16384_1_16384(name, rounds, dot_prod_f64),
        "dot_prod_q31" => run_i32_i32_to_i64_16384_16384_1_16384(name, rounds, dot_prod_q31),
        "fill_f32" => run__to_f32(name, rounds, fill_f32),
        "fill_f64" => run__to_f64(name, rounds, fill_f64),
        "fill_q15" => run__to_i16(name, rounds, fill_q15),
        "fill_q31" => run__to_i32(name, rounds, fill_q31),
        "fill_q7" => run__to_i8(name, rounds, fill_q7),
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
        "scale_f32" => run_f32_to_f32(name, rounds, scale_f32),
        "scale_f64" => run_f64_to_f64(name, rounds, scale_f64),
        "scale_q15" => run_i16_to_i16(name, rounds, scale_q15),
        "scale_q31" => run_i32_to_i32(name, rounds, scale_q31),
        "scale_q7" => run_i8_to_i8(name, rounds, scale_q7),
        "shift_q15" => run_i16_to_i16(name, rounds, shift_q15),
        "shift_q31" => run_i32_to_i32(name, rounds, shift_q31),
        "shift_q7" => run_i8_to_i8(name, rounds, shift_q7),
        "sub_f32" => run_f32_f32_to_f32(name, rounds, sub_f32),
        "sub_f64" => run_f64_f64_to_f64(name, rounds, sub_f64),
        "sub_q15" => run_i16_i16_to_i16(name, rounds, sub_q15),
        "sub_q31" => run_i32_i32_to_i32(name, rounds, sub_q31),
        "sub_q7" => run_i8_i8_to_i8(name, rounds, sub_q7),
        "xor_u16" => run_u16_u16_to_u16(name, rounds, xor_u16),
        "xor_u32" => run_u32_u32_to_u32(name, rounds, xor_u32),
        "xor_u8" => run_u8_u8_to_u8(name, rounds, xor_u8),
        _ => std::process::exit(2),
    }
}
