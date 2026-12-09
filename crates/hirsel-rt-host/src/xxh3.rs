//! The seed-zero XXH3 short hash and the portable and vector stripe updates.

use std::sync::atomic::{AtomicU8, Ordering};

const UNINIT: u8 = 0;
const PORTABLE: u8 = 1;
#[cfg(target_arch = "x86_64")]
const AVX2: u8 = 2;
#[cfg(target_arch = "x86_64")]
const SSE2: u8 = 3;
#[cfg(target_arch = "aarch64")]
const NEON: u8 = 4;

static MODE: AtomicU8 = AtomicU8::new(UNINIT);

#[cold]
#[inline(never)]
fn init_mode() -> u8 {
    let mode = if std::env::var_os("HIRSEL_XXH3").is_some_and(|v| v == "portable") {
        PORTABLE
    } else {
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            AVX2
        } else if std::is_x86_feature_detected!("sse2") {
            SSE2
        } else {
            PORTABLE
        }
        #[cfg(target_arch = "aarch64")]
        if std::arch::is_aarch64_feature_detected!("neon") {
            NEON
        } else {
            PORTABLE
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            PORTABLE
        }
    };
    MODE.store(mode, Ordering::Relaxed);
    mode
}

#[inline(always)]
fn mode() -> u8 {
    let cached = MODE.load(Ordering::Relaxed);
    if cached != UNINIT {
        cached
    } else {
        init_mode()
    }
}

/// Hash at most 240 bytes with seed zero and the default secret.
///
/// # Safety
/// When `len` is nonzero, `data` points to `len` readable bytes. The caller
/// checks the 240-byte limit before entering this row.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_xxh3_short(data: *const u8, len: u64) -> u64 {
    let input = if len == 0 {
        &[]
    } else {
        // SAFETY: the caller provides the complete byte span.
        unsafe { std::slice::from_raw_parts(data, len as usize) }
    };
    twox_hash::XxHash3_64::oneshot(input)
}

/// Accumulate `count` XXH3 stripes, advancing eight bytes in the secret
/// per stripe. The caller handles block scrambling and the final stripe.
///
/// # Safety
/// `acc` is eight aligned writable words. When `count` is nonzero, `data`
/// contains `64 * count` readable bytes and `secret` contains at least
/// `64 + 8 * (count - 1)` readable bytes. Neither overlaps `acc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_xxh3_stripes(
    acc: *mut u64,
    data: *const u8,
    secret: *const u8,
    count: u64,
) {
    if count == 0 {
        return;
    }
    let count = count as usize;
    // SAFETY: the front end checked both source ranges, and mode only chooses
    // a kernel when its target features are present.
    unsafe {
        let acc = &mut *acc.cast::<[u64; 8]>();
        let data = std::slice::from_raw_parts(data.cast::<[u8; 64]>(), count);
        let secret = std::slice::from_raw_parts(secret, 64 + 8 * (count - 1));
        match mode() {
            #[cfg(target_arch = "x86_64")]
            AVX2 => avx2::accumulate(acc, data, secret),
            #[cfg(target_arch = "x86_64")]
            SSE2 => sse2::accumulate(acc, data, secret),
            #[cfg(target_arch = "aarch64")]
            NEON => neon::accumulate(acc, data, secret),
            _ => portable(acc, data, secret),
        }
    }
}

/// Accumulate `count` 1024-byte XXH3 blocks (16 stripes plus block scramble
/// with `secret[128..192]` per block).
///
/// # Safety
/// `acc` is eight aligned writable words. When `count` is nonzero, `data`
/// contains `1024 * count` readable bytes and `secret` contains 192 readable
/// bytes. Neither overlaps `acc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_xxh3_blocks(
    acc: *mut u64,
    data: *const u8,
    secret: *const u8,
    count: u64,
) {
    if count == 0 {
        return;
    }
    let count = count as usize;
    // SAFETY: the front end checked the byte span, and mode only chooses a
    // kernel when its target features are present.
    unsafe {
        let acc = &mut *acc.cast::<[u64; 8]>();
        let data = std::slice::from_raw_parts(data.cast::<[u8; 1024]>(), count);
        let secret = &*secret.cast::<[u8; 192]>();
        match mode() {
            #[cfg(target_arch = "x86_64")]
            AVX2 => avx2::blocks(acc, data, secret),
            #[cfg(target_arch = "x86_64")]
            SSE2 => sse2::blocks(acc, data, secret),
            #[cfg(target_arch = "aarch64")]
            NEON => neon::blocks(acc, data, secret),
            _ => portable_blocks(acc, data, secret),
        }
    }
}

fn portable(acc: &mut [u64; 8], stripes: &[[u8; 64]], secret: &[u8]) {
    for (stripe, secret) in stripes.iter().zip(secret.windows(64).step_by(8)) {
        for (i, (data, key)) in stripe
            .as_chunks::<8>()
            .0
            .iter()
            .zip(secret.as_chunks::<8>().0)
            .enumerate()
        {
            let data = u64::from_le_bytes(*data);
            let keyed = data ^ u64::from_le_bytes(*key);
            acc[i ^ 1] = acc[i ^ 1].wrapping_add(data);
            acc[i] = acc[i].wrapping_add((keyed & 0xffff_ffff) * (keyed >> 32));
        }
    }
}

fn portable_blocks(acc: &mut [u64; 8], blocks: &[[u8; 1024]], secret: &[u8; 192]) {
    for block in blocks {
        portable(acc, block.as_chunks::<64>().0, secret);
        for (i, key) in secret[128..].as_chunks::<8>().0.iter().enumerate() {
            let x = acc[i] ^ (acc[i] >> 47) ^ u64::from_le_bytes(*key);
            acc[i] = x.wrapping_mul(0x9E37_79B1);
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use std::arch::x86_64::*;

    #[inline]
    #[target_feature(enable = "avx2")]
    fn stripe(acc: __m256i, data: __m256i, secret: __m256i) -> __m256i {
        let keyed = _mm256_xor_si256(data, secret);
        let product = _mm256_mul_epu32(keyed, _mm256_srli_epi64::<32>(keyed));
        let swapped = _mm256_shuffle_epi32::<0b01_00_11_10>(data);
        _mm256_add_epi64(_mm256_add_epi64(acc, swapped), product)
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    fn scramble(acc: __m256i, secret: __m256i, prime: __m256i) -> __m256i {
        let x = _mm256_xor_si256(_mm256_xor_si256(acc, _mm256_srli_epi64::<47>(acc)), secret);
        let lo = _mm256_mul_epu32(x, prime);
        let hi = _mm256_slli_epi64::<32>(_mm256_mul_epu32(_mm256_srli_epi64::<32>(x), prime));
        _mm256_add_epi64(lo, hi)
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn accumulate(acc: &mut [u64; 8], stripes: &[[u8; 64]], secret: &[u8]) {
        let acc = acc.as_mut_ptr().cast::<__m256i>();
        // SAFETY: all loads and stores are unaligned within the validated spans.
        unsafe {
            let mut low = _mm256_loadu_si256(acc);
            let mut high = _mm256_loadu_si256(acc.add(1));
            for (i, block) in stripes.iter().enumerate() {
                let d = block.as_ptr().cast::<__m256i>();
                let k = secret.as_ptr().add(i * 8).cast::<__m256i>();
                low = stripe(low, _mm256_loadu_si256(d), _mm256_loadu_si256(k));
                high = stripe(
                    high,
                    _mm256_loadu_si256(d.add(1)),
                    _mm256_loadu_si256(k.add(1)),
                );
            }
            _mm256_storeu_si256(acc, low);
            _mm256_storeu_si256(acc.add(1), high);
        }
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn blocks(acc: &mut [u64; 8], blocks: &[[u8; 1024]], secret: &[u8; 192]) {
        let acc = acc.as_mut_ptr().cast::<__m256i>();
        let secret_ptr = secret.as_ptr();
        let prime = _mm256_set1_epi32(0x9E37_79B1u32 as i32);
        // SAFETY: acc is 64 writable bytes, secret is 192 readable bytes, and
        // each block is 1024 readable bytes.
        unsafe {
            let mut low = _mm256_loadu_si256(acc);
            let mut high = _mm256_loadu_si256(acc.add(1));
            let scramble_lo = _mm256_loadu_si256(secret_ptr.add(128).cast::<__m256i>());
            let scramble_hi = _mm256_loadu_si256(secret_ptr.add(160).cast::<__m256i>());
            for block in blocks {
                let base = block.as_ptr();
                for i in 0..16 {
                    let d = base.add(i * 64).cast::<__m256i>();
                    let k = secret_ptr.add(i * 8).cast::<__m256i>();
                    low = stripe(low, _mm256_loadu_si256(d), _mm256_loadu_si256(k));
                    high = stripe(
                        high,
                        _mm256_loadu_si256(d.add(1)),
                        _mm256_loadu_si256(k.add(1)),
                    );
                }
                low = scramble(low, scramble_lo, prime);
                high = scramble(high, scramble_hi, prime);
            }
            _mm256_storeu_si256(acc, low);
            _mm256_storeu_si256(acc.add(1), high);
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod sse2 {
    use std::arch::x86_64::*;

    #[inline]
    #[target_feature(enable = "sse2")]
    fn stripe(acc: __m128i, data: __m128i, secret: __m128i) -> __m128i {
        let keyed = _mm_xor_si128(data, secret);
        let product = _mm_mul_epu32(keyed, _mm_srli_epi64::<32>(keyed));
        let swapped = _mm_shuffle_epi32::<0b01_00_11_10>(data);
        _mm_add_epi64(_mm_add_epi64(acc, swapped), product)
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    fn scramble(acc: __m128i, secret: __m128i, prime: __m128i) -> __m128i {
        let x = _mm_xor_si128(_mm_xor_si128(acc, _mm_srli_epi64::<47>(acc)), secret);
        let lo = _mm_mul_epu32(x, prime);
        let hi = _mm_slli_epi64::<32>(_mm_mul_epu32(_mm_srli_epi64::<32>(x), prime));
        _mm_add_epi64(lo, hi)
    }

    #[target_feature(enable = "sse2")]
    pub(super) unsafe fn accumulate(acc: &mut [u64; 8], stripes: &[[u8; 64]], secret: &[u8]) {
        let acc = acc.as_mut_ptr().cast::<__m128i>();
        // SAFETY: acc, each stripe, and each eight-byte-stepped secret
        // window cover four unaligned 16-byte loads. Only acc is written.
        unsafe {
            let mut a0 = _mm_loadu_si128(acc);
            let mut a1 = _mm_loadu_si128(acc.add(1));
            let mut a2 = _mm_loadu_si128(acc.add(2));
            let mut a3 = _mm_loadu_si128(acc.add(3));
            for (i, block) in stripes.iter().enumerate() {
                let data = block.as_ptr().cast::<__m128i>();
                let key = secret.as_ptr().add(i * 8).cast::<__m128i>();
                a0 = stripe(a0, _mm_loadu_si128(data), _mm_loadu_si128(key));
                a1 = stripe(
                    a1,
                    _mm_loadu_si128(data.add(1)),
                    _mm_loadu_si128(key.add(1)),
                );
                a2 = stripe(
                    a2,
                    _mm_loadu_si128(data.add(2)),
                    _mm_loadu_si128(key.add(2)),
                );
                a3 = stripe(
                    a3,
                    _mm_loadu_si128(data.add(3)),
                    _mm_loadu_si128(key.add(3)),
                );
            }
            _mm_storeu_si128(acc, a0);
            _mm_storeu_si128(acc.add(1), a1);
            _mm_storeu_si128(acc.add(2), a2);
            _mm_storeu_si128(acc.add(3), a3);
        }
    }

    #[target_feature(enable = "sse2")]
    pub(super) unsafe fn blocks(acc: &mut [u64; 8], blocks: &[[u8; 1024]], secret: &[u8; 192]) {
        let acc = acc.as_mut_ptr().cast::<__m128i>();
        let secret_ptr = secret.as_ptr();
        let prime = _mm_set1_epi32(0x9E37_79B1u32 as i32);
        // SAFETY: acc is 64 writable bytes, secret is 192 readable bytes, and
        // each block is 1024 readable bytes.
        unsafe {
            let mut a0 = _mm_loadu_si128(acc);
            let mut a1 = _mm_loadu_si128(acc.add(1));
            let mut a2 = _mm_loadu_si128(acc.add(2));
            let mut a3 = _mm_loadu_si128(acc.add(3));
            let s0 = _mm_loadu_si128(secret_ptr.add(128).cast::<__m128i>());
            let s1 = _mm_loadu_si128(secret_ptr.add(144).cast::<__m128i>());
            let s2 = _mm_loadu_si128(secret_ptr.add(160).cast::<__m128i>());
            let s3 = _mm_loadu_si128(secret_ptr.add(176).cast::<__m128i>());
            for block in blocks {
                let base = block.as_ptr();
                for i in 0..16 {
                    let data = base.add(i * 64).cast::<__m128i>();
                    let key = secret_ptr.add(i * 8).cast::<__m128i>();
                    a0 = stripe(a0, _mm_loadu_si128(data), _mm_loadu_si128(key));
                    a1 = stripe(
                        a1,
                        _mm_loadu_si128(data.add(1)),
                        _mm_loadu_si128(key.add(1)),
                    );
                    a2 = stripe(
                        a2,
                        _mm_loadu_si128(data.add(2)),
                        _mm_loadu_si128(key.add(2)),
                    );
                    a3 = stripe(
                        a3,
                        _mm_loadu_si128(data.add(3)),
                        _mm_loadu_si128(key.add(3)),
                    );
                }
                a0 = scramble(a0, s0, prime);
                a1 = scramble(a1, s1, prime);
                a2 = scramble(a2, s2, prime);
                a3 = scramble(a3, s3, prime);
            }
            _mm_storeu_si128(acc, a0);
            _mm_storeu_si128(acc.add(1), a1);
            _mm_storeu_si128(acc.add(2), a2);
            _mm_storeu_si128(acc.add(3), a3);
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::*;

    #[inline]
    #[target_feature(enable = "neon")]
    fn stripe(acc: uint64x2_t, data: uint64x2_t, secret: uint64x2_t) -> uint64x2_t {
        let keyed = veorq_u64(data, secret);
        let low = vmovn_u64(keyed);
        let high = vshrn_n_u64::<32>(keyed);
        let with_data = vaddq_u64(acc, vextq_u64::<1>(data, data));
        vmlal_u32(with_data, low, high)
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn scramble(acc: uint64x2_t, secret: uint64x2_t, prime: uint32x2_t) -> uint64x2_t {
        let x = veorq_u64(veorq_u64(acc, vshrq_n_u64::<47>(acc)), secret);
        let lo = vmull_u32(vmovn_u64(x), prime);
        let hi = vshlq_n_u64::<32>(vmull_u32(vshrn_n_u64::<32>(x), prime));
        vaddq_u64(lo, hi)
    }

    #[target_feature(enable = "neon")]
    pub(super) unsafe fn accumulate(acc: &mut [u64; 8], stripes: &[[u8; 64]], secret: &[u8]) {
        let acc = acc.as_mut_ptr();
        // SAFETY: NEON loads accept unaligned addresses. Every window and
        // stripe is 64 readable bytes, and acc has eight writable words.
        unsafe {
            let mut a0 = vld1q_u64(acc);
            let mut a1 = vld1q_u64(acc.add(2));
            let mut a2 = vld1q_u64(acc.add(4));
            let mut a3 = vld1q_u64(acc.add(6));
            for (i, block) in stripes.iter().enumerate() {
                let data = block.as_ptr().cast::<u64>();
                let key = secret.as_ptr().add(i * 8).cast::<u64>();
                a0 = stripe(a0, vld1q_u64(data), vld1q_u64(key));
                a1 = stripe(a1, vld1q_u64(data.add(2)), vld1q_u64(key.add(2)));
                a2 = stripe(a2, vld1q_u64(data.add(4)), vld1q_u64(key.add(4)));
                a3 = stripe(a3, vld1q_u64(data.add(6)), vld1q_u64(key.add(6)));
            }
            vst1q_u64(acc, a0);
            vst1q_u64(acc.add(2), a1);
            vst1q_u64(acc.add(4), a2);
            vst1q_u64(acc.add(6), a3);
        }
    }

    #[target_feature(enable = "neon")]
    pub(super) unsafe fn blocks(acc: &mut [u64; 8], blocks: &[[u8; 1024]], secret: &[u8; 192]) {
        let acc = acc.as_mut_ptr();
        let secret_ptr = secret.as_ptr();
        let prime = vdup_n_u32(0x9E37_79B1);
        // SAFETY: acc is 64 writable bytes, secret is 192 readable bytes, and
        // each block is 1024 readable bytes.
        unsafe {
            let mut a0 = vld1q_u64(acc);
            let mut a1 = vld1q_u64(acc.add(2));
            let mut a2 = vld1q_u64(acc.add(4));
            let mut a3 = vld1q_u64(acc.add(6));
            let s0 = vld1q_u64(secret_ptr.add(128).cast::<u64>());
            let s1 = vld1q_u64(secret_ptr.add(144).cast::<u64>());
            let s2 = vld1q_u64(secret_ptr.add(160).cast::<u64>());
            let s3 = vld1q_u64(secret_ptr.add(176).cast::<u64>());
            for block in blocks {
                let base = block.as_ptr();
                for i in 0..16 {
                    let data = base.add(i * 64).cast::<u64>();
                    let key = secret_ptr.add(i * 8).cast::<u64>();
                    a0 = stripe(a0, vld1q_u64(data), vld1q_u64(key));
                    a1 = stripe(a1, vld1q_u64(data.add(2)), vld1q_u64(key.add(2)));
                    a2 = stripe(a2, vld1q_u64(data.add(4)), vld1q_u64(key.add(4)));
                    a3 = stripe(a3, vld1q_u64(data.add(6)), vld1q_u64(key.add(6)));
                }
                a0 = scramble(a0, s0, prime);
                a1 = scramble(a1, s1, prime);
                a2 = scramble(a2, s2, prime);
                a3 = scramble(a3, s3, prime);
            }
            vst1q_u64(acc, a0);
            vst1q_u64(acc.add(2), a1);
            vst1q_u64(acc.add(4), a2);
            vst1q_u64(acc.add(6), a3);
        }
    }
}
