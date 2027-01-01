use std::arch::x86_64::*;
use std::time::Instant;

#[inline(always)]
unsafe fn widen(x: u16) -> f32 {
    _mm_cvtss_f32(_mm_cvtph_ps(_mm_cvtsi32_si128(x as i32)))
}

#[inline(always)]
unsafe fn narrow(x: f32) -> u16 {
    _mm_cvtsi128_si32(_mm_cvtps_ph::<0>(_mm_set_ss(x))) as u16
}

#[inline(always)]
unsafe fn rounded(x: f32) -> f32 {
    widen(narrow(x))
}

#[inline(always)]
unsafe fn expand(a: &[u16]) -> __m256 {
    _mm256_cvtph_ps(_mm_loadu_si128(a.as_ptr().cast()))
}

#[inline(always)]
unsafe fn put(d: &mut [u16], x: __m256) {
    _mm_storeu_si128(d.as_mut_ptr().cast(), _mm256_cvtps_ph::<0>(x));
}

const N: usize = 4096;
const KERNELS: &str = "add_f16\t2048\nadd_packet\t2048\nmad_f16\t2048\nsqrt_f16\t2048\nclip_f16\t2048\nsum_f16\t512\ndot_f32\t2048\nabove_f16\t2048\nuntil_f16\t2048\nstraight_f16\t2048\ncomplex_f16\t1024\nfir_f16\t256\nfeedback_f16\t512\nscale_f16\t2048\nnarrow_f16\t2048\ntranspose_f16\t2048\nmatvec_f16\t512\nfused_f16\t512\nsparse_f16\t512\npool_f16\t512\nstride_f16\t512\ndequant_f16\t512\nbutterfly_f16\t512\n";
const PRIME: u64 = 1099511628211;

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next().unwrap();
    if first == "list" {
        print!("{KERNELS}");
        return;
    }
    let rounds = first.parse::<usize>().unwrap();
    let name = args.next().unwrap();
    let mut a = vec![0u16; N];
    let mut b = vec![0u16; N];
    let mut d = vec![0u16; N];
    let mut src = vec![0.0f32; N];
    let mut state = 8195u64;
    for i in 0..N {
        state = state.wrapping_mul(6364136223846793005);
        a[i] = 0x2000 + ((state >> 23) % 7168) as u16;
        b[i] = 0x3000 + ((state >> 37) % 3072) as u16;
        src[i] = f32::from_bits(0x3f000000 + (state >> 41) as u32);
    }
    a[N - 1] = 0x3c00;
    let mut h = 0u64;
    let start = Instant::now();
    for r in 0..rounds {
        a[0] = 0x3800 + (r % 1024) as u16;
        unsafe {
            src[0] = widen(a[0]);
            match name.as_str() {
                "add_f16" | "add_packet" => {
                    for i in (0..N).step_by(8) {
                        put(&mut d[i..], _mm256_add_ps(expand(&a[i..]), expand(&b[i..])));
                    }
                }
                "mad_f16" => {
                    for i in (0..N).step_by(8) {
                        let x = expand(&a[i..]);
                        let p = _mm256_mul_ps(x, expand(&b[i..]));
                        let y = _mm256_cvtph_ps(_mm256_cvtps_ph::<0>(p));
                        put(&mut d[i..], _mm256_add_ps(y, x));
                    }
                }
                "sqrt_f16" => {
                    for i in (0..N).step_by(8) {
                        put(&mut d[i..], _mm256_sqrt_ps(expand(&a[i..])));
                    }
                }
                "clip_f16" => {
                    for i in (0..N).step_by(8) {
                        let x = _mm256_max_ps(expand(&a[i..]), _mm256_set1_ps(0.25));
                        put(&mut d[i..], _mm256_min_ps(x, _mm256_set1_ps(0.75)));
                    }
                }
                "sum_f16" => {
                    let mut s = 0.0;
                    for &x in &a {
                        s = rounded(s + widen(x));
                    }
                    h = h.wrapping_add(narrow(s) as u64);
                }
                "dot_f32" => {
                    let mut s = 0.0;
                    for i in 0..N {
                        s += widen(a[i]) * widen(b[i]);
                    }
                    h = h.wrapping_add(s.to_bits() as u64);
                }
                "above_f16" => {
                    let mut count = 0u64;
                    for i in (0..N).step_by(8) {
                        let m = _mm256_cmp_ps::<_CMP_GT_OQ>(expand(&a[i..]), _mm256_set1_ps(0.5));
                        count += _mm256_movemask_ps(m).count_ones() as u64;
                    }
                    h = h.wrapping_add(count);
                }
                "until_f16" => {
                    let mut i = 0;
                    while i < N && widen(a[i]) < 1.0 {
                        d[i] = narrow(-widen(a[i]));
                        i += 1;
                    }
                    h = h.wrapping_add(i as u64);
                }
                "straight_f16" => {
                    for i in (0..N).step_by(8) {
                        put(&mut d[i..], _mm256_mul_ps(expand(&a[i..]), expand(&b[i..])));
                    }
                }
                "complex_f16" => {
                    for i in (0..N).step_by(2) {
                        let (x, y) = (widen(a[i]), widen(a[i + 1]));
                        let (u, v) = (widen(b[i]), widen(b[i + 1]));
                        d[i] = narrow(rounded(x * u) - rounded(y * v));
                        d[i + 1] = narrow(rounded(x * v) + rounded(y * u));
                    }
                }
                "fir_f16" => {
                    for i in 0..N - 7 {
                        let mut s = 0.0;
                        for j in 0..8 {
                            s = rounded(s + rounded(widen(a[i + j]) * widen(b[j])));
                        }
                        d[i] = narrow(s);
                    }
                }
                "feedback_f16" => {
                    let mut s = 0.0;
                    for i in 0..N {
                        s = rounded(rounded(s + widen(a[i])) * 0.5);
                        d[i] = narrow(s);
                    }
                }
                "scale_f16" => {
                    for base in 0..N / 32 {
                        let mut m = 0.0f32;
                        for j in 0..32 {
                            m = m.max(src[base * 32 + j].abs());
                        }
                        d[base] = narrow(m / 127.0);
                    }
                }
                "narrow_f16" => {
                    for i in (0..N).step_by(8) {
                        put(&mut d[i..], _mm256_loadu_ps(src[i..].as_ptr()));
                    }
                }
                "transpose_f16" => {
                    for i in 0..64 {
                        for j in 0..64 {
                            d[64 * j + i] = a[64 * i + j];
                        }
                    }
                }
                "matvec_f16" => {
                    for i in 0..64 {
                        let mut s = 0.0;
                        for j in 0..64 {
                            s = rounded(s + rounded(widen(a[64 * i + j]) * widen(b[j])));
                        }
                        d[i] = narrow(s);
                    }
                }
                "fused_f16" => {
                    for i in 0..N {
                        let p = widen(a[i]) as f64 * widen(b[i]) as f64 + 1.0;
                        let odd =
                            (p.to_bits() >> 29) | u64::from(p.to_bits() & ((1 << 29) - 1) != 0);
                        d[i] = narrow(f64::from_bits(odd << 29) as f32);
                    }
                }
                "sparse_f16" => {
                    for i in 0..N / 8 {
                        let mut s = 0.0;
                        for j in i * 8..i * 8 + 8 {
                            let at = (b[j] & 4095) as usize;
                            s = rounded(s + rounded(widen(b[j]) * widen(a[at])));
                        }
                        d[i] = narrow(s);
                    }
                }
                "pool_f16" => {
                    for i in (0..N).step_by(8) {
                        let x = expand(&a[i..]);
                        let y = _mm256_max_ps(x, _mm256_permute_ps::<0xb1>(x));
                        let z = _mm256_max_ps(y, _mm256_permute_ps::<0x4e>(y));
                        let pair = _mm_unpacklo_ps(
                            _mm256_castps256_ps128(z),
                            _mm256_extractf128_ps::<1>(z),
                        );
                        let bits = _mm_cvtsi128_si32(_mm_cvtps_ph::<0>(pair)) as u32;
                        d[i / 4] = bits as u16;
                        d[i / 4 + 1] = (bits >> 16) as u16;
                    }
                }
                "stride_f16" => {
                    for i in 0..N / 3 {
                        d[i] = narrow(widen(a[3 * i]) + widen(a[3 * i + 2]));
                    }
                }
                "dequant_f16" => {
                    for i in 0..N {
                        d[i] = narrow((a[i] as u8 as f32) * widen(b[i / 32]));
                    }
                }
                "butterfly_f16" => {
                    for i in (0..N / 2).step_by(8) {
                        let (x, y) = (expand(&a[i..]), expand(&a[i + N / 2..]));
                        put(&mut d[i..], _mm256_add_ps(x, y));
                        put(&mut d[i + N / 2..], _mm256_sub_ps(x, y));
                    }
                }
                _ => panic!("unknown kernel"),
            }
        }
        h = (h ^ d[r % N] as u64).wrapping_mul(PRIME);
    }
    let ps = start.elapsed().as_nanos() * 1000 / (rounds * N) as u128;
    for x in d {
        h = (h ^ x as u64).wrapping_mul(PRIME);
    }
    println!("{name}\t{ps}\t{h:016x}");
}
