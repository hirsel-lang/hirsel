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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("list") {
        for (name, count) in [
            ("avg_up", 1861),
            ("blend_q6", 1356),
            ("alpha_over", 911),
            ("screen", 1051),
            ("rgb_luma", 908),
            ("high_depth", 1822),
            ("sat_add", 2041),
            ("sat_sub", 1545),
            ("clamp_band", 1118),
            ("abs_diff", 1440),
            ("threshold_planes", 180),
            ("median3", 1112),
            ("residual_add", 193),
            ("q15_abs", 1507),
            ("q15_add", 1176),
            ("q15_halfdiff", 2348),
            ("q15_round_mac", 709),
            ("q15_leaky", 1365),
            ("dequant_band", 224),
            ("level_shift", 3037),
            ("uv_split", 1154),
            ("uv_zip", 1440),
            ("rgb_flip", 1277),
            ("rgba_drop", 1460),
            ("alpha_channel", 3633),
            ("mirror_uv", 1076),
            ("transpose128", 1088),
            ("transpose4", 606),
            ("q15_iq_power", 1353),
            ("haar_pair", 1141),
            ("hadamard4", 608),
            ("complex_mul", 273),
            ("mid_side", 1120),
            ("rotate_q14", 662),
            ("fir4", 636),
            ("fir6", 414),
            ("q15_decimate", 885),
            ("box_2x2", 445),
            ("maxpool_2x2", 357),
            ("sobel_x", 401),
            ("laplace", 345),
            ("gaussian3", 273),
            ("unsharp", 350),
            ("edge_vote", 265),
            ("vertical_interp", 533),
            ("sad", 1390),
            ("ssd", 1827),
            ("sad_i16", 1324),
            ("motion_sad", 892),
            ("masked_sad", 194),
            ("q15_energy", 2008),
            ("q15_lag", 1650),
            ("black_count", 1739),
            ("band_count", 1739),
            ("q4_dot", 812),
            ("bit_intersection", 1615),
            ("q4_unpack", 1403),
            ("pack_nibbles", 1293),
            ("unpack_10x3", 1069),
            ("pack_10x3", 975),
            ("rgb565", 983),
            ("rgb565_red", 1269),
            ("byte_lut", 1705),
            ("nibble_class", 1014),
            ("q4_codebook", 848),
            ("mask_merge", 4180),
            ("compare_mask", 1594),
            ("movemask8", 373),
            ("compress_bytes", 232),
            ("mask_indices", 916),
            ("prefix_i16", 1338),
            ("iir_q15", 377),
            ("biquad", 334),
            ("lpc_residual", 1336),
            ("delta_reconstruct", 2665),
            ("sliding_sum", 1338),
            ("weighted_prefix", 1158),
            ("mask_parity", 2312),
            ("histogram", 2236),
            ("blend_grainmerge", 578),
            ("blend_and", 27743),
            ("blend_average", 2134),
            ("blend_darken", 1988),
            ("blend_grainextract", 597),
            ("blend_hardmix", 1390),
            ("blend_lighten", 1963),
            ("blend_multiply", 1356),
            ("blend_or", 27743),
            ("blend_phoenix", 1116),
            ("blend_xor", 27743),
            ("blend_extremity", 1333),
            ("blend_negation", 1056),
            ("sat_add_wide", 1988),
            ("blend_grainmerge_wide", 1116),
            ("blend_and_wide", 10899),
            ("blend_average_wide", 2252),
            ("blend_darken_wide", 2035),
            ("blend_grainextract_wide", 1197),
            ("abs_diff_wide", 1557),
            ("blend_extremity_wide", 1324),
            ("blend_negation_wide", 1090),
            ("blend_lighten_wide", 2041),
            ("blend_or_wide", 11516),
            ("blend_phoenix_wide", 1233),
            ("sat_sub_wide", 1705),
            ("clear_coefficients", 30000),
            ("fill_plane", 2787),
            ("swap_words", 922),
            ("swap_halves", 2725),
            ("round_dequant", 1822),
            ("clip_signed", 201),
            ("bias_signed", 222),
            ("unpack_pixels", 2963),
            ("pixel_delta", 2787),
            ("add_bytes", 29064),
            ("subtract_bytes", 29064),
            ("add_ten_bit", 10173),
            ("basis_add", 1705),
            ("overlap_weight", 1557),
            ("shrink_coefficients", 681),
            ("pixel_sum", 2725),
            ("pixel_norm", 2041),
            ("sad_unsigned16", 1365),
            ("field_curvature", 977),
            ("comb_metric", 597),
            ("field_variation", 1253),
            ("mixed_ssd", 1700),
            ("band_offset", 908),
            ("edge_offset", 214),
            ("reverse_bytes", 1988),
            ("contrast", 640),
            ("out_of_range", 923),
            ("alpha_kind", 1122),
            ("pad_edges", 891),
            ("emulate_edge", 579),
            ("encode_median_256", 769),
            ("decode_median_256", 292),
            ("encode_median_1024", 719),
            ("decode_median_1024", 295),
            ("left_ten_bit", 1400),
            ("restore_gradient", 933),
            ("left_delta", 30000),
            ("zip_halves", 2090),
            ("biased_prefix", 1393),
            ("paeth", 160),
            ("four_prefixes", 1515),
            ("restore_green_8", 844),
            ("restore_green_10", 800),
            ("copy_plane", 30000),
            ("load_quads", 618),
            ("store_quads", 1126),
            ("unpack_flags", 501),
            ("pack_flags", 507),
            ("replicate_bit", 1850),
            ("replicate_pair", 25431),
            ("replicate_quad", 14194),
            ("narrow_byte", 3633),
            ("widen_half", 3913),
            ("widen_word", 3722),
            ("byte_to_float", 1246),
            ("float_scale", 8361),
            ("float_offset", 8597),
            ("left_align", 2839),
            ("right_align", 16496),
            ("tile_dither", 890),
            ("colour_cube", 656),
            ("horizontal_fir", 1285),
            ("vertical_fir", 1397),
            ("permute_2103", 970),
            ("permute_0321", 969),
            ("permute_1230", 969),
            ("permute_3012", 975),
            ("permute_3210", 975),
            ("permute_3102", 970),
            ("permute_2013", 861),
            ("permute_1203", 949),
            ("permute_2130", 951),
            ("drop_and_swap", 1464),
            ("expand_and_swap", 1139),
            ("product_f32", 5450),
            ("gain_f32", 6858),
            ("gain_add_f32", 5262),
            ("dot_f32", 1359),
            ("complex_accumulate_f32", 489),
            ("fft_stage_f32", 342),
            ("product_f64", 3098),
            ("gain_f64", 2725),
            ("gain_add_f64", 2879),
            ("dot_f64", 1183),
            ("complex_accumulate_f64", 496),
            ("fft_stage_f64", 389),
            ("mul_add_f32", 5926),
            ("reverse_product", 1106),
            ("fold_window", 533),
            ("float_butterfly", 683),
            ("cosine_rotation", 493),
            ("clip_word", 1569),
            ("clip_float", 248),
            ("power_three_quarters", 400),
            ("signed_bands", 76),
            ("fixed24", 586),
            ("float_to_pcm", 513),
            ("exponent_min", 239),
            ("exponent_count", 1369),
            ("mantissa_bits", 128),
            ("stereo_energy_i32", 108),
            ("stereo_energy_f32", 129),
            ("uncouple", 90),
            ("deemphasis", 399),
            ("comb_delay_15", 295),
            ("comb_delay_512", 314),
            ("comb_delay_1022", 318),
            ("welch_window", 787),
            ("autocorrelation", 1362),
            ("outer_triangle", 717),
            ("predict_linear", 190),
            ("inverse_colour_float", 464),
            ("inverse_colour_int", 447),
            ("multiply_q31", 2028),
            ("mul_add_q31", 1581),
            ("reverse_q31", 1060),
            ("window_q31", 448),
            ("scaled_window_q31", 123),
            ("wrapping_butterfly", 948),
            ("dot_q31", 1397),
            ("dot_pcm", 2701),
            ("decode_left_side", 1350),
            ("decode_right_side", 1553),
            ("decode_mid_side", 1365),
            ("zip_pcm", 1589),
            ("restore_bits", 6707),
            ("restore_wide_bits", 2565),
            ("weighted_stereo", 988),
            ("append_bits", 2041),
            ("restore_sum", 5172),
            ("restore_difference", 5401),
            ("planar_side", 940),
            ("restore_weighted", 1213),
            ("predict_i16", 556),
            ("predict_i32", 547),
            ("predict_i64", 823),
            ("stereo_interpolate", 552),
            ("add_energy", 1022),
            ("scale_pair", 569),
            ("hybrid_band", 65),
            ("zip_bands", 590),
            ("split_bands", 221),
            ("polyphase_float", 127),
            ("polyphase_fixed", 73),
            ("two_phase", 667),
            ("even_odd_fir", 51),
            ("analyse_bands_4", 39),
            ("analyse_bands_8", 29),
            ("block_scale", 172),
            ("sum_five", 532),
            ("complex_energy", 1243),
            ("negate_odd", 1467),
            ("pre_shuffle", 564),
            ("post_shuffle", 630),
            ("split_negative", 497),
            ("mirror_butterfly", 674),
            ("complex_lag", 544),
            ("complex_two_lag", 355),
            ("strided_gain", 503),
            ("harmonic_noise", 158),
            ("synthesis_window", 71),
            ("dot_update_i16", 762),
            ("dot_update_i32", 994),
            ("encode_adaptive", 67),
            ("decode_adaptive", 87),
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
        _ => std::process::exit(2),
    }
}
