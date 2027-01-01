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
fn samples_of(n: usize, seed: u64) -> Vec<f32> {
    gen(n, seed, |s| (s >> 32) as i32 as f32 * (1.0 / 2147483648.0))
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("list") {
        for (name, count) in [
            ("avg_up", 1381),
            ("blend_q6", 1090),
            ("alpha_over", 745),
            ("screen", 851),
            ("rgb_luma", 746),
            ("high_depth", 1500),
            ("sat_add", 1668),
            ("sat_sub", 1397),
            ("clamp_band", 935),
            ("abs_diff", 1183),
            ("threshold_planes", 144),
            ("median3", 915),
            ("residual_add", 157),
            ("q15_abs", 1145),
            ("q15_add", 929),
            ("q15_halfdiff", 1838),
            ("q15_round_mac", 645),
            ("q15_leaky", 1149),
            ("dequant_band", 195),
            ("level_shift", 2533),
            ("uv_split", 994),
            ("uv_zip", 1474),
            ("rgb_flip", 1042),
            ("rgba_drop", 1213),
            ("alpha_channel", 3083),
            ("mirror_uv", 938),
            ("transpose128", 943),
            ("transpose4", 526),
            ("q15_iq_power", 1185),
            ("haar_pair", 850),
            ("hadamard4", 393),
            ("complex_mul", 233),
            ("mid_side", 830),
            ("rotate_q14", 589),
            ("fir4", 539),
            ("fir6", 363),
            ("q15_decimate", 750),
            ("box_2x2", 394),
            ("maxpool_2x2", 306),
            ("sobel_x", 344),
            ("laplace", 305),
            ("gaussian3", 246),
            ("unsharp", 319),
            ("edge_vote", 242),
            ("vertical_interp", 485),
            ("sad", 1296),
            ("ssd", 1659),
            ("sad_i16", 1266),
            ("motion_sad", 804),
            ("masked_sad", 180),
            ("q15_energy", 1890),
            ("q15_lag", 1549),
            ("black_count", 1623),
            ("band_count", 1619),
            ("q4_dot", 761),
            ("bit_intersection", 1356),
            ("q4_unpack", 1226),
            ("pack_nibbles", 1204),
            ("unpack_10x3", 1036),
            ("pack_10x3", 747),
            ("rgb565", 955),
            ("rgb565_red", 1216),
            ("byte_lut", 1606),
            ("nibble_class", 992),
            ("q4_codebook", 828),
            ("mask_merge", 3052),
            ("compare_mask", 1282),
            ("movemask8", 347),
            ("compress_bytes", 221),
            ("mask_indices", 911),
            ("prefix_i16", 1238),
            ("iir_q15", 356),
            ("biquad", 312),
            ("lpc_residual", 1246),
            ("delta_reconstruct", 2461),
            ("sliding_sum", 1246),
            ("weighted_prefix", 1045),
            ("mask_parity", 1925),
            ("histogram", 1681),
            ("blend_grainmerge", 512),
            ("blend_and", 23475),
            ("blend_average", 1913),
            ("blend_darken", 1739),
            ("blend_grainextract", 509),
            ("blend_hardmix", 1313),
            ("blend_lighten", 1691),
            ("blend_multiply", 1154),
            ("blend_or", 23475),
            ("blend_phoenix", 1024),
            ("blend_xor", 23475),
            ("blend_extremity", 1141),
            ("blend_negation", 894),
            ("sat_add_wide", 1585),
            ("blend_grainmerge_wide", 1011),
            ("blend_and_wide", 10006),
            ("blend_average_wide", 1749),
            ("blend_darken_wide", 1672),
            ("blend_grainextract_wide", 900),
            ("abs_diff_wide", 1251),
            ("blend_extremity_wide", 1130),
            ("blend_negation_wide", 922),
            ("blend_lighten_wide", 1700),
            ("blend_or_wide", 3677),
            ("blend_phoenix_wide", 1061),
            ("sat_sub_wide", 1515),
            ("clear_coefficients", 30000),
            ("fill_plane", 3229),
            ("swap_words", 874),
            ("swap_halves", 2432),
            ("round_dequant", 1310),
            ("clip_signed", 195),
            ("bias_signed", 200),
            ("unpack_pixels", 2737),
            ("pixel_delta", 2269),
            ("add_bytes", 25431),
            ("subtract_bytes", 25431),
            ("add_ten_bit", 9390),
            ("basis_add", 1485),
            ("overlap_weight", 1384),
            ("shrink_coefficients", 604),
            ("pixel_sum", 2422),
            ("pixel_norm", 1811),
            ("sad_unsigned16", 1290),
            ("field_curvature", 942),
            ("comb_metric", 532),
            ("field_variation", 1118),
            ("mixed_ssd", 1511),
            ("band_offset", 806),
            ("edge_offset", 185),
            ("reverse_bytes", 1464),
            ("contrast", 562),
            ("out_of_range", 827),
            ("alpha_kind", 948),
            ("pad_edges", 754),
            ("emulate_edge", 538),
            ("encode_median_256", 680),
            ("decode_median_256", 263),
            ("encode_median_1024", 610),
            ("decode_median_1024", 249),
            ("left_ten_bit", 1209),
            ("restore_gradient", 789),
            ("left_delta", 30000),
            ("zip_halves", 1744),
            ("biased_prefix", 1190),
            ("paeth", 130),
            ("four_prefixes", 1264),
            ("restore_green_8", 645),
            ("restore_green_10", 658),
            ("copy_plane", 30000),
            ("load_quads", 521),
            ("store_quads", 918),
            ("unpack_flags", 431),
            ("pack_flags", 408),
            ("replicate_bit", 1577),
            ("replicate_pair", 21047),
            ("replicate_quad", 21047),
            ("narrow_byte", 3179),
            ("widen_half", 3528),
            ("widen_word", 3098),
            ("byte_to_float", 1156),
            ("float_scale", 7443),
            ("float_offset", 7629),
            ("left_align", 2295),
            ("right_align", 12986),
            ("tile_dither", 737),
            ("colour_cube", 577),
            ("horizontal_fir", 1042),
            ("vertical_fir", 1154),
            ("permute_2103", 775),
            ("permute_0321", 761),
            ("permute_1230", 773),
            ("permute_3012", 764),
            ("permute_3210", 765),
            ("permute_3102", 763),
            ("permute_2013", 720),
            ("permute_1203", 755),
            ("permute_2130", 775),
            ("drop_and_swap", 1178),
            ("expand_and_swap", 958),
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
        _ => std::process::exit(2),
    }
}
