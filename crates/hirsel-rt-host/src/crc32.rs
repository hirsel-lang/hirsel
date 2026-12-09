//! Native IEEE 802.3 CRC-32 updates.

use std::sync::OnceLock;

const IEEE: u32 = 0xedb88320;

const fn advance_bit(crc: u32) -> u32 {
    (crc >> 1) ^ (IEEE & (crc & 1).wrapping_neg())
}

const fn slicing_table() -> [[u32; 256]; 8] {
    let mut table = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = byte as u32;
        let mut row = 0;
        while row < 8 {
            let mut bit = 0;
            while bit < 8 {
                crc = advance_bit(crc);
                bit += 1;
            }
            table[row][byte] = crc;
            row += 1;
        }
        byte += 1;
    }
    table
}

static TABLE: [[u32; 256]; 8] = slicing_table();

fn portable(mut crc: u32, bytes: &[u8]) -> u32 {
    let (words, tail) = bytes.as_chunks::<8>();
    for &word in words {
        let [a, b, c, d, e, f, g, h] = (u64::from_le_bytes(word) ^ u64::from(crc)).to_le_bytes();
        crc = TABLE[7][a as usize]
            ^ TABLE[6][b as usize]
            ^ TABLE[5][c as usize]
            ^ TABLE[4][d as usize]
            ^ TABLE[3][e as usize]
            ^ TABLE[2][f as usize]
            ^ TABLE[1][g as usize]
            ^ TABLE[0][h as usize];
    }
    for &byte in tail {
        crc = TABLE[0][(crc as u8 ^ byte) as usize] ^ (crc >> 8);
    }
    crc
}

type Update = unsafe fn(u32, &[u8]) -> u32;

fn select() -> Update {
    if super::crc::force_portable() {
        return portable;
    }
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("pclmulqdq") {
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("vpclmulqdq") {
            return folding::x86::wide;
        }
        return folding::x86::folded;
    }
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if std::arch::is_aarch64_feature_detected!("pmull")
        && std::arch::is_aarch64_feature_detected!("aes")
    {
        return folding::arm::folded;
    }
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("crc") {
        return aarch64_crc;
    }
    portable
}

/// Extend a finalized IEEE CRC-32 over `len` bytes at `data`.
///
/// # Safety
/// For a nonzero `len`, `data` must point to `len` initialized bytes in one
/// allocation, valid for shared reads for the duration of this call, with
/// `len <= isize::MAX`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_crc32(crc: u32, data: *const u8, len: u64) -> u32 {
    if len == 0 {
        return crc;
    }
    static UPDATE: OnceLock<Update> = OnceLock::new();
    let update = *UPDATE.get_or_init(select);
    // SAFETY: the caller supplies the readable range, and select only returns
    // accelerated functions whose target features the current CPU supports.
    unsafe { !update(!crc, std::slice::from_raw_parts(data, len as usize)) }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "crc")]
unsafe fn aarch64_crc(mut crc: u32, bytes: &[u8]) -> u32 {
    use std::arch::aarch64::{__crc32b, __crc32d};

    let (words, tail) = bytes.as_chunks::<8>();
    for &word in words {
        crc = __crc32d(crc, u64::from_le_bytes(word));
    }
    for &byte in tail {
        crc = __crc32b(crc, byte);
    }
    crc
}

#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
mod folding {
    use super::{IEEE, advance_bit, portable};

    const fn shift_one(bits: usize) -> u64 {
        let mut rem = 1u32;
        let mut i = 0;
        while i < bits {
            rem = advance_bit(rem);
            i += 1;
        }
        rem as u64
    }

    // A carry-less product contributes its low half first in reflected order.
    // Moving a 128-bit lane by n bytes applies the zero-bit map 8*n times to
    // the low half and 8*n - 64 times to the high half.
    const fn factors(bytes: usize) -> [u64; 2] {
        [shift_one(bytes * 8), shift_one(bytes * 8 - 64)]
    }

    const X16: [u64; 2] = factors(16);
    const X32: [u64; 2] = factors(32);
    const X48: [u64; 2] = factors(48);
    const X64: [u64; 2] = factors(64);
    #[cfg(target_arch = "x86_64")]
    const X128: [u64; 2] = factors(128);
    const K32: u64 = shift_one(32);

    // Reversed 33-bit generator x^32 + reflected(IEEE) and its inverse mod x^32.
    const REDUCTION_POLY: u64 = ((IEEE as u64) << 1) | 1;
    const INVERSE: u64 = inverse_mod_x32(REDUCTION_POLY);

    const fn inverse_mod_x32(poly: u64) -> u64 {
        let mut residue = 1u64;
        let mut inverse = 0u64;
        let mut bit = 0;
        while bit < 32 {
            if residue & (1 << bit) != 0 {
                inverse |= 1 << bit;
                residue ^= poly << bit;
            }
            bit += 1;
        }
        inverse
    }

    macro_rules! fold_blocks {
        ($crc:expr, $bytes:expr) => {{
            let crc = $crc;
            let (groups, rest) = $bytes.as_chunks::<64>();
            if let Some((first, groups)) = groups.split_first() {
                let blocks = first.as_chunks::<16>().0;
                let mut a = xor(load(&blocks[0]), lanes([u64::from(crc), 0]));
                let mut b = load(&blocks[1]);
                let mut c = load(&blocks[2]);
                let mut d = load(&blocks[3]);
                let factor = lanes(X64);
                for group in groups {
                    let blocks = group.as_chunks::<16>().0;
                    a = xor(fold(a, factor), load(&blocks[0]));
                    b = xor(fold(b, factor), load(&blocks[1]));
                    c = xor(fold(c, factor), load(&blocks[2]));
                    d = xor(fold(d, factor), load(&blocks[3]));
                }
                let acc = xor(
                    xor(fold(a, lanes(X48)), fold(b, lanes(X32))),
                    xor(fold(c, lanes(X16)), d),
                );
                finish(acc, rest)
            } else if let Some((first, rest)) = $bytes.split_first_chunk::<16>() {
                finish(xor(load(first), lanes([u64::from(crc), 0])), rest)
            } else {
                portable(crc, $bytes)
            }
        }};
    }

    #[cfg(target_arch = "x86_64")]
    pub(super) mod x86 {
        use super::*;
        use std::arch::x86_64::*;

        #[target_feature(enable = "sse2")]
        fn lanes([lo, hi]: [u64; 2]) -> __m128i {
            _mm_set_epi64x(hi as i64, lo as i64)
        }

        #[target_feature(enable = "sse2")]
        fn load(block: &[u8; 16]) -> __m128i {
            // SAFETY: loadu reads the 16 initialized bytes of block at any alignment.
            unsafe { _mm_loadu_si128(block.as_ptr().cast()) }
        }

        #[target_feature(enable = "sse2")]
        fn xor(a: __m128i, b: __m128i) -> __m128i {
            _mm_xor_si128(a, b)
        }

        #[target_feature(enable = "pclmulqdq")]
        fn fold(a: __m128i, k: __m128i) -> __m128i {
            xor(
                _mm_clmulepi64_si128::<0>(a, k),
                _mm_clmulepi64_si128::<0x11>(a, k),
            )
        }

        #[target_feature(enable = "pclmulqdq")]
        fn finish(mut a: __m128i, rest: &[u8]) -> u32 {
            let (blocks, tail) = rest.as_chunks::<16>();
            for block in blocks {
                a = xor(fold(a, lanes(X16)), load(block));
            }
            let mask32 = lanes([u64::from(u32::MAX), 0]);
            let v = xor(
                _mm_srli_si128::<8>(a),
                _mm_clmulepi64_si128::<0x10>(a, lanes(X16)),
            );
            let w = xor(
                _mm_srli_si128::<4>(v),
                _mm_clmulepi64_si128::<0>(_mm_and_si128(v, mask32), lanes([K32, 0])),
            );
            let q = _mm_and_si128(
                _mm_clmulepi64_si128::<0>(_mm_and_si128(w, mask32), lanes([INVERSE, 0])),
                mask32,
            );
            let rem = xor(w, _mm_clmulepi64_si128::<0>(q, lanes([REDUCTION_POLY, 0])));
            portable(((_mm_cvtsi128_si64(rem) as u64) >> 32) as u32, tail)
        }

        #[target_feature(enable = "pclmulqdq")]
        pub(in crate::crc32) unsafe fn folded(crc: u32, bytes: &[u8]) -> u32 {
            fold_blocks!(crc, bytes)
        }

        #[target_feature(enable = "avx2")]
        fn load_wide(block: &[u8; 32]) -> __m256i {
            // SAFETY: loadu reads the 32 initialized bytes of block at any alignment.
            unsafe { _mm256_loadu_si256(block.as_ptr().cast()) }
        }

        #[target_feature(enable = "avx2,vpclmulqdq")]
        fn fold_wide(a: __m256i, k: __m256i, block: &[u8; 32]) -> __m256i {
            let input = load_wide(block);
            let lo = _mm256_clmulepi64_epi128::<0>(a, k);
            let hi = _mm256_clmulepi64_epi128::<0x11>(a, k);
            _mm256_xor_si256(_mm256_xor_si256(lo, hi), input)
        }

        #[target_feature(enable = "pclmulqdq,avx2,vpclmulqdq")]
        pub(in crate::crc32) unsafe fn wide(crc: u32, bytes: &[u8]) -> u32 {
            let (groups, rest) = bytes.as_chunks::<128>();
            let Some((first, groups)) = groups.split_first() else {
                return fold_blocks!(crc, bytes);
            };
            let chunks = first.as_chunks::<32>().0;
            let zero = _mm256_setzero_si256();
            let seed = _mm256_inserti128_si256::<0>(zero, lanes([u64::from(crc), 0]));
            let factor = _mm256_broadcastsi128_si256(lanes(X128));
            let mut a = _mm256_xor_si256(load_wide(&chunks[0]), seed);
            let mut b = load_wide(&chunks[1]);
            let mut c = load_wide(&chunks[2]);
            let mut d = load_wide(&chunks[3]);
            for group in groups {
                let chunks = group.as_chunks::<32>().0;
                a = fold_wide(a, factor, &chunks[0]);
                b = fold_wide(b, factor, &chunks[1]);
                c = fold_wide(c, factor, &chunks[2]);
                d = fold_wide(d, factor, &chunks[3]);
            }

            let k16 = lanes(X16);
            let k32 = lanes(X32);
            let mut acc = xor(
                fold(_mm256_castsi256_si128(a), k16),
                _mm256_extracti128_si256::<1>(a),
            );
            for pair in [b, c, d] {
                let lo = _mm256_castsi256_si128(pair);
                let hi = _mm256_extracti128_si256::<1>(pair);
                acc = xor(xor(fold(acc, k32), fold(lo, k16)), hi);
            }
            finish(acc, rest)
        }
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    pub(super) mod arm {
        use super::*;
        use std::arch::aarch64::*;

        #[target_feature(enable = "aes")]
        fn lanes([lo, hi]: [u64; 2]) -> poly64x2_t {
            vreinterpretq_p64_u64(vcombine_u64(vcreate_u64(lo), vcreate_u64(hi)))
        }

        #[target_feature(enable = "aes")]
        fn load(block: &[u8; 16]) -> poly64x2_t {
            // SAFETY: vld1q_u8 reads the 16 initialized bytes of block.
            unsafe { vreinterpretq_p64_u8(vld1q_u8(block.as_ptr())) }
        }

        #[target_feature(enable = "aes")]
        fn xor(a: poly64x2_t, b: poly64x2_t) -> poly64x2_t {
            vreinterpretq_p64_u64(veorq_u64(
                vreinterpretq_u64_p64(a),
                vreinterpretq_u64_p64(b),
            ))
        }

        #[target_feature(enable = "aes")]
        fn fold(a: poly64x2_t, k: poly64x2_t) -> poly64x2_t {
            let lo = vmull_p64(vgetq_lane_p64::<0>(a), vgetq_lane_p64::<0>(k));
            let hi = vmull_high_p64(a, k);
            xor(vreinterpretq_p64_p128(lo), vreinterpretq_p64_p128(hi))
        }

        #[target_feature(enable = "aes")]
        fn finish(mut a: poly64x2_t, rest: &[u8]) -> u32 {
            let (blocks, tail) = rest.as_chunks::<16>();
            for block in blocks {
                a = xor(fold(a, lanes(X16)), load(block));
            }
            let [lo, hi] = [vgetq_lane_p64::<0>(a), vgetq_lane_p64::<1>(a)];
            let v = vmull_p64(lo, X16[1]) ^ u128::from(hi);
            let w = (v >> 32) ^ vmull_p64(u64::from(v as u32), K32);
            let q = u64::from(vmull_p64(u64::from(w as u32), INVERSE) as u32);
            let rem = w ^ vmull_p64(q, REDUCTION_POLY);
            portable((rem >> 32) as u32, tail)
        }

        #[target_feature(enable = "aes")]
        pub(in crate::crc32) unsafe fn folded(crc: u32, bytes: &[u8]) -> u32 {
            fold_blocks!(crc, bytes)
        }
    }
}
