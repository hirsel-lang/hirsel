//! FIPS 180-4 SHA-512 compression over 128-byte blocks and eight state words.
//! Set HIRSEL_SHA512=portable to disable the CPU instructions.

use hirsel_core_net::sha512;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use hirsel_core_net::sha512::{K, schedule};
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use std::sync::OnceLock;

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[derive(Clone, Copy)]
enum Path {
    Portable,
    #[cfg(target_arch = "x86_64")]
    Avx2,
    Instructions,
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn path() -> Path {
    static PATH: OnceLock<Path> = OnceLock::new();
    *PATH.get_or_init(|| {
        if std::env::var_os("HIRSEL_SHA512").is_some_and(|v| v == "portable") {
            return Path::Portable;
        }
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sha512") && std::is_x86_feature_detected!("avx2") {
                return Path::Instructions;
            }
            if std::is_x86_feature_detected!("avx2")
                && std::is_x86_feature_detected!("bmi1")
                && std::is_x86_feature_detected!("bmi2")
            {
                return Path::Avx2;
            }
        }
        #[cfg(target_arch = "aarch64")]
        if std::arch::is_aarch64_feature_detected!("sha3") {
            return Path::Instructions;
        }
        Path::Portable
    })
}

/// Compress `blocks` 128-byte blocks at `data` into the eight state words.
/// Zero blocks read nothing.
///
/// # Safety
/// For nonzero `blocks`, `state` must point to eight aligned, initialized,
/// writable `u64` words, and `data` to `128 × blocks` readable bytes.
/// The regions must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_sha512_blocks(state: *mut u64, data: *const u8, blocks: u64) {
    if blocks == 0 {
        return;
    }
    // SAFETY: the caller provides both valid, disjoint regions.
    let (state, blocks) = unsafe {
        (
            &mut *state.cast::<[u64; 8]>(),
            std::slice::from_raw_parts(data.cast::<[u8; 128]>(), blocks as usize),
        )
    };
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    match path() {
        Path::Portable => sha512::compress(state, blocks),
        #[cfg(target_arch = "x86_64")]
        // SAFETY: dispatch requires AVX2, BMI1 and BMI2.
        Path::Avx2 => unsafe { avx2::compress(state, blocks) },
        // SAFETY: dispatch requires the features of the target's instructions.
        Path::Instructions => unsafe { instructions::compress(state, blocks) },
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    sha512::compress(state, blocks);
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::K;
    use std::arch::x86_64::*;

    #[inline]
    #[target_feature(enable = "avx2")]
    fn sched2(w0: __m128i, w1: __m128i, w4: __m128i, w5: __m128i, w7: __m128i) -> __m128i {
        let t0 = _mm_alignr_epi8::<8>(w1, w0);
        let s0 = _mm_xor_si128(
            _mm_xor_si128(
                _mm_xor_si128(_mm_srli_epi64::<1>(t0), _mm_slli_epi64::<63>(t0)),
                _mm_xor_si128(_mm_srli_epi64::<8>(t0), _mm_slli_epi64::<56>(t0)),
            ),
            _mm_srli_epi64::<7>(t0),
        );
        let s1 = _mm_xor_si128(
            _mm_xor_si128(
                _mm_xor_si128(_mm_srli_epi64::<19>(w7), _mm_slli_epi64::<45>(w7)),
                _mm_xor_si128(_mm_srli_epi64::<61>(w7), _mm_slli_epi64::<3>(w7)),
            ),
            _mm_srli_epi64::<6>(w7),
        );
        let w_m7 = _mm_alignr_epi8::<8>(w5, w4);
        _mm_add_epi64(_mm_add_epi64(w0, s0), _mm_add_epi64(w_m7, s1))
    }

    macro_rules! round {
        ($a:ident, $b:ident, $c:ident, $d:ident, $e:ident, $f:ident, $g:ident, $h:ident, $wk:expr) => {
            let s1 = $e.rotate_right(14) ^ $e.rotate_right(18) ^ $e.rotate_right(41);
            let ch = ($e & $f) ^ (!$e & $g);
            let t1 = $h.wrapping_add(s1).wrapping_add(ch).wrapping_add($wk);
            let s0 = $a.rotate_right(28) ^ $a.rotate_right(34) ^ $a.rotate_right(39);
            let maj = ($a & ($b ^ $c)) ^ ($b & $c);
            $d = $d.wrapping_add(t1);
            $h = t1.wrapping_add(s0).wrapping_add(maj);
        };
    }

    #[target_feature(enable = "avx2,bmi1,bmi2")]
    pub(super) unsafe fn compress(state: &mut [u64; 8], blocks: &[[u8; 128]]) {
        let bswap = _mm_set_epi8(8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7);
        let k_ptr = K.as_ptr();
        let mut wk = [0u64; 16];
        let wk_ptr = wk.as_mut_ptr();
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;

        for block in blocks {
            let src = block.as_ptr();
            // SAFETY: block has 128 readable bytes, K has 80 words, wk has 16 words.
            let (mut w0, mut w1, mut w2, mut w3, mut w4, mut w5, mut w6, mut w7) = unsafe {
                let load = |i: usize| {
                    let v =
                        _mm_shuffle_epi8(_mm_loadu_si128(src.add(i * 16).cast::<__m128i>()), bswap);
                    let kv = _mm_loadu_si128(k_ptr.add(i * 2).cast::<__m128i>());
                    _mm_storeu_si128(wk_ptr.add(i * 2).cast::<__m128i>(), _mm_add_epi64(v, kv));
                    v
                };
                (
                    load(0),
                    load(1),
                    load(2),
                    load(3),
                    load(4),
                    load(5),
                    load(6),
                    load(7),
                )
            };

            let (sa, sb, sc, sd, se, sf, sg, sh) = (a, b, c, d, e, f, g, h);

            macro_rules! step2 {
                ($r0:expr, $r1:expr, $a:ident, $b:ident, $c:ident, $d:ident, $e:ident, $f:ident, $g:ident, $h:ident,
                 $w0:ident, $w1:ident, $w4:ident, $w5:ident, $w7:ident, $k_idx:expr) => {
                    round!($a, $b, $c, $d, $e, $f, $g, $h, wk[$r0]);
                    round!($h, $a, $b, $c, $d, $e, $f, $g, wk[$r1]);
                    $w0 = sched2($w0, $w1, $w4, $w5, $w7);
                    // SAFETY: k_idx + 1 < 80 and r0 + 1 < 16.
                    unsafe {
                        let kv = _mm_loadu_si128(k_ptr.add($k_idx).cast::<__m128i>());
                        _mm_storeu_si128(wk_ptr.add($r0).cast::<__m128i>(), _mm_add_epi64($w0, kv));
                    }
                };
            }

            for base in [16usize, 32, 48, 64] {
                step2!(0, 1, a, b, c, d, e, f, g, h, w0, w1, w4, w5, w7, base);
                step2!(2, 3, g, h, a, b, c, d, e, f, w1, w2, w5, w6, w0, base + 2);
                step2!(4, 5, e, f, g, h, a, b, c, d, w2, w3, w6, w7, w1, base + 4);
                step2!(6, 7, c, d, e, f, g, h, a, b, w3, w4, w7, w0, w2, base + 6);
                step2!(8, 9, a, b, c, d, e, f, g, h, w4, w5, w0, w1, w3, base + 8);
                step2!(
                    10,
                    11,
                    g,
                    h,
                    a,
                    b,
                    c,
                    d,
                    e,
                    f,
                    w5,
                    w6,
                    w1,
                    w2,
                    w4,
                    base + 10
                );
                step2!(
                    12,
                    13,
                    e,
                    f,
                    g,
                    h,
                    a,
                    b,
                    c,
                    d,
                    w6,
                    w7,
                    w2,
                    w3,
                    w5,
                    base + 12
                );
                step2!(
                    14,
                    15,
                    c,
                    d,
                    e,
                    f,
                    g,
                    h,
                    a,
                    b,
                    w7,
                    w0,
                    w3,
                    w4,
                    w6,
                    base + 14
                );
            }

            // Final 16 rounds (64..80).
            round!(a, b, c, d, e, f, g, h, wk[0]);
            round!(h, a, b, c, d, e, f, g, wk[1]);
            round!(g, h, a, b, c, d, e, f, wk[2]);
            round!(f, g, h, a, b, c, d, e, wk[3]);
            round!(e, f, g, h, a, b, c, d, wk[4]);
            round!(d, e, f, g, h, a, b, c, wk[5]);
            round!(c, d, e, f, g, h, a, b, wk[6]);
            round!(b, c, d, e, f, g, h, a, wk[7]);
            round!(a, b, c, d, e, f, g, h, wk[8]);
            round!(h, a, b, c, d, e, f, g, wk[9]);
            round!(g, h, a, b, c, d, e, f, wk[10]);
            round!(f, g, h, a, b, c, d, e, wk[11]);
            round!(e, f, g, h, a, b, c, d, wk[12]);
            round!(d, e, f, g, h, a, b, c, wk[13]);
            round!(c, d, e, f, g, h, a, b, wk[14]);
            round!(b, c, d, e, f, g, h, a, wk[15]);

            a = a.wrapping_add(sa);
            b = b.wrapping_add(sb);
            c = c.wrapping_add(sc);
            d = d.wrapping_add(sd);
            e = e.wrapping_add(se);
            f = f.wrapping_add(sf);
            g = g.wrapping_add(sg);
            h = h.wrapping_add(sh);
        }

        *state = [a, b, c, d, e, f, g, h];
    }
}

#[cfg(target_arch = "x86_64")]
mod instructions {
    use super::{K, schedule};
    use std::arch::x86_64::*;

    #[target_feature(enable = "sha512,avx2")]
    pub(super) unsafe fn compress(state: &mut [u64; 8], blocks: &[[u8; 128]]) {
        let [a, b, c, d, e, f, g, h] = state.map(|x| x as i64);
        let mut abef = _mm256_set_epi64x(a, b, e, f);
        let mut cdgh = _mm256_set_epi64x(c, d, g, h);
        for block in blocks {
            let saved = (abef, cdgh);
            let words = schedule(block);
            for i in (0..80).step_by(2) {
                let wk = _mm_set_epi64x(
                    words[i + 1].wrapping_add(K[i + 1]) as i64,
                    words[i].wrapping_add(K[i]) as i64,
                );
                // After two rounds the old ABEF holds the new CDGH.
                (abef, cdgh) = (_mm256_sha512rnds2_epi64(cdgh, abef, wk), abef);
            }
            abef = _mm256_add_epi64(abef, saved.0);
            cdgh = _mm256_add_epi64(cdgh, saved.1);
        }
        // SAFETY: these are the same 32 bytes, with all u64 patterns valid.
        let ([f, e, b, a], [h, g, d, c]) = unsafe {
            (
                std::mem::transmute::<__m256i, [u64; 4]>(abef),
                std::mem::transmute::<__m256i, [u64; 4]>(cdgh),
            )
        };
        *state = [a, b, c, d, e, f, g, h];
    }
}

#[cfg(target_arch = "aarch64")]
mod instructions {
    use super::{K, schedule};
    use std::arch::aarch64::*;

    #[target_feature(enable = "neon,sha3")]
    pub(super) unsafe fn compress(state: &mut [u64; 8], blocks: &[[u8; 128]]) {
        let ptr = state.as_mut_ptr();
        // SAFETY: each load reads two words of the eight-word state.
        let (mut ab, mut cd, mut ef, mut gh) = unsafe {
            (
                vld1q_u64(ptr),
                vld1q_u64(ptr.add(2)),
                vld1q_u64(ptr.add(4)),
                vld1q_u64(ptr.add(6)),
            )
        };
        for block in blocks {
            let saved = (ab, cd, ef, gh);
            let words = schedule(block);
            for i in (0..80).step_by(2) {
                let wk = [
                    words[i + 1].wrapping_add(K[i + 1]),
                    words[i].wrapping_add(K[i]),
                ];
                // SAFETY: wk holds two initialized words.
                let wk = unsafe { vld1q_u64(wk.as_ptr()) };
                // SHA512H returns the two T1 terms in reverse round order,
                // matching the lane order of the new A/B and E/F pairs.
                let t = vsha512hq_u64(
                    vaddq_u64(gh, wk),
                    vextq_u64::<1>(ef, gh),
                    vextq_u64::<1>(cd, ef),
                );
                (ab, cd, ef, gh) = (vsha512h2q_u64(t, cd, ab), ab, vaddq_u64(cd, t), ef);
            }
            ab = vaddq_u64(ab, saved.0);
            cd = vaddq_u64(cd, saved.1);
            ef = vaddq_u64(ef, saved.2);
            gh = vaddq_u64(gh, saved.3);
        }
        // SAFETY: the four stores fill exactly the eight-word state.
        unsafe {
            vst1q_u64(ptr, ab);
            vst1q_u64(ptr.add(2), cd);
            vst1q_u64(ptr.add(4), ef);
            vst1q_u64(ptr.add(6), gh);
        }
    }
}
