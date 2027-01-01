use std::time::Instant;

fn measure<A, T>(
    label: &str,
    reps: usize,
    mut a: Vec<A>,
    mut d: Vec<T>,
    bits: impl Fn(&T) -> u64,
    kernel: impl Fn(&[A], &mut [T]),
) {
    let mut h = 14695981039346656037u64;
    let start = Instant::now();
    for r in 0..reps {
        a.swap((r * 73 + 11) & 16383, 0);
        kernel(&a, &mut d);
        std::hint::black_box(&d);
        h = h.wrapping_add(bits(&d[(r * 13 + 3) % d.len()]));
    }
    let ns = start.elapsed().as_nanos();
    for value in &d {
        h = (h ^ bits(value)).wrapping_mul(1099511628211);
    }
    let ps = ns * 1000 / (reps * 16384) as u128;
    println!("{label}\t{ps}\t{h:016x}");
}
fn fold<A>(label: &str, reps: usize, mut a: Vec<A>, kernel: impl Fn(&[A]) -> u64) {
    let mut h = 14695981039346656037u64;
    let start = Instant::now();
    for r in 0..reps {
        a.swap((r * 73 + 11) & 16383, 0);
        h = h.wrapping_add(std::hint::black_box(kernel(&a)));
    }
    let ps = start.elapsed().as_nanos() * 1000 / (reps * 16384) as u128;
    println!("{label}\t{ps}\t{h:016x}");
}
fn to_signed(v: f32) -> i32 {
    v as i32
}

fn next(s: u64) -> u64 {
    let a = s ^ (s << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}
fn gen<T>(n: usize, mut s: u64, f: impl Fn(u64) -> T) -> Vec<T> {
    (0..n)
        .map(|_| {
            s = next(s);
            f(s)
        })
        .collect()
}
fn clip(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}
fn clamp16(v: i32) -> i16 {
    v.clamp(-32768, 32767) as i16
}
fn mag(v: i32) -> i32 {
    v.abs()
}
fn low(x: i32, y: i32) -> i32 {
    x.min(y)
}
fn high(x: i32, y: i32) -> i32 {
    x.max(y)
}

fn clip_wide(v: i32) -> u16 {
    v.clamp(0, 65535) as u16
}
fn halves_of(n: usize, seed: u64) -> Vec<u16> {
    gen(n, seed, |s| (s >> 32) as u16)
}
fn signed_words_of(n: usize, seed: u64) -> Vec<i32> {
    gen(n, seed, |s| (s >> 32) as i32)
}
fn longs_of(n: usize, seed: u64) -> Vec<i64> {
    gen(n, seed, |s| (s >> 32) as i32 as i64)
}
fn samples_of(n: usize, seed: u64) -> Vec<f32> {
    gen(n, seed, |s| (s >> 32) as i32 as f32 * (1.0 / 2147483648.0))
}
fn doubles_of(n: usize, seed: u64) -> Vec<f64> {
    gen(n, seed, |s| (s >> 32) as i32 as f64 * (1.0 / 2147483648.0))
}
fn bytes_of(n: usize, seed: u64) -> Vec<u8> {
    gen(n, seed, |s| (s >> 32) as u8)
}
fn shorts_of(n: usize, seed: u64) -> Vec<i16> {
    gen(n, seed, |s| (s >> 32) as i16)
}
fn words_of(n: usize, seed: u64) -> Vec<u32> {
    gen(n, seed, |s| (s >> 32) as u32)
}

#[inline(never)]
fn avg_up(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn blend_q6(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((19 * x + 45 * y + 32) >> 6) as u8;
    }
}

#[inline(never)]
fn alpha_over(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = ((x * z + y * (255 - z) + 127) / 255) as u8;
    }
}

#[inline(never)]
fn screen(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (255 - ((255 - x) * (255 - y)) / 255) as u8;
    }
}

#[inline(never)]
fn rgb_luma(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = ((77 * x + 150 * y + 29 * z + 128) >> 8) as u8;
    }
}

#[inline(never)]
fn high_depth(a: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clip(((x & 1023) * 55 + 128) >> 8);
    }
}

#[inline(never)]
fn sat_add(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(x + y);
    }
}

#[inline(never)]
fn sat_sub(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(x - y);
    }
}

#[inline(never)]
fn clamp_band(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = if a[i] < 16 {
            16u8
        } else if a[i] > 235 {
            235u8
        } else {
            a[i]
        };
    }
}

#[inline(never)]
fn abs_diff(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (mag(x - y)) as u8;
    }
}

#[inline(never)]
fn threshold_planes(a: &[u8], b: &[u8], c: &[u8], e: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = if a[i] <= b[i] { c[i] } else { e[i] };
    }
}

#[inline(never)]
fn median3(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = (high(low(x, y), low(high(x, y), z))) as u8;
    }
}

#[inline(never)]
fn residual_add(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(x + y);
    }
}

#[inline(never)]
fn q15_abs(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clamp16(mag(x));
    }
}

#[inline(never)]
fn q15_add(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clamp16(x + y);
    }
}

#[inline(never)]
fn q15_halfdiff(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x - y) >> 1) as i16;
    }
}

#[inline(never)]
fn q15_round_mac(a: &[i16], b: &[i16], c: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = clamp16(((x * y + 16384) >> 15) + z);
    }
}

#[inline(never)]
fn q15_leaky(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = if x < 0 {
            ((x * 13 + 32) >> 6) as i16
        } else {
            a[i]
        };
    }
}

#[inline(never)]
fn dequant_band(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clamp16((x * (y & 255) + 8) >> 4);
    }
}

#[inline(never)]
fn level_shift(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = (x - 128) as i16;
    }
}

#[inline(never)]
fn uv_split(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i] = a[i * 2];
        d[16384 + i] = a[i * 2 + 1];
    }
}

#[inline(never)]
fn uv_zip(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        d[i * 2] = a[i];
        d[i * 2 + 1] = b[i];
    }
}

#[inline(never)]
fn rgb_flip(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i * 3] = a[i * 3 + 2];
        d[i * 3 + 1] = a[i * 3 + 1];
        d[i * 3 + 2] = a[i * 3];
    }
}

#[inline(never)]
fn rgba_drop(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i * 3] = a[i * 4];
        d[i * 3 + 1] = a[i * 4 + 1];
        d[i * 3 + 2] = a[i * 4 + 2];
    }
}

#[inline(never)]
fn alpha_channel(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i * 4 + 3];
    }
}

#[inline(never)]
fn mirror_uv(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i * 2] = a[32766 - i * 2];
        d[i * 2 + 1] = a[32767 - i * 2];
    }
}

#[inline(never)]
fn transpose128(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[(i & 127) * 128 + (i >> 7)] = a[i];
    }
}

#[inline(never)]
fn transpose4(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let base = i * 4;
        let j = (i & 16380) * 4 + (i & 3);
        d[base] = a[j];
        d[base + 1] = a[j + 4];
        d[base + 2] = a[j + 8];
        d[base + 3] = a[j + 12];
    }
}

#[inline(never)]
fn q15_iq_power(a: &[i16], d: &mut [u32]) {
    for i in 0usize..d.len() {
        let re: i32 = a[2 * i] as i32;
        let im: i32 = a[2 * i + 1] as i32;
        d[i] = ((re * re) as u32) + ((im * im) as u32);
    }
}

#[inline(never)]
fn haar_pair(a: &[u8], d: &mut [i16]) {
    for i in 0usize..16384 {
        let left: i32 = a[2 * i] as i32;
        let right: i32 = a[2 * i + 1] as i32;
        d[i] = ((left + right) >> 1) as i16;
        d[16384 + i] = (left - right) as i16;
    }
}

#[inline(never)]
fn hadamard4(a: &[u8], d: &mut [i16]) {
    for i in 0usize..16384 {
        let u: i32 = a[4 * i] as i32;
        let v: i32 = a[4 * i + 1] as i32;
        let w: i32 = a[4 * i + 2] as i32;
        let t: i32 = a[4 * i + 3] as i32;
        d[4 * i] = (u + v + w + t) as i16;
        d[4 * i + 1] = (u - v + w - t) as i16;
        d[4 * i + 2] = (u + v - w - t) as i16;
        d[4 * i + 3] = (u - v - w + t) as i16;
    }
}

#[inline(never)]
fn complex_mul(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let u: i32 = a[2 * i] as i32;
        let v: i32 = a[2 * i + 1] as i32;
        let w: i32 = b[2 * i] as i32;
        let t: i32 = b[2 * i + 1] as i32;
        d[2 * i] = clamp16(((u * w) >> 15) - ((v * t) >> 15));
        d[2 * i + 1] = clamp16(((v * w) >> 15) + ((u * t) >> 15));
    }
}

#[inline(never)]
fn mid_side(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x + y) >> 1) as i16;
        d[i + 16384] = (x - y) as i16;
    }
}

#[inline(never)]
fn rotate_q14(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[2 * i] = ((15137 * x - 6270 * y + 8192) >> 14) as i16;
        d[2 * i + 1] = ((6270 * x + 15137 * y + 8192) >> 14) as i16;
    }
}

#[inline(never)]
fn fir4(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let u: i32 = a[i] as i32;
        let v: i32 = a[i + 1] as i32;
        let w: i32 = a[i + 2] as i32;
        let t: i32 = a[i + 3] as i32;
        d[i] = clip((9 * (v + w) - u - t + 8) >> 4);
    }
}

#[inline(never)]
fn fir6(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let u: i32 = a[i] as i32;
        let v: i32 = a[i + 1] as i32;
        let w: i32 = a[i + 2] as i32;
        let t: i32 = a[i + 3] as i32;
        let j: i32 = a[i + 4] as i32;
        let k: i32 = a[i + 5] as i32;
        d[i] = clip((u - 5 * v + 20 * w + 20 * t - 5 * j + k + 16) >> 5);
    }
}

#[inline(never)]
fn q15_decimate(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let u: i32 = a[i * 2 + 0] as i32;
        let v: i32 = a[i * 2 + 1] as i32;
        let w: i32 = a[i * 2 + 2] as i32;
        let t: i32 = a[i * 2 + 3] as i32;
        d[i] = ((u + 3 * v + 3 * w + t + 4) >> 3) as i16;
    }
}

#[inline(never)]
fn box_2x2(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 258 + (i & 127) * 2;
        let u: i32 = a[pos + 0] as i32;
        let v: i32 = a[pos + 1] as i32;
        let w: i32 = a[pos + 258] as i32;
        let t: i32 = a[pos + 259] as i32;
        d[i] = ((u + v + w + t + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn maxpool_2x2(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 258 + (i & 127) * 2;
        let u: i32 = a[pos + 0] as i32;
        let v: i32 = a[pos + 1] as i32;
        let w: i32 = a[pos + 258] as i32;
        let t: i32 = a[pos + 259] as i32;
        d[i] = (high(high(u, v), high(w, t))) as u8;
    }
}

#[inline(never)]
fn sobel_x(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 258 + (i & 127) * 1;
        let u: i32 = a[pos + 0] as i32;
        let v: i32 = a[pos + 2] as i32;
        let w: i32 = a[pos + 258] as i32;
        let t: i32 = a[pos + 260] as i32;
        let j: i32 = a[pos + 516] as i32;
        let k: i32 = a[pos + 518] as i32;
        d[i] = (v - u + 2 * (t - w) + k - j) as i16;
    }
}

#[inline(never)]
fn laplace(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 258 + (i & 127) * 1;
        let u: i32 = a[pos + 1] as i32;
        let v: i32 = a[pos + 258] as i32;
        let w: i32 = a[pos + 259] as i32;
        let t: i32 = a[pos + 260] as i32;
        let j: i32 = a[pos + 517] as i32;
        d[i] = (4 * w - u - v - t - j) as i16;
    }
}

#[inline(never)]
fn gaussian3(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 258 + (i & 127) * 1;
        let u: i32 = a[pos + 0] as i32;
        let v: i32 = a[pos + 1] as i32;
        let w: i32 = a[pos + 2] as i32;
        let t: i32 = a[pos + 258] as i32;
        let j: i32 = a[pos + 259] as i32;
        let k: i32 = a[pos + 260] as i32;
        let m: i32 = a[pos + 516] as i32;
        let o: i32 = a[pos + 517] as i32;
        let p: i32 = a[pos + 518] as i32;
        d[i] = ((u + 2 * v + w + 2 * t + 4 * j + 2 * k + m + 2 * o + p + 8) >> 4) as u8;
    }
}

#[inline(never)]
fn unsharp(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let u: i32 = a[i] as i32;
        let v: i32 = a[i + 1] as i32;
        let w: i32 = a[i + 2] as i32;
        d[i] = clip((6 * v - u - w + 2) >> 2);
    }
}

#[inline(never)]
fn edge_vote(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let u: i32 = a[i] as i32;
        let v: i32 = a[i + 1] as i32;
        let w: i32 = a[i + 2] as i32;
        d[i] = ((if v > u {
            2i32
        } else if v == u {
            1i32
        } else {
            0i32
        }) + (if v > w {
            2i32
        } else if v == w {
            1i32
        } else {
            0i32
        })) as u8;
    }
}

#[inline(never)]
fn vertical_interp(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 257 + (i & 127) * 1;
        let u: i32 = a[pos + 0] as i32;
        let v: i32 = a[pos + 257] as i32;
        d[i] = ((u + v + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn sad(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let term: i32 = mag(x - y);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn ssd(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let term: i32 = (x - y) * (x - y);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn sad_i16(a: &[i16], b: &[i16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let term: i32 = mag(x - y);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn motion_sad(a: &[u8], b: &[u8], c: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let term: i32 = mag(x - ((y + z + 1) >> 1));
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn masked_sad(a: &[u8], b: &[u8], c: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let term: i32 = if c[i] > 127 { mag(x - y) } else { 0i32 };
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn q15_energy(a: &[i16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let term: i32 = x * x;
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn q15_lag(a: &[i16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let lag: i32 = a[i + 7] as i32;
        let term: i32 = x * lag;
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn black_count(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let term: i32 = if x <= 16 { 1i32 } else { 0i32 };
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn band_count(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let term: i32 = if x >= 55 && x < 166 { 1i32 } else { 0i32 };
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn q4_dot(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let lo_byte: i32 = b[2 * i] as i32;
        let hi_byte: i32 = b[2 * i + 1] as i32;
        let term: i32 = ((x & 15) - 8) * (lo_byte - 128) + ((x >> 4) - 8) * (hi_byte - 128);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn bit_intersection(a: &[u32], b: &[u32]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let term: i32 = ((a[i] & b[i]).count_ones()) as i32;
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn q4_unpack(a: &[u8], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        d[2 * i] = ((x & 15) - 8) as i16;
        d[2 * i + 1] = ((x >> 4) - 8) as i16;
    }
}

#[inline(never)]
fn pack_nibbles(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = (a[2 * i] & 15) | ((a[2 * i + 1] & 15) << 4);
    }
}

#[inline(never)]
fn unpack_10x3(a: &[u32], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let bits = a[i];
        d[3 * i] = (bits & 1023) as i16;
        d[3 * i + 1] = ((bits >> 10) & 1023) as i16;
        d[3 * i + 2] = ((bits >> 20) & 1023) as i16;
    }
}

#[inline(never)]
fn pack_10x3(a: &[i16], d: &mut [u32]) {
    for i in 0usize..d.len() {
        let u: i32 = a[3 * i] as i32;
        let v: i32 = a[3 * i + 1] as i32;
        let w: i32 = a[3 * i + 2] as i32;
        d[i] = ((u & 1023) | ((v & 1023) << 10) | ((w & 1023) << 20)) as u32;
    }
}

#[inline(never)]
fn rgb565(a: &[u8], b: &[u8], c: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = (((x & 248) << 8) | ((y & 252) << 3) | (z >> 3)) as i16;
    }
}

#[inline(never)]
fn rgb565_red(a: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let red = (x >> 11) & 31;
        d[i] = ((red << 3) | (red >> 2)) as u8;
    }
}

#[inline(never)]
fn byte_lut(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let idx: usize = a[i] as usize;
        d[i] = b[idx];
    }
}

#[inline(never)]
fn nibble_class(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let l: usize = (a[i] & 15) as usize;
        let h: usize = (a[i] >> 4) as usize;
        d[i] = b[l] & c[h];
    }
}

#[inline(never)]
fn q4_codebook(a: &[u8], b: &[i16], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let l: usize = (a[i] & 15) as usize;
        let h: usize = (a[i] >> 4) as usize;
        d[2 * i] = b[l];
        d[2 * i + 1] = b[h];
    }
}

#[inline(never)]
fn mask_merge(a: &[u32], b: &[u32], c: &[u32], d: &mut [u32]) {
    for i in 0usize..d.len() {
        d[i] = (a[i] & b[i]) | (c[i] & (b[i] ^ 4294967295));
    }
}

#[inline(never)]
fn compare_mask(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = if a[i] >= b[i] { 255u8 } else { 0u8 };
    }
}

#[inline(never)]
fn movemask8(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = ((a[i * 8 + 0] >> 7) << 0)
            | ((a[i * 8 + 1] >> 7) << 1)
            | ((a[i * 8 + 2] >> 7) << 2)
            | ((a[i * 8 + 3] >> 7) << 3)
            | ((a[i * 8 + 4] >> 7) << 4)
            | ((a[i * 8 + 5] >> 7) << 5)
            | ((a[i * 8 + 6] >> 7) << 6)
            | ((a[i * 8 + 7] >> 7) << 7);
    }
}

#[inline(never)]
fn compress_bytes(a: &[u8], b: &[u8], d: &mut [u8]) {
    let mut k = 0usize;
    for i in 0usize..d.len() {
        if b[i] >= 128 {
            d[k] = a[i];
            k += 1;
        }
    }
}

#[inline(never)]
fn mask_indices(a: &[u8], d: &mut [u32]) {
    let mut k = 0usize;
    for i in 0usize..d.len() {
        if a[i] < 32 {
            d[k] = (i) as u32;
            k += 1;
        }
    }
}

#[inline(never)]
fn prefix_i16(a: &[i16], d: &mut [u32]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        state += x;
        d[i] = (state) as u32;
    }
}

#[inline(never)]
fn iir_q15(a: &[i16], d: &mut [i16]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        state = (state * 13 + x * 3 + 8) >> 4;
        d[i] = (state) as i16;
    }
}

#[inline(never)]
fn biquad(a: &[i16], d: &mut [i16]) {
    let mut prev = 0i32;
    let mut older = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let val = (x * 5 + prev * 6 - older * 2 + 8) >> 4;
        older = prev;
        prev = val;
        d[i] = (val) as i16;
    }
}

#[inline(never)]
fn lpc_residual(a: &[i16], d: &mut [u32]) {
    let mut prev = 0i32;
    let mut older = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = (x - 2 * prev + older) as u32;
        older = prev;
        prev = x;
    }
}

#[inline(never)]
fn delta_reconstruct(a: &[u8], d: &mut [u8]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        state = (state + x) & 255;
        d[i] = (state) as u8;
    }
}

#[inline(never)]
fn sliding_sum(a: &[u8], d: &mut [i16]) {
    let mut state = 0i32;
    for j in 0usize..16 {
        let first: i32 = a[j] as i32;
        state += first;
    }
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let tail: i32 = a[i + 16] as i32;
        state += tail - x;
        d[i] = (state) as i16;
    }
}

#[inline(never)]
fn weighted_prefix(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    let mut state = 1i32;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        state += x;
        acc += (state) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn mask_parity(a: &[u8], d: &mut [u8]) {
    let mut state = 0u8;
    for i in 0usize..d.len() {
        state = state ^ (a[i] & 1);
        d[i] = state;
    }
}

#[inline(never)]
fn histogram(a: &[u8], d: &mut [u32]) {
    for i in 0usize..a.len() {
        let idx: usize = a[i] as usize;
        d[idx] = d[idx] + 1;
    }
}

#[inline(never)]
fn blend_grainmerge(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(x + y - 128);
    }
}

#[inline(never)]
fn blend_and(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i] & b[i];
    }
}

#[inline(never)]
fn blend_average(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x + y) >> 1) as u8;
    }
}

#[inline(never)]
fn blend_darken(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (low(x, y)) as u8;
    }
}

#[inline(never)]
fn blend_grainextract(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(x - y + 128);
    }
}

#[inline(never)]
fn blend_hardmix(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = if x + y < 255 { 0u8 } else { 255u8 };
    }
}

#[inline(never)]
fn blend_lighten(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (high(x, y)) as u8;
    }
}

#[inline(never)]
fn blend_multiply(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (x * y / 255) as u8;
    }
}

#[inline(never)]
fn blend_or(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i] | b[i];
    }
}

#[inline(never)]
fn blend_phoenix(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (255 - mag(x - y)) as u8;
    }
}

#[inline(never)]
fn blend_xor(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i] ^ b[i];
    }
}

#[inline(never)]
fn blend_extremity(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (mag(255 - x - y)) as u8;
    }
}

#[inline(never)]
fn blend_negation(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (255 - mag(255 - x - y)) as u8;
    }
}

#[inline(never)]
fn sat_add_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip_wide(x + y);
    }
}

#[inline(never)]
fn blend_grainmerge_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip_wide(x + y - 32768);
    }
}

#[inline(never)]
fn blend_and_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = a[i] & b[i];
    }
}

#[inline(never)]
fn blend_average_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x + y) >> 1) as u16;
    }
}

#[inline(never)]
fn blend_darken_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (low(x, y)) as u16;
    }
}

#[inline(never)]
fn blend_grainextract_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip_wide(x - y + 32768);
    }
}

#[inline(never)]
fn abs_diff_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (mag(x - y)) as u16;
    }
}

#[inline(never)]
fn blend_extremity_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (mag(65535 - x - y)) as u16;
    }
}

#[inline(never)]
fn blend_negation_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (65535 - mag(65535 - x - y)) as u16;
    }
}

#[inline(never)]
fn blend_lighten_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (high(x, y)) as u16;
    }
}

#[inline(never)]
fn blend_or_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = a[i] | b[i];
    }
}

#[inline(never)]
fn blend_phoenix_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (65535 - mag(x - y)) as u16;
    }
}

#[inline(never)]
fn sat_sub_wide(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip_wide(x - y);
    }
}

#[inline(never)]
fn clear_coefficients(a: &[i16], d: &mut [i16]) {
    for i in 0usize..a.len() {
        d[i] = 0i16;
    }
}

#[inline(never)]
fn fill_plane(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[0];
    }
}

#[inline(never)]
fn swap_words(a: &[u32], d: &mut [u32]) {
    for i in 0usize..d.len() {
        d[i] = ((a[i] & 255) << 24) | ((a[i] & 65280) << 8) | ((a[i] >> 8) & 65280) | (a[i] >> 24);
    }
}

#[inline(never)]
fn swap_halves(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = (a[i] >> 8) | ((a[i] & 255) << 8);
    }
}

#[inline(never)]
fn round_dequant(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((x + 8) >> 4) as i16;
    }
}

#[inline(never)]
fn clip_signed(a: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clip(x);
    }
}

#[inline(never)]
fn bias_signed(a: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clip(x + 128);
    }
}

#[inline(never)]
fn unpack_pixels(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = (x) as i16;
    }
}

#[inline(never)]
fn pixel_delta(a: &[u8], b: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (x - y) as i16;
    }
}

#[inline(never)]
fn add_bytes(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (x + y) as u8;
    }
}

#[inline(never)]
fn subtract_bytes(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (x - y) as u8;
    }
}

#[inline(never)]
fn add_ten_bit(a: &[u16], b: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x + y) & 1023) as u16;
    }
}

#[inline(never)]
fn basis_add(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = (x + ((y * 29 + 64) >> 7)) as i16;
    }
}

#[inline(never)]
fn overlap_weight(a: &[u8], b: &[u8], c: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = (z + (x - 128) * y) as i16;
    }
}

#[inline(never)]
fn shrink_coefficients(a: &[i16], b: &[i16], d: &mut [u32]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let amp = mag(x);
        let left = high(0, amp - (y & 255));
        d[i] = (if x < 0 { -left } else { left }) as u32;
        d[i + 16384] = d[i + 16384].wrapping_add(amp as u32);
    }
}

#[inline(never)]
fn pixel_sum(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let term: i32 = x;
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn pixel_norm(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let term: i32 = x * x;
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn sad_unsigned16(a: &[u16], b: &[u16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let term: i32 = mag(x - y);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn field_curvature(a: &[u8], b: &[u8], c: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let term: i32 = mag(x + z - 2 * y);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn comb_metric(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let next_a: i32 = a[i + 128] as i32;
        let next_b: i32 = b[i + 128] as i32;
        let term: i32 = mag(2 * x - y - next_b) + mag(2 * next_b - x - next_a);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn field_variation(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let other: i32 = a[i + 128] as i32;
        let term: i32 = 4 * mag(x - other);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn mixed_ssd(a: &[u8], b: &[i16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let signed = x - 128;
        let term: i32 = (signed - y) * (signed - y);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn band_offset(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let k: usize = (a[i] >> 3) as usize;
        let off: i32 = b[k] as i32;
        d[i] = clip(x + ((off & 15) - 8));
    }
}

#[inline(never)]
fn edge_offset(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let mid: i32 = a[i + 1] as i32;
        let right: i32 = a[i + 2] as i32;
        let l = if mid > x {
            2usize
        } else if mid == x {
            1usize
        } else {
            0usize
        };
        let h = if mid > right {
            2usize
        } else if mid == right {
            1usize
        } else {
            0usize
        };
        let bias: i32 = b[l + h] as i32;
        d[i] = clip(mid + ((bias & 15) - 8));
    }
}

#[inline(never)]
fn reverse_bytes(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[16383 - i];
    }
}

#[inline(never)]
fn contrast(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clip(((x * 305) >> 8) - 27);
    }
}

#[inline(never)]
fn out_of_range(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let v = if i < 16320 { 16 + (x % 220) } else { x };
        if v < 16 || v > 235 {
            acc = 1;
            break;
        }
    }
    (acc) as u64
}

#[inline(never)]
fn alpha_kind(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let alpha = if i < 16320 { 255i32 } else { y };
        if x > alpha {
            acc = 2;
            break;
        }
        if alpha != 255 {
            acc = 1;
        }
    }
    (acc) as u64
}

#[inline(never)]
fn pad_edges(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let col = i & 127;
        let pos = if col < 8 {
            8usize
        } else if col > 119 {
            119usize
        } else {
            col
        };
        d[i] = a[(i & 16256) + pos];
    }
}

#[inline(never)]
fn emulate_edge(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let col = i & 127;
        let r = i >> 7;
        let cx = if col < 5 { 0usize } else { col - 5 };
        let cy = if r < 3 { 0usize } else { r - 3 };
        d[i] = a[cy * 128 + cx];
    }
}

#[inline(never)]
fn encode_median_256(a: &[u8], b: &[u8], d: &mut [u8]) {
    let mut prev = 0i32;
    let mut older = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let slope = (prev + x - older) & 255;
        let prediction = high(low(prev, x), low(high(prev, x), slope));
        older = x;
        prev = y;
        d[i] = ((y - prediction) & 255) as u8;
    }
}

#[inline(never)]
fn decode_median_256(a: &[u8], b: &[u8], d: &mut [u8]) {
    let mut prev = 0i32;
    let mut older = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let slope = (prev + x - older) & 255;
        let prediction = high(low(prev, x), low(high(prev, x), slope));
        older = x;
        prev = (prediction + y) & 255;
        d[i] = (prev) as u8;
    }
}

#[inline(never)]
fn encode_median_1024(a: &[u16], b: &[u16], d: &mut [u16]) {
    let mut prev = 0i32;
    let mut older = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let slope = (prev + x - older) & 1023;
        let prediction = high(low(prev, x), low(high(prev, x), slope));
        older = x;
        prev = y;
        d[i] = ((y - prediction) & 1023) as u16;
    }
}

#[inline(never)]
fn decode_median_1024(a: &[u16], b: &[u16], d: &mut [u16]) {
    let mut prev = 0i32;
    let mut older = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let slope = (prev + x - older) & 1023;
        let prediction = high(low(prev, x), low(high(prev, x), slope));
        older = x;
        prev = (prediction + y) & 1023;
        d[i] = (prev) as u16;
    }
}

#[inline(never)]
fn left_ten_bit(a: &[u16], d: &mut [u16]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        state = (state + x) & 1023;
        d[i] = (state) as u16;
    }
}

#[inline(never)]
fn restore_gradient(a: &[u8], b: &[u8], d: &mut [u8]) {
    let mut state = 0i32;
    let mut prev = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        state = (state + x + y - prev) & 255;
        prev = x;
        d[i] = (state) as u8;
    }
}

#[inline(never)]
fn left_delta(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let next_byte: i32 = a[i + 1] as i32;
        d[i] = (next_byte - x) as u8;
    }
}

#[inline(never)]
fn zip_halves(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[16384 + i];
    }
}

#[inline(never)]
fn biased_prefix(a: &[u8], d: &mut [u8]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        state = (state + x - 128) & 255;
        d[i] = (state) as u8;
    }
}

#[inline(never)]
fn paeth(a: &[u8], b: &[u8], d: &mut [u8]) {
    let mut state = 0i32;
    let mut prev = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let dl = mag(x - prev);
        let dt = mag(state - prev);
        let dc = mag(state + x - 2 * prev);
        let pred = if dl <= dt && dl <= dc {
            state
        } else if dt <= dc {
            x
        } else {
            prev
        };
        state = (pred + y) & 255;
        prev = x;
        d[i] = (state) as u8;
    }
}

#[inline(never)]
fn four_prefixes(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let back = if i < 4 { 0u8 } else { d[i - 4] };
        let p0: i32 = (back) as i32;
        d[i] = (p0 + x) as u8;
    }
}

#[inline(never)]
fn restore_green_8(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let delta = y - 128;
        d[i] = ((x + delta) & 255) as u8;
        d[i + 16384] = ((z + delta) & 255) as u8;
    }
}

#[inline(never)]
fn restore_green_10(a: &[u16], b: &[u16], c: &[u16], d: &mut [u16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let delta = y - 512;
        d[i] = ((x + delta) & 1023) as u16;
        d[i + 16384] = ((z + delta) & 1023) as u16;
    }
}

#[inline(never)]
fn copy_plane(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i];
    }
}

#[inline(never)]
fn load_quads(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i] = a[4 * i];
        d[i + 16384] = a[4 * i + 1];
        d[i + 32768] = a[4 * i + 2];
        d[i + 49152] = a[4 * i + 3];
    }
}

#[inline(never)]
fn store_quads(a: &[u8], b: &[u8], c: &[u8], e: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        d[4 * i] = a[i];
        d[4 * i + 1] = b[i];
        d[4 * i + 2] = c[i];
        d[4 * i + 3] = e[i];
    }
}

#[inline(never)]
fn unpack_flags(a: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        d[i * 8 + 0] = (a[i] >> 7) & 1;
        d[i * 8 + 1] = (a[i] >> 6) & 1;
        d[i * 8 + 2] = (a[i] >> 5) & 1;
        d[i * 8 + 3] = (a[i] >> 4) & 1;
        d[i * 8 + 4] = (a[i] >> 3) & 1;
        d[i * 8 + 5] = (a[i] >> 2) & 1;
        d[i * 8 + 6] = (a[i] >> 1) & 1;
        d[i * 8 + 7] = (a[i] >> 0) & 1;
    }
}

#[inline(never)]
fn pack_flags(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = ((a[i * 8 + 0] & 1) << 7)
            | ((a[i * 8 + 1] & 1) << 6)
            | ((a[i * 8 + 2] & 1) << 5)
            | ((a[i * 8 + 3] & 1) << 4)
            | ((a[i * 8 + 4] & 1) << 3)
            | ((a[i * 8 + 5] & 1) << 2)
            | ((a[i * 8 + 6] & 1) << 1)
            | ((a[i * 8 + 7] & 1) << 0);
    }
}

#[inline(never)]
fn replicate_bit(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = if a[i] & 1 == 0 { 0u8 } else { 255u8 };
    }
}

#[inline(never)]
fn replicate_pair(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((x & 3) * 85) as u8;
    }
}

#[inline(never)]
fn replicate_quad(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((x & 15) * 17) as u8;
    }
}

#[inline(never)]
fn narrow_byte(a: &[u16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i] as u8;
    }
}

#[inline(never)]
fn widen_half(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = a[i].into();
    }
}

#[inline(never)]
fn widen_word(a: &[u16], d: &mut [u32]) {
    for i in 0usize..d.len() {
        d[i] = a[i].into();
    }
}

#[inline(never)]
fn byte_to_float(a: &[u8], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = f32::from(a[i]);
    }
}

#[inline(never)]
fn float_scale(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * 0.75f32;
    }
}

#[inline(never)]
fn float_offset(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = a[i] + 0.375f32;
    }
}

#[inline(never)]
fn left_align(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = (a[i] & 1023) << 6;
    }
}

#[inline(never)]
fn right_align(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = a[i] >> 6;
    }
}

#[inline(never)]
fn tile_dither(a: &[u16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let idx = ((i >> 7) & 7) * 8 + (i & 7);
        let noise: i32 = b[idx] as i32;
        d[i] = clip((x + (noise & 63)) >> 6);
    }
}

#[inline(never)]
fn colour_cube(a: &[u8], b: &[u8], c: &[u8], e: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let idx: usize = (a[i] >> 4) as usize;
        let green: usize = (b[i] >> 4) as usize;
        let blue: usize = (c[i] >> 4) as usize;
        d[i] = e[(idx << 8) | (green << 4) | blue];
    }
}

#[inline(never)]
fn horizontal_fir(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let u: i32 = a[i + 1] as i32;
        let v: i32 = a[i + 2] as i32;
        d[i] = ((x + 2 * u + v + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn vertical_fir(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let u: i32 = a[i + 128] as i32;
        let v: i32 = a[i + 256] as i32;
        d[i] = ((x + 2 * u + v + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn permute_2103(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 2];
        d[4 * i + 1] = a[4 * i + 1];
        d[4 * i + 2] = a[4 * i];
        d[4 * i + 3] = a[4 * i + 3];
    }
}

#[inline(never)]
fn permute_0321(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i];
        d[4 * i + 1] = a[4 * i + 3];
        d[4 * i + 2] = a[4 * i + 2];
        d[4 * i + 3] = a[4 * i + 1];
    }
}

#[inline(never)]
fn permute_1230(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 1];
        d[4 * i + 1] = a[4 * i + 2];
        d[4 * i + 2] = a[4 * i + 3];
        d[4 * i + 3] = a[4 * i];
    }
}

#[inline(never)]
fn permute_3012(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 3];
        d[4 * i + 1] = a[4 * i];
        d[4 * i + 2] = a[4 * i + 1];
        d[4 * i + 3] = a[4 * i + 2];
    }
}

#[inline(never)]
fn permute_3210(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 3];
        d[4 * i + 1] = a[4 * i + 2];
        d[4 * i + 2] = a[4 * i + 1];
        d[4 * i + 3] = a[4 * i];
    }
}

#[inline(never)]
fn permute_3102(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 3];
        d[4 * i + 1] = a[4 * i + 1];
        d[4 * i + 2] = a[4 * i];
        d[4 * i + 3] = a[4 * i + 2];
    }
}

#[inline(never)]
fn permute_2013(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 2];
        d[4 * i + 1] = a[4 * i];
        d[4 * i + 2] = a[4 * i + 1];
        d[4 * i + 3] = a[4 * i + 3];
    }
}

#[inline(never)]
fn permute_1203(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 1];
        d[4 * i + 1] = a[4 * i + 2];
        d[4 * i + 2] = a[4 * i];
        d[4 * i + 3] = a[4 * i + 3];
    }
}

#[inline(never)]
fn permute_2130(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[4 * i] = a[4 * i + 2];
        d[4 * i + 1] = a[4 * i + 1];
        d[4 * i + 2] = a[4 * i + 3];
        d[4 * i + 3] = a[4 * i];
    }
}

#[inline(never)]
fn drop_and_swap(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i * 3] = a[i * 4 + 2];
        d[i * 3 + 1] = a[i * 4 + 1];
        d[i * 3 + 2] = a[i * 4];
    }
}

#[inline(never)]
fn expand_and_swap(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        d[i * 4] = a[i * 3 + 2];
        d[i * 4 + 1] = a[i * 3 + 1];
        d[i * 4 + 2] = a[i * 3];
        d[i * 4 + 3] = 255;
    }
}

#[inline(never)]
fn product_f32(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * b[i];
    }
}

#[inline(never)]
fn gain_f32(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * 0.75f32;
    }
}

#[inline(never)]
fn gain_add_f32(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = b[i] + a[i] * 0.75f32;
    }
}

#[inline(never)]
fn dot_f32(a: &[f32], b: &[f32]) -> u64 {
    let mut acc = 0.0f32;
    for i in 0usize..a.len() {
        acc += a[i] * b[i];
    }
    acc.to_bits() as u64
}

#[inline(never)]
fn complex_accumulate_f32(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = 2 * i;
        d[j] = c[j] + (a[j] * b[j] - a[j + 1] * b[j + 1]);
        d[j + 1] = c[j + 1] + (a[j + 1] * b[j] + a[j] * b[j + 1]);
    }
}

#[inline(never)]
fn fft_stage_f32(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = 2 * i;
        let re = b[j] * c[j] - b[j + 1] * c[j + 1];
        let im = b[j + 1] * c[j] + b[j] * c[j + 1];
        d[j] = a[j] + re;
        d[j + 1] = a[j + 1] + im;
        d[32768 + j] = a[j] - re;
        d[32769 + j] = a[j + 1] - im;
    }
}

#[inline(never)]
fn product_f64(a: &[f64], b: &[f64], d: &mut [f64]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * b[i];
    }
}

#[inline(never)]
fn gain_f64(a: &[f64], d: &mut [f64]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * 0.75f64;
    }
}

#[inline(never)]
fn gain_add_f64(a: &[f64], b: &[f64], d: &mut [f64]) {
    for i in 0usize..d.len() {
        d[i] = b[i] + a[i] * 0.75f64;
    }
}

#[inline(never)]
fn dot_f64(a: &[f64], b: &[f64]) -> u64 {
    let mut acc = 0.0f64;
    for i in 0usize..a.len() {
        acc += a[i] * b[i];
    }
    acc.to_bits()
}

#[inline(never)]
fn complex_accumulate_f64(a: &[f64], b: &[f64], c: &[f64], d: &mut [f64]) {
    for i in 0usize..16384 {
        let j = 2 * i;
        d[j] = c[j] + (a[j] * b[j] - a[j + 1] * b[j + 1]);
        d[j + 1] = c[j + 1] + (a[j + 1] * b[j] + a[j] * b[j + 1]);
    }
}

#[inline(never)]
fn fft_stage_f64(a: &[f64], b: &[f64], c: &[f64], d: &mut [f64]) {
    for i in 0usize..16384 {
        let j = 2 * i;
        let re = b[j] * c[j] - b[j + 1] * c[j + 1];
        let im = b[j + 1] * c[j] + b[j] * c[j + 1];
        d[j] = a[j] + re;
        d[j + 1] = a[j + 1] + im;
        d[32768 + j] = a[j] - re;
        d[32769 + j] = a[j + 1] - im;
    }
}

#[inline(never)]
fn mul_add_f32(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * b[i] + c[i];
    }
}

#[inline(never)]
fn reverse_product(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * b[16383 - i];
    }
}

#[inline(never)]
fn fold_window(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        let j = 16383 - i;
        let u = c[i];
        let v = c[32767 - i];
        d[i] = a[i] * v - b[j] * u;
        d[32767 - i] = a[i] * u + b[j] * v;
    }
}

#[inline(never)]
fn float_butterfly(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        d[i] = a[i] + b[i];
        d[i + 16384] = a[i] - b[i];
    }
}

#[inline(never)]
fn cosine_rotation(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = 2 * i;
        d[i] = a[j] * b[j] + a[j + 1] * b[j + 1];
        d[32767 - i] = a[j] * b[j + 1] - a[j + 1] * b[j];
    }
}

#[inline(never)]
fn clip_word(a: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        d[i] = high(-8388608, low(8388607, a[i]));
    }
}

#[inline(never)]
fn clip_float(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = f32::min(0.75f32, f32::max(-0.75f32, a[i]));
    }
}

#[inline(never)]
fn power_three_quarters(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let amp = f32::abs(a[i]);
        d[i] = f32::sqrt(amp * f32::sqrt(amp));
    }
}

#[inline(never)]
fn signed_bands(a: &[f32], b: &[f32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let v = to_signed(f32::min(8191.0f32, f32::abs(a[i]) * 12000.0f32 + 0.4054f32));
        d[i] = if b[i] > 0.0f32 { v } else { -v };
    }
}

#[inline(never)]
fn fixed24(a: &[f32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        d[i] = to_signed(f32::round_ties_even(a[i] * 8388608.0f32));
    }
}

#[inline(never)]
fn float_to_pcm(a: &[f32], d: &mut [i16]) {
    for i in 0usize..d.len() {
        d[i] = clamp16(to_signed(f32::round_ties_even(a[i] * 32768.0f32)));
    }
}

#[inline(never)]
fn exponent_min(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut best = a[i];
        for j in 1usize..6 {
            let val = a[i + 16384 * j];
            if val < best {
                best = val;
            }
        }
        d[i] = best;
    }
}

#[inline(never)]
fn exponent_count(a: &[i32], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let val: u32 = (mag(a[i] >> 8)) as u32;
        d[i] = (u32::leading_zeros(val) - 8) as u8;
    }
}

#[inline(never)]
fn mantissa_bits(a: &[u8], b: &[u8], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let j = 16 * i;
        let v1: i32 = a[j + 1] as i32;
        let v2: i32 = a[j + 2] as i32;
        let v3: i32 = a[j + 3] as i32;
        let v4: i32 = a[j + 4] as i32;
        let mut sum = v1 / 3 * 5 + v2 / 3 * 7 + v3 * 3 + v4 / 2 * 7;
        for k in 5usize..16 {
            let cnt: i32 = a[j + k] as i32;
            let bits: i32 = b[k] as i32;
            sum += cnt * bits;
        }
        d[i] = sum;
    }
}

#[inline(never)]
fn stereo_energy_i32(a: &[i32], b: &[i32], d: &mut [i64]) {
    for i in 0usize..16384 {
        let mut ll = 0i64;
        let mut rr = 0i64;
        let mut plus = 0i64;
        let mut minus = 0i64;
        for j in i * 4..i * 4 + 4 {
            let l: i64 = (a[j] >> 12) as i64;
            let r: i64 = (b[j] >> 12) as i64;
            ll += l * l;
            rr += r * r;
            plus += (l + r) * (l + r);
            minus += (l - r) * (l - r);
        }
        d[4 * i] = ll;
        d[4 * i + 1] = rr;
        d[4 * i + 2] = plus;
        d[4 * i + 3] = minus;
    }
}

#[inline(never)]
fn stereo_energy_f32(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let mut ll = 0.0f32;
        let mut rr = 0.0f32;
        let mut plus = 0.0f32;
        let mut minus = 0.0f32;
        for j in i * 4..i * 4 + 4 {
            let l = a[j];
            let r = b[j];
            ll += l * l;
            rr += r * r;
            plus += (l + r) * (l + r);
            minus += (l - r) * (l - r);
        }
        d[4 * i] = ll;
        d[4 * i + 1] = rr;
        d[4 * i + 2] = plus;
        d[4 * i + 3] = minus;
    }
}

#[inline(never)]
fn uncouple(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        let value = if a[i] > 0.0f32 { b[i] } else { -b[i] };
        let test = b[i] > 0.0f32;
        d[i] = if test { a[i] } else { a[i] + value };
        d[i + 16384] = if test { a[i] - value } else { a[i] };
    }
}

#[inline(never)]
fn deemphasis(a: &[f32], d: &mut [f32]) {
    let mut state = 0.0f32;
    for i in 0usize..d.len() {
        state = a[i] + state * 0.85f32;
        d[i] = state;
    }
}

#[inline(never)]
fn comb_delay_15(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let j = i + 2;
        let first = if j < 15 { 0.0f32 } else { d[j - 15] };
        let second = if j < 16 { 0.0f32 } else { d[j - 16] };
        let third = if j < 17 { 0.0f32 } else { d[j - 17] };
        let fourth = if j < 18 { 0.0f32 } else { d[j - 18] };
        let fifth = if j < 19 { 0.0f32 } else { d[j - 19] };
        d[i] = a[i] + (third * 0.4f32 + (second + fourth) * 0.1f32 + (first + fifth) * 0.05f32);
    }
}

#[inline(never)]
fn comb_delay_512(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let j = i + 2;
        let first = if j < 512 { 0.0f32 } else { d[j - 512] };
        let second = if j < 513 { 0.0f32 } else { d[j - 513] };
        let third = if j < 514 { 0.0f32 } else { d[j - 514] };
        let fourth = if j < 515 { 0.0f32 } else { d[j - 515] };
        let fifth = if j < 516 { 0.0f32 } else { d[j - 516] };
        d[i] = a[i] + (third * 0.4f32 + (second + fourth) * 0.1f32 + (first + fifth) * 0.05f32);
    }
}

#[inline(never)]
fn comb_delay_1022(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let j = i + 2;
        let first = if j < 1022 { 0.0f32 } else { d[j - 1022] };
        let second = if j < 1023 { 0.0f32 } else { d[j - 1023] };
        let third = if j < 1024 { 0.0f32 } else { d[j - 1024] };
        let fourth = if j < 1025 { 0.0f32 } else { d[j - 1025] };
        let fifth = if j < 1026 { 0.0f32 } else { d[j - 1026] };
        d[i] = a[i] + (third * 0.4f32 + (second + fourth) * 0.1f32 + (first + fifth) * 0.05f32);
    }
}

#[inline(never)]
fn welch_window(a: &[i32], d: &mut [f64]) {
    for i in 0usize..d.len() {
        let pos = (i as f64) * (2.0f64 / 16383.0) - 1.0;
        let amp: f64 = a[i] as f64;
        d[i] = amp * (1.0 - pos * pos);
    }
}

#[inline(never)]
fn autocorrelation(a: &[f64]) -> u64 {
    let mut acc = 0.0f64;
    for i in 0usize..16384 {
        acc += a[i] * a[i + 5];
    }
    acc.to_bits()
}

#[inline(never)]
fn outer_triangle(a: &[f64], b: &[f64], d: &mut [f64]) {
    for i in 0usize..d.len() {
        let row = (i >> 7) & 127;
        let col = i & 127;
        d[i] = if col >= row {
            b[i] + a[row] * a[col]
        } else {
            b[i]
        };
    }
}

#[inline(never)]
fn predict_linear(a: &[f64], b: &[f64], d: &mut [f64]) {
    for i in 0usize..d.len() {
        let mut sum = 0.0f64;
        for j in 0usize..8 {
            sum += a[8 * i + j] * b[j];
        }
        d[i] = sum;
    }
}

#[inline(never)]
fn inverse_colour_float(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        d[i] = a[i] + 1.402f32 * c[i];
        d[i + 16384] = a[i] - 0.344136f32 * b[i] - 0.714136f32 * c[i];
        d[i + 32768] = a[i] + 1.772f32 * b[i];
    }
}

#[inline(never)]
fn inverse_colour_int(a: &[i64], b: &[i64], c: &[i64], d: &mut [i64]) {
    for i in 0usize..a.len() {
        let green = a[i] - ((b[i] + c[i]) >> 2);
        d[i] = green + c[i];
        d[16384 + i] = green;
        d[32768 + i] = green + b[i];
    }
}

#[inline(never)]
fn multiply_q31(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let l: i64 = a[i] as i64;
        let r: i64 = b[i] as i64;
        let val: i32 = ((l * r + 1073741824) >> 31) as i32;
        d[i] = val;
    }
}

#[inline(never)]
fn mul_add_q31(a: &[i32], b: &[i32], c: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let l: i64 = a[i] as i64;
        let r: i64 = b[i] as i64;
        let val: i32 = ((l * r + 1073741824) >> 31) as i32;
        d[i] = i32::wrapping_add(val, c[i]);
    }
}

#[inline(never)]
fn reverse_q31(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let l: i64 = a[i] as i64;
        let r: i64 = b[16383 - i] as i64;
        let val: i32 = ((l * r + 1073741824) >> 31) as i32;
        d[i] = val;
    }
}

#[inline(never)]
fn window_q31(a: &[i32], b: &[i32], c: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        let l: i64 = (a[i] >> 1) as i64;
        let r: i64 = (b[16383 - i] >> 1) as i64;
        let u: i64 = c[i] as i64;
        let v: i64 = c[32767 - i] as i64;
        let left: i32 = ((l * v - r * u + 1073741824) >> 31) as i32;
        let right: i32 = ((l * u + r * v + 1073741824) >> 31) as i32;
        d[i] = left;
        d[32767 - i] = right;
    }
}

#[inline(never)]
fn scaled_window_q31(a: &[i32], b: &[i32], c: &[i32], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let l: i64 = (a[i] >> 1) as i64;
        let r: i64 = (b[16383 - i] >> 1) as i64;
        let u: i64 = c[i] as i64;
        let v: i64 = c[32767 - i] as i64;
        let left: i32 = ((l * v - r * u + 1073741824) >> 31) as i32;
        let right: i32 = ((l * u + r * v + 1073741824) >> 31) as i32;
        d[i] = clamp16((left + 8192) >> 14);
        d[32767 - i] = clamp16((right + 8192) >> 14);
    }
}

#[inline(never)]
fn wrapping_butterfly(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        d[i] = i32::wrapping_add(a[i], b[i]);
        d[i + 16384] = i32::wrapping_sub(a[i], b[i]);
    }
}

#[inline(never)]
fn dot_q31(a: &[i32], b: &[i32]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let l: i64 = (a[i] >> 8) as i64;
        let r: i64 = (b[i] >> 8) as i64;
        acc += l * r;
    }
    ((acc + 1073741824) >> 31) as u64
}

#[inline(never)]
fn dot_pcm(a: &[i16], b: &[i16]) -> u64 {
    let mut acc = 0i32;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        acc = i32::wrapping_add(acc, x * y);
    }
    acc as u32 as u64
}

#[inline(never)]
fn decode_left_side(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        d[2 * i] = a[i];
        d[2 * i + 1] = i32::wrapping_sub(a[i], b[i]);
    }
}

#[inline(never)]
fn decode_right_side(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        d[2 * i] = i32::wrapping_add(a[i], b[i]);
        d[2 * i + 1] = b[i];
    }
}

#[inline(never)]
fn decode_mid_side(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        let mid = i32::wrapping_sub(a[i], b[i] >> 1);
        d[2 * i] = i32::wrapping_add(mid, b[i]);
        d[2 * i + 1] = mid;
    }
}

#[inline(never)]
fn zip_pcm(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        d[i * 2] = a[i];
        d[2 * i + 1] = b[i];
    }
}

#[inline(never)]
fn restore_bits(a: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        d[i] = i32::wrapping_shl(a[i], 5);
    }
}

#[inline(never)]
fn restore_wide_bits(a: &[i64], d: &mut [i64]) {
    for i in 0usize..d.len() {
        d[i] = a[i] * 32;
    }
}

#[inline(never)]
fn weighted_stereo(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        let side = i32::wrapping_sub(a[i], i32::wrapping_mul(b[i], 19) >> 6);
        d[i] = i32::wrapping_add(side, b[i]);
        d[i + 16384] = side;
    }
}

#[inline(never)]
fn append_bits(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        d[i] = i32::wrapping_shl(a[i], 6) | (b[i] & 63);
    }
}

#[inline(never)]
fn restore_sum(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        d[i] = i32::wrapping_add(a[i], b[i]);
    }
}

#[inline(never)]
fn restore_difference(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        d[i] = i32::wrapping_sub(b[i], a[i]);
    }
}

#[inline(never)]
fn planar_side(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..a.len() {
        let mid = i32::wrapping_sub(a[i], b[i] >> 1);
        d[i] = mid;
        d[i + 16384] = i32::wrapping_add(mid, b[i]);
    }
}

#[inline(never)]
fn restore_weighted(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let scale = i32::wrapping_add(i32::wrapping_mul(b[i] >> 3, 91), 128) >> 8;
        d[i] = i32::wrapping_sub(i32::wrapping_shl(scale, 3), a[i]);
    }
}

#[inline(never)]
fn predict_i16(a: &[i16], d: &mut [i32]) {
    let mut prev = 0i32;
    let mut older = prev;
    for i in 0usize..d.len() {
        let pred = i32::wrapping_add(i32::wrapping_mul(prev, 2), older) >> 2;
        older = prev;
        prev = i32::wrapping_add(a[i] as i32, pred);
        d[i] = prev;
    }
}

#[inline(never)]
fn predict_i32(a: &[i32], d: &mut [i32]) {
    let mut prev = 0i32;
    let mut older = prev;
    for i in 0usize..d.len() {
        let pred = i32::wrapping_add(i32::wrapping_mul(prev, 2), older) >> 2;
        older = prev;
        prev = i32::wrapping_add(a[i], pred);
        d[i] = prev;
    }
}

#[inline(never)]
fn predict_i64(a: &[i64], d: &mut [i64]) {
    let mut prev = 0i64;
    let mut older = prev;
    for i in 0usize..d.len() {
        let pred = prev - (older >> 1);
        older = prev;
        prev = (a[i] >> 4) + (pred >> 1);
        d[i] = prev;
    }
}

#[inline(never)]
fn stereo_interpolate(a: &[f32], b: &[f32], d: &mut [f32]) {
    let mut gain = 0.25f32;
    for i in 0usize..a.len() {
        gain += 0.0000152587890625f32;
        let anti = 1.0f32 - gain;
        d[i] = gain * a[i] + anti * b[i];
        d[i + 16384] = anti * a[i] + gain * b[i];
    }
}

#[inline(never)]
fn add_energy(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let re = a[i * 2];
        let im = a[i * 2 + 1];
        d[i] = b[i] + (re * re + im * im);
    }
}

#[inline(never)]
fn scale_pair(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        d[i * 2] = a[i * 2] * b[i];
        d[i * 2 + 1] = a[i * 2 + 1] * b[i];
    }
}

#[inline(never)]
fn hybrid_band(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let mut re = 0.0f32;
        let mut im = 0.0f32;
        for j in 0usize..6 {
            let left = 2 * (i + j);
            let right = 2 * (i + 12 - j);
            re += (a[left] + a[right]) * b[2 * j] - (a[left + 1] - a[right + 1]) * b[2 * j + 1];
            im += (a[left + 1] + a[right + 1]) * b[2 * j] + (a[left] - a[right]) * b[2 * j + 1];
        }
        d[2 * i] = re + a[2 * i + 12] * b[12];
        d[2 * i + 1] = im + a[2 * i + 13] * b[12];
    }
}

#[inline(never)]
fn zip_bands(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        let j = (i & 63) * 256 + (i >> 6);
        d[i * 2] = a[j];
        d[i * 2 + 1] = b[j];
    }
}

#[inline(never)]
fn split_bands(a: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = (i & 63) * 256 + (i >> 6);
        d[j] = a[2 * i];
        d[16384 + j] = a[2 * i + 1];
    }
}

#[inline(never)]
fn polyphase_float(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let mut left = 0.0f32;
        let mut right = 0.0f32;
        for j in 0usize..8 {
            let tap = (i & 15) * 8 + j;
            left += b[tap] * a[i + 7 - j];
            right += b[255 - tap] * a[i + 7 - j];
        }
        d[i * 2] = left;
        d[i * 2 + 1] = right;
    }
}

#[inline(never)]
fn polyphase_fixed(a: &[i32], b: &[i32], d: &mut [i32]) {
    for i in 0usize..16384 {
        let mut left = 0i64;
        let mut right = 0i64;
        for j in 0usize..8 {
            let tap = (i & 15) * 8 + j;
            let sample: i64 = (a[i + 7 - j] >> 8) as i64;
            let lo_tap: i64 = (b[tap] >> 8) as i64;
            let hi_tap: i64 = (b[255 - tap] >> 8) as i64;
            left += lo_tap * sample;
            right += hi_tap * sample;
        }
        d[i * 2] = high(-8388608, low(8388607, ((left + 4194304) >> 23) as i32));
        d[i * 2 + 1] = high(-8388608, low(8388607, ((right + 4194304) >> 23) as i32));
    }
}

#[inline(never)]
fn two_phase(a: &[i32], d: &mut [i32]) {
    let mut prev = 0i64;
    for i in 0usize..a.len() {
        let cur: i64 = (a[i] >> 8) as i64;
        let left = (cur * 2097471 + prev * 6291137 + 4194304) >> 23;
        let right = (cur * 6291137 + prev * 2097471 + 4194304) >> 23;
        prev = cur;
        d[2 * i] = (left) as i32;
        d[2 * i + 1] = (right) as i32;
    }
}

#[inline(never)]
fn even_odd_fir(a: &[i16], b: &[i16], d: &mut [i32]) {
    for i in 0usize..16384 {
        let mut even = 0i32;
        let mut odd = 0i32;
        for j in 0usize..12 {
            let u: i32 = a[2 * (i + j)] as i32;
            let v: i32 = a[2 * (i + j) + 1] as i32;
            let tap: i32 = b[j] as i32;
            let flip: i32 = b[11 - j] as i32;
            even += u * (tap >> 4);
            odd += v * (flip >> 4);
        }
        d[i * 2] = even;
        d[i * 2 + 1] = odd;
    }
}

#[inline(never)]
fn analyse_bands_4(a: &[i16], b: &[i16], c: &[i16], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..4 {
            let mut band = 0i32;
            for k in 0usize..5 {
                let idx = j + 4 * k;
                let sig: i32 = a[i + idx] as i32;
                let tap: i32 = b[idx] as i32;
                band += (sig >> 2) * (tap >> 2);
            }
            let weight: i32 = c[j] as i32;
            sum += (band >> 15) * (weight >> 2);
        }
        d[i] = sum;
    }
}

#[inline(never)]
fn analyse_bands_8(a: &[i16], b: &[i16], c: &[i16], d: &mut [i32]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..8 {
            let mut band = 0i32;
            for k in 0usize..5 {
                let idx = j + 8 * k;
                let sig: i32 = a[i + idx] as i32;
                let tap: i32 = b[idx] as i32;
                band += (sig >> 2) * (tap >> 2);
            }
            let weight: i32 = c[j] as i32;
            sum += (band >> 15) * (weight >> 2);
        }
        d[i] = sum;
    }
}

#[inline(never)]
fn block_scale(a: &[i32], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut mask = 1u32;
        for j in 0usize..8 {
            mask = mask | ((mag(a[8 * i + j] >> 1)) as u32);
        }
        d[i] = (31 - u32::leading_zeros(mask)) as u8;
    }
}

#[inline(never)]
fn sum_five(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let j = (i >> 6) * 320 + (i & 63);
        d[i] = a[j] + a[j + 64] + a[j + 128] + a[j + 192] + a[j + 256];
    }
}

#[inline(never)]
fn complex_energy(a: &[f32]) -> u64 {
    let mut imag = 0.0f32;
    let mut acc = 0.0f32;
    for i in 0usize..16384 {
        imag += a[2 * i + 1] * a[2 * i + 1];
        acc += a[2 * i] * a[2 * i];
    }
    (acc + imag).to_bits() as u64
}

#[inline(never)]
fn negate_odd(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = if i & 1 == 0 { a[i] } else { -a[i] };
    }
}

#[inline(never)]
fn pre_shuffle(a: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i & 31;
        let base = (i >> 5) * 64;
        d[2 * i] = if j == 0 { a[base] } else { -a[base + 64 - j] };
        d[2 * i + 1] = a[base + j + 1];
    }
}

#[inline(never)]
fn post_shuffle(a: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i & 31;
        let base = (i >> 5) * 64;
        d[2 * i] = -a[base + 63 - j];
        d[2 * i + 1] = a[base + j];
    }
}

#[inline(never)]
fn split_negative(a: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i & 31;
        let base = (i >> 5) * 64;
        d[base + j] = a[base + 63 - 2 * j];
        d[base + 63 - j] = -a[base + 62 - 2 * j];
    }
}

#[inline(never)]
fn mirror_butterfly(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        let r = b[16383 - i];
        d[i] = a[i] - r;
        d[32767 - i] = a[i] + r;
    }
}

#[inline(never)]
fn complex_lag(a: &[f32], d: &mut [f32]) {
    let mut left = 0.0f32;
    let mut right = 0.0f32;
    for i in 0usize..16384 {
        let j = 2 * i;
        let re = a[j] * a[j + 2] + a[j + 1] * a[j + 3];
        let im = a[j] * a[j + 3] - a[j + 1] * a[j + 2];
        left += re;
        right += im;
        d[j] = left;
        d[j + 1] = right;
    }
}

#[inline(never)]
fn complex_two_lag(a: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i * 2;
        d[j] = a[j + 4] + 0.25f32 * a[j + 2] - 0.125f32 * a[j + 3] + 0.0625f32 * a[j]
            - 0.5f32 * a[j + 1];
        d[j + 1] = a[j + 5]
            + 0.25f32 * a[j + 3]
            + 0.125f32 * a[j + 2]
            + 0.0625f32 * a[j + 1]
            + 0.5f32 * a[j];
    }
}

#[inline(never)]
fn strided_gain(a: &[f32], b: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = (i & 255) * 80 + 2 * ((i >> 8) % 40);
        d[i * 2] = a[j] * b[i];
        d[i * 2 + 1] = a[j + 1] * b[i];
    }
}

#[inline(never)]
fn harmonic_noise(a: &[f32], b: &[f32], c: &[f32], e: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = 2 * i;
        let k = 2 * (i & 511);
        let tone = b[i] > 0.0f32;
        d[j] = a[j] + if tone { b[i] } else { c[i] * e[k] };
        d[j + 1] = a[j + 1] + if tone { 0.0f32 } else { c[i] * e[k + 1] };
    }
}

#[inline(never)]
fn synthesis_window(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let phase = i & 15;
        let base = i & 15872;
        let mut sum = b[i];
        for j in 0usize..8 {
            let k = j * 64;
            sum += c[k + phase] * (-a[base + k + 15 - phase])
                + c[k + 32 + phase] * a[base + k + 16 + phase];
        }
        d[i] = sum;
    }
}

#[inline(never)]
fn dot_update_i16(a: &[i16], b: &[i16], c: &[i16], d: &mut [i32]) {
    let mut state = 0i32;
    for i in 0usize..a.len() {
        let u: i32 = a[i] as i32;
        let v: i32 = b[i] as i32;
        let w: i32 = c[i] as i32;
        let update: i16 = (u + 7 * w) as i16;
        d[i] = (update) as i32;
        state = i32::wrapping_add(state, i32::wrapping_mul(u, v));
        d[16384] = state;
    }
}

#[inline(never)]
fn dot_update_i32(a: &[i32], b: &[i32], c: &[i32], d: &mut [i32]) {
    let mut state = 0i32;
    for i in 0usize..a.len() {
        let u = a[i];
        let v = b[i];
        d[i] = i32::wrapping_add(u, i32::wrapping_mul(c[i], 7));
        state = i32::wrapping_add(state, i32::wrapping_mul(u, v));
        d[16384] = state;
    }
}

#[inline(never)]
fn encode_adaptive(a: &[i32], b: &[i32], c: &[i32], e: &[i32], d: &mut [i32]) {
    let mut prev = 0i32;
    for i in 0usize..d.len() {
        let sign = if prev < 0 {
            -1i32
        } else if prev > 0 {
            1i32
        } else {
            0i32
        };
        let mut sum = 1024i32;
        for j in 0usize..8 {
            let idx = i * 8 + j;
            let tap = i32::wrapping_add(b[idx], i32::wrapping_mul(sign, c[idx] >> 26));
            sum = i32::wrapping_add(sum, i32::wrapping_mul(tap, e[idx]));
        }
        prev = i32::wrapping_sub(a[i], sum >> 11);
        d[i] = prev;
    }
}

#[inline(never)]
fn decode_adaptive(a: &[i32], b: &[i32], c: &[i32], e: &[i32], d: &mut [i32]) {
    let mut prev = 0i32;
    for i in 0usize..d.len() {
        let sign = if prev < 0 {
            -1i32
        } else if prev > 0 {
            1i32
        } else {
            0i32
        };
        let mut sum = 1024i32;
        for j in 0usize..8 {
            let idx = i * 8 + j;
            let tap = i32::wrapping_add(b[idx], i32::wrapping_mul(sign, c[idx] >> 26));
            sum = i32::wrapping_add(sum, i32::wrapping_mul(tap, e[idx]));
        }
        prev = a[i];
        d[i] = i32::wrapping_add(prev, sum >> 11);
    }
}

#[inline(never)]
fn repack_15_16(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let w = a[i];
        d[i] = ((w & 32736) << 1) | (w & 31) | ((w >> 4) & 32);
    }
}

#[inline(never)]
fn repack_16_15(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let w = a[i];
        d[i] = ((w & 65472) >> 1) | (w & 31);
    }
}

#[inline(never)]
fn pack_32_16(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[4 * i + 2] as i32;
        let green: i32 = a[4 * i + 1] as i32;
        let blue: i32 = a[4 * i] as i32;
        d[i] = (((r >> 3) << 11) | ((green >> 2) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_32_16_swap(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[4 * i] as i32;
        let green: i32 = a[4 * i + 1] as i32;
        let blue: i32 = a[4 * i + 2] as i32;
        d[i] = (((r >> 3) << 11) | ((green >> 2) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_32_15(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[4 * i + 2] as i32;
        let green: i32 = a[4 * i + 1] as i32;
        let blue: i32 = a[4 * i] as i32;
        d[i] = (((r >> 3) << 10) | ((green >> 3) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_32_15_swap(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[4 * i] as i32;
        let green: i32 = a[4 * i + 1] as i32;
        let blue: i32 = a[4 * i + 2] as i32;
        d[i] = (((r >> 3) << 10) | ((green >> 3) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_24_16_swap(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[3 * i] as i32;
        let green: i32 = a[3 * i + 1] as i32;
        let blue: i32 = a[3 * i + 2] as i32;
        d[i] = (((r >> 3) << 11) | ((green >> 2) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_24_16(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[3 * i + 2] as i32;
        let green: i32 = a[3 * i + 1] as i32;
        let blue: i32 = a[3 * i] as i32;
        d[i] = (((r >> 3) << 11) | ((green >> 2) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_24_15_swap(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[3 * i] as i32;
        let green: i32 = a[3 * i + 1] as i32;
        let blue: i32 = a[3 * i + 2] as i32;
        d[i] = (((r >> 3) << 10) | ((green >> 3) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn pack_24_15(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let r: i32 = a[3 * i + 2] as i32;
        let green: i32 = a[3 * i + 1] as i32;
        let blue: i32 = a[3 * i] as i32;
        d[i] = (((r >> 3) << 10) | ((green >> 3) << 5) | (blue >> 3)) as u16;
    }
}

#[inline(never)]
fn expand_15_24(a: &[u16], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let w = a[i];
        d[i * 3 + 0] = (((w >> 10) & 31) << 3) as u8;
        d[i * 3 + 1] = (((w >> 5) & 31) << 3) as u8;
        d[i * 3 + 2] = ((w & 31) << 3) as u8;
    }
}

#[inline(never)]
fn expand_16_24(a: &[u16], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let w = a[i];
        d[i * 3 + 0] = (((w >> 11) & 31) << 3) as u8;
        d[i * 3 + 1] = (((w >> 5) & 63) << 2) as u8;
        d[i * 3 + 2] = ((w & 31) << 3) as u8;
    }
}

#[inline(never)]
fn expand_15_32(a: &[u16], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let w = a[i];
        d[i * 4 + 0] = ((w & 31) << 3) as u8;
        d[i * 4 + 1] = (((w >> 5) & 31) << 3) as u8;
        d[i * 4 + 2] = (((w >> 10) & 31) << 3) as u8;
        d[4 * i + 3] = 255;
    }
}

#[inline(never)]
fn expand_16_32(a: &[u16], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let w = a[i];
        d[i * 4 + 0] = ((w & 31) << 3) as u8;
        d[i * 4 + 1] = (((w >> 5) & 63) << 2) as u8;
        d[i * 4 + 2] = (((w >> 11) & 31) << 3) as u8;
        d[4 * i + 3] = 255;
    }
}

#[inline(never)]
fn split_uyvy_420(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let row = (i >> 7) * 512 + (i & 127) * 4;
        d[2 * i] = a[row + 1];
        d[2 * i + 1] = a[row + 3];
        d[32768 + i] = a[row + 0];
        d[49152 + i] = a[row + 2];
        d[4 * 16384 + 2 * i] = a[row + 256 + 1];
        d[4 * 16384 + 2 * i + 1] = a[row + 258 + 1];
    }
}

#[inline(never)]
fn join_uyvy_420(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let j = ((i >> 8) << 7) + (i & 127);
        d[i * 4 + 1] = a[2 * i];
        d[i * 4 + 3] = a[2 * i + 1];
        d[i * 4 + 0] = b[j];
        d[i * 4 + 2] = c[j];
    }
}

#[inline(never)]
fn split_uyvy_422(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let row = i * 4;
        d[2 * i] = a[row + 1];
        d[2 * i + 1] = a[row + 3];
        d[32768 + i] = a[row + 0];
        d[49152 + i] = a[row + 2];
    }
}

#[inline(never)]
fn join_uyvy_422(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let j = i;
        d[i * 4 + 1] = a[2 * i];
        d[i * 4 + 3] = a[2 * i + 1];
        d[i * 4 + 0] = b[j];
        d[i * 4 + 2] = c[j];
    }
}

#[inline(never)]
fn split_yuyv_420(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let row = (i >> 7) * 512 + (i & 127) * 4;
        d[2 * i] = a[row + 0];
        d[2 * i + 1] = a[row + 2];
        d[32768 + i] = a[row + 1];
        d[49152 + i] = a[row + 3];
        d[4 * 16384 + 2 * i] = a[row + 256 + 0];
        d[4 * 16384 + 2 * i + 1] = a[row + 258 + 0];
    }
}

#[inline(never)]
fn join_yuyv_420(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let j = ((i >> 8) << 7) + (i & 127);
        d[i * 4 + 0] = a[2 * i];
        d[i * 4 + 2] = a[2 * i + 1];
        d[i * 4 + 1] = b[j];
        d[i * 4 + 3] = c[j];
    }
}

#[inline(never)]
fn split_yuyv_422(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let row = i * 4;
        d[2 * i] = a[row + 0];
        d[2 * i + 1] = a[row + 2];
        d[32768 + i] = a[row + 1];
        d[49152 + i] = a[row + 3];
    }
}

#[inline(never)]
fn join_yuyv_422(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let j = i;
        d[i * 4 + 0] = a[2 * i];
        d[i * 4 + 2] = a[2 * i + 1];
        d[i * 4 + 1] = b[j];
        d[i * 4 + 3] = c[j];
    }
}

#[inline(never)]
fn unpack_be10(a: &[u8], d: &mut [u16]) {
    for i in 0usize..16384 {
        let j = 5 * i;
        let p0: i32 = a[j] as i32;
        let p1: i32 = a[j + 1] as i32;
        let p2: i32 = a[j + 2] as i32;
        let p3: i32 = a[j + 3] as i32;
        let p4: i32 = a[j + 4] as i32;
        d[i + 32768] = (p0 * 4 + (p1 >> 6)) as u16;
        d[2 * i] = ((p1 & 63) * 16 + (p2 >> 4)) as u16;
        d[i + 49152] = ((p2 & 15) * 64 + (p3 >> 2)) as u16;
        d[2 * i + 1] = ((p3 & 3) * 256 + p4) as u16;
    }
}

#[inline(never)]
fn split_ten_bit(a: &[u32], d: &mut [u16]) {
    for i in 0usize..16384 {
        d[3 * i + 98304] = ((a[4 * i] >> 0) & 1023) as u16;
        d[6 * i] = ((a[4 * i] >> 10) & 1023) as u16;
        d[3 * i + 147456] = ((a[4 * i] >> 20) & 1023) as u16;
        d[6 * i + 1] = ((a[4 * i + 1] >> 0) & 1023) as u16;
        d[3 * i + 98305] = ((a[4 * i + 1] >> 10) & 1023) as u16;
        d[6 * i + 2] = ((a[4 * i + 1] >> 20) & 1023) as u16;
        d[3 * i + 147457] = ((a[4 * i + 2] >> 0) & 1023) as u16;
        d[6 * i + 3] = ((a[4 * i + 2] >> 10) & 1023) as u16;
        d[3 * i + 98306] = ((a[4 * i + 2] >> 20) & 1023) as u16;
        d[6 * i + 4] = ((a[4 * i + 3] >> 0) & 1023) as u16;
        d[3 * i + 147458] = ((a[4 * i + 3] >> 10) & 1023) as u16;
        d[6 * i + 5] = ((a[4 * i + 3] >> 20) & 1023) as u16;
    }
}

#[inline(never)]
fn join_ten_bit_from_8(a: &[u8], b: &[u8], c: &[u8], d: &mut [u32]) {
    for i in 0usize..16384 {
        let s0: i32 = b[3 * i] as i32;
        let v0 = high(1, low(254, s0)) << 2;
        let s1: i32 = a[6 * i] as i32;
        let v1 = high(1, low(254, s1)) << 2;
        let s2: i32 = c[3 * i] as i32;
        let v2 = high(1, low(254, s2)) << 2;
        d[4 * i] = (v0 | (v1 << 10) | (v2 << 20)) as u32;
        let s3: i32 = a[6 * i + 1] as i32;
        let v3 = high(1, low(254, s3)) << 2;
        let s4: i32 = b[3 * i + 1] as i32;
        let v4 = high(1, low(254, s4)) << 2;
        let s5: i32 = a[6 * i + 2] as i32;
        let v5 = high(1, low(254, s5)) << 2;
        d[4 * i + 1] = (v3 | (v4 << 10) | (v5 << 20)) as u32;
        let s6: i32 = c[3 * i + 1] as i32;
        let v6 = high(1, low(254, s6)) << 2;
        let s7: i32 = a[6 * i + 3] as i32;
        let v7 = high(1, low(254, s7)) << 2;
        let s8: i32 = b[3 * i + 2] as i32;
        let v8 = high(1, low(254, s8)) << 2;
        d[4 * i + 2] = (v6 | (v7 << 10) | (v8 << 20)) as u32;
        let s9: i32 = a[6 * i + 4] as i32;
        let v9 = high(1, low(254, s9)) << 2;
        let s10: i32 = c[3 * i + 2] as i32;
        let v10 = high(1, low(254, s10)) << 2;
        let s11: i32 = a[6 * i + 5] as i32;
        let v11 = high(1, low(254, s11)) << 2;
        d[4 * i + 3] = (v9 | (v10 << 10) | (v11 << 20)) as u32;
    }
}

#[inline(never)]
fn join_ten_bit_from_10(a: &[u16], b: &[u16], c: &[u16], d: &mut [u32]) {
    for i in 0usize..16384 {
        let s0: i32 = b[3 * i] as i32;
        let v0 = high(4, low(1019, s0)) << 0;
        let s1: i32 = a[6 * i] as i32;
        let v1 = high(4, low(1019, s1)) << 0;
        let s2: i32 = c[3 * i] as i32;
        let v2 = high(4, low(1019, s2)) << 0;
        d[4 * i] = (v0 | (v1 << 10) | (v2 << 20)) as u32;
        let s3: i32 = a[6 * i + 1] as i32;
        let v3 = high(4, low(1019, s3)) << 0;
        let s4: i32 = b[3 * i + 1] as i32;
        let v4 = high(4, low(1019, s4)) << 0;
        let s5: i32 = a[6 * i + 2] as i32;
        let v5 = high(4, low(1019, s5)) << 0;
        d[4 * i + 1] = (v3 | (v4 << 10) | (v5 << 20)) as u32;
        let s6: i32 = c[3 * i + 1] as i32;
        let v6 = high(4, low(1019, s6)) << 0;
        let s7: i32 = a[6 * i + 3] as i32;
        let v7 = high(4, low(1019, s7)) << 0;
        let s8: i32 = b[3 * i + 2] as i32;
        let v8 = high(4, low(1019, s8)) << 0;
        d[4 * i + 2] = (v6 | (v7 << 10) | (v8 << 20)) as u32;
        let s9: i32 = a[6 * i + 4] as i32;
        let v9 = high(4, low(1019, s9)) << 0;
        let s10: i32 = c[3 * i + 2] as i32;
        let v10 = high(4, low(1019, s10)) << 0;
        let s11: i32 = a[6 * i + 5] as i32;
        let v11 = high(4, low(1019, s11)) << 0;
        d[4 * i + 3] = (v9 | (v10 << 10) | (v11 << 20)) as u32;
    }
}

#[inline(never)]
fn compress_luma(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((x * 219 + 127) / 255 + 16) as u8;
    }
}

#[inline(never)]
fn expand_luma(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clip(((x - 16) * 255 + 109) / 219);
    }
}

#[inline(never)]
fn compress_chroma(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x * 224 + 127) / 255 + 16) as u8;
        d[i + 16384] = ((y * 224 + 127) / 255 + 16) as u8;
    }
}

#[inline(never)]
fn expand_chroma(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(((x - 16) * 255 + 112) / 224);
        d[i + 16384] = clip(((y - 16) * 255 + 112) / 224);
    }
}

#[inline(never)]
fn double_row(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let r: i32 = a[i + 1] as i32;
        d[2 * i] = ((3 * x + r + 2) >> 2) as u8;
        d[2 * i + 1] = ((x + 3 * r + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn packed_luma(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let r: i32 = a[3 * i] as i32;
        let green: i32 = a[3 * i + 1] as i32;
        let blue: i32 = a[3 * i + 2] as i32;
        d[i] = (((66 * r + 129 * green + 25 * blue + 128) >> 8) + 16) as u8;
    }
}

#[inline(never)]
fn packed_chroma(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let r: i32 = a[3 * i] as i32;
        let green: i32 = a[3 * i + 1] as i32;
        let blue: i32 = a[3 * i + 2] as i32;
        d[i] = (128 + ((-38 * r - 74 * green + 112 * blue + 128) >> 8)) as u8;
        d[16384 + i] = (128 + ((112 * r - 94 * green - 18 * blue + 128) >> 8)) as u8;
    }
}

#[inline(never)]
fn rgb_subsample(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let j = (i >> 7) * 1536 + (i & 127) * 6;
        let r0: i32 = a[j + 0] as i32;
        let r1: i32 = a[j + 3] as i32;
        let r2: i32 = a[j + 768] as i32;
        let r3: i32 = a[j + 771] as i32;
        let r = (r0 + r1 + r2 + r3 + 2) >> 2;
        let green0: i32 = a[j + 1] as i32;
        let green1: i32 = a[j + 4] as i32;
        let green2: i32 = a[j + 769] as i32;
        let green3: i32 = a[j + 772] as i32;
        let green = (green0 + green1 + green2 + green3 + 2) >> 2;
        let blue0: i32 = a[j + 2] as i32;
        let blue1: i32 = a[j + 5] as i32;
        let blue2: i32 = a[j + 770] as i32;
        let blue3: i32 = a[j + 773] as i32;
        let blue = (blue0 + blue1 + blue2 + blue3 + 2) >> 2;
        d[i] = (128 + ((-38 * r - 74 * green + 112 * blue + 128) >> 8)) as u8;
        d[16384 + i] = (128 + ((112 * r - 94 * green - 18 * blue + 128) >> 8)) as u8;
        d[32768 + 4 * i] = (((66 * r0 + 129 * green0 + 25 * blue0 + 128) >> 8) + 16) as u8;
        d[32768 + 4 * i + 1] = (((66 * r1 + 129 * green1 + 25 * blue1 + 128) >> 8) + 16) as u8;
        d[32768 + 4 * i + 2] = (((66 * r2 + 129 * green2 + 25 * blue2 + 128) >> 8) + 16) as u8;
        d[32768 + 4 * i + 3] = (((66 * r3 + 129 * green3 + 25 * blue3 + 128) >> 8) + 16) as u8;
    }
}

#[inline(never)]
fn planar_luma(a: &[u8], b: &[u8], c: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = (2048 + ((66 * x + 129 * y + 25 * z + 1) >> 1)) as u16;
    }
}

#[inline(never)]
fn planar_chroma(a: &[u8], b: &[u8], c: &[u8], d: &mut [u16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = (16384 + ((-38 * x - 74 * y + 112 * z + 1) >> 1)) as u16;
        d[16384 + i] = (16384 + ((112 * x - 94 * y - 18 * z + 1) >> 1)) as u16;
    }
}

#[inline(never)]
fn alpha_scale(a: &[u8], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = (x << 7) as u16;
    }
}

#[inline(never)]
fn subsampled_rgb(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let yy = x;
        let raw_u: i32 = b[i >> 1] as i32;
        let raw_v: i32 = c[i >> 1] as i32;
        let uu = raw_u - 128;
        let vv = raw_v - 128;
        let lum = 298 * (yy - 16);
        let red = (lum + 409 * vv + 128) >> 8;
        let green = (lum - 100 * uu - 208 * vv + 128) >> 8;
        let blue = (lum + 516 * uu + 128) >> 8;
        d[3 * i] = clip(red);
        d[3 * i + 1] = clip(green);
        d[3 * i + 2] = clip(blue);
    }
}

#[inline(never)]
fn planar_rgb_signed(a: &[u8], b: &[u8], c: &[u8], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let yy = x;
        let uu = y - 128;
        let vv = z - 128;
        let lum = 298 * (yy - 16);
        let red = (lum + 409 * vv + 128) >> 8;
        let green = (lum - 100 * uu - 208 * vv + 128) >> 8;
        let blue = (lum + 516 * uu + 128) >> 8;
        d[i] = clamp16(red * 64);
        d[i + 16384] = clamp16(green * 64);
        d[i + 32768] = clamp16(blue * 64);
    }
}

#[inline(never)]
fn planar_rgb(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let yy = x;
        let uu = y - 128;
        let vv = z - 128;
        let lum = 298 * (yy - 16);
        let red = (lum + 409 * vv + 128) >> 8;
        let green = (lum - 100 * uu - 208 * vv + 128) >> 8;
        let blue = (lum + 516 * uu + 128) >> 8;
        d[i] = clip(red);
        d[i + 16384] = clip(green);
        d[i + 32768] = clip(blue);
    }
}

#[inline(never)]
fn packed_rgb(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let yy = x;
        let uu = y - 128;
        let vv = z - 128;
        let lum = 298 * (yy - 16);
        let red = (lum + 409 * vv + 128) >> 8;
        let green = (lum - 100 * uu - 208 * vv + 128) >> 8;
        let blue = (lum + 516 * uu + 128) >> 8;
        d[3 * i] = clip(red);
        d[3 * i + 1] = clip(green);
        d[3 * i + 2] = clip(blue);
    }
}

#[inline(never)]
fn filtered_rgb_2(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let a0: i32 = a[i] as i32;
        let a1: i32 = a[i + 16384] as i32;
        let yy = (3 * a0 + a1 + 2) >> 2;
        let b0: i32 = b[i] as i32;
        let b1: i32 = b[i + 16384] as i32;
        let uu = ((3 * b0 + b1 + 2) >> 2) - 128;
        let c0: i32 = c[i] as i32;
        let c1: i32 = c[i + 16384] as i32;
        let vv = ((3 * c0 + c1 + 2) >> 2) - 128;
        let lum = 298 * (yy - 16);
        let red = (lum + 409 * vv + 128) >> 8;
        let green = (lum - 100 * uu - 208 * vv + 128) >> 8;
        let blue = (lum + 516 * uu + 128) >> 8;
        d[3 * i] = clip(red);
        d[3 * i + 1] = clip(green);
        d[3 * i + 2] = clip(blue);
    }
}

#[inline(never)]
fn filtered_rgb_4(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let a0: i32 = a[i] as i32;
        let a1: i32 = a[i + 16384] as i32;
        let a2: i32 = a[i + 32768] as i32;
        let a3: i32 = a[i + 49152] as i32;
        let yy = (a0 + 3 * a1 + 3 * a2 + a3 + 4) >> 3;
        let b0: i32 = b[i] as i32;
        let b1: i32 = b[i + 16384] as i32;
        let b2: i32 = b[i + 32768] as i32;
        let b3: i32 = b[i + 49152] as i32;
        let uu = ((b0 + 3 * b1 + 3 * b2 + b3 + 4) >> 3) - 128;
        let c0: i32 = c[i] as i32;
        let c1: i32 = c[i + 16384] as i32;
        let c2: i32 = c[i + 32768] as i32;
        let c3: i32 = c[i + 49152] as i32;
        let vv = ((c0 + 3 * c1 + 3 * c2 + c3 + 4) >> 3) - 128;
        let lum = 298 * (yy - 16);
        let red = (lum + 409 * vv + 128) >> 8;
        let green = (lum - 100 * uu - 208 * vv + 128) >> 8;
        let blue = (lum + 516 * uu + 128) >> 8;
        d[3 * i] = clip(red);
        d[3 * i + 1] = clip(green);
        d[3 * i + 2] = clip(blue);
    }
}

#[inline(never)]
fn signed_to_yuv(a: &[i16], b: &[i16], c: &[i16], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = clip(16 + ((66 * x + 129 * y + 25 * z + 8192) >> 14));
        d[i + 16384] = clip(128 + ((-38 * x - 74 * y + 112 * z + 8192) >> 14));
        d[i + 32768] = clip(128 + ((112 * x - 94 * y - 18 * z + 8192) >> 14));
    }
}

#[inline(never)]
fn yuv_matrix(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let u = y - 128;
        let v = z - 128;
        d[i] = clip(x + ((9 * u - 21 * v + 64) >> 7));
        d[i + 16384] = clip(128 + ((122 * u + 5 * v + 64) >> 7));
        d[i + 32768] = clip(128 + ((7 * u + 127 * v + 64) >> 7));
    }
}

#[inline(never)]
fn matrix_fixed(a: &[i16], b: &[i16], c: &[i16], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = clamp16((117 * x + 17 * y - 6 * z + 64) >> 7);
        d[i + 16384] = clamp16((-7 * x + 124 * y + 11 * z + 64) >> 7);
        d[i + 32768] = clamp16((3 * x + 12 * y + 113 * z + 64) >> 7);
    }
}

#[inline(never)]
fn matrix_float(a: &[f32], b: &[f32], c: &[f32], d: &mut [f32]) {
    for i in 0usize..a.len() {
        d[i] = 0.5f32 * a[i] + 0.375f32 * b[i] + 0.125f32 * c[i];
        d[16384 + i] = 0.125f32 * a[i] - 0.5f32 * b[i] + 0.25f32 * c[i] + 0.5f32;
        d[32768 + i] = 0.375f32 * a[i] + 0.125f32 * b[i] - 0.5f32 * c[i] + 0.5f32;
    }
}

#[inline(never)]
fn gamma_matrix(a: &[u16], b: &[u16], c: &[u16], d: &mut [u16]) {
    for i in 0usize..16384 {
        let ix: usize = (a[i * 3] >> 4) as usize;
        let iy: usize = (a[i * 3 + 1] >> 4) as usize;
        let iz: usize = (a[i * 3 + 2] >> 4) as usize;
        let ax: i32 = (b[ix] >> 4) as i32;
        let ay: i32 = (b[iy] >> 4) as i32;
        let az: i32 = (b[iz] >> 4) as i32;
        let red: usize = (high(0, low(4095, (415 * ax - 197 * ay - 64 * az) >> 7))) as usize;
        let green: usize = (high(0, low(4095, (-124 * ax + 240 * ay + 5 * az) >> 7))) as usize;
        let blue: usize = (high(0, low(4095, (7 * ax - 26 * ay + 135 * az) >> 7))) as usize;
        d[3 * i] = c[red];
        d[3 * i + 1] = c[green];
        d[3 * i + 2] = c[blue];
    }
}

#[inline(never)]
fn dither_row(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let threshold: i32 = b[i & 7] as i32;
        d[i] = clip((x + (threshold & 127)) >> 7);
    }
}

#[inline(never)]
fn vertical_scale(a: &[i16], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..4 {
            let v: i32 = a[i + j * 16384] as i32;
            let tap: i32 = b[j] as i32;
            sum += v * (tap >> 3);
        }
        d[i] = clip((sum + 524288) >> 20);
    }
}

#[inline(never)]
fn paired_scale(a: &[i16], b: &[i16], c: &[i16], d: &mut [u8]) {
    for i in 0usize..16384 {
        let mut sum = 0i32;
        let mut other = 0i32;
        for j in 0usize..4 {
            let v: i32 = a[i + j * 16384] as i32;
            let tap: i32 = b[j] as i32;
            sum += v * (tap >> 3);
            let more: i32 = c[i + j * 16384] as i32;
            other += more * (tap >> 3);
        }
        d[2 * i] = clip((sum + 524288) >> 20);
        d[2 * i + 1] = clip((other + 524288) >> 20);
    }
}

#[inline(never)]
fn horizontal_scale(a: &[u8], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..4 {
            let v: i32 = a[i + j] as i32;
            let tap: i32 = b[j] as i32;
            sum += v * (tap >> 3);
        }
        d[i] = clamp16((sum + 32) >> 6);
    }
}

#[inline(never)]
fn bilinear_1(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let coord = 173 * i;
        let j = coord >> 8;
        let weight: i32 = (coord & 255) as i32;
        let l0: i32 = a[j] as i32;
        let r0: i32 = a[j + 1] as i32;
        d[i] = ((l0 * (256 - weight) + r0 * weight) >> 1) as i16;
    }
}

#[inline(never)]
fn bilinear_2(a: &[u8], b: &[u8], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let coord = 173 * i;
        let j = coord >> 8;
        let weight: i32 = (coord & 255) as i32;
        let l0: i32 = a[j] as i32;
        let r0: i32 = a[j + 1] as i32;
        d[i] = ((l0 * (256 - weight) + r0 * weight) >> 1) as i16;
        let l1: i32 = b[j] as i32;
        let r1: i32 = b[j + 1] as i32;
        d[i + 16384] = ((l1 * (256 - weight) + r1 * weight) >> 1) as i16;
    }
}

#[inline(never)]
fn sobel_magnitude(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 7) * 130 + (i & 127);
        let p0: i32 = a[pos + 0] as i32;
        let p1: i32 = a[pos + 1] as i32;
        let p2: i32 = a[pos + 2] as i32;
        let p3: i32 = a[pos + 130] as i32;
        let p4: i32 = a[pos + 132] as i32;
        let p5: i32 = a[pos + 260] as i32;
        let p6: i32 = a[pos + 261] as i32;
        let p7: i32 = a[pos + 262] as i32;
        let dx = p2 - p0 + 2 * (p4 - p3) + p7 - p5;
        let dy = p5 - p0 + 2 * (p6 - p1) + p7 - p2;
        let sq: f32 = (dx * dx + dy * dy) as f32;
        d[i] = clip(to_signed(f32::sqrt(sq) + 0.5f32));
    }
}

#[inline(never)]
fn blur_scale(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        d[i] = f32::min(1.0f32, f32::max(-1.0f32, a[i] * 1.25f32));
    }
}

#[inline(never)]
fn blur_step_1(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let prev = if i < 1 { 0.0f32 } else { d[i - 1] };
        d[i] = a[i] + prev * 0.625f32;
    }
}

#[inline(never)]
fn blur_step_128(a: &[f32], d: &mut [f32]) {
    for i in 0usize..d.len() {
        let prev = if i < 128 { 0.0f32 } else { d[i - 128] };
        d[i] = a[i] + prev * 0.625f32;
    }
}

#[inline(never)]
fn ssd_integral(a: &[u8], b: &[u8], d: &mut [i32]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        if i & 127 == 0 {
            state = 0;
        }
        state += (x - y) * (x - y);
        let prior = if i < 128 { 0i32 } else { d[i - 128] };
        d[i] = state + prior;
    }
}

#[inline(never)]
fn patch_weight(a: &[i16], b: &[f32], c: &[f32], e: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let v1: i32 = a[i] as i32;
        let v2: i32 = a[i + 5] as i32;
        let v3: i32 = a[i + 640] as i32;
        let v4: i32 = a[i + 645] as i32;
        let score = (v1 - v2) - (v3 - v4);
        let masked: u32 = (mag(score) >> 8) as u32;
        let idx: usize = (masked & 4095) as usize;
        let weight = b[idx];
        d[i] = e[i] + weight;
        d[16384 + i] = e[16384 + i] + weight * c[i];
    }
}

#[inline(never)]
fn encode_triples(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let j = 3 * i;
        let p0: i32 = a[j] as i32;
        let p1: i32 = a[j + 1] as i32;
        let p2: i32 = a[j + 2] as i32;
        let bits = (p0 << 16) | (p1 << 8) | p2;
        let ix0: u32 = ((bits >> 18) & 63) as u32;
        let pos0: usize = (ix0) as usize;
        d[4 * i] = b[pos0];
        let ix1: u32 = ((bits >> 12) & 63) as u32;
        let pos1: usize = (ix1) as usize;
        d[4 * i + 1] = b[pos1];
        let ix2: u32 = ((bits >> 6) & 63) as u32;
        let pos2: usize = (ix2) as usize;
        d[4 * i + 2] = b[pos2];
        let ix3: u32 = ((bits >> 0) & 63) as u32;
        let pos3: usize = (ix3) as usize;
        d[4 * i + 3] = b[pos3];
    }
}

#[inline(never)]
fn byte_remainder(a: &[u8], b: &[u32], d: &mut [u32]) {
    let mut state = 4294967295u32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let byte: u32 = (x) as u32;
        let idx: usize = ((state ^ byte) & 255) as usize;
        state = (state >> 8) ^ b[idx];
        d[i] = state;
    }
}

#[inline(never)]
fn table_round_forward(a: &[u32], b: &[u32], c: &[u32], d: &mut [u32]) {
    for i in 0usize..16384 {
        let v0 = a[4 * i];
        let v1 = a[4 * i + 1];
        let v2 = a[4 * i + 2];
        let v3 = a[4 * i + 3];
        let index0_0: usize = ((v0 >> 0) & 255) as usize;
        let index0_1: usize = ((v1 >> 8) & 255) as usize;
        let index0_2: usize = ((v2 >> 16) & 255) as usize;
        let index0_3: usize = ((v3 >> 24) & 255) as usize;
        d[4 * i] =
            b[0 + index0_0] ^ b[256 + index0_1] ^ b[512 + index0_2] ^ b[768 + index0_3] ^ c[0];
        let index1_0: usize = ((v1 >> 0) & 255) as usize;
        let index1_1: usize = ((v2 >> 8) & 255) as usize;
        let index1_2: usize = ((v3 >> 16) & 255) as usize;
        let index1_3: usize = ((v0 >> 24) & 255) as usize;
        d[4 * i + 1] =
            b[0 + index1_0] ^ b[256 + index1_1] ^ b[512 + index1_2] ^ b[768 + index1_3] ^ c[1];
        let index2_0: usize = ((v2 >> 0) & 255) as usize;
        let index2_1: usize = ((v3 >> 8) & 255) as usize;
        let index2_2: usize = ((v0 >> 16) & 255) as usize;
        let index2_3: usize = ((v1 >> 24) & 255) as usize;
        d[4 * i + 2] =
            b[0 + index2_0] ^ b[256 + index2_1] ^ b[512 + index2_2] ^ b[768 + index2_3] ^ c[2];
        let index3_0: usize = ((v3 >> 0) & 255) as usize;
        let index3_1: usize = ((v0 >> 8) & 255) as usize;
        let index3_2: usize = ((v1 >> 16) & 255) as usize;
        let index3_3: usize = ((v2 >> 24) & 255) as usize;
        d[4 * i + 3] =
            b[0 + index3_0] ^ b[256 + index3_1] ^ b[512 + index3_2] ^ b[768 + index3_3] ^ c[3];
    }
}

#[inline(never)]
fn table_round_inverse(a: &[u32], b: &[u32], c: &[u32], d: &mut [u32]) {
    for i in 0usize..16384 {
        let v0 = a[4 * i];
        let v1 = a[4 * i + 1];
        let v2 = a[4 * i + 2];
        let v3 = a[4 * i + 3];
        let index0_0: usize = ((v0 >> 0) & 255) as usize;
        let index0_1: usize = ((v3 >> 8) & 255) as usize;
        let index0_2: usize = ((v2 >> 16) & 255) as usize;
        let index0_3: usize = ((v1 >> 24) & 255) as usize;
        d[4 * i] =
            b[0 + index0_0] ^ b[256 + index0_1] ^ b[512 + index0_2] ^ b[768 + index0_3] ^ c[0];
        let index1_0: usize = ((v1 >> 0) & 255) as usize;
        let index1_1: usize = ((v0 >> 8) & 255) as usize;
        let index1_2: usize = ((v3 >> 16) & 255) as usize;
        let index1_3: usize = ((v2 >> 24) & 255) as usize;
        d[4 * i + 1] =
            b[0 + index1_0] ^ b[256 + index1_1] ^ b[512 + index1_2] ^ b[768 + index1_3] ^ c[1];
        let index2_0: usize = ((v2 >> 0) & 255) as usize;
        let index2_1: usize = ((v1 >> 8) & 255) as usize;
        let index2_2: usize = ((v0 >> 16) & 255) as usize;
        let index2_3: usize = ((v3 >> 24) & 255) as usize;
        d[4 * i + 2] =
            b[0 + index2_0] ^ b[256 + index2_1] ^ b[512 + index2_2] ^ b[768 + index2_3] ^ c[2];
        let index3_0: usize = ((v3 >> 0) & 255) as usize;
        let index3_1: usize = ((v2 >> 8) & 255) as usize;
        let index3_2: usize = ((v1 >> 16) & 255) as usize;
        let index3_3: usize = ((v0 >> 24) & 255) as usize;
        d[4 * i + 3] =
            b[0 + index3_0] ^ b[256 + index3_1] ^ b[512 + index3_2] ^ b[768 + index3_3] ^ c[3];
    }
}

#[inline(never)]
fn remove_escape(a: &[u8], d: &mut [u8]) {
    let mut k = 0usize;
    for i in 0usize..d.len() {
        let value = a[i + 2] & 7;
        let escaped = (a[i] & 7) == 0 && (a[i + 1] & 7) == 0 && value == 3 && (a[i + 3] & 7) < 4;
        if !escaped {
            d[k] = value;
            k += 1;
        }
    }
}

#[inline(never)]
fn inverse_quant_mpeg1_intra(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let level = mag(x);
        let weight = (y & 255) + 1;
        let scaled = level * 14 * weight;
        let raw = scaled >> 4;
        let amount = (raw - 1) | 1;
        d[i] = if x == 0 {
            0i16
        } else if x < 0 {
            (-amount) as i16
        } else {
            (amount) as i16
        };
        if i & 63 == 0 {
            d[i] = (x * 8) as i16;
        }
    }
}

#[inline(never)]
fn inverse_quant_mpeg1_inter(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let level = mag(x);
        let weight = (y & 255) + 1;
        let scaled = (2 * level + 1) * 7 * weight;
        let raw = scaled >> 4;
        let amount = (raw - 1) | 1;
        d[i] = if x == 0 {
            0i16
        } else if x < 0 {
            (-amount) as i16
        } else {
            (amount) as i16
        };
    }
}

#[inline(never)]
fn inverse_quant_mpeg2_intra(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let level = mag(x);
        let weight = (y & 255) + 1;
        let scaled = level * 14 * weight;
        let raw = scaled >> 5;
        let amount = raw;
        d[i] = if x == 0 {
            0i16
        } else if x < 0 {
            (-amount) as i16
        } else {
            (amount) as i16
        };
        if i & 63 == 0 {
            d[i] = (x * 8) as i16;
        }
    }
}

#[inline(never)]
fn inverse_quant_mpeg2_inter(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let level = mag(x);
        let weight = (y & 255) + 1;
        let scaled = (2 * level + 1) * 7 * weight;
        let raw = scaled >> 5;
        let amount = raw;
        d[i] = if x == 0 {
            0i16
        } else if x < 0 {
            (-amount) as i16
        } else {
            (amount) as i16
        };
    }
}

#[inline(never)]
fn inverse_quant_h263_intra(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let level = mag(x);
        let amount = level * 14 + 7;
        d[i] = if x == 0 {
            0i16
        } else if x < 0 {
            (-amount) as i16
        } else {
            (amount) as i16
        };
        if i & 63 == 0 {
            d[i] = (x * 8) as i16;
        }
    }
}

#[inline(never)]
fn inverse_quant_h263_inter(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let level = mag(x);
        let amount = level * 14 + 7;
        d[i] = if x == 0 {
            0i16
        } else if x < 0 {
            (-amount) as i16
        } else {
            (amount) as i16
        };
    }
}

#[inline(never)]
fn block_prefix(a: &[i16], d: &mut [i16]) {
    let mut state = 0i32;
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        if i & 15 == 0 {
            state = 0;
        }
        state = high(-32768, low(32767, state + x));
        d[i] = (state) as i16;
    }
}

#[inline(never)]
fn joint_chroma(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((-x) >> 1) as i16;
    }
}

#[inline(never)]
fn residual_colour(a: &[i16], b: &[i16], c: &[i16], d: &mut [i16]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let t = x - (y >> 1);
        let green = t + y;
        let blue = t - (z >> 1);
        d[i] = clamp16(blue + z);
        d[16384 + i] = clamp16(green);
        d[32768 + i] = clamp16(blue);
    }
}

#[inline(never)]
fn wavelet_lift(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let u: i32 = a[i + 256] as i32;
        let v: i32 = a[i + 128] as i32;
        d[i] = (v - ((x + u + 2) >> 2)) as i16;
    }
}

#[inline(never)]
fn overlap_add(a: &[u8], b: &[u8], c: &[u8], e: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let other = e[i] as i32;
        d[i] = clip(((x * z + y * (256 - z) + 128) >> 8) + other);
    }
}

#[inline(never)]
fn luma_internal(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (4) * p1
            + (-11) * p2
            + (40) * p3
            + (40) * p4
            + (-11) * p5
            + (4) * p6
            + (-1) * p7;
        d[i] = (dot) as i16;
    }
}

#[inline(never)]
fn luma_uni(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (4) * p1
            + (-11) * p2
            + (40) * p3
            + (40) * p4
            + (-11) * p5
            + (4) * p6
            + (-1) * p7;
        d[i] = clip((dot + 32) >> 6);
    }
}

#[inline(never)]
fn luma_weighted(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (4) * p1
            + (-11) * p2
            + (40) * p3
            + (40) * p4
            + (-11) * p5
            + (4) * p6
            + (-1) * p7;
        d[i] = clip(((5 * dot + 128) >> 8) - 7);
    }
}

#[inline(never)]
fn luma_pair(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (4) * p1
            + (-11) * p2
            + (40) * p3
            + (40) * p4
            + (-11) * p5
            + (4) * p6
            + (-1) * p7;
        d[i] = clip((dot + y + 64) >> 7);
    }
}

#[inline(never)]
fn luma_pair_weighted(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (4) * p1
            + (-11) * p2
            + (40) * p3
            + (40) * p4
            + (-11) * p5
            + (4) * p6
            + (-1) * p7;
        d[i] = clip(((3 * dot + 5 * y + 256) >> 9) + 2);
    }
}

#[inline(never)]
fn chroma_internal(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (36) * p1 + (36) * p2 + (-4) * p3;
        d[i] = (dot) as i16;
    }
}

#[inline(never)]
fn chroma_uni(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (36) * p1 + (36) * p2 + (-4) * p3;
        d[i] = clip((dot + 32) >> 6);
    }
}

#[inline(never)]
fn chroma_weighted(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (36) * p1 + (36) * p2 + (-4) * p3;
        d[i] = clip(((5 * dot + 128) >> 8) - 7);
    }
}

#[inline(never)]
fn chroma_pair(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (36) * p1 + (36) * p2 + (-4) * p3;
        d[i] = clip((dot + y + 64) >> 7);
    }
}

#[inline(never)]
fn chroma_pair_weighted(a: &[u8], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (36) * p1 + (36) * p2 + (-4) * p3;
        d[i] = clip(((3 * dot + 5 * y + 256) >> 9) + 2);
    }
}

#[inline(never)]
fn put_half_up(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let right: i32 = a[i + 1] as i32;
        d[i] = ((x + right + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn put_sinc_up(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (3) * p1
            + (-6) * p2
            + (20) * p3
            + (20) * p4
            + (-6) * p5
            + (3) * p6
            + (-1) * p7;
        d[i] = clip((dot + 16) >> 5);
    }
}

#[inline(never)]
fn put_half_down(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let right: i32 = a[i + 1] as i32;
        d[i] = ((x + right + 0) >> 1) as u8;
    }
}

#[inline(never)]
fn put_sinc_down(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (3) * p1
            + (-6) * p2
            + (20) * p3
            + (20) * p4
            + (-6) * p5
            + (3) * p6
            + (-1) * p7;
        d[i] = clip((dot + 15) >> 5);
    }
}

#[inline(never)]
fn put_quarter_six(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let dot = (1) * p0 + (-7) * p1 + (96) * p2 + (42) * p3 + (-5) * p4 + (1) * p5;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn put_quarter_cubic(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (53) * p1 + (18) * p2 + (-3) * p3;
        d[i] = clip((dot + 32) >> 6);
    }
}

#[inline(never)]
fn put_bilinear_32(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let tr: i32 = a[i + 1] as i32;
        let bl: i32 = a[i + 128] as i32;
        let br: i32 = a[i + 129] as i32;
        d[i] = ((15 * x + 9 * tr + 25 * bl + 15 * br + 32) >> 6) as u8;
    }
}

#[inline(never)]
fn put_bilinear_28(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let tr: i32 = a[i + 1] as i32;
        let bl: i32 = a[i + 128] as i32;
        let br: i32 = a[i + 129] as i32;
        d[i] = ((15 * x + 9 * tr + 25 * bl + 15 * br + 28) >> 6) as u8;
    }
}

#[inline(never)]
fn put_eight_smooth(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (-4) * p1
            + (14) * p2
            + (55) * p3
            + (55) * p4
            + (14) * p5
            + (-4) * p6
            + (-1) * p7;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn put_eight_regular(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (6) * p1
            + (-19) * p2
            + (78) * p3
            + (78) * p4
            + (-19) * p5
            + (6) * p6
            + (-1) * p7;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn put_eight_sharp(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-4) * p0
            + (11) * p1
            + (-23) * p2
            + (80) * p3
            + (80) * p4
            + (-23) * p5
            + (11) * p6
            + (-4) * p7;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn put_linear_eighth(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let dot = (5) * p0 + (3) * p1;
        d[i] = ((dot + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn avg_half_up(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let right: i32 = a[i + 1] as i32;
        let predicted: u8 = ((x + right + 1) >> 1) as u8;
        let pred: i32 = (predicted) as i32;
        d[i] = ((pred + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_sinc_up(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (3) * p1
            + (-6) * p2
            + (20) * p3
            + (20) * p4
            + (-6) * p5
            + (3) * p6
            + (-1) * p7;
        d[i] = ((((clip((dot + 16) >> 5)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_half_down(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let right: i32 = a[i + 1] as i32;
        let predicted: u8 = ((x + right + 0) >> 1) as u8;
        let pred: i32 = (predicted) as i32;
        d[i] = ((pred + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_quarter_six(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let dot = (1) * p0 + (-7) * p1 + (96) * p2 + (42) * p3 + (-5) * p4 + (1) * p5;
        d[i] = ((((clip((dot + 64) >> 7)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_quarter_cubic(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-4) * p0 + (53) * p1 + (18) * p2 + (-3) * p3;
        d[i] = ((((clip((dot + 32) >> 6)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_bilinear_32(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let tr: i32 = a[i + 1] as i32;
        let bl: i32 = a[i + 128] as i32;
        let br: i32 = a[i + 129] as i32;
        let predicted: u8 = ((15 * x + 9 * tr + 25 * bl + 15 * br + 32) >> 6) as u8;
        let pred: i32 = (predicted) as i32;
        d[i] = ((pred + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_bilinear_28(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let tr: i32 = a[i + 1] as i32;
        let bl: i32 = a[i + 128] as i32;
        let br: i32 = a[i + 129] as i32;
        let predicted: u8 = ((15 * x + 9 * tr + 25 * bl + 15 * br + 28) >> 6) as u8;
        let pred: i32 = (predicted) as i32;
        d[i] = ((pred + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_eight_smooth(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (-4) * p1
            + (14) * p2
            + (55) * p3
            + (55) * p4
            + (14) * p5
            + (-4) * p6
            + (-1) * p7;
        d[i] = ((((clip((dot + 64) >> 7)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_eight_regular(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-1) * p0
            + (6) * p1
            + (-19) * p2
            + (78) * p3
            + (78) * p4
            + (-19) * p5
            + (6) * p6
            + (-1) * p7;
        d[i] = ((((clip((dot + 64) >> 7)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_eight_sharp(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let p6: i32 = a[i + 6] as i32;
        let p7: i32 = a[i + 7] as i32;
        let dot = (-4) * p0
            + (11) * p1
            + (-23) * p2
            + (80) * p3
            + (80) * p4
            + (-23) * p5
            + (11) * p6
            + (-4) * p7;
        d[i] = ((((clip((dot + 64) >> 7)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_linear_eighth(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let dot = (5) * p0 + (3) * p1;
        d[i] = ((((dot + 4) >> 3) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn avg_six(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let y: i32 = b[i] as i32;
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let dot = (1) * p0 + (-5) * p1 + (20) * p2 + (20) * p3 + (-5) * p4 + (1) * p5;
        d[i] = ((((clip((dot + 16) >> 5)) as i32) + y + 1) >> 1) as u8;
    }
}

#[inline(never)]
fn eighth_four(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let dot = (-6) * p0 + (123) * p1 + (12) * p2 + (-1) * p3;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn eighth_six(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let p3: i32 = a[i + 3] as i32;
        let p4: i32 = a[i + 4] as i32;
        let p5: i32 = a[i + 5] as i32;
        let dot = (3) * p0 + (-16) * p1 + (77) * p2 + (77) * p3 + (-16) * p4 + (3) * p5;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn diagonal_cubic(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 129] as i32;
        let p2: i32 = a[i + 258] as i32;
        let p3: i32 = a[i + 387] as i32;
        let dot = (-8) * p0 + (72) * p1 + (72) * p2 + (-8) * p3;
        d[i] = clip((dot + 64) >> 7);
    }
}

#[inline(never)]
fn single_weight(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = clip(((7 * x + 4) >> 3) + 12);
    }
}

#[inline(never)]
fn dual_weight(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(((7 * x + 9 * y + 8) >> 4) - 4);
    }
}

#[inline(never)]
fn internal_mean(a: &[i16], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip((x + y + 64) >> 7);
    }
}

#[inline(never)]
fn internal_mix(a: &[i16], b: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip((3 * x + 5 * y + 256) >> 9);
    }
}

#[inline(never)]
fn refine_motion(a: &[u8], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let dot = (11) * p0 + (5) * p1;
        d[i] = ((dot + 2) >> 2) as i16;
    }
}

#[inline(never)]
fn optical_fusion(a: &[i16], b: &[i16], c: &[i16], e: &[i16], f: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let dx: i32 = e[i] as i32;
        let dy: i32 = f[i] as i32;
        let correction = 3 * (z - dx) - 2 * dy;
        d[i] = clip((x + y + correction + 64) >> 7);
    }
}

#[inline(never)]
fn vertical_abs(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let bot: i32 = a[i + 128] as i32;
        let refbot: i32 = b[i + 128] as i32;
        let diff = (x - y) - (bot - refbot);
        let term: i32 = mag(diff);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn vertical_square(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let bot: i32 = a[i + 128] as i32;
        let refbot: i32 = b[i + 128] as i32;
        let diff = (x - y) - (bot - refbot);
        let term: i32 = diff * diff;
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn median_error(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let left: i32 = b[i + 128] as i32;
        let above: i32 = b[i + 1] as i32;
        let corner: i32 = b[i] as i32;
        let term: i32 = mag(x - low(
            high(left, above),
            high(low(left, above), left + above - corner),
        ));
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn noise_energy(a: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let left: i32 = a[i + 128] as i32;
        let top: i32 = a[i + 1] as i32;
        let corner: i32 = a[i + 129] as i32;
        let term: i32 = mag(x + corner - top - left);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn warp_inside(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let u = (i * 19 + 5) & 2047;
        let v = (i * 7 + 11) & 2047;
        let col = u >> 4;
        let line = v >> 4;
        let base = line * 129 + col;
        let right = base + 1;
        let down = base + 129;
        let cross = down + 1;
        let left0: i32 = a[base] as i32;
        let left1: i32 = a[down] as i32;
        let right0: i32 = a[right] as i32;
        let right1: i32 = a[cross] as i32;
        let dx: i32 = (u & 15) as i32;
        let dy: i32 = (v & 15) as i32;
        d[i] = ((((16 - dx) * left0 + dx * right0) * (16 - dy)
            + ((16 - dx) * left1 + dx * right1) * dy
            + 128)
            >> 8) as u8;
    }
}

#[inline(never)]
fn warp_border(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let u = (i * 19 + 5) & 2047;
        let v = (i * 7 + 11) & 2047;
        let col = u >> 4;
        let line = v >> 4;
        let base = line * 128 + col;
        let right = if col == 127 { base } else { base + 1 };
        let down = if line == 127 { base } else { base + 128 };
        let cross = if line == 127 { right } else { right + 128 };
        let left0: i32 = a[base] as i32;
        let left1: i32 = a[down] as i32;
        let right0: i32 = a[right] as i32;
        let right1: i32 = a[cross] as i32;
        let dx: i32 = (u & 15) as i32;
        let dy: i32 = (v & 15) as i32;
        d[i] = ((((16 - dx) * left0 + dx * right0) * (16 - dy)
            + ((16 - dx) * left1 + dx * right1) * dy
            + 128)
            >> 8) as u8;
    }
}

#[inline(never)]
fn boundary_127(_a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = 127u8;
    }
}

#[inline(never)]
fn boundary_128(_a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = 128u8;
    }
}

#[inline(never)]
fn boundary_129(_a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = 129u8;
    }
}

#[inline(never)]
fn boundary_mean_8_both(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..4 {
            let v: i32 = a[i * 4 + j] as i32;
            sum += v;
            let h: i32 = b[i * 4 + j] as i32;
            sum += h;
        }
        d[i] = ((sum + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn boundary_mean_4_row(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..4 {
            let v: i32 = a[i * 4 + j] as i32;
            sum += v;
        }
        d[i] = ((sum + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn boundary_mean_4_column(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..4 {
            let v: i32 = a[i * 64 + j * 16] as i32;
            sum += v;
        }
        d[i] = ((sum + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn boundary_mean_16_both(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..8 {
            let v: i32 = a[i * 8 + j] as i32;
            sum += v;
            let h: i32 = b[i * 8 + j] as i32;
            sum += h;
        }
        d[i] = ((sum + 8) >> 4) as u8;
    }
}

#[inline(never)]
fn boundary_mean_8_row(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..8 {
            let v: i32 = a[i * 8 + j] as i32;
            sum += v;
        }
        d[i] = ((sum + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn boundary_mean_8_column(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..8 {
            let v: i32 = a[i * 128 + j * 16] as i32;
            sum += v;
        }
        d[i] = ((sum + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn boundary_mean_32_both(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let v: i32 = a[i * 16 + j] as i32;
            sum += v;
            let h: i32 = b[i * 16 + j] as i32;
            sum += h;
        }
        d[i] = ((sum + 16) >> 5) as u8;
    }
}

#[inline(never)]
fn boundary_mean_16_row(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let v: i32 = a[i * 16 + j] as i32;
            sum += v;
        }
        d[i] = ((sum + 8) >> 4) as u8;
    }
}

#[inline(never)]
fn boundary_mean_16_column(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..16 {
            let v: i32 = a[i * 256 + j * 16] as i32;
            sum += v;
        }
        d[i] = ((sum + 8) >> 4) as u8;
    }
}

#[inline(never)]
fn quadrant_lower_only(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let top = (i & 32) == 0;

        let has_side = !top;
        d[i] = if has_side { a[i] } else { 128u8 };
    }
}

#[inline(never)]
fn quadrant_upper_only(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let top = (i & 32) == 0;

        let has_side = top;
        d[i] = if has_side { a[i] } else { 128u8 };
    }
}

#[inline(never)]
fn quadrant_lower_top(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let top = (i & 32) == 0;
        let left = (i & 4) == 0;
        let has_side = !top;
        d[i] = if has_side && left {
            ((x + y + 1) >> 1) as u8
        } else if has_side && !top {
            a[i]
        } else {
            b[i]
        };
    }
}

#[inline(never)]
fn quadrant_upper_top(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let top = (i & 32) == 0;
        let left = (i & 4) == 0;
        let has_side = top;
        d[i] = if has_side && left {
            ((x + y + 1) >> 1) as u8
        } else if has_side && !top {
            a[i]
        } else {
            b[i]
        };
    }
}

#[inline(never)]
fn from_top(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[(i / 64) * 8 + (i & 7)];
    }
}

#[inline(never)]
fn from_left(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        d[i] = a[i / 8];
    }
}

#[inline(never)]
fn edge_plane(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        d[i] = clip(x + y - z);
    }
}

#[inline(never)]
fn smooth_top(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p2: i32 = a[i + 2] as i32;
        let dot = (1) * p0 + (2) * p1 + (1) * p2;
        d[i] = ((dot + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn smooth_left(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let p0: i32 = a[i] as i32;
        let p1: i32 = a[i + 16] as i32;
        let p2: i32 = a[i + 32] as i32;
        let dot = (1) * p0 + (2) * p1 + (1) * p2;
        d[i] = ((dot + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn project_down_left(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 3) & 7;
        let start = (i / 64) * 32 + ((i & 7) + pos) * 1;
        let p: i32 = a[start] as i32;
        let q: i32 = a[start + 1] as i32;
        let r: i32 = a[start + 2] as i32;
        d[i] = ((p + 2 * q + r + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn project_down_right(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 3) & 7;
        let start = (i / 64) * 32 + ((i & 7) + 8 - pos) * 1;
        let p: i32 = a[start] as i32;
        let q: i32 = a[start + 1] as i32;
        let r: i32 = a[start + 2] as i32;
        d[i] = ((p + 2 * q + r + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn project_vertical_left(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 3) & 7;
        let start = (i / 64) * 32 + ((i & 7) + (pos >> 1)) * 1;
        let p: i32 = a[start] as i32;
        let q: i32 = a[start + 1] as i32;
        let r: i32 = a[start + 2] as i32;
        d[i] = if (pos & 1) == 0 {
            ((p + q + 1) >> 1) as u8
        } else {
            ((p + 2 * q + r + 2) >> 2) as u8
        };
    }
}

#[inline(never)]
fn project_vertical_right(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = (i >> 3) & 7;
        let start = (i / 64) * 32 + ((i & 7) + 8 - (pos >> 1)) * 1;
        let p: i32 = a[start] as i32;
        let q: i32 = a[start + 1] as i32;
        let r: i32 = a[start + 2] as i32;
        d[i] = if (pos & 1) == 0 {
            ((p + q + 1) >> 1) as u8
        } else {
            ((p + 2 * q + r + 2) >> 2) as u8
        };
    }
}

#[inline(never)]
fn project_horizontal_down(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = i & 7;
        let start = (i / 64) * 512 + (((i >> 3) & 7) + 8 - (pos >> 1)) * 16;
        let p: i32 = a[start] as i32;
        let q: i32 = a[start + 16] as i32;
        let r: i32 = a[start + 32] as i32;
        d[i] = if (pos & 1) == 0 {
            ((p + q + 1) >> 1) as u8
        } else {
            ((p + 2 * q + r + 2) >> 2) as u8
        };
    }
}

#[inline(never)]
fn project_horizontal_up(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let pos = i & 7;
        let start = (i / 64) * 512 + (((i >> 3) & 7) + (pos >> 1)) * 16;
        let p: i32 = a[start] as i32;
        let q: i32 = a[start + 16] as i32;
        let r: i32 = a[start + 32] as i32;
        d[i] = if (pos & 1) == 0 {
            ((p + q + 1) >> 1) as u8
        } else {
            ((p + 2 * q + r + 2) >> 2) as u8
        };
    }
}

#[inline(never)]
fn cross_down_left(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let j = i + 1;
        let t: i32 = a[i + 1] as i32;
        let l: i32 = b[j] as i32;
        d[i] = ((x + t + y + l + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn cross_down_left_extend(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let j = if (i & 3) == 3 { i } else { i + 1 };
        let t: i32 = a[i + 1] as i32;
        let l: i32 = b[j] as i32;
        d[i] = ((x + t + y + l + 2) >> 2) as u8;
    }
}

#[inline(never)]
fn cross_vertical_left(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let j = i + 1;
        let t: i32 = a[i + 1] as i32;
        let l: i32 = b[j] as i32;
        d[i] = ((3 * x + 3 * t + y + l + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn cross_vertical_left_extend(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let j = if (i & 3) == 3 { i } else { i + 1 };
        let t: i32 = a[i + 1] as i32;
        let l: i32 = b[j] as i32;
        d[i] = ((3 * x + 3 * t + y + l + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn cross_horizontal_up(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let j = i + 1;
        let t: i32 = a[i + 1] as i32;
        let l: i32 = b[j] as i32;
        d[i] = ((x + t + 3 * y + 3 * l + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn cross_horizontal_up_extend(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let j = if (i & 3) == 3 { i } else { i + 1 };
        let t: i32 = a[i + 1] as i32;
        let l: i32 = b[j] as i32;
        d[i] = ((x + t + 3 * y + 3 * l + 4) >> 3) as u8;
    }
}

#[inline(never)]
fn cross_average(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = ((x + y) >> 1) as u8;
    }
}

#[inline(never)]
fn ramp_5(a: &[u8], b: &[i16], c: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let col: i32 = (i & 15) as i32;
        let line: i32 = ((i >> 4) & 15) as i32;
        d[i] = clip(x + (5 * ((col - 7) * y + (line - 7) * z) >> 7));
    }
}

#[inline(never)]
fn ramp_1(a: &[u8], b: &[i16], c: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let col: i32 = (i & 15) as i32;
        let line: i32 = ((i >> 4) & 15) as i32;
        d[i] = clip(x + (1 * ((col - 7) * y + (line - 7) * z) >> 7));
    }
}

#[inline(never)]
fn ramp_3(a: &[u8], b: &[i16], c: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let col: i32 = (i & 15) as i32;
        let line: i32 = ((i >> 4) & 15) as i32;
        d[i] = clip(x + (3 * ((col - 7) * y + (line - 7) * z) >> 7));
    }
}

#[inline(never)]
fn planar_blend(a: &[u8], b: &[u8], c: &[u8], e: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let z: i32 = c[i] as i32;
        let col: i32 = (i & 7) as i32;
        let line: i32 = ((i >> 3) & 7) as i32;
        let down: i32 = e[i] as i32;
        d[i] =
            (((7 - col) * x + (col + 1) * y + (7 - line) * z + (line + 1) * down + 8) >> 4) as u8;
    }
}

#[inline(never)]
fn smooth_reference(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let pos: i32 = (i & 63) as i32;
        d[i] = (((64 - pos) * x + pos * y + 32) >> 6) as u8;
    }
}

#[inline(never)]
fn angular_top(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let phase = (i & 31) * 13;
        let j = i + (phase >> 5) * 1;
        let frac: i32 = (phase & 31) as i32;
        let p: i32 = a[j] as i32;
        let q: i32 = a[j + 1] as i32;
        d[i] = (((32 - frac) * p + frac * q + 16) >> 5) as u8;
    }
}

#[inline(never)]
fn angular_left(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let phase = (i & 31) * 13;
        let j = i + (phase >> 5) * 32;
        let frac: i32 = (phase & 31) as i32;
        let p: i32 = a[j] as i32;
        let q: i32 = a[j + 32] as i32;
        d[i] = (((32 - frac) * p + frac * q + 16) >> 5) as u8;
    }
}

#[inline(never)]
fn matrix_predict(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let mut sum = 0i32;
        for j in 0usize..8 {
            let sample: i32 = a[i * 8 + j] as i32;
            let weight: i32 = b[(i & 15) * 8 + j] as i32;
            sum += (sample - 128) * ((weight & 63) - 32);
        }
        d[i] = clip(((sum + 32) >> 6) + 128);
    }
}

#[inline(never)]
fn triangular_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let raw = (p1 - 4 * p0 + 4 * q0 - q1) / 8;
        let amount = high(0, low(mag(raw), 24 - mag(raw)));
        let change = if raw < 0 { -amount } else { amount };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn limit_lookup_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let raw = (p1 - q1 + 3 * (q0 - p0) + 4) >> 3;
        let amount = high(0, 15 - mag(mag(raw) - 15));
        let change = if raw < 0 { -amount } else { amount };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn smooth_if_flat_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let q2: i32 = a[i + 5] as i32;
        let curve = (2 * (p1 - q1) - 5 * (p0 - q0) + 4) >> 3;
        let near = low(mag(p2 - p1), mag(q2 - q1));
        let bound = low(mag(p0 - q0) >> 1, high(0, mag(curve) - near));
        let change = if mag(curve) >= 16 {
            0i32
        } else if curve < 0 {
            -bound
        } else {
            bound
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn weak_luma_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let q2: i32 = a[i + 5] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        let limit = 2
            + (if mag(p2 - p0) < 24 { 1i32 } else { 0i32 })
            + (if mag(q2 - q0) < 24 { 1i32 } else { 0i32 });
        let change = if active {
            low(limit, high(-limit, (4 * (q0 - p0) + p1 - q1 + 4) >> 3))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn weak_luma_field(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 2] as i32;
        let p0: i32 = a[i + 4] as i32;
        let q0: i32 = a[i + 6] as i32;
        let q1: i32 = a[i + 8] as i32;
        let q2: i32 = a[i + 10] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        let limit = 2
            + (if mag(p2 - p0) < 24 { 1i32 } else { 0i32 })
            + (if mag(q2 - q0) < 24 { 1i32 } else { 0i32 });
        let change = if active {
            low(limit, high(-limit, (4 * (q0 - p0) + p1 - q1 + 4) >> 3))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn strong_luma_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let q2: i32 = a[i + 5] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        d[2 * i] = clip(if active {
            (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            (q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3
        } else {
            q0
        });
    }
}

#[inline(never)]
fn strong_luma_field(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 2] as i32;
        let p0: i32 = a[i + 4] as i32;
        let q0: i32 = a[i + 6] as i32;
        let q1: i32 = a[i + 8] as i32;
        let q2: i32 = a[i + 10] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        d[2 * i] = clip(if active {
            (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            (q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3
        } else {
            q0
        });
    }
}

#[inline(never)]
fn deblock_luma_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let raw = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
        let change = if mag(raw) < 60 {
            high(-6, low(6, raw))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn deblock_luma_h_masked(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let raw = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
        let change = if mag(raw) < 60 {
            high(-6, low(6, raw))
        } else {
            0i32
        };
        d[2 * i] = if (i & 4) == 0 {
            clip(p0 + change)
        } else {
            (p0) as u8
        };
        d[2 * i + 1] = if (i & 8) == 0 {
            clip(q0 - change)
        } else {
            (q0) as u8
        };
    }
}

#[inline(never)]
fn weak_chroma_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        let limit = 3i32;
        let change = if active {
            low(limit, high(-limit, (4 * (q0 - p0) + p1 - q1 + 4) >> 3))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn weak_chroma_field(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 2] as i32;
        let p0: i32 = a[i + 4] as i32;
        let q0: i32 = a[i + 6] as i32;
        let q1: i32 = a[i + 8] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        let limit = 3i32;
        let change = if active {
            low(limit, high(-limit, (4 * (q0 - p0) + p1 - q1 + 4) >> 3))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn strong_chroma_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        d[2 * i] = clip(if active {
            (2 * p1 + p0 + q1 + 2) >> 2
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            (2 * q1 + q0 + p1 + 2) >> 2
        } else {
            q0
        });
    }
}

#[inline(never)]
fn strong_chroma_field(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 2] as i32;
        let p0: i32 = a[i + 4] as i32;
        let q0: i32 = a[i + 6] as i32;
        let q1: i32 = a[i + 8] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        d[2 * i] = clip(if active {
            (2 * p1 + p0 + q1 + 2) >> 2
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            (2 * q1 + q0 + p1 + 2) >> 2
        } else {
            q0
        });
    }
}

#[inline(never)]
fn deblock_chroma_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let raw = (4 * (q0 - p0) + p1 - q1 + 4) >> 3;
        let change = high(-6, low(6, raw));
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn deblock_chroma_h_masked(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let raw = (4 * (q0 - p0) + p1 - q1 + 4) >> 3;
        let change = high(-6, low(6, raw));
        d[2 * i] = if (i & 4) == 0 {
            clip(p0 + change)
        } else {
            (p0) as u8
        };
        d[2 * i + 1] = if (i & 8) == 0 {
            clip(q0 - change)
        } else {
            (q0) as u8
        };
    }
}

#[inline(never)]
fn simple_pair_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let change = if active { (slope + 4) >> 3 } else { 0i32 };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn boundary_inner_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let rough = high(mag(p1 - p0), mag(q1 - q0));
        let use_filter = active && rough <= 32;
        let change = if use_filter { (slope + 4) >> 3 } else { 0i32 };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn boundary_outer_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let rough = high(mag(p1 - p0), mag(q1 - q0));
        let use_filter = active && rough <= 32;
        let change = if use_filter {
            if rough > 7 {
                (slope + 4) >> 3
            } else {
                (27 * slope + 63) >> 7
            }
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn adaptive_4_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        d[2 * i] = clip(if active { p0 + ((slope + 4) >> 3) } else { p0 });
        d[2 * i + 1] = clip(if active { q0 - ((slope + 3) >> 3) } else { q0 });
    }
}

#[inline(never)]
fn adaptive_8_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let q2: i32 = a[i + 5] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let smooth = high(mag(p2 - p0), mag(q2 - q0)) < 4;
        d[2 * i] = clip(if active {
            if smooth {
                (2 * p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3
            } else {
                p0 + ((slope + 4) >> 3)
            }
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            if smooth {
                (2 * q2 + q1 + 2 * q0 + p0 + p1 + p2 + 4) >> 3
            } else {
                q0 - ((slope + 3) >> 3)
            }
        } else {
            q0
        });
    }
}

#[inline(never)]
fn adaptive_16_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let q2: i32 = a[i + 5] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let smooth = high(mag(p2 - p0), mag(q2 - q0)) < 4;
        d[2 * i] = clip(if active {
            if smooth {
                (6 * p2 + p1 + 2 * p0 + q0 + q1 + 5 * q2 + 8) >> 4
            } else {
                p0 + ((slope + 4) >> 3)
            }
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            if smooth {
                (6 * q2 + q1 + 2 * q0 + p0 + p1 + 5 * p2 + 8) >> 4
            } else {
                q0 - ((slope + 3) >> 3)
            }
        } else {
            q0
        });
    }
}

#[inline(never)]
fn adaptive_mix_h(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 1] as i32;
        let p0: i32 = a[i + 2] as i32;
        let q0: i32 = a[i + 3] as i32;
        let q1: i32 = a[i + 4] as i32;
        let q2: i32 = a[i + 5] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let smooth = high(mag(p2 - p0), mag(q2 - q0)) < 4 && (i & 8) == 0;
        d[2 * i] = clip(if active {
            if smooth {
                (2 * p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3
            } else {
                p0 + ((slope + 4) >> 3)
            }
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            if smooth {
                (2 * q2 + q1 + 2 * q0 + p0 + p1 + p2 + 4) >> 3
            } else {
                q0 - ((slope + 3) >> 3)
            }
        } else {
            q0
        });
    }
}

#[inline(never)]
fn triangular_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let raw = (p1 - 4 * p0 + 4 * q0 - q1) / 8;
        let amount = high(0, low(mag(raw), 24 - mag(raw)));
        let change = if raw < 0 { -amount } else { amount };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn limit_lookup_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let raw = (p1 - q1 + 3 * (q0 - p0) + 4) >> 3;
        let amount = high(0, 15 - mag(mag(raw) - 15));
        let change = if raw < 0 { -amount } else { amount };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn smooth_if_flat_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let q2: i32 = a[i + 640] as i32;
        let curve = (2 * (p1 - q1) - 5 * (p0 - q0) + 4) >> 3;
        let near = low(mag(p2 - p1), mag(q2 - q1));
        let bound = low(mag(p0 - q0) >> 1, high(0, mag(curve) - near));
        let change = if mag(curve) >= 16 {
            0i32
        } else if curve < 0 {
            -bound
        } else {
            bound
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn weak_luma_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let q2: i32 = a[i + 640] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        let limit = 2
            + (if mag(p2 - p0) < 24 { 1i32 } else { 0i32 })
            + (if mag(q2 - q0) < 24 { 1i32 } else { 0i32 });
        let change = if active {
            low(limit, high(-limit, (4 * (q0 - p0) + p1 - q1 + 4) >> 3))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn strong_luma_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let q2: i32 = a[i + 640] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        d[2 * i] = clip(if active {
            (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            (q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3
        } else {
            q0
        });
    }
}

#[inline(never)]
fn deblock_luma_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let raw = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
        let change = if mag(raw) < 60 {
            high(-6, low(6, raw))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn deblock_luma_v_masked(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let raw = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
        let change = if mag(raw) < 60 {
            high(-6, low(6, raw))
        } else {
            0i32
        };
        d[2 * i] = if (i & 4) == 0 {
            clip(p0 + change)
        } else {
            (p0) as u8
        };
        d[2 * i + 1] = if (i & 8) == 0 {
            clip(q0 - change)
        } else {
            (q0) as u8
        };
    }
}

#[inline(never)]
fn weak_chroma_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        let limit = 3i32;
        let change = if active {
            low(limit, high(-limit, (4 * (q0 - p0) + p1 - q1 + 4) >> 3))
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn strong_chroma_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let active = mag(p0 - q0) < 64 && mag(p1 - p0) < 24 && mag(q1 - q0) < 24;
        d[2 * i] = clip(if active {
            (2 * p1 + p0 + q1 + 2) >> 2
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            (2 * q1 + q0 + p1 + 2) >> 2
        } else {
            q0
        });
    }
}

#[inline(never)]
fn deblock_chroma_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let raw = (4 * (q0 - p0) + p1 - q1 + 4) >> 3;
        let change = high(-6, low(6, raw));
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn deblock_chroma_v_masked(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let raw = (4 * (q0 - p0) + p1 - q1 + 4) >> 3;
        let change = high(-6, low(6, raw));
        d[2 * i] = if (i & 4) == 0 {
            clip(p0 + change)
        } else {
            (p0) as u8
        };
        d[2 * i + 1] = if (i & 8) == 0 {
            clip(q0 - change)
        } else {
            (q0) as u8
        };
    }
}

#[inline(never)]
fn simple_pair_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let change = if active { (slope + 4) >> 3 } else { 0i32 };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn boundary_inner_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let rough = high(mag(p1 - p0), mag(q1 - q0));
        let use_filter = active && rough <= 32;
        let change = if use_filter { (slope + 4) >> 3 } else { 0i32 };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn boundary_outer_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let rough = high(mag(p1 - p0), mag(q1 - q0));
        let use_filter = active && rough <= 32;
        let change = if use_filter {
            if rough > 7 {
                (slope + 4) >> 3
            } else {
                (27 * slope + 63) >> 7
            }
        } else {
            0i32
        };
        d[2 * i] = clip(p0 + change);
        d[2 * i + 1] = clip(q0 - change);
    }
}

#[inline(never)]
fn adaptive_4_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        d[2 * i] = clip(if active { p0 + ((slope + 4) >> 3) } else { p0 });
        d[2 * i + 1] = clip(if active { q0 - ((slope + 3) >> 3) } else { q0 });
    }
}

#[inline(never)]
fn adaptive_8_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let q2: i32 = a[i + 640] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let smooth = high(mag(p2 - p0), mag(q2 - q0)) < 4;
        d[2 * i] = clip(if active {
            if smooth {
                (2 * p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3
            } else {
                p0 + ((slope + 4) >> 3)
            }
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            if smooth {
                (2 * q2 + q1 + 2 * q0 + p0 + p1 + p2 + 4) >> 3
            } else {
                q0 - ((slope + 3) >> 3)
            }
        } else {
            q0
        });
    }
}

#[inline(never)]
fn adaptive_16_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let q2: i32 = a[i + 640] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let smooth = high(mag(p2 - p0), mag(q2 - q0)) < 4;
        d[2 * i] = clip(if active {
            if smooth {
                (6 * p2 + p1 + 2 * p0 + q0 + q1 + 5 * q2 + 8) >> 4
            } else {
                p0 + ((slope + 4) >> 3)
            }
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            if smooth {
                (6 * q2 + q1 + 2 * q0 + p0 + p1 + 5 * p2 + 8) >> 4
            } else {
                q0 - ((slope + 3) >> 3)
            }
        } else {
            q0
        });
    }
}

#[inline(never)]
fn adaptive_mix_v(a: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p2: i32 = a[i] as i32;
        let p1: i32 = a[i + 128] as i32;
        let p0: i32 = a[i + 256] as i32;
        let q0: i32 = a[i + 384] as i32;
        let q1: i32 = a[i + 512] as i32;
        let q2: i32 = a[i + 640] as i32;
        let active = 2 * mag(p0 - q0) + (mag(p1 - q1) >> 1) <= 64;
        let slope = high(-128, low(127, p1 - q1 + 3 * (q0 - p0)));
        let smooth = high(mag(p2 - p0), mag(q2 - q0)) < 4 && (i & 8) == 0;
        d[2 * i] = clip(if active {
            if smooth {
                (2 * p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3
            } else {
                p0 + ((slope + 4) >> 3)
            }
        } else {
            p0
        });
        d[2 * i + 1] = clip(if active {
            if smooth {
                (2 * q2 + q1 + 2 * q0 + p0 + p1 + p2 + 4) >> 3
            } else {
                q0 - ((slope + 3) >> 3)
            }
        } else {
            q0
        });
    }
}

#[inline(never)]
fn field_byte(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let row0a: i32 = a[i + 256] as i32;
        let row0b: i32 = a[i + 512] as i32;
        let row0c: i32 = a[i] as i32;
        let row0e: i32 = a[i + 768] as i32;
        let row0prev: i32 = b[i] as i32;
        let row0next: i32 = c[i] as i32;
        let row0mid = (row0prev + row0next) >> 1;
        let row0radius = high(mag(row0prev - row0next) >> 1, mag(row0a - row0b) >> 1);
        d[i] = clip(low(
            row0mid + row0radius,
            high(
                row0mid - row0radius,
                (9 * row0a + 9 * row0b - row0c - row0e + 8) >> 4,
            ),
        ));
    }
}

#[inline(never)]
fn field_deep(a: &[u16], b: &[u16], c: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let row0a: i32 = a[i + 256] as i32;
        let row0b: i32 = a[i + 512] as i32;
        let row0c: i32 = a[i] as i32;
        let row0e: i32 = a[i + 768] as i32;
        let row0prev: i32 = b[i] as i32;
        let row0next: i32 = c[i] as i32;
        let row0mid = (row0prev + row0next) >> 1;
        let row0radius = high(mag(row0prev - row0next) >> 1, mag(row0a - row0b) >> 1);
        d[i] = clip_wide(low(
            row0mid + row0radius,
            high(
                row0mid - row0radius,
                (9 * row0a + 9 * row0b - row0c - row0e + 8) >> 4,
            ),
        ));
    }
}

#[inline(never)]
fn field_three(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let row0a: i32 = a[i + 256] as i32;
        let row0b: i32 = a[i + 512] as i32;
        let row0c: i32 = a[i] as i32;
        let row0e: i32 = a[i + 768] as i32;
        let row0prev: i32 = b[i] as i32;
        let row0next: i32 = c[i] as i32;
        let row0mid = (row0prev + row0next) >> 1;
        let row0radius = high(mag(row0prev - row0next) >> 1, mag(row0a - row0b) >> 1);
        d[i] = clip(low(
            row0mid + row0radius,
            high(
                row0mid - row0radius,
                (9 * row0a + 9 * row0b - row0c - row0e + 8) >> 4,
            ),
        ));
        let row1a: i32 = a[i + 384] as i32;
        let row1b: i32 = a[i + 640] as i32;
        let row1c: i32 = a[i + 128] as i32;
        let row1e: i32 = a[i + 896] as i32;
        let row1prev: i32 = b[i + 128] as i32;
        let row1next: i32 = c[i + 128] as i32;
        let row1mid = (row1prev + row1next) >> 1;
        let row1radius = high(mag(row1prev - row1next) >> 1, mag(row1a - row1b) >> 1);
        d[i + 16384] = clip(low(
            row1mid + row1radius,
            high(
                row1mid - row1radius,
                (9 * row1a + 9 * row1b - row1c - row1e + 8) >> 4,
            ),
        ));
        let row2a: i32 = a[i + 512] as i32;
        let row2b: i32 = a[i + 768] as i32;
        let row2c: i32 = a[i + 256] as i32;
        let row2e: i32 = a[i + 1024] as i32;
        let row2prev: i32 = b[i + 256] as i32;
        let row2next: i32 = c[i + 256] as i32;
        let row2mid = (row2prev + row2next) >> 1;
        let row2radius = high(mag(row2prev - row2next) >> 1, mag(row2a - row2b) >> 1);
        d[i + 32768] = clip(low(
            row2mid + row2radius,
            high(
                row2mid - row2radius,
                (9 * row2a + 9 * row2b - row2c - row2e + 8) >> 4,
            ),
        ));
    }
}

#[inline(never)]
fn field_edge(a: &[u8], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let row0a: i32 = a[i + 256] as i32;
        let row0b: i32 = a[i + 512] as i32;
        let row0prev: i32 = b[i] as i32;
        let row0next: i32 = c[i] as i32;
        let row0mid = (row0prev + row0next) >> 1;
        let row0radius = high(mag(row0prev - row0next) >> 1, mag(row0a - row0b) >> 1);
        d[i] = clip(low(
            row0mid + row0radius,
            high(row0mid - row0radius, (row0a + row0b) >> 1),
        ));
    }
}

#[inline(never)]
fn field_intra(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let row0a: i32 = a[i + 256] as i32;
        let row0b: i32 = a[i + 512] as i32;
        let row0c: i32 = a[i] as i32;
        let row0e: i32 = a[i + 768] as i32;
        d[i] = clip((9 * row0a + 9 * row0b - row0c - row0e + 8) >> 4);
    }
}

#[inline(never)]
fn diamond_luma(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let middle: i32 = a[i + 384] as i32;
        let mut sum = 0i32;
        let lo0: i32 = a[i + 383] as i32;
        let hi0: i32 = a[i + 385] as i32;
        let weight0: i32 = b[0] as i32;
        sum += ((weight0 & 31) - 16)
            * (low(15, high(-15, lo0 - middle)) + low(15, high(-15, hi0 - middle)));
        let lo1: i32 = a[i + 382] as i32;
        let hi1: i32 = a[i + 386] as i32;
        let weight1: i32 = b[1] as i32;
        sum += ((weight1 & 31) - 16)
            * (low(15, high(-15, lo1 - middle)) + low(15, high(-15, hi1 - middle)));
        let lo2: i32 = a[i + 381] as i32;
        let hi2: i32 = a[i + 387] as i32;
        let weight2: i32 = b[2] as i32;
        sum += ((weight2 & 31) - 16)
            * (low(15, high(-15, lo2 - middle)) + low(15, high(-15, hi2 - middle)));
        let lo3: i32 = a[i + 256] as i32;
        let hi3: i32 = a[i + 512] as i32;
        let weight3: i32 = b[3] as i32;
        sum += ((weight3 & 31) - 16)
            * (low(15, high(-15, lo3 - middle)) + low(15, high(-15, hi3 - middle)));
        let lo4: i32 = a[i + 255] as i32;
        let hi4: i32 = a[i + 513] as i32;
        let weight4: i32 = b[4] as i32;
        sum += ((weight4 & 31) - 16)
            * (low(15, high(-15, lo4 - middle)) + low(15, high(-15, hi4 - middle)));
        let lo5: i32 = a[i + 254] as i32;
        let hi5: i32 = a[i + 514] as i32;
        let weight5: i32 = b[5] as i32;
        sum += ((weight5 & 31) - 16)
            * (low(15, high(-15, lo5 - middle)) + low(15, high(-15, hi5 - middle)));
        let lo6: i32 = a[i + 257] as i32;
        let hi6: i32 = a[i + 511] as i32;
        let weight6: i32 = b[6] as i32;
        sum += ((weight6 & 31) - 16)
            * (low(15, high(-15, lo6 - middle)) + low(15, high(-15, hi6 - middle)));
        let lo7: i32 = a[i + 258] as i32;
        let hi7: i32 = a[i + 510] as i32;
        let weight7: i32 = b[7] as i32;
        sum += ((weight7 & 31) - 16)
            * (low(15, high(-15, lo7 - middle)) + low(15, high(-15, hi7 - middle)));
        let lo8: i32 = a[i + 128] as i32;
        let hi8: i32 = a[i + 640] as i32;
        let weight8: i32 = b[8] as i32;
        sum += ((weight8 & 31) - 16)
            * (low(15, high(-15, lo8 - middle)) + low(15, high(-15, hi8 - middle)));
        let lo9: i32 = a[i + 127] as i32;
        let hi9: i32 = a[i + 641] as i32;
        let weight9: i32 = b[9] as i32;
        sum += ((weight9 & 31) - 16)
            * (low(15, high(-15, lo9 - middle)) + low(15, high(-15, hi9 - middle)));
        let lo10: i32 = a[i + 129] as i32;
        let hi10: i32 = a[i + 639] as i32;
        let weight10: i32 = b[10] as i32;
        sum += ((weight10 & 31) - 16)
            * (low(15, high(-15, lo10 - middle)) + low(15, high(-15, hi10 - middle)));
        let lo11: i32 = a[i] as i32;
        let hi11: i32 = a[i + 768] as i32;
        let weight11: i32 = b[11] as i32;
        sum += ((weight11 & 31) - 16)
            * (low(15, high(-15, lo11 - middle)) + low(15, high(-15, hi11 - middle)));
        d[i] = clip(middle + ((sum + 64) >> 7));
    }
}

#[inline(never)]
fn diamond_chroma(a: &[u8], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let middle: i32 = a[i + 384] as i32;
        let mut sum = 0i32;
        let lo0: i32 = a[i + 383] as i32;
        let hi0: i32 = a[i + 385] as i32;
        let weight0: i32 = b[0] as i32;
        sum += ((weight0 & 31) - 16)
            * (low(15, high(-15, lo0 - middle)) + low(15, high(-15, hi0 - middle)));
        let lo1: i32 = a[i + 382] as i32;
        let hi1: i32 = a[i + 386] as i32;
        let weight1: i32 = b[1] as i32;
        sum += ((weight1 & 31) - 16)
            * (low(15, high(-15, lo1 - middle)) + low(15, high(-15, hi1 - middle)));
        let lo2: i32 = a[i + 256] as i32;
        let hi2: i32 = a[i + 512] as i32;
        let weight2: i32 = b[2] as i32;
        sum += ((weight2 & 31) - 16)
            * (low(15, high(-15, lo2 - middle)) + low(15, high(-15, hi2 - middle)));
        let lo3: i32 = a[i + 257] as i32;
        let hi3: i32 = a[i + 511] as i32;
        let weight3: i32 = b[3] as i32;
        sum += ((weight3 & 31) - 16)
            * (low(15, high(-15, lo3 - middle)) + low(15, high(-15, hi3 - middle)));
        let lo4: i32 = a[i + 255] as i32;
        let hi4: i32 = a[i + 513] as i32;
        let weight4: i32 = b[4] as i32;
        sum += ((weight4 & 31) - 16)
            * (low(15, high(-15, lo4 - middle)) + low(15, high(-15, hi4 - middle)));
        let lo5: i32 = a[i + 128] as i32;
        let hi5: i32 = a[i + 640] as i32;
        let weight5: i32 = b[5] as i32;
        sum += ((weight5 & 31) - 16)
            * (low(15, high(-15, lo5 - middle)) + low(15, high(-15, hi5 - middle)));
        d[i] = clip(middle + ((sum + 64) >> 7));
    }
}

#[inline(never)]
fn direction_class(a: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let centre: i32 = a[i + 129] as i32;
        let top: i32 = a[i + 1] as i32;
        let bottom: i32 = a[i + 257] as i32;
        let left: i32 = a[i + 128] as i32;
        let right: i32 = a[i + 130] as i32;
        let hv = mag(2 * centre - left - right);
        let vv = mag(2 * centre - top - bottom);
        d[i] = (low(15, (hv + vv) >> 5) + if hv > vv { 16i32 } else { 0i32 }) as u8;
    }
}

#[inline(never)]
fn split_pcm(a: &[f32], d: &mut [i16]) {
    for i in 0usize..16384 {
        d[i] = clamp16(to_signed(f32::round_ties_even(a[i * 2] * 32768.0f32)));
        d[i + 16384] = clamp16(to_signed(f32::round_ties_even(a[i * 2 + 1] * 32768.0f32)));
    }
}

#[inline(never)]
fn merge_pcm(a: &[f32], b: &[f32], d: &mut [i16]) {
    for i in 0usize..a.len() {
        d[i * 2] = clamp16(to_signed(f32::round_ties_even(a[i] * 32768.0f32)));
        d[i * 2 + 1] = clamp16(to_signed(f32::round_ties_even(b[i] * 32768.0f32)));
    }
}

#[inline(never)]
fn complex_interpolate(a: &[f32], b: &[f32], d: &mut [f32]) {
    let mut gain = 0.25f32;
    for i in 0usize..16384 {
        gain += 0.0000152587890625f32;
        let anti = 1.0f32 - gain;
        let j = i * 2;
        d[j] = gain * a[j] - anti * a[j + 1] + anti * b[j] + gain * b[j + 1];
        d[j + 1] = gain * a[j + 1] + anti * a[j] + anti * b[j + 1] - gain * b[j];
    }
}

#[inline(never)]
fn harmonic_phase_1(a: &[f32], b: &[f32], c: &[f32], e: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i * 2;
        let k = 2 * (i & 511);
        let tone = b[i] > 0.0f32;
        d[j] = a[j] + if tone { 0.0f32 } else { c[i] * e[k] };
        d[j + 1] = a[j + 1]
            + if tone {
                if (i & 1) == 0 {
                    b[i]
                } else {
                    -b[i]
                }
            } else {
                c[i] * e[k + 1]
            };
    }
}

#[inline(never)]
fn harmonic_phase_2(a: &[f32], b: &[f32], c: &[f32], e: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i * 2;
        let k = 2 * (i & 511);
        let tone = b[i] > 0.0f32;
        d[j] = a[j] + if tone { -b[i] } else { c[i] * e[k] };
        d[j + 1] = a[j + 1] + if tone { 0.0f32 } else { c[i] * e[k + 1] };
    }
}

#[inline(never)]
fn harmonic_phase_3(a: &[f32], b: &[f32], c: &[f32], e: &[f32], d: &mut [f32]) {
    for i in 0usize..16384 {
        let j = i * 2;
        let k = 2 * (i & 511);
        let tone = b[i] > 0.0f32;
        d[j] = a[j] + if tone { 0.0f32 } else { c[i] * e[k] };
        d[j + 1] = a[j + 1]
            + if tone {
                if (i & 1) == 1 {
                    b[i]
                } else {
                    -b[i]
                }
            } else {
                c[i] * e[k + 1]
            };
    }
}

#[inline(never)]
fn scaled_cosine(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let w0: i32 = b[i * 8 + 0] as i32;
        let w1: i32 = b[i * 8 + 1] as i32;
        let w2: i32 = b[i * 8 + 2] as i32;
        let w3: i32 = b[i * 8 + 3] as i32;
        let w4: i32 = b[i * 8 + 4] as i32;
        let w5: i32 = b[i * 8 + 5] as i32;
        let w6: i32 = b[i * 8 + 6] as i32;
        let w7: i32 = b[i * 8 + 7] as i32;
        let row0 = ((64) * p0 * (w0 & 31)
            + (89) * p1 * (w1 & 31)
            + (84) * p2 * (w2 & 31)
            + (75) * p3 * (w3 & 31)
            + (64) * p4 * (w4 & 31)
            + (50) * p5 * (w5 & 31)
            + (35) * p6 * (w6 & 31)
            + (18) * p7 * (w7 & 31)
            + 1024)
            >> 11;
        d[4 * i] = clamp16(row0);
        let row1 = ((64) * p0 * (w0 & 31)
            + (75) * p1 * (w1 & 31)
            + (35) * p2 * (w2 & 31)
            + (-18) * p3 * (w3 & 31)
            + (-64) * p4 * (w4 & 31)
            + (-89) * p5 * (w5 & 31)
            + (-84) * p6 * (w6 & 31)
            + (-50) * p7 * (w7 & 31)
            + 1024)
            >> 11;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((64) * p0 * (w0 & 31)
            + (50) * p1 * (w1 & 31)
            + (-35) * p2 * (w2 & 31)
            + (-89) * p3 * (w3 & 31)
            + (-64) * p4 * (w4 & 31)
            + (18) * p5 * (w5 & 31)
            + (84) * p6 * (w6 & 31)
            + (75) * p7 * (w7 & 31)
            + 1024)
            >> 11;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((64) * p0 * (w0 & 31)
            + (18) * p1 * (w1 & 31)
            + (-84) * p2 * (w2 & 31)
            + (-50) * p3 * (w3 & 31)
            + (64) * p4 * (w4 & 31)
            + (75) * p5 * (w5 & 31)
            + (-35) * p6 * (w6 & 31)
            + (-89) * p7 * (w7 & 31)
            + 1024)
            >> 11;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn cosine_residual(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let row0 = ((64) * p0
            + (89) * p1
            + (84) * p2
            + (75) * p3
            + (64) * p4
            + (50) * p5
            + (35) * p6
            + (18) * p7
            + 2048)
            >> 12;
        let pixel0: i32 = b[4 * i] as i32;
        d[4 * i] = clip(pixel0 + row0);
        let row1 = ((64) * p0
            + (75) * p1
            + (35) * p2
            + (-18) * p3
            + (-64) * p4
            + (-89) * p5
            + (-84) * p6
            + (-50) * p7
            + 2048)
            >> 12;
        let pixel1: i32 = b[4 * i + 1] as i32;
        d[4 * i + 1] = clip(pixel1 + row1);
        let row2 = ((64) * p0
            + (50) * p1
            + (-35) * p2
            + (-89) * p3
            + (-64) * p4
            + (18) * p5
            + (84) * p6
            + (75) * p7
            + 2048)
            >> 12;
        let pixel2: i32 = b[4 * i + 2] as i32;
        d[4 * i + 2] = clip(pixel2 + row2);
        let row3 = ((64) * p0
            + (18) * p1
            + (-84) * p2
            + (-50) * p3
            + (64) * p4
            + (75) * p5
            + (-35) * p6
            + (-89) * p7
            + 2048)
            >> 12;
        let pixel3: i32 = b[4 * i + 3] as i32;
        d[4 * i + 3] = clip(pixel3 + row3);
    }
}

#[inline(never)]
fn cosine_forward(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let row0 = ((64) * p0
            + (64) * p1
            + (64) * p2
            + (64) * p3
            + (64) * p4
            + (64) * p5
            + (64) * p6
            + (64) * p7
            + 32)
            >> 6;
        d[4 * i] = clamp16(row0);
        let row1 = ((89) * p0
            + (75) * p1
            + (50) * p2
            + (18) * p3
            + (-18) * p4
            + (-50) * p5
            + (-75) * p6
            + (-89) * p7
            + 32)
            >> 6;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((84) * p0
            + (35) * p1
            + (-35) * p2
            + (-84) * p3
            + (-84) * p4
            + (-35) * p5
            + (35) * p6
            + (84) * p7
            + 32)
            >> 6;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((75) * p0
            + (-18) * p1
            + (-89) * p2
            + (-50) * p3
            + (50) * p4
            + (89) * p5
            + (18) * p6
            + (-75) * p7
            + 32)
            >> 6;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn cosine_column(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 64 + 0] as i32;
        let p1: i32 = a[i * 64 + 8] as i32;
        let p2: i32 = a[i * 64 + 16] as i32;
        let p3: i32 = a[i * 64 + 24] as i32;
        let p4: i32 = a[i * 64 + 32] as i32;
        let p5: i32 = a[i * 64 + 40] as i32;
        let p6: i32 = a[i * 64 + 48] as i32;
        let p7: i32 = a[i * 64 + 56] as i32;
        let row0 = ((64) * p0
            + (89) * p1
            + (84) * p2
            + (75) * p3
            + (64) * p4
            + (50) * p5
            + (35) * p6
            + (18) * p7
            + 64)
            >> 7;
        d[4 * i] = clamp16(row0);
        let row1 = ((64) * p0
            + (75) * p1
            + (35) * p2
            + (-18) * p3
            + (-64) * p4
            + (-89) * p5
            + (-84) * p6
            + (-50) * p7
            + 64)
            >> 7;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((64) * p0
            + (50) * p1
            + (-35) * p2
            + (-89) * p3
            + (-64) * p4
            + (18) * p5
            + (84) * p6
            + (75) * p7
            + 64)
            >> 7;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((64) * p0
            + (18) * p1
            + (-84) * p2
            + (-50) * p3
            + (64) * p4
            + (75) * p5
            + (-35) * p6
            + (-89) * p7
            + 64)
            >> 7;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn sparse_column(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 8] as i32;
        let row0 = ((64) * p0 + (89) * p1 + 64) >> 7;
        d[4 * i] = clamp16(row0);
        let row1 = ((64) * p0 + (75) * p1 + 64) >> 7;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((64) * p0 + (50) * p1 + 64) >> 7;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((64) * p0 + (18) * p1 + 64) >> 7;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn sine_column(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 4] as i32;
        let p2: i32 = a[i * 16 + 8] as i32;
        let p3: i32 = a[i * 16 + 12] as i32;
        let row0 = ((31) * p0 + (58) * p1 + (78) * p2 + (89) * p3 + 64) >> 7;
        d[4 * i] = clamp16(row0);
        let row1 = ((78) * p0 + (78) * p1 + (-78) * p3 + 64) >> 7;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((89) * p0 + (-31) * p1 + (-78) * p2 + (58) * p3 + 64) >> 7;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((58) * p0 + (-89) * p1 + (78) * p2 + (-31) * p3 + 64) >> 7;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn cosine_deep(a: &[i16], d: &mut [u16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let row0 = ((64) * p0
            + (89) * p1
            + (84) * p2
            + (75) * p3
            + (64) * p4
            + (50) * p5
            + (35) * p6
            + (18) * p7
            + 1024)
            >> 11;
        d[4 * i] = (low(4091, high(4, 2048 + row0))) as u16;
        let row1 = ((64) * p0
            + (75) * p1
            + (35) * p2
            + (-18) * p3
            + (-64) * p4
            + (-89) * p5
            + (-84) * p6
            + (-50) * p7
            + 1024)
            >> 11;
        d[4 * i + 1] = (low(4091, high(4, 2048 + row1))) as u16;
        let row2 = ((64) * p0
            + (50) * p1
            + (-35) * p2
            + (-89) * p3
            + (-64) * p4
            + (18) * p5
            + (84) * p6
            + (75) * p7
            + 1024)
            >> 11;
        d[4 * i + 2] = (low(4091, high(4, 2048 + row2))) as u16;
        let row3 = ((64) * p0
            + (18) * p1
            + (-84) * p2
            + (-50) * p3
            + (64) * p4
            + (75) * p5
            + (-35) * p6
            + (-89) * p7
            + 1024)
            >> 11;
        d[4 * i + 3] = (low(4091, high(4, 2048 + row3))) as u16;
    }
}

#[inline(never)]
fn cosine_put(a: &[i16], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 64 + 0] as i32;
        let p1: i32 = a[i * 64 + 8] as i32;
        let p2: i32 = a[i * 64 + 16] as i32;
        let p3: i32 = a[i * 64 + 24] as i32;
        let p4: i32 = a[i * 64 + 32] as i32;
        let p5: i32 = a[i * 64 + 40] as i32;
        let p6: i32 = a[i * 64 + 48] as i32;
        let p7: i32 = a[i * 64 + 56] as i32;
        let row0 = ((64) * p0
            + (89) * p1
            + (84) * p2
            + (75) * p3
            + (64) * p4
            + (50) * p5
            + (35) * p6
            + (18) * p7
            + 512)
            >> 10;
        d[4 * i] = clip(128 + row0);
        let row1 = ((64) * p0
            + (75) * p1
            + (35) * p2
            + (-18) * p3
            + (-64) * p4
            + (-89) * p5
            + (-84) * p6
            + (-50) * p7
            + 512)
            >> 10;
        d[4 * i + 1] = clip(128 + row1);
        let row2 = ((64) * p0
            + (50) * p1
            + (-35) * p2
            + (-89) * p3
            + (-64) * p4
            + (18) * p5
            + (84) * p6
            + (75) * p7
            + 512)
            >> 10;
        d[4 * i + 2] = clip(128 + row2);
        let row3 = ((64) * p0
            + (18) * p1
            + (-84) * p2
            + (-50) * p3
            + (64) * p4
            + (75) * p5
            + (-35) * p6
            + (-89) * p7
            + 512)
            >> 10;
        d[4 * i + 3] = clip(128 + row3);
    }
}

#[inline(never)]
fn cosine_add(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 64 + 0] as i32;
        let p1: i32 = a[i * 64 + 8] as i32;
        let p2: i32 = a[i * 64 + 16] as i32;
        let p3: i32 = a[i * 64 + 24] as i32;
        let p4: i32 = a[i * 64 + 32] as i32;
        let p5: i32 = a[i * 64 + 40] as i32;
        let p6: i32 = a[i * 64 + 48] as i32;
        let p7: i32 = a[i * 64 + 56] as i32;
        let row0 = ((64) * p0
            + (89) * p1
            + (84) * p2
            + (75) * p3
            + (64) * p4
            + (50) * p5
            + (35) * p6
            + (18) * p7
            + 512)
            >> 10;
        let pixel0: i32 = b[4 * i] as i32;
        d[4 * i] = clip(pixel0 + row0);
        let row1 = ((64) * p0
            + (75) * p1
            + (35) * p2
            + (-18) * p3
            + (-64) * p4
            + (-89) * p5
            + (-84) * p6
            + (-50) * p7
            + 512)
            >> 10;
        let pixel1: i32 = b[4 * i + 1] as i32;
        d[4 * i + 1] = clip(pixel1 + row1);
        let row2 = ((64) * p0
            + (50) * p1
            + (-35) * p2
            + (-89) * p3
            + (-64) * p4
            + (18) * p5
            + (84) * p6
            + (75) * p7
            + 512)
            >> 10;
        let pixel2: i32 = b[4 * i + 2] as i32;
        d[4 * i + 2] = clip(pixel2 + row2);
        let row3 = ((64) * p0
            + (18) * p1
            + (-84) * p2
            + (-50) * p3
            + (64) * p4
            + (75) * p5
            + (-35) * p6
            + (-89) * p7
            + 512)
            >> 10;
        let pixel3: i32 = b[4 * i + 3] as i32;
        d[4 * i + 3] = clip(pixel3 + row3);
    }
}

#[inline(never)]
fn cosine_restore(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let row0 = ((64) * p0
            + (89) * p1
            + (84) * p2
            + (75) * p3
            + (64) * p4
            + (50) * p5
            + (35) * p6
            + (18) * p7
            + 256)
            >> 9;
        d[4 * i] = clamp16(row0);
        let row1 = ((64) * p0
            + (75) * p1
            + (35) * p2
            + (-18) * p3
            + (-64) * p4
            + (-89) * p5
            + (-84) * p6
            + (-50) * p7
            + 256)
            >> 9;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((64) * p0
            + (50) * p1
            + (-35) * p2
            + (-89) * p3
            + (-64) * p4
            + (18) * p5
            + (84) * p6
            + (75) * p7
            + 256)
            >> 9;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((64) * p0
            + (18) * p1
            + (-84) * p2
            + (-50) * p3
            + (64) * p4
            + (75) * p5
            + (-35) * p6
            + (-89) * p7
            + 256)
            >> 9;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn cosine_row(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let row0 = ((64) * p0
            + (64) * p1
            + (64) * p2
            + (64) * p3
            + (64) * p4
            + (64) * p5
            + (64) * p6
            + (64) * p7
            + 128)
            >> 8;
        d[4 * i] = clamp16(row0);
        let row1 = ((89) * p0
            + (75) * p1
            + (50) * p2
            + (18) * p3
            + (-18) * p4
            + (-50) * p5
            + (-75) * p6
            + (-89) * p7
            + 128)
            >> 8;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((84) * p0
            + (35) * p1
            + (-35) * p2
            + (-84) * p3
            + (-84) * p4
            + (-35) * p5
            + (35) * p6
            + (84) * p7
            + 128)
            >> 8;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((75) * p0
            + (-18) * p1
            + (-89) * p2
            + (-50) * p3
            + (50) * p4
            + (89) * p5
            + (18) * p6
            + (-75) * p7
            + 128)
            >> 8;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn cosine_small(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 4 + 0] as i32;
        let p1: i32 = a[i * 4 + 1] as i32;
        let p2: i32 = a[i * 4 + 2] as i32;
        let p3: i32 = a[i * 4 + 3] as i32;
        let row0 = ((13) * p0 + (17) * p1 + (13) * p2 + (7) * p3 + 512) >> 10;
        let pixel0: i32 = b[4 * i] as i32;
        d[4 * i] = clip(pixel0 + row0);
        let row1 = ((13) * p0 + (7) * p1 + (-13) * p2 + (-17) * p3 + 512) >> 10;
        let pixel1: i32 = b[4 * i + 1] as i32;
        d[4 * i + 1] = clip(pixel1 + row1);
        let row2 = ((13) * p0 + (-7) * p1 + (-13) * p2 + (17) * p3 + 512) >> 10;
        let pixel2: i32 = b[4 * i + 2] as i32;
        d[4 * i + 2] = clip(pixel2 + row2);
        let row3 = ((13) * p0 + (-17) * p1 + (13) * p2 + (-7) * p3 + 512) >> 10;
        let pixel3: i32 = b[4 * i + 3] as i32;
        d[4 * i + 3] = clip(pixel3 + row3);
    }
}

#[inline(never)]
fn cosine_wide(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 1] as i32;
        let p2: i32 = a[i * 8 + 2] as i32;
        let p3: i32 = a[i * 8 + 3] as i32;
        let p4: i32 = a[i * 8 + 4] as i32;
        let p5: i32 = a[i * 8 + 5] as i32;
        let p6: i32 = a[i * 8 + 6] as i32;
        let p7: i32 = a[i * 8 + 7] as i32;
        let row0 = ((12) * p0
            + (17) * p1
            + (16) * p2
            + (14) * p3
            + (12) * p4
            + (9) * p5
            + (6) * p6
            + (3) * p7
            + 4)
            >> 3;
        d[4 * i] = clamp16(row0);
        let row1 = ((12) * p0
            + (14) * p1
            + (6) * p2
            + (-3) * p3
            + (-12) * p4
            + (-17) * p5
            + (-16) * p6
            + (-9) * p7
            + 4)
            >> 3;
        d[4 * i + 1] = clamp16(row1);
        let row2 = ((12) * p0
            + (9) * p1
            + (-6) * p2
            + (-17) * p3
            + (-12) * p4
            + (3) * p5
            + (16) * p6
            + (14) * p7
            + 4)
            >> 3;
        d[4 * i + 2] = clamp16(row2);
        let row3 = ((12) * p0
            + (3) * p1
            + (-16) * p2
            + (-9) * p3
            + (12) * p4
            + (14) * p5
            + (-6) * p6
            + (-17) * p7
            + 4)
            >> 3;
        d[4 * i + 3] = clamp16(row3);
    }
}

#[inline(never)]
fn rectangle_8x4(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 32 + 0] as i32;
        let p1: i32 = a[i * 32 + 8] as i32;
        let p2: i32 = a[i * 32 + 16] as i32;
        let p3: i32 = a[i * 32 + 24] as i32;
        let row0 = ((17) * p0 + (22) * p1 + (17) * p2 + (9) * p3 + 64) >> 7;
        let pixel0: i32 = b[4 * i] as i32;
        d[4 * i] = clip(pixel0 + row0);
        let row1 = ((17) * p0 + (9) * p1 + (-17) * p2 + (-22) * p3 + 64) >> 7;
        let pixel1: i32 = b[4 * i + 1] as i32;
        d[4 * i + 1] = clip(pixel1 + row1);
        let row2 = ((17) * p0 + (-9) * p1 + (-17) * p2 + (22) * p3 + 64) >> 7;
        let pixel2: i32 = b[4 * i + 2] as i32;
        d[4 * i + 2] = clip(pixel2 + row2);
        let row3 = ((17) * p0 + (-22) * p1 + (17) * p2 + (-9) * p3 + 64) >> 7;
        let pixel3: i32 = b[4 * i + 3] as i32;
        d[4 * i + 3] = clip(pixel3 + row3);
    }
}

#[inline(never)]
fn rectangle_4x8(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 32 + 0] as i32;
        let p1: i32 = a[i * 32 + 4] as i32;
        let p2: i32 = a[i * 32 + 8] as i32;
        let p3: i32 = a[i * 32 + 12] as i32;
        let p4: i32 = a[i * 32 + 16] as i32;
        let p5: i32 = a[i * 32 + 20] as i32;
        let p6: i32 = a[i * 32 + 24] as i32;
        let p7: i32 = a[i * 32 + 28] as i32;
        let row0 = ((12) * p0
            + (17) * p1
            + (16) * p2
            + (14) * p3
            + (12) * p4
            + (9) * p5
            + (6) * p6
            + (3) * p7
            + 64)
            >> 7;
        let pixel0: i32 = b[4 * i] as i32;
        d[4 * i] = clip(pixel0 + row0);
        let row1 = ((12) * p0
            + (14) * p1
            + (6) * p2
            + (-3) * p3
            + (-12) * p4
            + (-17) * p5
            + (-16) * p6
            + (-9) * p7
            + 64)
            >> 7;
        let pixel1: i32 = b[4 * i + 1] as i32;
        d[4 * i + 1] = clip(pixel1 + row1);
        let row2 = ((12) * p0
            + (9) * p1
            + (-6) * p2
            + (-17) * p3
            + (-12) * p4
            + (3) * p5
            + (16) * p6
            + (14) * p7
            + 64)
            >> 7;
        let pixel2: i32 = b[4 * i + 2] as i32;
        d[4 * i + 2] = clip(pixel2 + row2);
        let row3 = ((12) * p0
            + (3) * p1
            + (-16) * p2
            + (-9) * p3
            + (12) * p4
            + (14) * p5
            + (-6) * p6
            + (-17) * p7
            + 64)
            >> 7;
        let pixel3: i32 = b[4 * i + 3] as i32;
        d[4 * i + 3] = clip(pixel3 + row3);
    }
}

#[inline(never)]
fn rectangle_4x4(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 4] as i32;
        let p2: i32 = a[i * 16 + 8] as i32;
        let p3: i32 = a[i * 16 + 12] as i32;
        let row0 = ((17) * p0 + (22) * p1 + (17) * p2 + (9) * p3 + 64) >> 7;
        let pixel0: i32 = b[4 * i] as i32;
        d[4 * i] = clip(pixel0 + row0);
        let row1 = ((17) * p0 + (9) * p1 + (-17) * p2 + (-22) * p3 + 64) >> 7;
        let pixel1: i32 = b[4 * i + 1] as i32;
        d[4 * i + 1] = clip(pixel1 + row1);
        let row2 = ((17) * p0 + (-9) * p1 + (-17) * p2 + (22) * p3 + 64) >> 7;
        let pixel2: i32 = b[4 * i + 2] as i32;
        d[4 * i + 2] = clip(pixel2 + row2);
        let row3 = ((17) * p0 + (-22) * p1 + (17) * p2 + (-9) * p3 + 64) >> 7;
        let pixel3: i32 = b[4 * i + 3] as i32;
        d[4 * i + 3] = clip(pixel3 + row3);
    }
}

#[inline(never)]
fn inverse_dct_dct(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 1] as i32;
        let p2: i32 = a[i * 16 + 2] as i32;
        let p3: i32 = a[i * 16 + 3] as i32;
        let p4: i32 = a[i * 16 + 4] as i32;
        let p5: i32 = a[i * 16 + 5] as i32;
        let p6: i32 = a[i * 16 + 6] as i32;
        let p7: i32 = a[i * 16 + 7] as i32;
        let p8: i32 = a[i * 16 + 8] as i32;
        let p9: i32 = a[i * 16 + 9] as i32;
        let p10: i32 = a[i * 16 + 10] as i32;
        let p11: i32 = a[i * 16 + 11] as i32;
        let p12: i32 = a[i * 16 + 12] as i32;
        let p13: i32 = a[i * 16 + 13] as i32;
        let p14: i32 = a[i * 16 + 14] as i32;
        let p15: i32 = a[i * 16 + 15] as i32;
        let mid0 = ((64) * p0 + (84) * p1 + (64) * p2 + (35) * p3 + 32) >> 6;
        let mid1 = ((64) * p4 + (84) * p5 + (64) * p6 + (35) * p7 + 32) >> 6;
        let mid2 = ((64) * p8 + (84) * p9 + (64) * p10 + (35) * p11 + 32) >> 6;
        let mid3 = ((64) * p12 + (84) * p13 + (64) * p14 + (35) * p15 + 32) >> 6;
        let out0: i32 = b[i * 4 + 0] as i32;
        d[i * 4 + 0] =
            clip(out0 + ((((64) * mid0 + (84) * mid1 + (64) * mid2 + (35) * mid3) + 512) >> 10));
        let out1: i32 = b[i * 4 + 1] as i32;
        d[i * 4 + 1] =
            clip(out1 + ((((64) * mid0 + (35) * mid1 + (-64) * mid2 + (-84) * mid3) + 512) >> 10));
        let out2: i32 = b[i * 4 + 2] as i32;
        d[i * 4 + 2] =
            clip(out2 + ((((64) * mid0 + (-35) * mid1 + (-64) * mid2 + (84) * mid3) + 512) >> 10));
        let out3: i32 = b[i * 4 + 3] as i32;
        d[i * 4 + 3] =
            clip(out3 + ((((64) * mid0 + (-84) * mid1 + (64) * mid2 + (-35) * mid3) + 512) >> 10));
    }
}

#[inline(never)]
fn inverse_adst_dct(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 1] as i32;
        let p2: i32 = a[i * 16 + 2] as i32;
        let p3: i32 = a[i * 16 + 3] as i32;
        let p4: i32 = a[i * 16 + 4] as i32;
        let p5: i32 = a[i * 16 + 5] as i32;
        let p6: i32 = a[i * 16 + 6] as i32;
        let p7: i32 = a[i * 16 + 7] as i32;
        let p8: i32 = a[i * 16 + 8] as i32;
        let p9: i32 = a[i * 16 + 9] as i32;
        let p10: i32 = a[i * 16 + 10] as i32;
        let p11: i32 = a[i * 16 + 11] as i32;
        let p12: i32 = a[i * 16 + 12] as i32;
        let p13: i32 = a[i * 16 + 13] as i32;
        let p14: i32 = a[i * 16 + 14] as i32;
        let p15: i32 = a[i * 16 + 15] as i32;
        let mid0 = ((31) * p0 + (58) * p1 + (78) * p2 + (89) * p3 + 32) >> 6;
        let mid1 = ((31) * p4 + (58) * p5 + (78) * p6 + (89) * p7 + 32) >> 6;
        let mid2 = ((31) * p8 + (58) * p9 + (78) * p10 + (89) * p11 + 32) >> 6;
        let mid3 = ((31) * p12 + (58) * p13 + (78) * p14 + (89) * p15 + 32) >> 6;
        let out0: i32 = b[i * 4 + 0] as i32;
        d[i * 4 + 0] =
            clip(out0 + ((((64) * mid0 + (84) * mid1 + (64) * mid2 + (35) * mid3) + 512) >> 10));
        let out1: i32 = b[i * 4 + 1] as i32;
        d[i * 4 + 1] =
            clip(out1 + ((((64) * mid0 + (35) * mid1 + (-64) * mid2 + (-84) * mid3) + 512) >> 10));
        let out2: i32 = b[i * 4 + 2] as i32;
        d[i * 4 + 2] =
            clip(out2 + ((((64) * mid0 + (-35) * mid1 + (-64) * mid2 + (84) * mid3) + 512) >> 10));
        let out3: i32 = b[i * 4 + 3] as i32;
        d[i * 4 + 3] =
            clip(out3 + ((((64) * mid0 + (-84) * mid1 + (64) * mid2 + (-35) * mid3) + 512) >> 10));
    }
}

#[inline(never)]
fn inverse_dct_adst(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 1] as i32;
        let p2: i32 = a[i * 16 + 2] as i32;
        let p3: i32 = a[i * 16 + 3] as i32;
        let p4: i32 = a[i * 16 + 4] as i32;
        let p5: i32 = a[i * 16 + 5] as i32;
        let p6: i32 = a[i * 16 + 6] as i32;
        let p7: i32 = a[i * 16 + 7] as i32;
        let p8: i32 = a[i * 16 + 8] as i32;
        let p9: i32 = a[i * 16 + 9] as i32;
        let p10: i32 = a[i * 16 + 10] as i32;
        let p11: i32 = a[i * 16 + 11] as i32;
        let p12: i32 = a[i * 16 + 12] as i32;
        let p13: i32 = a[i * 16 + 13] as i32;
        let p14: i32 = a[i * 16 + 14] as i32;
        let p15: i32 = a[i * 16 + 15] as i32;
        let mid0 = ((64) * p0 + (84) * p1 + (64) * p2 + (35) * p3 + 32) >> 6;
        let mid1 = ((64) * p4 + (84) * p5 + (64) * p6 + (35) * p7 + 32) >> 6;
        let mid2 = ((64) * p8 + (84) * p9 + (64) * p10 + (35) * p11 + 32) >> 6;
        let mid3 = ((64) * p12 + (84) * p13 + (64) * p14 + (35) * p15 + 32) >> 6;
        let out0: i32 = b[i * 4 + 0] as i32;
        d[i * 4 + 0] =
            clip(out0 + ((((31) * mid0 + (58) * mid1 + (78) * mid2 + (89) * mid3) + 512) >> 10));
        let out1: i32 = b[i * 4 + 1] as i32;
        d[i * 4 + 1] =
            clip(out1 + ((((78) * mid0 + (78) * mid1 + (0) * mid2 + (-78) * mid3) + 512) >> 10));
        let out2: i32 = b[i * 4 + 2] as i32;
        d[i * 4 + 2] =
            clip(out2 + ((((89) * mid0 + (-31) * mid1 + (-78) * mid2 + (58) * mid3) + 512) >> 10));
        let out3: i32 = b[i * 4 + 3] as i32;
        d[i * 4 + 3] =
            clip(out3 + ((((58) * mid0 + (-89) * mid1 + (78) * mid2 + (-31) * mid3) + 512) >> 10));
    }
}

#[inline(never)]
fn inverse_adst_adst(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 16 + 0] as i32;
        let p1: i32 = a[i * 16 + 1] as i32;
        let p2: i32 = a[i * 16 + 2] as i32;
        let p3: i32 = a[i * 16 + 3] as i32;
        let p4: i32 = a[i * 16 + 4] as i32;
        let p5: i32 = a[i * 16 + 5] as i32;
        let p6: i32 = a[i * 16 + 6] as i32;
        let p7: i32 = a[i * 16 + 7] as i32;
        let p8: i32 = a[i * 16 + 8] as i32;
        let p9: i32 = a[i * 16 + 9] as i32;
        let p10: i32 = a[i * 16 + 10] as i32;
        let p11: i32 = a[i * 16 + 11] as i32;
        let p12: i32 = a[i * 16 + 12] as i32;
        let p13: i32 = a[i * 16 + 13] as i32;
        let p14: i32 = a[i * 16 + 14] as i32;
        let p15: i32 = a[i * 16 + 15] as i32;
        let mid0 = ((31) * p0 + (58) * p1 + (78) * p2 + (89) * p3 + 32) >> 6;
        let mid1 = ((31) * p4 + (58) * p5 + (78) * p6 + (89) * p7 + 32) >> 6;
        let mid2 = ((31) * p8 + (58) * p9 + (78) * p10 + (89) * p11 + 32) >> 6;
        let mid3 = ((31) * p12 + (58) * p13 + (78) * p14 + (89) * p15 + 32) >> 6;
        let out0: i32 = b[i * 4 + 0] as i32;
        d[i * 4 + 0] =
            clip(out0 + ((((31) * mid0 + (58) * mid1 + (78) * mid2 + (89) * mid3) + 512) >> 10));
        let out1: i32 = b[i * 4 + 1] as i32;
        d[i * 4 + 1] =
            clip(out1 + ((((78) * mid0 + (78) * mid1 + (0) * mid2 + (-78) * mid3) + 512) >> 10));
        let out2: i32 = b[i * 4 + 2] as i32;
        d[i * 4 + 2] =
            clip(out2 + ((((89) * mid0 + (-31) * mid1 + (-78) * mid2 + (58) * mid3) + 512) >> 10));
        let out3: i32 = b[i * 4 + 3] as i32;
        d[i * 4 + 3] =
            clip(out3 + ((((58) * mid0 + (-89) * mid1 + (78) * mid2 + (-31) * mid3) + 512) >> 10));
    }
}

#[inline(never)]
fn basis_dct2(a: &[i32], d: &mut [i32]) {
    for i in 0usize..16384 {
        let p0 = a[i * 4 + 0] >> 12;
        let p1 = a[i * 4 + 1] >> 12;
        let p2 = a[i * 4 + 2] >> 12;
        let p3 = a[i * 4 + 3] >> 12;
        d[i * 4 + 0] = (64) * p0 + (84) * p1 + (64) * p2 + (35) * p3;
        d[i * 4 + 1] = (64) * p0 + (35) * p1 + (-64) * p2 + (-84) * p3;
        d[i * 4 + 2] = (64) * p0 + (-35) * p1 + (-64) * p2 + (84) * p3;
        d[i * 4 + 3] = (64) * p0 + (-84) * p1 + (64) * p2 + (-35) * p3;
    }
}

#[inline(never)]
fn basis_dst7(a: &[i32], d: &mut [i32]) {
    for i in 0usize..16384 {
        let p0 = a[i * 4 + 0] >> 12;
        let p1 = a[i * 4 + 1] >> 12;
        let p2 = a[i * 4 + 2] >> 12;
        let p3 = a[i * 4 + 3] >> 12;
        d[i * 4 + 0] = (31) * p0 + (58) * p1 + (78) * p2 + (89) * p3;
        d[i * 4 + 1] = (78) * p0 + (78) * p1 + (0) * p2 + (-78) * p3;
        d[i * 4 + 2] = (89) * p0 + (-31) * p1 + (-78) * p2 + (58) * p3;
        d[i * 4 + 3] = (58) * p0 + (-89) * p1 + (78) * p2 + (-31) * p3;
    }
}

#[inline(never)]
fn basis_dct8(a: &[i32], d: &mut [i32]) {
    for i in 0usize..16384 {
        let p0 = a[i * 4 + 0] >> 12;
        let p1 = a[i * 4 + 1] >> 12;
        let p2 = a[i * 4 + 2] >> 12;
        let p3 = a[i * 4 + 3] >> 12;
        d[i * 4 + 0] = (89) * p0 + (78) * p1 + (58) * p2 + (31) * p3;
        d[i * 4 + 1] = (78) * p0 + (0) * p1 + (-78) * p2 + (-78) * p3;
        d[i * 4 + 2] = (58) * p0 + (-78) * p1 + (-31) * p2 + (89) * p3;
        d[i * 4 + 3] = (31) * p0 + (-78) * p1 + (89) * p2 + (-58) * p3;
    }
}

#[inline(never)]
fn integer_inverse(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 4 + 0] as i32;
        let p1: i32 = a[i * 4 + 1] as i32;
        let p2: i32 = a[i * 4 + 2] as i32;
        let p3: i32 = a[i * 4 + 3] as i32;
        let even = p0 + p2;
        let odd = p0 - p2;
        let left = (p1 >> 1) - p3;
        let right = p1 + (p3 >> 1);
        let dst0: i32 = b[i * 4 + 0] as i32;
        d[i * 4 + 0] = clip(dst0 + ((even + right + 32) >> 6));
        let dst1: i32 = b[i * 4 + 1] as i32;
        d[i * 4 + 1] = clip(dst1 + ((odd + left + 32) >> 6));
        let dst2: i32 = b[i * 4 + 2] as i32;
        d[i * 4 + 2] = clip(dst2 + ((odd - left + 32) >> 6));
        let dst3: i32 = b[i * 4 + 3] as i32;
        d[i * 4 + 3] = clip(dst3 + ((even - right + 32) >> 6));
    }
}

#[inline(never)]
fn integer_inverse_eight(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 8 + 0] as i32;
        let p1: i32 = a[i * 8 + 2] as i32;
        let p2: i32 = a[i * 8 + 4] as i32;
        let p3: i32 = a[i * 8 + 6] as i32;
        let mid = p0 + p2;
        let diff = p0 - p2;
        let lo = (p1 >> 1) - p3;
        let hi = p1 + (p3 >> 1);
        d[4 * i] = (mid + hi) as i16;
        d[4 * i + 1] = (diff + lo) as i16;
        d[4 * i + 2] = (diff - lo) as i16;
        d[4 * i + 3] = (mid - hi) as i16;
    }
}

#[inline(never)]
fn add_clear_4(a: &[i16], b: &[u8], d: &mut [i16]) {
    for i in 0usize..16384 {
        for j in 0usize..4 {
            let k = i * 4 + j;
            let value: i32 = a[k] as i32;
            let dst: i32 = b[k] as i32;
            let pixel: i32 = (clip(value + dst)) as i32;
            d[k] = (pixel) as i16;
            d[k + 65536] = 0i16;
        }
    }
}

#[inline(never)]
fn add_clear_8(a: &[i16], b: &[u8], d: &mut [i16]) {
    for i in 0usize..16384 {
        for j in 0usize..8 {
            let k = i * 8 + j;
            let value: i32 = a[k] as i32;
            let dst: i32 = b[k] as i32;
            let pixel: i32 = (clip(value + dst)) as i32;
            d[k] = (pixel) as i16;
            d[k + 131072] = 0i16;
        }
    }
}

#[inline(never)]
fn dc_row_4(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let dc = (x + 32) >> 6;
        for j in 0usize..4 {
            let v: i32 = b[i * 4 + j] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn dc_row_8(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let dc = (x + 32) >> 6;
        for j in 0usize..8 {
            let v: i32 = b[i * 8 + j] as i32;
            d[i * 8 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn restore_luma_sparse(a: &[i16], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let coeff: i32 = a[i * 16] as i32;
        let dc = if (b[i] & 3) != 0 {
            (coeff + 32) >> 6
        } else {
            0i32
        };
        for j in 0usize..4 {
            let v: i32 = c[i * 64 + j * 16] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn restore_luma_intra(a: &[i16], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let coeff: i32 = a[i * 16] as i32;
        let dc = if (b[i] & 3) != 0 || coeff != 0 {
            (coeff + 32) >> 6
        } else {
            0i32
        };
        for j in 0usize..4 {
            let v: i32 = c[i * 64 + j * 16] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn restore_luma_large(a: &[i16], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let coeff: i32 = a[i * 64] as i32;
        let dc = if (b[i] & 3) != 0 {
            (coeff + 32) >> 6
        } else {
            0i32
        };
        for j in 0usize..4 {
            let v: i32 = c[i * 64 + j * 16] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn restore_chroma_sparse(a: &[i16], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let coeff: i32 = a[(i / 4) * 128 + (i & 3) * 16] as i32;
        let dc = if (b[i] & 3) != 0 || coeff != 0 {
            (coeff + 32) >> 6
        } else {
            0i32
        };
        for j in 0usize..4 {
            let v: i32 = c[i * 64 + j * 8] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn restore_chroma_tall(a: &[i16], b: &[u8], c: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        let coeff: i32 = a[(i / 8) * 256 + (i & 7) * 16] as i32;
        let dc = if (b[i] & 3) != 0 || coeff != 0 {
            (coeff + 32) >> 6
        } else {
            0i32
        };
        for j in 0usize..4 {
            let v: i32 = c[i * 64 + j * 8] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn dequant_dc(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 4 + 0] as i32;
        let p1: i32 = a[i * 4 + 1] as i32;
        let p2: i32 = a[i * 4 + 2] as i32;
        let p3: i32 = a[i * 4 + 3] as i32;
        let mid = p0 + p1;
        let diff = p0 - p1;
        let hi = p2 + p3;
        let lo = p2 - p3;
        d[i * 4 + 0] = clamp16(((mid + hi) * 91 + 128) >> 8);
        d[i * 4 + 1] = clamp16(((diff + lo) * 91 + 128) >> 8);
        d[i * 4 + 2] = clamp16(((mid - hi) * 91 + 128) >> 8);
        d[i * 4 + 3] = clamp16(((diff - lo) * 91 + 128) >> 8);
    }
}

#[inline(never)]
fn walsh_dc(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 4 + 0] as i32;
        let p1: i32 = a[i * 4 + 1] as i32;
        let p2: i32 = a[i * 4 + 2] as i32;
        let p3: i32 = a[i * 4 + 3] as i32;
        let mid = p0 + p1;
        let diff = p0 - p1;
        let hi = p2 + p3;
        let lo = p2 - p3;
        d[i * 4 + 0] = (((mid + hi) + 3) >> 3) as i16;
        d[i * 4 + 1] = (((diff + lo) + 3) >> 3) as i16;
        d[i * 4 + 2] = (((mid - hi) + 3) >> 3) as i16;
        d[i * 4 + 3] = (((diff - lo) + 3) >> 3) as i16;
    }
}

#[inline(never)]
fn walsh_lossless(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 4 + 0] as i32;
        let p1: i32 = a[i * 4 + 1] as i32;
        let p2: i32 = a[i * 4 + 2] as i32;
        let p3: i32 = a[i * 4 + 3] as i32;
        let mid = p0 + p1;
        let diff = p0 - p1;
        let hi = p2 + p3;
        let lo = p2 - p3;
        d[i * 4 + 0] = ((mid + hi) >> 1) as i16;
        d[i * 4 + 1] = ((diff + lo) >> 1) as i16;
        d[i * 4 + 2] = ((mid - hi) >> 1) as i16;
        d[i * 4 + 3] = ((diff - lo) >> 1) as i16;
    }
}

#[inline(never)]
fn walsh_sad(a: &[u8], b: &[u8]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..16384 {
        let a0: i32 = a[i * 8 + 0] as i32;
        let b0: i32 = b[i * 8 + 0] as i32;
        let p0 = a0 - b0;
        let a1: i32 = a[i * 8 + 1] as i32;
        let b1: i32 = b[i * 8 + 1] as i32;
        let p1 = a1 - b1;
        let a2: i32 = a[i * 8 + 2] as i32;
        let b2: i32 = b[i * 8 + 2] as i32;
        let p2 = a2 - b2;
        let a3: i32 = a[i * 8 + 3] as i32;
        let b3: i32 = b[i * 8 + 3] as i32;
        let p3 = a3 - b3;
        let a4: i32 = a[i * 8 + 4] as i32;
        let b4: i32 = b[i * 8 + 4] as i32;
        let p4 = a4 - b4;
        let a5: i32 = a[i * 8 + 5] as i32;
        let b5: i32 = b[i * 8 + 5] as i32;
        let p5 = a5 - b5;
        let a6: i32 = a[i * 8 + 6] as i32;
        let b6: i32 = b[i * 8 + 6] as i32;
        let p6 = a6 - b6;
        let a7: i32 = a[i * 8 + 7] as i32;
        let b7: i32 = b[i * 8 + 7] as i32;
        let p7 = a7 - b7;
        let term: i32 = mag(p0 + p1 + p2 + p3 + p4 + p5 + p6 + p7)
            + mag(p0 - p1 + p2 - p3 + p4 - p5 + p6 - p7)
            + mag(p0 + p1 - p2 - p3 + p4 + p5 - p6 - p7)
            + mag(p0 - p1 - p2 + p3 + p4 - p5 - p6 + p7)
            + mag(p0 + p1 + p2 + p3 - p4 - p5 - p6 - p7)
            + mag(p0 - p1 + p2 - p3 - p4 + p5 - p6 + p7)
            + mag(p0 + p1 - p2 - p3 - p4 - p5 + p6 + p7)
            + mag(p0 - p1 - p2 + p3 - p4 + p5 + p6 - p7);
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn dc_scaling(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((((x + 1) >> 1) + 32) >> 6) as i16;
    }
}

#[inline(never)]
fn dc_constant(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((x * 169 + 512) >> 10) as i16;
    }
}

#[inline(never)]
fn dc_compensate(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(y + ((169 * x + 512) >> 10));
    }
}

#[inline(never)]
fn dc_rectangle_8x8(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let row = (12 * x + 4) >> 3;
        let dc = (12 * row + 64) >> 7;
        for j in 0usize..8 {
            let v: i32 = b[i * 8 + j] as i32;
            d[i * 8 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn dc_rectangle_8x4(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let row = (12 * x + 4) >> 3;
        let dc = (17 * row + 64) >> 7;
        for j in 0usize..8 {
            let v: i32 = b[i * 8 + j] as i32;
            d[i * 8 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn dc_rectangle_4x8(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let row = (17 * x + 4) >> 3;
        let dc = (12 * row + 64) >> 7;
        for j in 0usize..4 {
            let v: i32 = b[i * 4 + j] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn dc_rectangle_4x4(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let row = (17 * x + 4) >> 3;
        let dc = (17 * row + 64) >> 7;
        for j in 0usize..4 {
            let v: i32 = b[i * 4 + j] as i32;
            d[i * 4 + j] = clip(v + dc);
        }
    }
}

#[inline(never)]
fn store_dither(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let bias: i32 = b[i & 63] as i32;
        d[i] = clip((x + (bias & 31)) >> 5);
    }
}

#[inline(never)]
fn store_combined(a: &[i16], b: &[u8], c: &[i16], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let z: i32 = c[i] as i32;
        let bias: i32 = b[i & 63] as i32;
        d[i] = clip((x + z + (bias & 31)) >> 5);
    }
}

#[inline(never)]
fn threshold_matrix(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = (x * 11) as i16;
    }
}

#[inline(never)]
fn band_gate(a: &[i16], b: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let next: i32 = a[i + 8] as i32;
        let dc = x + next;
        let delta = x - next;
        let ac = if mag(delta) > mag(y) { delta } else { 0i32 };
        d[i * 2] = ((dc + ac) >> 1) as i16;
        d[i * 2 + 1] = ((dc - ac) >> 1) as i16;
    }
}

#[inline(never)]
fn seven_point(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 28 + 0] as i32;
        let p1: i32 = a[i * 28 + 4] as i32;
        let p2: i32 = a[i * 28 + 8] as i32;
        let p3: i32 = a[i * 28 + 12] as i32;
        let p4: i32 = a[i * 28 + 16] as i32;
        let p5: i32 = a[i * 28 + 20] as i32;
        let p6: i32 = a[i * 28 + 24] as i32;
        let left = p0 + p6;
        let mid = p1 + p5;
        let right = p2 + p4;
        d[i * 4] = (left + mid + right + p3) as i16;
        d[i * 4 + 1] = (p0 - p6 + p1 - p5) as i16;
        d[i * 4 + 2] = (left - right) as i16;
        d[i * 4 + 3] = (mid - 2 * p3) as i16;
    }
}

#[inline(never)]
fn dc_round_five(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(y + ((x + 15) >> 5));
    }
}

#[inline(never)]
fn inverse_rotate(a: &[i16], d: &mut [i16]) {
    for i in 0usize..16384 {
        let p0: i32 = a[i * 4 + 0] as i32;
        let p1: i32 = a[i * 4 + 1] as i32;
        let p2: i32 = a[i * 4 + 2] as i32;
        let p3: i32 = a[i * 4 + 3] as i32;
        let sum = p0 + p2;
        let diff = p0 - p2;
        let left = ((p1 * 35468) >> 16) - p3 - ((p3 * 20091) >> 16);
        let right = p1 + ((p1 * 20091) >> 16) + ((p3 * 35468) >> 16);
        d[4 * i] = (sum + right) as i16;
        d[4 * i + 1] = (diff + left) as i16;
        d[4 * i + 2] = (diff - left) as i16;
        d[4 * i + 3] = (sum - right) as i16;
    }
}

#[inline(never)]
fn dc_round_three(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        d[i] = clip(y + ((x + 4) >> 3));
    }
}

#[inline(never)]
fn dc_four_luma(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        for j in 0usize..4 {
            let v: i32 = a[64 * i + j * 16] as i32;
            let dst: i32 = b[i * 64 + j * 16] as i32;
            d[i * 4 + j] = clip(dst + ((v + 4) >> 3));
        }
    }
}

#[inline(never)]
fn dc_four_chroma(a: &[i16], b: &[u8], d: &mut [u8]) {
    for i in 0usize..16384 {
        for j in 0usize..4 {
            let v: i32 = a[64 * i + j * 16] as i32;
            let dst: i32 = b[i * 64 + j * 8] as i32;
            d[i * 4 + j] = clip(dst + ((v + 4) >> 3));
        }
    }
}

#[inline(never)]
fn walsh_constant(a: &[i16], d: &mut [i16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = ((x + 3) >> 3) as i16;
    }
}

#[inline(never)]
fn swapped_sad(a: &[u16], b: &[u16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let term: i32 = mag(((x >> 8) | ((x & 255) << 8)) - ((y >> 8) | ((y & 255) << 8)));
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn reverse_words(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = a[16383 - i];
    }
}

#[inline(never)]
fn wide_limits(a: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        let x: i32 = a[i] as i32;
        d[i] = (high(4096, low(60160, x))) as u16;
    }
}

#[inline(never)]
fn choose_wide(a: &[u16], b: &[u16], c: &[u16], e: &[u16], d: &mut [u16]) {
    for i in 0usize..d.len() {
        d[i] = if a[i] <= b[i] { c[i] } else { e[i] };
    }
}

#[inline(never)]
fn dark_words(a: &[u16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let term: i32 = if x <= 4096 { 1i32 } else { 0i32 };
        acc += (term) as i64;
    }
    (acc) as u64
}

#[inline(never)]
fn wide_range(a: &[u16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let v = if i < 16352 { 4096 + (x % 56064) } else { x };
        if v < 4096 || v > 60160 {
            acc = 1;
            break;
        }
    }
    (acc) as u64
}

#[inline(never)]
fn wide_alpha(a: &[u16], b: &[u16]) -> u64 {
    let mut acc = 0i64;
    for i in 0usize..a.len() {
        let x: i32 = a[i] as i32;
        let y: i32 = b[i] as i32;
        let alpha = if i < 16352 { 65535i32 } else { y };
        if x > alpha {
            acc = 2;
            break;
        }
        if alpha != 65535 {
            acc = 1;
        }
    }
    (acc) as u64
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("list") {
        for (name, count) in [
            ("avg_up", 1192),
            ("blend_q6", 952),
            ("alpha_over", 631),
            ("screen", 745),
            ("rgb_luma", 644),
            ("high_depth", 1290),
            ("sat_add", 1433),
            ("sat_sub", 1211),
            ("clamp_band", 798),
            ("abs_diff", 1022),
            ("threshold_planes", 129),
            ("median3", 770),
            ("residual_add", 146),
            ("q15_abs", 1049),
            ("q15_add", 770),
            ("q15_halfdiff", 1598),
            ("q15_round_mac", 519),
            ("q15_leaky", 970),
            ("dequant_band", 164),
            ("level_shift", 2211),
            ("uv_split", 820),
            ("uv_zip", 1009),
            ("rgb_flip", 895),
            ("rgba_drop", 999),
            ("alpha_channel", 1995),
            ("mirror_uv", 727),
            ("transpose128", 771),
            ("transpose4", 430),
            ("q15_iq_power", 960),
            ("haar_pair", 805),
            ("hadamard4", 392),
            ("complex_mul", 194),
            ("mid_side", 787),
            ("rotate_q14", 484),
            ("fir4", 452),
            ("fir6", 301),
            ("q15_decimate", 623),
            ("box_2x2", 322),
            ("maxpool_2x2", 250),
            ("sobel_x", 283),
            ("laplace", 244),
            ("gaussian3", 196),
            ("unsharp", 245),
            ("edge_vote", 193),
            ("vertical_interp", 369),
            ("sad", 1009),
            ("ssd", 1187),
            ("sad_i16", 933),
            ("motion_sad", 604),
            ("masked_sad", 141),
            ("q15_energy", 1433),
            ("q15_lag", 1199),
            ("black_count", 1236),
            ("band_count", 1243),
            ("q4_dot", 565),
            ("bit_intersection", 1158),
            ("q4_unpack", 1007),
            ("pack_nibbles", 932),
            ("unpack_10x3", 712),
            ("pack_10x3", 684),
            ("rgb565", 727),
            ("rgb565_red", 932),
            ("byte_lut", 1256),
            ("nibble_class", 750),
            ("q4_codebook", 625),
            ("mask_merge", 3247),
            ("compare_mask", 1024),
            ("movemask8", 261),
            ("compress_bytes", 155),
            ("mask_indices", 676),
            ("prefix_i16", 970),
            ("iir_q15", 274),
            ("biquad", 243),
            ("lpc_residual", 964),
            ("delta_reconstruct", 1907),
            ("sliding_sum", 915),
            ("weighted_prefix", 832),
            ("mask_parity", 1569),
            ("histogram", 1006),
            ("blend_grainmerge", 422),
            ("blend_and", 19689),
            ("blend_average", 1623),
            ("blend_darken", 1436),
            ("blend_grainextract", 431),
            ("blend_hardmix", 1058),
            ("blend_lighten", 1433),
            ("blend_multiply", 964),
            ("blend_or", 19074),
            ("blend_phoenix", 873),
            ("blend_xor", 15259),
            ("blend_extremity", 999),
            ("blend_negation", 770),
            ("sat_add_wide", 1443),
            ("blend_grainmerge_wide", 868),
            ("blend_and_wide", 8138),
            ("blend_average_wide", 1553),
            ("blend_darken_wide", 1467),
            ("blend_grainextract_wide", 850),
            ("abs_diff_wide", 1076),
            ("blend_extremity_wide", 961),
            ("blend_negation_wide", 770),
            ("blend_lighten_wide", 1443),
            ("blend_or_wide", 8361),
            ("blend_phoenix_wide", 886),
            ("sat_sub_wide", 1246),
            ("clear_coefficients", 30000),
            ("fill_plane", 2800),
            ("swap_words", 728),
            ("swap_halves", 1995),
            ("round_dequant", 1333),
            ("clip_signed", 149),
            ("bias_signed", 151),
            ("unpack_pixels", 2188),
            ("pixel_delta", 1944),
            ("add_bytes", 20345),
            ("subtract_bytes", 19689),
            ("add_ten_bit", 7266),
            ("basis_add", 1118),
            ("overlap_weight", 1139),
            ("shrink_coefficients", 400),
            ("pixel_sum", 2001),
            ("pixel_norm", 1485),
            ("sad_unsigned16", 1001),
            ("field_curvature", 792),
            ("comb_metric", 426),
            ("field_variation", 939),
            ("mixed_ssd", 1082),
            ("band_offset", 665),
            ("edge_offset", 153),
            ("reverse_bytes", 1147),
            ("contrast", 492),
            ("out_of_range", 764),
            ("alpha_kind", 826),
            ("pad_edges", 655),
            ("emulate_edge", 449),
            ("encode_median_256", 550),
            ("decode_median_256", 222),
            ("encode_median_1024", 535),
            ("decode_median_1024", 225),
            ("left_ten_bit", 1054),
            ("restore_gradient", 706),
            ("left_delta", 26537),
            ("zip_halves", 1565),
            ("biased_prefix", 1063),
            ("paeth", 120),
            ("four_prefixes", 1141),
            ("restore_green_8", 634),
            ("restore_green_10", 604),
            ("copy_plane", 30000),
            ("load_quads", 471),
            ("store_quads", 833),
            ("unpack_flags", 377),
            ("pack_flags", 386),
            ("replicate_bit", 1413),
            ("replicate_pair", 18496),
            ("replicate_quad", 18496),
            ("narrow_byte", 3146),
            ("widen_half", 2839),
            ("widen_word", 2866),
            ("byte_to_float", 1001),
            ("float_scale", 5354),
            ("float_offset", 6165),
            ("left_align", 2172),
            ("right_align", 12456),
            ("tile_dither", 692),
            ("colour_cube", 546),
            ("horizontal_fir", 986),
            ("vertical_fir", 1108),
            ("permute_2103", 779),
            ("permute_0321", 779),
            ("permute_1230", 781),
            ("permute_3012", 740),
            ("permute_3210", 795),
            ("permute_3102", 803),
            ("permute_2013", 801),
            ("permute_1203", 799),
            ("permute_2130", 823),
            ("drop_and_swap", 1258),
            ("expand_and_swap", 986),
            ("product_f32", 4922),
            ("gain_f32", 7016),
            ("gain_add_f32", 4883),
            ("dot_f32", 1211),
            ("complex_accumulate_f32", 433),
            ("fft_stage_f32", 297),
            ("product_f64", 2701),
            ("gain_f64", 2375),
            ("gain_add_f64", 2543),
            ("dot_f64", 1218),
            ("complex_accumulate_f64", 434),
            ("fft_stage_f64", 344),
            ("mul_add_f32", 5217),
            ("reverse_product", 824),
            ("fold_window", 485),
            ("float_butterfly", 1369),
            ("cosine_rotation", 440),
            ("clip_word", 1378),
            ("clip_float", 229),
            ("power_three_quarters", 338),
            ("signed_bands", 67),
            ("fixed24", 507),
            ("float_to_pcm", 441),
            ("exponent_min", 211),
            ("exponent_count", 1172),
            ("mantissa_bits", 109),
            ("stereo_energy_i32", 93),
            ("stereo_energy_f32", 117),
            ("uncouple", 78),
            ("deemphasis", 343),
            ("comb_delay_15", 238),
            ("comb_delay_512", 260),
            ("comb_delay_1022", 254),
            ("welch_window", 598),
            ("autocorrelation", 1029),
            ("outer_triangle", 534),
            ("predict_linear", 135),
            ("inverse_colour_float", 333),
            ("inverse_colour_int", 310),
            ("multiply_q31", 1341),
            ("mul_add_q31", 988),
            ("reverse_q31", 727),
            ("window_q31", 311),
            ("scaled_window_q31", 87),
            ("wrapping_butterfly", 665),
            ("dot_q31", 1002),
            ("dot_pcm", 1878),
            ("decode_left_side", 967),
            ("decode_right_side", 1014),
            ("decode_mid_side", 969),
            ("zip_pcm", 1029),
            ("restore_bits", 5813),
            ("restore_wide_bits", 1896),
            ("weighted_stereo", 642),
            ("append_bits", 1443),
            ("restore_sum", 3528),
            ("restore_difference", 3768),
            ("planar_side", 668),
            ("restore_weighted", 969),
            ("predict_i16", 388),
            ("predict_i32", 389),
            ("predict_i64", 549),
            ("stereo_interpolate", 395),
            ("add_energy", 763),
            ("scale_pair", 483),
            ("hybrid_band", 46),
            ("zip_bands", 414),
            ("split_bands", 156),
            ("polyphase_float", 88),
            ("polyphase_fixed", 54),
            ("two_phase", 479),
            ("even_odd_fir", 37),
            ("analyse_bands_4", 28),
            ("analyse_bands_8", 25),
            ("block_scale", 116),
            ("sum_five", 336),
            ("complex_energy", 869),
            ("negate_odd", 1211),
            ("pre_shuffle", 370),
            ("post_shuffle", 465),
            ("split_negative", 395),
            ("mirror_butterfly", 468),
            ("complex_lag", 366),
            ("complex_two_lag", 240),
            ("strided_gain", 342),
            ("harmonic_noise", 106),
            ("synthesis_window", 48),
            ("dot_update_i16", 527),
            ("dot_update_i32", 662),
            ("encode_adaptive", 46),
            ("decode_adaptive", 63),
            ("repack_15_16", 801),
            ("repack_16_15", 1149),
            ("pack_32_16", 647),
            ("pack_32_16_swap", 664),
            ("pack_32_15", 664),
            ("pack_32_15_swap", 659),
            ("pack_24_16_swap", 666),
            ("pack_24_16", 599),
            ("pack_24_15_swap", 666),
            ("pack_24_15", 599),
            ("expand_15_24", 640),
            ("expand_16_24", 666),
            ("expand_15_32", 683),
            ("expand_16_32", 686),
            ("split_uyvy_420", 275),
            ("join_uyvy_420", 479),
            ("split_uyvy_422", 566),
            ("join_uyvy_422", 587),
            ("split_yuyv_420", 283),
            ("join_yuyv_420", 470),
            ("split_yuyv_422", 584),
            ("join_yuyv_422", 587),
            ("unpack_be10", 395),
            ("split_ten_bit", 145),
            ("join_ten_bit_from_8", 77),
            ("join_ten_bit_from_10", 94),
            ("compress_luma", 1124),
            ("expand_luma", 506),
            ("compress_chroma", 560),
            ("expand_chroma", 240),
            ("double_row", 772),
            ("packed_luma", 765),
            ("packed_chroma", 326),
            ("rgb_subsample", 77),
            ("planar_luma", 857),
            ("planar_chroma", 308),
            ("alpha_scale", 2357),
            ("subsampled_rgb", 93),
            ("planar_rgb_signed", 196),
            ("planar_rgb", 113),
            ("packed_rgb", 101),
            ("filtered_rgb_2", 92),
            ("filtered_rgb_4", 119),
            ("signed_to_yuv", 61),
            ("yuv_matrix", 241),
            ("matrix_fixed", 179),
            ("matrix_float", 288),
            ("gamma_matrix", 160),
            ("dither_row", 160),
            ("vertical_scale", 128),
            ("paired_scale", 60),
            ("horizontal_scale", 324),
            ("bilinear_1", 623),
            ("bilinear_2", 402),
            ("sobel_magnitude", 67),
            ("blur_scale", 237),
            ("blur_step_1", 153),
            ("blur_step_128", 798),
            ("ssd_integral", 528),
            ("patch_weight", 176),
            ("encode_triples", 286),
            ("byte_remainder", 300),
            ("table_round_forward", 101),
            ("table_round_inverse", 104),
            ("remove_escape", 510),
            ("inverse_quant_mpeg1_intra", 152),
            ("inverse_quant_mpeg1_inter", 139),
            ("inverse_quant_mpeg2_intra", 155),
            ("inverse_quant_mpeg2_inter", 149),
            ("inverse_quant_h263_intra", 662),
            ("inverse_quant_h263_inter", 784),
            ("block_prefix", 344),
            ("joint_chroma", 1956),
            ("residual_colour", 254),
            ("wavelet_lift", 1333),
            ("overlap_add", 130),
            ("luma_internal", 261),
            ("luma_uni", 234),
            ("luma_weighted", 186),
            ("luma_pair", 109),
            ("luma_pair_weighted", 84),
            ("chroma_internal", 939),
            ("chroma_uni", 527),
            ("chroma_weighted", 436),
            ("chroma_pair", 134),
            ("chroma_pair_weighted", 114),
            ("put_half_up", 1450),
            ("put_sinc_up", 245),
            ("put_half_down", 1800),
            ("put_sinc_down", 247),
            ("put_quarter_six", 352),
            ("put_quarter_cubic", 478),
            ("put_bilinear_32", 679),
            ("put_bilinear_28", 683),
            ("put_eight_smooth", 177),
            ("put_eight_regular", 197),
            ("put_eight_sharp", 165),
            ("put_linear_eighth", 1029),
            ("avg_half_up", 820),
            ("avg_sinc_up", 188),
            ("avg_half_down", 989),
            ("avg_quarter_six", 258),
            ("avg_quarter_cubic", 336),
            ("avg_bilinear_32", 495),
            ("avg_bilinear_28", 477),
            ("avg_eight_smooth", 150),
            ("avg_eight_regular", 163),
            ("avg_eight_sharp", 146),
            ("avg_linear_eighth", 742),
            ("avg_six", 252),
            ("eighth_four", 392),
            ("eighth_six", 247),
            ("diagonal_cubic", 440),
            ("single_weight", 940),
            ("dual_weight", 724),
            ("internal_mean", 118),
            ("internal_mix", 116),
            ("refine_motion", 960),
            ("optical_fusion", 93),
            ("vertical_abs", 613),
            ("vertical_square", 687),
            ("median_error", 120),
            ("noise_energy", 622),
            ("warp_inside", 208),
            ("warp_border", 191),
            ("boundary_127", 30000),
            ("boundary_128", 30000),
            ("boundary_129", 30000),
            ("boundary_mean_8_both", 535),
            ("boundary_mean_4_row", 885),
            ("boundary_mean_4_column", 366),
            ("boundary_mean_16_both", 199),
            ("boundary_mean_8_row", 396),
            ("boundary_mean_8_column", 222),
            ("boundary_mean_32_both", 42),
            ("boundary_mean_16_row", 32),
            ("boundary_mean_16_column", 72),
            ("quadrant_lower_only", 1181),
            ("quadrant_upper_only", 1264),
            ("quadrant_lower_top", 489),
            ("quadrant_upper_top", 549),
            ("from_top", 773),
            ("from_left", 967),
            ("edge_plane", 689),
            ("smooth_top", 964),
            ("smooth_left", 969),
            ("project_down_left", 370),
            ("project_down_right", 372),
            ("project_vertical_left", 328),
            ("project_vertical_right", 327),
            ("project_horizontal_down", 266),
            ("project_horizontal_up", 277),
            ("cross_down_left", 854),
            ("cross_down_left_extend", 484),
            ("cross_vertical_left", 765),
            ("cross_vertical_left_extend", 526),
            ("cross_horizontal_up", 760),
            ("cross_horizontal_up_extend", 480),
            ("cross_average", 1573),
            ("ramp_5", 99),
            ("ramp_1", 107),
            ("ramp_3", 96),
            ("planar_blend", 376),
            ("smooth_reference", 778),
            ("angular_top", 349),
            ("angular_left", 343),
            ("matrix_predict", 102),
            ("triangular_h", 157),
            ("limit_lookup_h", 91),
            ("smooth_if_flat_h", 87),
            ("weak_luma_h", 72),
            ("weak_luma_field", 75),
            ("strong_luma_h", 88),
            ("strong_luma_field", 95),
            ("deblock_luma_h", 96),
            ("deblock_luma_h_masked", 104),
            ("weak_chroma_h", 88),
            ("weak_chroma_field", 88),
            ("strong_chroma_h", 96),
            ("strong_chroma_field", 89),
            ("deblock_chroma_h", 284),
            ("deblock_chroma_h_masked", 300),
            ("simple_pair_h", 154),
            ("boundary_inner_h", 124),
            ("boundary_outer_h", 112),
            ("adaptive_4_h", 120),
            ("adaptive_8_h", 102),
            ("adaptive_16_h", 93),
            ("adaptive_mix_h", 92),
            ("triangular_v", 168),
            ("limit_lookup_v", 90),
            ("smooth_if_flat_v", 89),
            ("weak_luma_v", 76),
            ("strong_luma_v", 93),
            ("deblock_luma_v", 86),
            ("deblock_luma_v_masked", 94),
            ("weak_chroma_v", 87),
            ("strong_chroma_v", 103),
            ("deblock_chroma_v", 300),
            ("deblock_chroma_v_masked", 261),
            ("simple_pair_v", 165),
            ("boundary_inner_v", 128),
            ("boundary_outer_v", 117),
            ("adaptive_4_v", 104),
            ("adaptive_8_v", 81),
            ("adaptive_16_v", 96),
            ("adaptive_mix_v", 94),
            ("field_byte", 64),
            ("field_deep", 61),
            ("field_three", 68),
            ("field_edge", 65),
            ("field_intra", 528),
            ("diamond_luma", 32),
            ("diamond_chroma", 59),
            ("direction_class", 267),
            ("split_pcm", 165),
            ("merge_pcm", 144),
            ("complex_interpolate", 289),
            ("harmonic_phase_1", 103),
            ("harmonic_phase_2", 98),
            ("harmonic_phase_3", 102),
            ("scaled_cosine", 25),
            ("cosine_residual", 25),
            ("cosine_forward", 26),
            ("cosine_column", 42),
            ("sparse_column", 148),
            ("sine_column", 86),
            ("cosine_deep", 50),
            ("cosine_put", 25),
            ("cosine_add", 25),
            ("cosine_restore", 56),
            ("cosine_row", 52),
            ("cosine_small", 29),
            ("cosine_wide", 25),
            ("rectangle_8x4", 27),
            ("rectangle_4x8", 25),
            ("rectangle_4x4", 27),
            ("inverse_dct_dct", 25),
            ("inverse_adst_dct", 25),
            ("inverse_dct_adst", 25),
            ("inverse_adst_adst", 25),
            ("basis_dct2", 132),
            ("basis_dst7", 133),
            ("basis_dct8", 126),
            ("integer_inverse", 31),
            ("integer_inverse_eight", 381),
            ("add_clear_4", 31),
            ("add_clear_8", 25),
            ("dc_row_4", 82),
            ("dc_row_8", 51),
            ("restore_luma_sparse", 95),
            ("restore_luma_intra", 66),
            ("restore_luma_large", 81),
            ("restore_chroma_sparse", 62),
            ("restore_chroma_tall", 64),
            ("dequant_dc", 98),
            ("walsh_dc", 391),
            ("walsh_lossless", 387),
            ("walsh_sad", 36),
            ("dc_scaling", 795),
            ("dc_constant", 1330),
            ("dc_compensate", 125),
            ("dc_rectangle_8x8", 54),
            ("dc_rectangle_8x4", 52),
            ("dc_rectangle_4x8", 63),
            ("dc_rectangle_4x4", 66),
            ("store_dither", 115),
            ("store_combined", 106),
            ("threshold_matrix", 9248),
            ("band_gate", 411),
            ("seven_point", 199),
            ("dc_round_five", 132),
            ("inverse_rotate", 205),
            ("dc_round_three", 130),
            ("dc_four_luma", 29),
            ("dc_four_chroma", 32),
            ("walsh_constant", 1453),
            ("swapped_sad", 552),
            ("reverse_words", 1681),
            ("wide_limits", 1118),
            ("choose_wide", 146),
            ("dark_words", 1534),
            ("wide_range", 734),
            ("wide_alpha", 943),
        ] {
            println!("{name}\t{count}");
        }
        return;
    }
    let reps: usize = args[1].parse().unwrap();
    assert!(reps > 0);
    let only = &args[2];
    let n = 16384usize;
    match only.as_str() {
        "avg_up" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_up(a, &b, d),
            );
        }
        "blend_q6" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_q6(a, &b, d),
            );
        }
        "alpha_over" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| alpha_over(a, &b, &c, d),
            );
        }
        "screen" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| screen(a, &b, d),
            );
        }
        "rgb_luma" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| rgb_luma(a, &b, &c, d),
            );
        }
        "high_depth" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| high_depth(a, d),
            );
        }
        "sat_add" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| sat_add(a, &b, d),
            );
        }
        "sat_sub" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| sat_sub(a, &b, d),
            );
        }
        "clamp_band" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| clamp_band(a, d),
            );
        }
        "abs_diff" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| abs_diff(a, &b, d),
            );
        }
        "threshold_planes" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            let e = bytes_of(n, 362);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| threshold_planes(a, &b, &c, &e, d),
            );
        }
        "median3" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| median3(a, &b, &c, d),
            );
        }
        "residual_add" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| residual_add(a, &b, d),
            );
        }
        "q15_abs" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| q15_abs(a, d),
            );
        }
        "q15_add" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| q15_add(a, &b, d),
            );
        }
        "q15_halfdiff" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| q15_halfdiff(a, &b, d),
            );
        }
        "q15_round_mac" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| q15_round_mac(a, &b, &c, d),
            );
        }
        "q15_leaky" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| q15_leaky(a, d),
            );
        }
        "dequant_band" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| dequant_band(a, &b, d),
            );
        }
        "level_shift" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| level_shift(a, d),
            );
        }
        "uv_split" => {
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| uv_split(a, d),
            );
        }
        "uv_zip" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| uv_zip(a, &b, d),
            );
        }
        "rgb_flip" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| rgb_flip(a, d),
            );
        }
        "rgba_drop" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| rgba_drop(a, d),
            );
        }
        "alpha_channel" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| alpha_channel(a, d),
            );
        }
        "mirror_uv" => {
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| mirror_uv(a, d),
            );
        }
        "transpose128" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| transpose128(a, d),
            );
        }
        "transpose4" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| transpose4(a, d),
            );
        }
        "q15_iq_power" => {
            measure(
                only,
                reps,
                shorts_of(n * 2, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| q15_iq_power(a, d),
            );
        }
        "haar_pair" => {
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| haar_pair(a, d),
            );
        }
        "hadamard4" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| hadamard4(a, d),
            );
        }
        "complex_mul" => {
            let b = shorts_of(n * 2, 168);
            measure(
                only,
                reps,
                shorts_of(n * 2, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| complex_mul(a, &b, d),
            );
        }
        "mid_side" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| mid_side(a, &b, d),
            );
        }
        "rotate_q14" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| rotate_q14(a, &b, d),
            );
        }
        "fir4" => {
            measure(
                only,
                reps,
                bytes_of(n * 1 + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| fir4(a, d),
            );
        }
        "fir6" => {
            measure(
                only,
                reps,
                bytes_of(n * 1 + 5, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| fir6(a, d),
            );
        }
        "q15_decimate" => {
            measure(
                only,
                reps,
                shorts_of(n * 2 + 3, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| q15_decimate(a, d),
            );
        }
        "box_2x2" => {
            measure(
                only,
                reps,
                bytes_of(34000, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| box_2x2(a, d),
            );
        }
        "maxpool_2x2" => {
            measure(
                only,
                reps,
                bytes_of(34000, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| maxpool_2x2(a, d),
            );
        }
        "sobel_x" => {
            measure(
                only,
                reps,
                bytes_of(34000, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| sobel_x(a, d),
            );
        }
        "laplace" => {
            measure(
                only,
                reps,
                bytes_of(34000, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| laplace(a, d),
            );
        }
        "gaussian3" => {
            measure(
                only,
                reps,
                bytes_of(34000, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| gaussian3(a, d),
            );
        }
        "unsharp" => {
            measure(
                only,
                reps,
                bytes_of(n * 1 + 2, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| unsharp(a, d),
            );
        }
        "edge_vote" => {
            measure(
                only,
                reps,
                bytes_of(n * 1 + 2, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| edge_vote(a, d),
            );
        }
        "vertical_interp" => {
            measure(
                only,
                reps,
                bytes_of(34000, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| vertical_interp(a, d),
            );
        }
        "sad" => {
            let b = bytes_of(n, 168);
            fold(only, reps, bytes_of(n, 71), |a| sad(a, &b));
        }
        "ssd" => {
            let b = bytes_of(n, 168);
            fold(only, reps, bytes_of(n, 71), |a| ssd(a, &b));
        }
        "sad_i16" => {
            let b = shorts_of(n, 168);
            fold(only, reps, shorts_of(n, 71), |a| sad_i16(a, &b));
        }
        "motion_sad" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            fold(only, reps, bytes_of(n, 71), |a| motion_sad(a, &b, &c));
        }
        "masked_sad" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            fold(only, reps, bytes_of(n, 71), |a| masked_sad(a, &b, &c));
        }
        "q15_energy" => {
            fold(only, reps, shorts_of(n, 71), |a| q15_energy(a));
        }
        "q15_lag" => {
            fold(only, reps, shorts_of(n + 7, 71), |a| q15_lag(a));
        }
        "black_count" => {
            fold(only, reps, bytes_of(n, 71), |a| black_count(a));
        }
        "band_count" => {
            fold(only, reps, bytes_of(n, 71), |a| band_count(a));
        }
        "q4_dot" => {
            let b = bytes_of(n * 2, 168);
            fold(only, reps, bytes_of(n, 71), |a| q4_dot(a, &b));
        }
        "bit_intersection" => {
            let b = words_of(n, 168);
            fold(only, reps, words_of(n, 71), |a| bit_intersection(a, &b));
        }
        "q4_unpack" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| q4_unpack(a, d),
            );
        }
        "pack_nibbles" => {
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| pack_nibbles(a, d),
            );
        }
        "unpack_10x3" => {
            measure(
                only,
                reps,
                words_of(n, 71),
                vec![0i16; n * 3],
                |x| *x as u16 as u64,
                |a, d| unpack_10x3(a, d),
            );
        }
        "pack_10x3" => {
            measure(
                only,
                reps,
                shorts_of(n * 3, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| pack_10x3(a, d),
            );
        }
        "rgb565" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| rgb565(a, &b, &c, d),
            );
        }
        "rgb565_red" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| rgb565_red(a, d),
            );
        }
        "byte_lut" => {
            let b = bytes_of(256, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| byte_lut(a, &b, d),
            );
        }
        "nibble_class" => {
            let b = bytes_of(16, 168);
            let c = bytes_of(16, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| nibble_class(a, &b, &c, d),
            );
        }
        "q4_codebook" => {
            let b = shorts_of(16, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| q4_codebook(a, &b, d),
            );
        }
        "mask_merge" => {
            let b = words_of(n, 168);
            let c = words_of(n, 265);
            measure(
                only,
                reps,
                words_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| mask_merge(a, &b, &c, d),
            );
        }
        "compare_mask" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| compare_mask(a, &b, d),
            );
        }
        "movemask8" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| movemask8(a, d),
            );
        }
        "compress_bytes" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| compress_bytes(a, &b, d),
            );
        }
        "mask_indices" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| mask_indices(a, d),
            );
        }
        "prefix_i16" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| prefix_i16(a, d),
            );
        }
        "iir_q15" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| iir_q15(a, d),
            );
        }
        "biquad" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| biquad(a, d),
            );
        }
        "lpc_residual" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| lpc_residual(a, d),
            );
        }
        "delta_reconstruct" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| delta_reconstruct(a, d),
            );
        }
        "sliding_sum" => {
            measure(
                only,
                reps,
                bytes_of(n + 16, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| sliding_sum(a, d),
            );
        }
        "weighted_prefix" => {
            fold(only, reps, bytes_of(n, 71), |a| weighted_prefix(a));
        }
        "mask_parity" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| mask_parity(a, d),
            );
        }
        "histogram" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u32; 256],
                |x| *x as u64,
                |a, d| histogram(a, d),
            );
        }
        "blend_grainmerge" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_grainmerge(a, &b, d),
            );
        }
        "blend_and" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_and(a, &b, d),
            );
        }
        "blend_average" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_average(a, &b, d),
            );
        }
        "blend_darken" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_darken(a, &b, d),
            );
        }
        "blend_grainextract" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_grainextract(a, &b, d),
            );
        }
        "blend_hardmix" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_hardmix(a, &b, d),
            );
        }
        "blend_lighten" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_lighten(a, &b, d),
            );
        }
        "blend_multiply" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_multiply(a, &b, d),
            );
        }
        "blend_or" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_or(a, &b, d),
            );
        }
        "blend_phoenix" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_phoenix(a, &b, d),
            );
        }
        "blend_xor" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_xor(a, &b, d),
            );
        }
        "blend_extremity" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_extremity(a, &b, d),
            );
        }
        "blend_negation" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| blend_negation(a, &b, d),
            );
        }
        "sat_add_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| sat_add_wide(a, &b, d),
            );
        }
        "blend_grainmerge_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_grainmerge_wide(a, &b, d),
            );
        }
        "blend_and_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_and_wide(a, &b, d),
            );
        }
        "blend_average_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_average_wide(a, &b, d),
            );
        }
        "blend_darken_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_darken_wide(a, &b, d),
            );
        }
        "blend_grainextract_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_grainextract_wide(a, &b, d),
            );
        }
        "abs_diff_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| abs_diff_wide(a, &b, d),
            );
        }
        "blend_extremity_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_extremity_wide(a, &b, d),
            );
        }
        "blend_negation_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_negation_wide(a, &b, d),
            );
        }
        "blend_lighten_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_lighten_wide(a, &b, d),
            );
        }
        "blend_or_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_or_wide(a, &b, d),
            );
        }
        "blend_phoenix_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| blend_phoenix_wide(a, &b, d),
            );
        }
        "sat_sub_wide" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| sat_sub_wide(a, &b, d),
            );
        }
        "clear_coefficients" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                shorts_of(n, 93),
                |x| *x as u16 as u64,
                |a, d| clear_coefficients(a, d),
            );
        }
        "fill_plane" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| fill_plane(a, d),
            );
        }
        "swap_words" => {
            measure(
                only,
                reps,
                words_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| swap_words(a, d),
            );
        }
        "swap_halves" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| swap_halves(a, d),
            );
        }
        "round_dequant" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| round_dequant(a, d),
            );
        }
        "clip_signed" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| clip_signed(a, d),
            );
        }
        "bias_signed" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| bias_signed(a, d),
            );
        }
        "unpack_pixels" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| unpack_pixels(a, d),
            );
        }
        "pixel_delta" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| pixel_delta(a, &b, d),
            );
        }
        "add_bytes" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| add_bytes(a, &b, d),
            );
        }
        "subtract_bytes" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| subtract_bytes(a, &b, d),
            );
        }
        "add_ten_bit" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| add_ten_bit(a, &b, d),
            );
        }
        "basis_add" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| basis_add(a, &b, d),
            );
        }
        "overlap_weight" => {
            let b = bytes_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| overlap_weight(a, &b, &c, d),
            );
        }
        "shrink_coefficients" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u32; n * 2],
                |x| *x as u64,
                |a, d| shrink_coefficients(a, &b, d),
            );
        }
        "pixel_sum" => {
            fold(only, reps, bytes_of(n, 71), |a| pixel_sum(a));
        }
        "pixel_norm" => {
            fold(only, reps, bytes_of(n, 71), |a| pixel_norm(a));
        }
        "sad_unsigned16" => {
            let b = halves_of(n, 168);
            fold(only, reps, halves_of(n, 71), |a| sad_unsigned16(a, &b));
        }
        "field_curvature" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            fold(only, reps, bytes_of(n, 71), |a| field_curvature(a, &b, &c));
        }
        "comb_metric" => {
            let b = bytes_of(n + 128, 168);
            fold(only, reps, bytes_of(n + 128, 71), |a| comb_metric(a, &b));
        }
        "field_variation" => {
            fold(only, reps, bytes_of(n + 128, 71), |a| field_variation(a));
        }
        "mixed_ssd" => {
            let b = shorts_of(n, 168);
            fold(only, reps, bytes_of(n, 71), |a| mixed_ssd(a, &b));
        }
        "band_offset" => {
            let b = shorts_of(32, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| band_offset(a, &b, d),
            );
        }
        "edge_offset" => {
            let b = shorts_of(5, 168);
            measure(
                only,
                reps,
                bytes_of(n + 2, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| edge_offset(a, &b, d),
            );
        }
        "reverse_bytes" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| reverse_bytes(a, d),
            );
        }
        "contrast" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| contrast(a, d),
            );
        }
        "out_of_range" => {
            fold(only, reps, bytes_of(n, 71), |a| out_of_range(a));
        }
        "alpha_kind" => {
            let b = bytes_of(n, 168);
            fold(only, reps, bytes_of(n, 71), |a| alpha_kind(a, &b));
        }
        "pad_edges" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| pad_edges(a, d),
            );
        }
        "emulate_edge" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| emulate_edge(a, d),
            );
        }
        "encode_median_256" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| encode_median_256(a, &b, d),
            );
        }
        "decode_median_256" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| decode_median_256(a, &b, d),
            );
        }
        "encode_median_1024" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| encode_median_1024(a, &b, d),
            );
        }
        "decode_median_1024" => {
            let b = halves_of(n, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| decode_median_1024(a, &b, d),
            );
        }
        "left_ten_bit" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| left_ten_bit(a, d),
            );
        }
        "restore_gradient" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| restore_gradient(a, &b, d),
            );
        }
        "left_delta" => {
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| left_delta(a, d),
            );
        }
        "zip_halves" => {
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| zip_halves(a, d),
            );
        }
        "biased_prefix" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| biased_prefix(a, d),
            );
        }
        "paeth" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| paeth(a, &b, d),
            );
        }
        "four_prefixes" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| four_prefixes(a, d),
            );
        }
        "restore_green_8" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| restore_green_8(a, &b, &c, d),
            );
        }
        "restore_green_10" => {
            let b = halves_of(n, 168);
            let c = halves_of(n, 265);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n * 2],
                |x| *x as u64,
                |a, d| restore_green_10(a, &b, &c, d),
            );
        }
        "copy_plane" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| copy_plane(a, d),
            );
        }
        "load_quads" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| load_quads(a, d),
            );
        }
        "store_quads" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            let e = bytes_of(n, 362);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| store_quads(a, &b, &c, &e, d),
            );
        }
        "unpack_flags" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 8],
                |x| *x as u64,
                |a, d| unpack_flags(a, d),
            );
        }
        "pack_flags" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| pack_flags(a, d),
            );
        }
        "replicate_bit" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| replicate_bit(a, d),
            );
        }
        "replicate_pair" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| replicate_pair(a, d),
            );
        }
        "replicate_quad" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| replicate_quad(a, d),
            );
        }
        "narrow_byte" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| narrow_byte(a, d),
            );
        }
        "widen_half" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| widen_half(a, d),
            );
        }
        "widen_word" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| widen_word(a, d),
            );
        }
        "byte_to_float" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| byte_to_float(a, d),
            );
        }
        "float_scale" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| float_scale(a, d),
            );
        }
        "float_offset" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| float_offset(a, d),
            );
        }
        "left_align" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| left_align(a, d),
            );
        }
        "right_align" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| right_align(a, d),
            );
        }
        "tile_dither" => {
            let b = bytes_of(64, 168);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| tile_dither(a, &b, d),
            );
        }
        "colour_cube" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            let e = bytes_of(4096, 362);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| colour_cube(a, &b, &c, &e, d),
            );
        }
        "horizontal_fir" => {
            measure(
                only,
                reps,
                bytes_of(n + 2, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| horizontal_fir(a, d),
            );
        }
        "vertical_fir" => {
            measure(
                only,
                reps,
                bytes_of(n + 256, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| vertical_fir(a, d),
            );
        }
        "permute_2103" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_2103(a, d),
            );
        }
        "permute_0321" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_0321(a, d),
            );
        }
        "permute_1230" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_1230(a, d),
            );
        }
        "permute_3012" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_3012(a, d),
            );
        }
        "permute_3210" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_3210(a, d),
            );
        }
        "permute_3102" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_3102(a, d),
            );
        }
        "permute_2013" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_2013(a, d),
            );
        }
        "permute_1203" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_1203(a, d),
            );
        }
        "permute_2130" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| permute_2130(a, d),
            );
        }
        "drop_and_swap" => {
            measure(
                only,
                reps,
                bytes_of(4 * n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| drop_and_swap(a, d),
            );
        }
        "expand_and_swap" => {
            measure(
                only,
                reps,
                bytes_of(3 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| expand_and_swap(a, d),
            );
        }
        "product_f32" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| product_f32(a, &b, d),
            );
        }
        "gain_f32" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| gain_f32(a, d),
            );
        }
        "gain_add_f32" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| gain_add_f32(a, &b, d),
            );
        }
        "dot_f32" => {
            let b = samples_of(n, 168);
            fold(only, reps, samples_of(n, 71), |a| dot_f32(a, &b));
        }
        "complex_accumulate_f32" => {
            let b = samples_of(2 * n, 168);
            let c = samples_of(2 * n, 265);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| complex_accumulate_f32(a, &b, &c, d),
            );
        }
        "fft_stage_f32" => {
            let b = samples_of(2 * n, 168);
            let c = samples_of(2 * n, 265);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 4],
                |x| x.to_bits() as u64,
                |a, d| fft_stage_f32(a, &b, &c, d),
            );
        }
        "product_f64" => {
            let b = doubles_of(n, 168);
            measure(
                only,
                reps,
                doubles_of(n, 71),
                vec![0.0f64; n],
                |x| x.to_bits(),
                |a, d| product_f64(a, &b, d),
            );
        }
        "gain_f64" => {
            measure(
                only,
                reps,
                doubles_of(n, 71),
                vec![0.0f64; n],
                |x| x.to_bits(),
                |a, d| gain_f64(a, d),
            );
        }
        "gain_add_f64" => {
            let b = doubles_of(n, 168);
            measure(
                only,
                reps,
                doubles_of(n, 71),
                vec![0.0f64; n],
                |x| x.to_bits(),
                |a, d| gain_add_f64(a, &b, d),
            );
        }
        "dot_f64" => {
            let b = doubles_of(n, 168);
            fold(only, reps, doubles_of(n, 71), |a| dot_f64(a, &b));
        }
        "complex_accumulate_f64" => {
            let b = doubles_of(2 * n, 168);
            let c = doubles_of(2 * n, 265);
            measure(
                only,
                reps,
                doubles_of(2 * n, 71),
                vec![0.0f64; n * 2],
                |x| x.to_bits(),
                |a, d| complex_accumulate_f64(a, &b, &c, d),
            );
        }
        "fft_stage_f64" => {
            let b = doubles_of(2 * n, 168);
            let c = doubles_of(2 * n, 265);
            measure(
                only,
                reps,
                doubles_of(2 * n, 71),
                vec![0.0f64; n * 4],
                |x| x.to_bits(),
                |a, d| fft_stage_f64(a, &b, &c, d),
            );
        }
        "mul_add_f32" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| mul_add_f32(a, &b, &c, d),
            );
        }
        "reverse_product" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| reverse_product(a, &b, d),
            );
        }
        "fold_window" => {
            let b = samples_of(n, 168);
            let c = samples_of(n * 2, 265);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| fold_window(a, &b, &c, d),
            );
        }
        "float_butterfly" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| float_butterfly(a, &b, d),
            );
        }
        "cosine_rotation" => {
            let b = samples_of(2 * n, 168);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| cosine_rotation(a, &b, d),
            );
        }
        "clip_word" => {
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| clip_word(a, d),
            );
        }
        "clip_float" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| clip_float(a, d),
            );
        }
        "power_three_quarters" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| power_three_quarters(a, d),
            );
        }
        "signed_bands" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| signed_bands(a, &b, d),
            );
        }
        "fixed24" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| fixed24(a, d),
            );
        }
        "float_to_pcm" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| float_to_pcm(a, d),
            );
        }
        "exponent_min" => {
            measure(
                only,
                reps,
                bytes_of(n * 6, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| exponent_min(a, d),
            );
        }
        "exponent_count" => {
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| exponent_count(a, d),
            );
        }
        "mantissa_bits" => {
            let b = bytes_of(16, 168);
            measure(
                only,
                reps,
                bytes_of(16 * n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| mantissa_bits(a, &b, d),
            );
        }
        "stereo_energy_i32" => {
            let b = signed_words_of(n * 4, 168);
            measure(
                only,
                reps,
                signed_words_of(n * 4, 71),
                vec![0i64; n * 4],
                |x| *x as u64,
                |a, d| stereo_energy_i32(a, &b, d),
            );
        }
        "stereo_energy_f32" => {
            let b = samples_of(n * 4, 168);
            measure(
                only,
                reps,
                samples_of(n * 4, 71),
                vec![0.0f32; n * 4],
                |x| x.to_bits() as u64,
                |a, d| stereo_energy_f32(a, &b, d),
            );
        }
        "uncouple" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| uncouple(a, &b, d),
            );
        }
        "deemphasis" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| deemphasis(a, d),
            );
        }
        "comb_delay_15" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| comb_delay_15(a, d),
            );
        }
        "comb_delay_512" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| comb_delay_512(a, d),
            );
        }
        "comb_delay_1022" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| comb_delay_1022(a, d),
            );
        }
        "welch_window" => {
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0.0f64; n],
                |x| x.to_bits(),
                |a, d| welch_window(a, d),
            );
        }
        "autocorrelation" => {
            fold(only, reps, doubles_of(n + 5, 71), |a| autocorrelation(a));
        }
        "outer_triangle" => {
            let b = doubles_of(n, 168);
            measure(
                only,
                reps,
                doubles_of(n, 71),
                vec![0.0f64; n],
                |x| x.to_bits(),
                |a, d| outer_triangle(a, &b, d),
            );
        }
        "predict_linear" => {
            let b = doubles_of(8, 168);
            measure(
                only,
                reps,
                doubles_of(n * 8, 71),
                vec![0.0f64; n],
                |x| x.to_bits(),
                |a, d| predict_linear(a, &b, d),
            );
        }
        "inverse_colour_float" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 3],
                |x| x.to_bits() as u64,
                |a, d| inverse_colour_float(a, &b, &c, d),
            );
        }
        "inverse_colour_int" => {
            let b = longs_of(n, 168);
            let c = longs_of(n, 265);
            measure(
                only,
                reps,
                longs_of(n, 71),
                vec![0i64; n * 3],
                |x| *x as u64,
                |a, d| inverse_colour_int(a, &b, &c, d),
            );
        }
        "multiply_q31" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| multiply_q31(a, &b, d),
            );
        }
        "mul_add_q31" => {
            let b = signed_words_of(n, 168);
            let c = signed_words_of(n, 265);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| mul_add_q31(a, &b, &c, d),
            );
        }
        "reverse_q31" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| reverse_q31(a, &b, d),
            );
        }
        "window_q31" => {
            let b = signed_words_of(n, 168);
            let c = signed_words_of(n * 2, 265);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| window_q31(a, &b, &c, d),
            );
        }
        "scaled_window_q31" => {
            let b = signed_words_of(n, 168);
            let c = signed_words_of(n * 2, 265);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| scaled_window_q31(a, &b, &c, d),
            );
        }
        "wrapping_butterfly" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| wrapping_butterfly(a, &b, d),
            );
        }
        "dot_q31" => {
            let b = signed_words_of(n, 168);
            fold(only, reps, signed_words_of(n, 71), |a| dot_q31(a, &b));
        }
        "dot_pcm" => {
            let b = shorts_of(n, 168);
            fold(only, reps, shorts_of(n, 71), |a| dot_pcm(a, &b));
        }
        "decode_left_side" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| decode_left_side(a, &b, d),
            );
        }
        "decode_right_side" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| decode_right_side(a, &b, d),
            );
        }
        "decode_mid_side" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| decode_mid_side(a, &b, d),
            );
        }
        "zip_pcm" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| zip_pcm(a, &b, d),
            );
        }
        "restore_bits" => {
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| restore_bits(a, d),
            );
        }
        "restore_wide_bits" => {
            measure(
                only,
                reps,
                longs_of(n, 71),
                vec![0i64; n],
                |x| *x as u64,
                |a, d| restore_wide_bits(a, d),
            );
        }
        "weighted_stereo" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| weighted_stereo(a, &b, d),
            );
        }
        "append_bits" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| append_bits(a, &b, d),
            );
        }
        "restore_sum" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| restore_sum(a, &b, d),
            );
        }
        "restore_difference" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| restore_difference(a, &b, d),
            );
        }
        "planar_side" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| planar_side(a, &b, d),
            );
        }
        "restore_weighted" => {
            let b = signed_words_of(n, 168);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| restore_weighted(a, &b, d),
            );
        }
        "predict_i16" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| predict_i16(a, d),
            );
        }
        "predict_i32" => {
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| predict_i32(a, d),
            );
        }
        "predict_i64" => {
            measure(
                only,
                reps,
                longs_of(n, 71),
                vec![0i64; n],
                |x| *x as u64,
                |a, d| predict_i64(a, d),
            );
        }
        "stereo_interpolate" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| stereo_interpolate(a, &b, d),
            );
        }
        "add_energy" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| add_energy(a, &b, d),
            );
        }
        "scale_pair" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| scale_pair(a, &b, d),
            );
        }
        "hybrid_band" => {
            let b = samples_of(13, 168);
            measure(
                only,
                reps,
                samples_of(n * 2 + 24, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| hybrid_band(a, &b, d),
            );
        }
        "zip_bands" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| zip_bands(a, &b, d),
            );
        }
        "split_bands" => {
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| split_bands(a, d),
            );
        }
        "polyphase_float" => {
            let b = samples_of(256, 168);
            measure(
                only,
                reps,
                samples_of(n + 7, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| polyphase_float(a, &b, d),
            );
        }
        "polyphase_fixed" => {
            let b = signed_words_of(256, 168);
            measure(
                only,
                reps,
                signed_words_of(n + 7, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| polyphase_fixed(a, &b, d),
            );
        }
        "two_phase" => {
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| two_phase(a, d),
            );
        }
        "even_odd_fir" => {
            let b = shorts_of(12, 168);
            measure(
                only,
                reps,
                shorts_of(2 * n + 22, 71),
                vec![0i32; n * 2],
                |x| *x as u32 as u64,
                |a, d| even_odd_fir(a, &b, d),
            );
        }
        "analyse_bands_4" => {
            let b = shorts_of(40, 168);
            let c = shorts_of(8, 265);
            measure(
                only,
                reps,
                shorts_of(n + 40, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| analyse_bands_4(a, &b, &c, d),
            );
        }
        "analyse_bands_8" => {
            let b = shorts_of(40, 168);
            let c = shorts_of(8, 265);
            measure(
                only,
                reps,
                shorts_of(n + 40, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| analyse_bands_8(a, &b, &c, d),
            );
        }
        "block_scale" => {
            measure(
                only,
                reps,
                signed_words_of(8 * n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| block_scale(a, d),
            );
        }
        "sum_five" => {
            measure(
                only,
                reps,
                samples_of(n * 5, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| sum_five(a, d),
            );
        }
        "complex_energy" => {
            fold(only, reps, samples_of(n * 2, 71), |a| complex_energy(a));
        }
        "negate_odd" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| negate_odd(a, d),
            );
        }
        "pre_shuffle" => {
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| pre_shuffle(a, d),
            );
        }
        "post_shuffle" => {
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| post_shuffle(a, d),
            );
        }
        "split_negative" => {
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| split_negative(a, d),
            );
        }
        "mirror_butterfly" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| mirror_butterfly(a, &b, d),
            );
        }
        "complex_lag" => {
            measure(
                only,
                reps,
                samples_of(n * 2 + 2, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| complex_lag(a, d),
            );
        }
        "complex_two_lag" => {
            measure(
                only,
                reps,
                samples_of(n * 2 + 4, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| complex_two_lag(a, d),
            );
        }
        "strided_gain" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(20480, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| strided_gain(a, &b, d),
            );
        }
        "harmonic_noise" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            let e = samples_of(1024, 362);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| harmonic_noise(a, &b, &c, &e, d),
            );
        }
        "synthesis_window" => {
            let b = samples_of(n, 168);
            let c = samples_of(512, 265);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| synthesis_window(a, &b, &c, d),
            );
        }
        "dot_update_i16" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i32; 16385],
                |x| *x as u32 as u64,
                |a, d| dot_update_i16(a, &b, &c, d),
            );
        }
        "dot_update_i32" => {
            let b = signed_words_of(n, 168);
            let c = signed_words_of(n, 265);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; 16385],
                |x| *x as u32 as u64,
                |a, d| dot_update_i32(a, &b, &c, d),
            );
        }
        "encode_adaptive" => {
            let b = signed_words_of(n * 8, 168);
            let c = signed_words_of(n * 8, 265);
            let e = signed_words_of(n * 8, 362);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| encode_adaptive(a, &b, &c, &e, d),
            );
        }
        "decode_adaptive" => {
            let b = signed_words_of(n * 8, 168);
            let c = signed_words_of(n * 8, 265);
            let e = signed_words_of(n * 8, 362);
            measure(
                only,
                reps,
                signed_words_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| decode_adaptive(a, &b, &c, &e, d),
            );
        }
        "repack_15_16" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| repack_15_16(a, d),
            );
        }
        "repack_16_15" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| repack_16_15(a, d),
            );
        }
        "pack_32_16" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_32_16(a, d),
            );
        }
        "pack_32_16_swap" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_32_16_swap(a, d),
            );
        }
        "pack_32_15" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_32_15(a, d),
            );
        }
        "pack_32_15_swap" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_32_15_swap(a, d),
            );
        }
        "pack_24_16_swap" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_24_16_swap(a, d),
            );
        }
        "pack_24_16" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_24_16(a, d),
            );
        }
        "pack_24_15_swap" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_24_15_swap(a, d),
            );
        }
        "pack_24_15" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| pack_24_15(a, d),
            );
        }
        "expand_15_24" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| expand_15_24(a, d),
            );
        }
        "expand_16_24" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| expand_16_24(a, d),
            );
        }
        "expand_15_32" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| expand_15_32(a, d),
            );
        }
        "expand_16_32" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| expand_16_32(a, d),
            );
        }
        "split_uyvy_420" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n * 6],
                |x| *x as u64,
                |a, d| split_uyvy_420(a, d),
            );
        }
        "join_uyvy_420" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| join_uyvy_420(a, &b, &c, d),
            );
        }
        "split_uyvy_422" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| split_uyvy_422(a, d),
            );
        }
        "join_uyvy_422" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| join_uyvy_422(a, &b, &c, d),
            );
        }
        "split_yuyv_420" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n * 6],
                |x| *x as u64,
                |a, d| split_yuyv_420(a, d),
            );
        }
        "join_yuyv_420" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| join_yuyv_420(a, &b, &c, d),
            );
        }
        "split_yuyv_422" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| split_yuyv_422(a, d),
            );
        }
        "join_yuyv_422" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| join_yuyv_422(a, &b, &c, d),
            );
        }
        "unpack_be10" => {
            measure(
                only,
                reps,
                bytes_of(n * 5, 71),
                vec![0u16; n * 4],
                |x| *x as u64,
                |a, d| unpack_be10(a, d),
            );
        }
        "split_ten_bit" => {
            measure(
                only,
                reps,
                words_of(n * 4, 71),
                vec![0u16; n * 12],
                |x| *x as u64,
                |a, d| split_ten_bit(a, d),
            );
        }
        "join_ten_bit_from_8" => {
            let b = bytes_of(n * 3, 168);
            let c = bytes_of(n * 3, 265);
            measure(
                only,
                reps,
                bytes_of(n * 6, 71),
                vec![0u32; n * 4],
                |x| *x as u64,
                |a, d| join_ten_bit_from_8(a, &b, &c, d),
            );
        }
        "join_ten_bit_from_10" => {
            let b = halves_of(n * 3, 168);
            let c = halves_of(n * 3, 265);
            measure(
                only,
                reps,
                halves_of(n * 6, 71),
                vec![0u32; n * 4],
                |x| *x as u64,
                |a, d| join_ten_bit_from_10(a, &b, &c, d),
            );
        }
        "compress_luma" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| compress_luma(a, d),
            );
        }
        "expand_luma" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| expand_luma(a, d),
            );
        }
        "compress_chroma" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| compress_chroma(a, &b, d),
            );
        }
        "expand_chroma" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| expand_chroma(a, &b, d),
            );
        }
        "double_row" => {
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| double_row(a, d),
            );
        }
        "packed_luma" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| packed_luma(a, d),
            );
        }
        "packed_chroma" => {
            measure(
                only,
                reps,
                bytes_of(n * 3, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| packed_chroma(a, d),
            );
        }
        "rgb_subsample" => {
            measure(
                only,
                reps,
                bytes_of(n * 12, 71),
                vec![0u8; n * 6],
                |x| *x as u64,
                |a, d| rgb_subsample(a, d),
            );
        }
        "planar_luma" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| planar_luma(a, &b, &c, d),
            );
        }
        "planar_chroma" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u16; n * 2],
                |x| *x as u64,
                |a, d| planar_chroma(a, &b, &c, d),
            );
        }
        "alpha_scale" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| alpha_scale(a, d),
            );
        }
        "subsampled_rgb" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| subsampled_rgb(a, &b, &c, d),
            );
        }
        "planar_rgb_signed" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n * 3],
                |x| *x as u16 as u64,
                |a, d| planar_rgb_signed(a, &b, &c, d),
            );
        }
        "planar_rgb" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| planar_rgb(a, &b, &c, d),
            );
        }
        "packed_rgb" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| packed_rgb(a, &b, &c, d),
            );
        }
        "filtered_rgb_2" => {
            let b = bytes_of(n * 2, 168);
            let c = bytes_of(n * 2, 265);
            measure(
                only,
                reps,
                bytes_of(n * 2, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| filtered_rgb_2(a, &b, &c, d),
            );
        }
        "filtered_rgb_4" => {
            let b = bytes_of(n * 4, 168);
            let c = bytes_of(n * 4, 265);
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| filtered_rgb_4(a, &b, &c, d),
            );
        }
        "signed_to_yuv" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| signed_to_yuv(a, &b, &c, d),
            );
        }
        "yuv_matrix" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| yuv_matrix(a, &b, &c, d),
            );
        }
        "matrix_fixed" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n * 3],
                |x| *x as u16 as u64,
                |a, d| matrix_fixed(a, &b, &c, d),
            );
        }
        "matrix_float" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n * 3],
                |x| x.to_bits() as u64,
                |a, d| matrix_float(a, &b, &c, d),
            );
        }
        "gamma_matrix" => {
            let b = halves_of(4096, 168);
            let c = halves_of(4096, 265);
            measure(
                only,
                reps,
                halves_of(3 * n, 71),
                vec![0u16; n * 3],
                |x| *x as u64,
                |a, d| gamma_matrix(a, &b, &c, d),
            );
        }
        "dither_row" => {
            let b = bytes_of(8, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| dither_row(a, &b, d),
            );
        }
        "vertical_scale" => {
            let b = shorts_of(4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 4, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| vertical_scale(a, &b, d),
            );
        }
        "paired_scale" => {
            let b = shorts_of(4, 168);
            let c = shorts_of(n * 4, 265);
            measure(
                only,
                reps,
                shorts_of(n * 4, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| paired_scale(a, &b, &c, d),
            );
        }
        "horizontal_scale" => {
            let b = shorts_of(4, 168);
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| horizontal_scale(a, &b, d),
            );
        }
        "bilinear_1" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| bilinear_1(a, d),
            );
        }
        "bilinear_2" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| bilinear_2(a, &b, d),
            );
        }
        "sobel_magnitude" => {
            measure(
                only,
                reps,
                bytes_of(17000, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| sobel_magnitude(a, d),
            );
        }
        "blur_scale" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| blur_scale(a, d),
            );
        }
        "blur_step_1" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| blur_step_1(a, d),
            );
        }
        "blur_step_128" => {
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0.0f32; n],
                |x| x.to_bits() as u64,
                |a, d| blur_step_128(a, d),
            );
        }
        "ssd_integral" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0i32; n],
                |x| *x as u32 as u64,
                |a, d| ssd_integral(a, &b, d),
            );
        }
        "patch_weight" => {
            let b = samples_of(4096, 168);
            let c = samples_of(n, 265);
            let e = samples_of(2 * n, 362);
            measure(
                only,
                reps,
                shorts_of(n + 645, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| patch_weight(a, &b, &c, &e, d),
            );
        }
        "encode_triples" => {
            let b = bytes_of(64, 168);
            measure(
                only,
                reps,
                bytes_of(3 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| encode_triples(a, &b, d),
            );
        }
        "byte_remainder" => {
            let b = words_of(256, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u32; n],
                |x| *x as u64,
                |a, d| byte_remainder(a, &b, d),
            );
        }
        "table_round_forward" => {
            let b = words_of(1024, 168);
            let c = words_of(4, 265);
            measure(
                only,
                reps,
                words_of(4 * n, 71),
                vec![0u32; n * 4],
                |x| *x as u64,
                |a, d| table_round_forward(a, &b, &c, d),
            );
        }
        "table_round_inverse" => {
            let b = words_of(1024, 168);
            let c = words_of(4, 265);
            measure(
                only,
                reps,
                words_of(4 * n, 71),
                vec![0u32; n * 4],
                |x| *x as u64,
                |a, d| table_round_inverse(a, &b, &c, d),
            );
        }
        "remove_escape" => {
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| remove_escape(a, d),
            );
        }
        "inverse_quant_mpeg1_intra" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| inverse_quant_mpeg1_intra(a, &b, d),
            );
        }
        "inverse_quant_mpeg1_inter" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| inverse_quant_mpeg1_inter(a, &b, d),
            );
        }
        "inverse_quant_mpeg2_intra" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| inverse_quant_mpeg2_intra(a, &b, d),
            );
        }
        "inverse_quant_mpeg2_inter" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| inverse_quant_mpeg2_inter(a, &b, d),
            );
        }
        "inverse_quant_h263_intra" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| inverse_quant_h263_intra(a, d),
            );
        }
        "inverse_quant_h263_inter" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| inverse_quant_h263_inter(a, d),
            );
        }
        "block_prefix" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| block_prefix(a, d),
            );
        }
        "joint_chroma" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| joint_chroma(a, d),
            );
        }
        "residual_colour" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n * 3],
                |x| *x as u16 as u64,
                |a, d| residual_colour(a, &b, &c, d),
            );
        }
        "wavelet_lift" => {
            measure(
                only,
                reps,
                shorts_of(n + 256, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| wavelet_lift(a, d),
            );
        }
        "overlap_add" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            let e = shorts_of(n, 362);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| overlap_add(a, &b, &c, &e, d),
            );
        }
        "luma_internal" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| luma_internal(a, d),
            );
        }
        "luma_uni" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| luma_uni(a, d),
            );
        }
        "luma_weighted" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| luma_weighted(a, d),
            );
        }
        "luma_pair" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| luma_pair(a, &b, d),
            );
        }
        "luma_pair_weighted" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| luma_pair_weighted(a, &b, d),
            );
        }
        "chroma_internal" => {
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| chroma_internal(a, d),
            );
        }
        "chroma_uni" => {
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| chroma_uni(a, d),
            );
        }
        "chroma_weighted" => {
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| chroma_weighted(a, d),
            );
        }
        "chroma_pair" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| chroma_pair(a, &b, d),
            );
        }
        "chroma_pair_weighted" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| chroma_pair_weighted(a, &b, d),
            );
        }
        "put_half_up" => {
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_half_up(a, d),
            );
        }
        "put_sinc_up" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_sinc_up(a, d),
            );
        }
        "put_half_down" => {
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_half_down(a, d),
            );
        }
        "put_sinc_down" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_sinc_down(a, d),
            );
        }
        "put_quarter_six" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_quarter_six(a, d),
            );
        }
        "put_quarter_cubic" => {
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_quarter_cubic(a, d),
            );
        }
        "put_bilinear_32" => {
            measure(
                only,
                reps,
                bytes_of(n + 129, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_bilinear_32(a, d),
            );
        }
        "put_bilinear_28" => {
            measure(
                only,
                reps,
                bytes_of(n + 129, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_bilinear_28(a, d),
            );
        }
        "put_eight_smooth" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_eight_smooth(a, d),
            );
        }
        "put_eight_regular" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_eight_regular(a, d),
            );
        }
        "put_eight_sharp" => {
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_eight_sharp(a, d),
            );
        }
        "put_linear_eighth" => {
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| put_linear_eighth(a, d),
            );
        }
        "avg_half_up" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_half_up(a, &b, d),
            );
        }
        "avg_sinc_up" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_sinc_up(a, &b, d),
            );
        }
        "avg_half_down" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_half_down(a, &b, d),
            );
        }
        "avg_quarter_six" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_quarter_six(a, &b, d),
            );
        }
        "avg_quarter_cubic" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_quarter_cubic(a, &b, d),
            );
        }
        "avg_bilinear_32" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 129, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_bilinear_32(a, &b, d),
            );
        }
        "avg_bilinear_28" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 129, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_bilinear_28(a, &b, d),
            );
        }
        "avg_eight_smooth" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_eight_smooth(a, &b, d),
            );
        }
        "avg_eight_regular" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_eight_regular(a, &b, d),
            );
        }
        "avg_eight_sharp" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 7, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_eight_sharp(a, &b, d),
            );
        }
        "avg_linear_eighth" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_linear_eighth(a, &b, d),
            );
        }
        "avg_six" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| avg_six(a, &b, d),
            );
        }
        "eighth_four" => {
            measure(
                only,
                reps,
                bytes_of(n + 3, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| eighth_four(a, d),
            );
        }
        "eighth_six" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| eighth_six(a, d),
            );
        }
        "diagonal_cubic" => {
            measure(
                only,
                reps,
                bytes_of(n + 387, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| diagonal_cubic(a, d),
            );
        }
        "single_weight" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| single_weight(a, d),
            );
        }
        "dual_weight" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| dual_weight(a, &b, d),
            );
        }
        "internal_mean" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| internal_mean(a, &b, d),
            );
        }
        "internal_mix" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| internal_mix(a, &b, d),
            );
        }
        "refine_motion" => {
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| refine_motion(a, d),
            );
        }
        "optical_fusion" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            let e = shorts_of(n, 362);
            let f = shorts_of(n, 459);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| optical_fusion(a, &b, &c, &e, &f, d),
            );
        }
        "vertical_abs" => {
            let b = bytes_of(n + 128, 168);
            fold(only, reps, bytes_of(n + 128, 71), |a| vertical_abs(a, &b));
        }
        "vertical_square" => {
            let b = bytes_of(n + 128, 168);
            fold(only, reps, bytes_of(n + 128, 71), |a| {
                vertical_square(a, &b)
            });
        }
        "median_error" => {
            let b = bytes_of(n + 128, 168);
            fold(only, reps, bytes_of(n, 71), |a| median_error(a, &b));
        }
        "noise_energy" => {
            fold(only, reps, bytes_of(n + 129, 71), |a| noise_energy(a));
        }
        "warp_inside" => {
            measure(
                only,
                reps,
                bytes_of(16641, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| warp_inside(a, d),
            );
        }
        "warp_border" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| warp_border(a, d),
            );
        }
        "boundary_127" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_127(a, d),
            );
        }
        "boundary_128" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_128(a, d),
            );
        }
        "boundary_129" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_129(a, d),
            );
        }
        "boundary_mean_8_both" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_8_both(a, &b, d),
            );
        }
        "boundary_mean_4_row" => {
            measure(
                only,
                reps,
                bytes_of(n * 4, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_4_row(a, d),
            );
        }
        "boundary_mean_4_column" => {
            measure(
                only,
                reps,
                bytes_of(n * 64, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_4_column(a, d),
            );
        }
        "boundary_mean_16_both" => {
            let b = bytes_of(n * 8, 168);
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_16_both(a, &b, d),
            );
        }
        "boundary_mean_8_row" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_8_row(a, d),
            );
        }
        "boundary_mean_8_column" => {
            measure(
                only,
                reps,
                bytes_of(n * 128, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_8_column(a, d),
            );
        }
        "boundary_mean_32_both" => {
            let b = bytes_of(n * 16, 168);
            measure(
                only,
                reps,
                bytes_of(n * 16, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_32_both(a, &b, d),
            );
        }
        "boundary_mean_16_row" => {
            measure(
                only,
                reps,
                bytes_of(n * 16, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_16_row(a, d),
            );
        }
        "boundary_mean_16_column" => {
            measure(
                only,
                reps,
                bytes_of(n * 256, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| boundary_mean_16_column(a, d),
            );
        }
        "quadrant_lower_only" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| quadrant_lower_only(a, d),
            );
        }
        "quadrant_upper_only" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| quadrant_upper_only(a, d),
            );
        }
        "quadrant_lower_top" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| quadrant_lower_top(a, &b, d),
            );
        }
        "quadrant_upper_top" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| quadrant_upper_top(a, &b, d),
            );
        }
        "from_top" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| from_top(a, d),
            );
        }
        "from_left" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| from_left(a, d),
            );
        }
        "edge_plane" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| edge_plane(a, &b, &c, d),
            );
        }
        "smooth_top" => {
            measure(
                only,
                reps,
                bytes_of(n + 2, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| smooth_top(a, d),
            );
        }
        "smooth_left" => {
            measure(
                only,
                reps,
                bytes_of(n + 32, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| smooth_left(a, d),
            );
        }
        "project_down_left" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| project_down_left(a, d),
            );
        }
        "project_down_right" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| project_down_right(a, d),
            );
        }
        "project_vertical_left" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| project_vertical_left(a, d),
            );
        }
        "project_vertical_right" => {
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| project_vertical_right(a, d),
            );
        }
        "project_horizontal_down" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| project_horizontal_down(a, d),
            );
        }
        "project_horizontal_up" => {
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| project_horizontal_up(a, d),
            );
        }
        "cross_down_left" => {
            let b = bytes_of(n + 1, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_down_left(a, &b, d),
            );
        }
        "cross_down_left_extend" => {
            let b = bytes_of(n + 1, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_down_left_extend(a, &b, d),
            );
        }
        "cross_vertical_left" => {
            let b = bytes_of(n + 1, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_vertical_left(a, &b, d),
            );
        }
        "cross_vertical_left_extend" => {
            let b = bytes_of(n + 1, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_vertical_left_extend(a, &b, d),
            );
        }
        "cross_horizontal_up" => {
            let b = bytes_of(n + 1, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_horizontal_up(a, &b, d),
            );
        }
        "cross_horizontal_up_extend" => {
            let b = bytes_of(n + 1, 168);
            measure(
                only,
                reps,
                bytes_of(n + 1, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_horizontal_up_extend(a, &b, d),
            );
        }
        "cross_average" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| cross_average(a, &b, d),
            );
        }
        "ramp_5" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| ramp_5(a, &b, &c, d),
            );
        }
        "ramp_1" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| ramp_1(a, &b, &c, d),
            );
        }
        "ramp_3" => {
            let b = shorts_of(n, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| ramp_3(a, &b, &c, d),
            );
        }
        "planar_blend" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n, 265);
            let e = bytes_of(n, 362);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| planar_blend(a, &b, &c, &e, d),
            );
        }
        "smooth_reference" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                bytes_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| smooth_reference(a, &b, d),
            );
        }
        "angular_top" => {
            measure(
                only,
                reps,
                bytes_of(n + 416, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| angular_top(a, d),
            );
        }
        "angular_left" => {
            measure(
                only,
                reps,
                bytes_of(n + 416, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| angular_left(a, d),
            );
        }
        "matrix_predict" => {
            let b = bytes_of(128, 168);
            measure(
                only,
                reps,
                bytes_of(n * 8, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| matrix_predict(a, &b, d),
            );
        }
        "triangular_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| triangular_h(a, d),
            );
        }
        "limit_lookup_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| limit_lookup_h(a, d),
            );
        }
        "smooth_if_flat_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| smooth_if_flat_h(a, d),
            );
        }
        "weak_luma_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| weak_luma_h(a, d),
            );
        }
        "weak_luma_field" => {
            measure(
                only,
                reps,
                bytes_of(n + 10, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| weak_luma_field(a, d),
            );
        }
        "strong_luma_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| strong_luma_h(a, d),
            );
        }
        "strong_luma_field" => {
            measure(
                only,
                reps,
                bytes_of(n + 10, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| strong_luma_field(a, d),
            );
        }
        "deblock_luma_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_luma_h(a, d),
            );
        }
        "deblock_luma_h_masked" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_luma_h_masked(a, d),
            );
        }
        "weak_chroma_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| weak_chroma_h(a, d),
            );
        }
        "weak_chroma_field" => {
            measure(
                only,
                reps,
                bytes_of(n + 10, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| weak_chroma_field(a, d),
            );
        }
        "strong_chroma_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| strong_chroma_h(a, d),
            );
        }
        "strong_chroma_field" => {
            measure(
                only,
                reps,
                bytes_of(n + 10, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| strong_chroma_field(a, d),
            );
        }
        "deblock_chroma_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_chroma_h(a, d),
            );
        }
        "deblock_chroma_h_masked" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_chroma_h_masked(a, d),
            );
        }
        "simple_pair_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| simple_pair_h(a, d),
            );
        }
        "boundary_inner_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| boundary_inner_h(a, d),
            );
        }
        "boundary_outer_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| boundary_outer_h(a, d),
            );
        }
        "adaptive_4_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_4_h(a, d),
            );
        }
        "adaptive_8_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_8_h(a, d),
            );
        }
        "adaptive_16_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_16_h(a, d),
            );
        }
        "adaptive_mix_h" => {
            measure(
                only,
                reps,
                bytes_of(n + 5, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_mix_h(a, d),
            );
        }
        "triangular_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| triangular_v(a, d),
            );
        }
        "limit_lookup_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| limit_lookup_v(a, d),
            );
        }
        "smooth_if_flat_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| smooth_if_flat_v(a, d),
            );
        }
        "weak_luma_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| weak_luma_v(a, d),
            );
        }
        "strong_luma_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| strong_luma_v(a, d),
            );
        }
        "deblock_luma_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_luma_v(a, d),
            );
        }
        "deblock_luma_v_masked" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_luma_v_masked(a, d),
            );
        }
        "weak_chroma_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| weak_chroma_v(a, d),
            );
        }
        "strong_chroma_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| strong_chroma_v(a, d),
            );
        }
        "deblock_chroma_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_chroma_v(a, d),
            );
        }
        "deblock_chroma_v_masked" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| deblock_chroma_v_masked(a, d),
            );
        }
        "simple_pair_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| simple_pair_v(a, d),
            );
        }
        "boundary_inner_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| boundary_inner_v(a, d),
            );
        }
        "boundary_outer_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| boundary_outer_v(a, d),
            );
        }
        "adaptive_4_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_4_v(a, d),
            );
        }
        "adaptive_8_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_8_v(a, d),
            );
        }
        "adaptive_16_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_16_v(a, d),
            );
        }
        "adaptive_mix_v" => {
            measure(
                only,
                reps,
                bytes_of(n + 640, 71),
                vec![0u8; n * 2],
                |x| *x as u64,
                |a, d| adaptive_mix_v(a, d),
            );
        }
        "field_byte" => {
            let b = bytes_of(n + 256, 168);
            let c = bytes_of(n + 256, 265);
            measure(
                only,
                reps,
                bytes_of(n + 1024, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| field_byte(a, &b, &c, d),
            );
        }
        "field_deep" => {
            let b = halves_of(n + 256, 168);
            let c = halves_of(n + 256, 265);
            measure(
                only,
                reps,
                halves_of(n + 1024, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| field_deep(a, &b, &c, d),
            );
        }
        "field_three" => {
            let b = bytes_of(n + 256, 168);
            let c = bytes_of(n + 256, 265);
            measure(
                only,
                reps,
                bytes_of(n + 1024, 71),
                vec![0u8; n * 3],
                |x| *x as u64,
                |a, d| field_three(a, &b, &c, d),
            );
        }
        "field_edge" => {
            let b = bytes_of(n + 256, 168);
            let c = bytes_of(n + 256, 265);
            measure(
                only,
                reps,
                bytes_of(n + 1024, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| field_edge(a, &b, &c, d),
            );
        }
        "field_intra" => {
            measure(
                only,
                reps,
                bytes_of(n + 1024, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| field_intra(a, d),
            );
        }
        "diamond_luma" => {
            let b = bytes_of(12, 168);
            measure(
                only,
                reps,
                bytes_of(n + 768, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| diamond_luma(a, &b, d),
            );
        }
        "diamond_chroma" => {
            let b = bytes_of(6, 168);
            measure(
                only,
                reps,
                bytes_of(n + 768, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| diamond_chroma(a, &b, d),
            );
        }
        "direction_class" => {
            measure(
                only,
                reps,
                bytes_of(n + 257, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| direction_class(a, d),
            );
        }
        "split_pcm" => {
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| split_pcm(a, d),
            );
        }
        "merge_pcm" => {
            let b = samples_of(n, 168);
            measure(
                only,
                reps,
                samples_of(n, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| merge_pcm(a, &b, d),
            );
        }
        "complex_interpolate" => {
            let b = samples_of(2 * n, 168);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| complex_interpolate(a, &b, d),
            );
        }
        "harmonic_phase_1" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            let e = samples_of(1024, 362);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| harmonic_phase_1(a, &b, &c, &e, d),
            );
        }
        "harmonic_phase_2" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            let e = samples_of(1024, 362);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| harmonic_phase_2(a, &b, &c, &e, d),
            );
        }
        "harmonic_phase_3" => {
            let b = samples_of(n, 168);
            let c = samples_of(n, 265);
            let e = samples_of(1024, 362);
            measure(
                only,
                reps,
                samples_of(2 * n, 71),
                vec![0.0f32; n * 2],
                |x| x.to_bits() as u64,
                |a, d| harmonic_phase_3(a, &b, &c, &e, d),
            );
        }
        "scaled_cosine" => {
            let b = shorts_of(n * 8, 168);
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| scaled_cosine(a, &b, d),
            );
        }
        "cosine_residual" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| cosine_residual(a, &b, d),
            );
        }
        "cosine_forward" => {
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| cosine_forward(a, d),
            );
        }
        "cosine_column" => {
            measure(
                only,
                reps,
                shorts_of(n * 64, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| cosine_column(a, d),
            );
        }
        "sparse_column" => {
            measure(
                only,
                reps,
                shorts_of(n * 16, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| sparse_column(a, d),
            );
        }
        "sine_column" => {
            measure(
                only,
                reps,
                shorts_of(n * 16, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| sine_column(a, d),
            );
        }
        "cosine_deep" => {
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0u16; n * 4],
                |x| *x as u64,
                |a, d| cosine_deep(a, d),
            );
        }
        "cosine_put" => {
            measure(
                only,
                reps,
                shorts_of(n * 64, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| cosine_put(a, d),
            );
        }
        "cosine_add" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 64, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| cosine_add(a, &b, d),
            );
        }
        "cosine_restore" => {
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| cosine_restore(a, d),
            );
        }
        "cosine_row" => {
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| cosine_row(a, d),
            );
        }
        "cosine_small" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 4, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| cosine_small(a, &b, d),
            );
        }
        "cosine_wide" => {
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| cosine_wide(a, d),
            );
        }
        "rectangle_8x4" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 32, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| rectangle_8x4(a, &b, d),
            );
        }
        "rectangle_4x8" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 32, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| rectangle_4x8(a, &b, d),
            );
        }
        "rectangle_4x4" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 16, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| rectangle_4x4(a, &b, d),
            );
        }
        "inverse_dct_dct" => {
            let b = bytes_of(4 * n, 168);
            measure(
                only,
                reps,
                shorts_of(16 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| inverse_dct_dct(a, &b, d),
            );
        }
        "inverse_adst_dct" => {
            let b = bytes_of(4 * n, 168);
            measure(
                only,
                reps,
                shorts_of(16 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| inverse_adst_dct(a, &b, d),
            );
        }
        "inverse_dct_adst" => {
            let b = bytes_of(4 * n, 168);
            measure(
                only,
                reps,
                shorts_of(16 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| inverse_dct_adst(a, &b, d),
            );
        }
        "inverse_adst_adst" => {
            let b = bytes_of(4 * n, 168);
            measure(
                only,
                reps,
                shorts_of(16 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| inverse_adst_adst(a, &b, d),
            );
        }
        "basis_dct2" => {
            measure(
                only,
                reps,
                signed_words_of(4 * n, 71),
                vec![0i32; n * 4],
                |x| *x as u32 as u64,
                |a, d| basis_dct2(a, d),
            );
        }
        "basis_dst7" => {
            measure(
                only,
                reps,
                signed_words_of(4 * n, 71),
                vec![0i32; n * 4],
                |x| *x as u32 as u64,
                |a, d| basis_dst7(a, d),
            );
        }
        "basis_dct8" => {
            measure(
                only,
                reps,
                signed_words_of(4 * n, 71),
                vec![0i32; n * 4],
                |x| *x as u32 as u64,
                |a, d| basis_dct8(a, d),
            );
        }
        "integer_inverse" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 4, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| integer_inverse(a, &b, d),
            );
        }
        "integer_inverse_eight" => {
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| integer_inverse_eight(a, d),
            );
        }
        "add_clear_4" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n * 4, 71),
                vec![0i16; n * 8],
                |x| *x as u16 as u64,
                |a, d| add_clear_4(a, &b, d),
            );
        }
        "add_clear_8" => {
            let b = bytes_of(n * 8, 168);
            measure(
                only,
                reps,
                shorts_of(n * 8, 71),
                vec![0i16; n * 16],
                |x| *x as u16 as u64,
                |a, d| add_clear_8(a, &b, d),
            );
        }
        "dc_row_4" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| dc_row_4(a, &b, d),
            );
        }
        "dc_row_8" => {
            let b = bytes_of(n * 8, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 8],
                |x| *x as u64,
                |a, d| dc_row_8(a, &b, d),
            );
        }
        "restore_luma_sparse" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n * 64, 265);
            measure(
                only,
                reps,
                shorts_of(n * 16, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| restore_luma_sparse(a, &b, &c, d),
            );
        }
        "restore_luma_intra" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n * 64, 265);
            measure(
                only,
                reps,
                shorts_of(n * 16, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| restore_luma_intra(a, &b, &c, d),
            );
        }
        "restore_luma_large" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n * 64, 265);
            measure(
                only,
                reps,
                shorts_of(n * 64, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| restore_luma_large(a, &b, &c, d),
            );
        }
        "restore_chroma_sparse" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n * 64, 265);
            measure(
                only,
                reps,
                shorts_of(n * 32, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| restore_chroma_sparse(a, &b, &c, d),
            );
        }
        "restore_chroma_tall" => {
            let b = bytes_of(n, 168);
            let c = bytes_of(n * 64, 265);
            measure(
                only,
                reps,
                shorts_of(n * 32, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| restore_chroma_tall(a, &b, &c, d),
            );
        }
        "dequant_dc" => {
            measure(
                only,
                reps,
                shorts_of(4 * n, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| dequant_dc(a, d),
            );
        }
        "walsh_dc" => {
            measure(
                only,
                reps,
                shorts_of(4 * n, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| walsh_dc(a, d),
            );
        }
        "walsh_lossless" => {
            measure(
                only,
                reps,
                shorts_of(4 * n, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| walsh_lossless(a, d),
            );
        }
        "walsh_sad" => {
            let b = bytes_of(8 * n, 168);
            fold(only, reps, bytes_of(8 * n, 71), |a| walsh_sad(a, &b));
        }
        "dc_scaling" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| dc_scaling(a, d),
            );
        }
        "dc_constant" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| dc_constant(a, d),
            );
        }
        "dc_compensate" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| dc_compensate(a, &b, d),
            );
        }
        "dc_rectangle_8x8" => {
            let b = bytes_of(n * 8, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 8],
                |x| *x as u64,
                |a, d| dc_rectangle_8x8(a, &b, d),
            );
        }
        "dc_rectangle_8x4" => {
            let b = bytes_of(n * 8, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 8],
                |x| *x as u64,
                |a, d| dc_rectangle_8x4(a, &b, d),
            );
        }
        "dc_rectangle_4x8" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| dc_rectangle_4x8(a, &b, d),
            );
        }
        "dc_rectangle_4x4" => {
            let b = bytes_of(n * 4, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| dc_rectangle_4x4(a, &b, d),
            );
        }
        "store_dither" => {
            let b = bytes_of(64, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| store_dither(a, &b, d),
            );
        }
        "store_combined" => {
            let b = bytes_of(64, 168);
            let c = shorts_of(n, 265);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| store_combined(a, &b, &c, d),
            );
        }
        "threshold_matrix" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| threshold_matrix(a, d),
            );
        }
        "band_gate" => {
            let b = shorts_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n + 8, 71),
                vec![0i16; n * 2],
                |x| *x as u16 as u64,
                |a, d| band_gate(a, &b, d),
            );
        }
        "seven_point" => {
            measure(
                only,
                reps,
                shorts_of(28 * n, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| seven_point(a, d),
            );
        }
        "dc_round_five" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| dc_round_five(a, &b, d),
            );
        }
        "inverse_rotate" => {
            measure(
                only,
                reps,
                shorts_of(4 * n, 71),
                vec![0i16; n * 4],
                |x| *x as u16 as u64,
                |a, d| inverse_rotate(a, d),
            );
        }
        "dc_round_three" => {
            let b = bytes_of(n, 168);
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0u8; n],
                |x| *x as u64,
                |a, d| dc_round_three(a, &b, d),
            );
        }
        "dc_four_luma" => {
            let b = bytes_of(64 * n, 168);
            measure(
                only,
                reps,
                shorts_of(64 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| dc_four_luma(a, &b, d),
            );
        }
        "dc_four_chroma" => {
            let b = bytes_of(64 * n, 168);
            measure(
                only,
                reps,
                shorts_of(64 * n, 71),
                vec![0u8; n * 4],
                |x| *x as u64,
                |a, d| dc_four_chroma(a, &b, d),
            );
        }
        "walsh_constant" => {
            measure(
                only,
                reps,
                shorts_of(n, 71),
                vec![0i16; n],
                |x| *x as u16 as u64,
                |a, d| walsh_constant(a, d),
            );
        }
        "swapped_sad" => {
            let b = halves_of(n, 168);
            fold(only, reps, halves_of(n, 71), |a| swapped_sad(a, &b));
        }
        "reverse_words" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| reverse_words(a, d),
            );
        }
        "wide_limits" => {
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| wide_limits(a, d),
            );
        }
        "choose_wide" => {
            let b = halves_of(n, 168);
            let c = halves_of(n, 265);
            let e = halves_of(n, 362);
            measure(
                only,
                reps,
                halves_of(n, 71),
                vec![0u16; n],
                |x| *x as u64,
                |a, d| choose_wide(a, &b, &c, &e, d),
            );
        }
        "dark_words" => {
            fold(only, reps, halves_of(n, 71), |a| dark_words(a));
        }
        "wide_range" => {
            fold(only, reps, halves_of(n, 71), |a| wide_range(a));
        }
        "wide_alpha" => {
            let b = halves_of(n, 168);
            fold(only, reps, halves_of(n, 71), |a| wide_alpha(a, &b));
        }
        _ => std::process::exit(2),
    }
}
