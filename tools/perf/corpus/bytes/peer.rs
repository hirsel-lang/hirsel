use std::time::Instant;

fn next(mut s: u64) -> u64 {
    s ^= s << 13;
    s ^= s >> 7;
    s ^ (s << 17)
}

fn long16(x: u16) -> u64 {
    x as u64
}

fn long32(x: u32) -> u64 {
    x as u64
}

fn narrow8(x: u64) -> u8 {
    x as u8
}

fn narrow16(x: u64) -> u16 {
    x as u16
}

fn clip(x: u32) -> u8 {
    x.min(255) as u8
}
fn index8(x: u8) -> usize {
    x as usize
}

fn widen8(x: u8) -> u32 {
    x as u32
}
fn signed(x: u32) -> i32 {
    x as i32
}
fn byte(x: i32) -> u8 {
    x.clamp(0, 255) as u8
}
fn ten(x: i32) -> u32 {
    x.clamp(0, 1023) as u32
}
fn half_channel(x: i32) -> u16 {
    let y = ((x.clamp(0, 16320) * 4112 + 16384) >> 15) as f32;
    ((y * f32::from_bits(0x02000000)).to_bits() >> 13) as u16
}

fn sub16(x: u16, y: u16) -> u16 {
    x.saturating_sub(y)
}
fn count64(x: u64) -> u64 {
    x.count_ones() as u64
}
fn shift_one(x: u64) -> u64 {
    x << 1
}
fn low_bit(x: u64) -> usize {
    x.trailing_zeros() as usize
}
fn bit_mask(x: u16) -> u64 {
    1u64 << (x & 63)
}

fn word16(x: i32) -> u16 {
    x as u16
}
fn integer(x: f32) -> i32 {
    x as i32
}

fn rounded(x: f32) -> u8 {
    x.round_ties_even() as u8
}

fn left32(x: u32, shift: u32) -> u32 {
    x.wrapping_shl(shift)
}
fn top32() -> u32 {
    u32::MAX
}
fn delta32(x: u32) -> u32 {
    x.wrapping_sub(31)
}
fn restore32(x: u32) -> u32 {
    x.wrapping_add(31)
}

fn left64(x: u64, shift: u32) -> u64 {
    x.wrapping_shl(shift)
}
fn top64() -> u64 {
    u64::MAX
}
fn delta64(x: u64) -> u64 {
    x.wrapping_sub(31)
}
fn restore64(x: u64) -> u64 {
    x.wrapping_add(31)
}

fn bf(x: u16) -> f32 {
    f32::from_bits(u32::from(x) << 16)
}

fn real(x: u32) -> f32 {
    x as f32
}
fn as_float(x: i32) -> f32 {
    x as f32
}
fn positive(x: i32) -> u32 {
    x as u32
}
fn index32(x: u32) -> usize {
    x as usize
}
fn from_real(x: f32) -> u8 {
    x as u8
}

fn two_rows8(a: &mut [u8], n: usize) {
    a.copy_within(..n, n);
    a[n * 2 - 1] ^= 1;
}

fn two_rows32(a: &mut [u32], n: usize) {
    a.copy_within(..n, n);
    a[n * 2 - 1] ^= 1;
}

fn two_rows64(a: &mut [u64], n: usize) {
    a.copy_within(..n, n);
    a[n * 2 - 1] ^= 1;
}

fn nearly_disjoint(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = (4 * i) as u16;
        a[i] = x + (a[i] & 1);
        a[n + i] = x + 2 + (a[n + i] & 1);
    }
    a[n * 2 - 1] = a[n - 1];
}

fn sparse_tail(a: &mut [u8], n: usize) {
    for i in 0usize..n - 1 {
        a[i] = 0;
    }
    a[n - 1] = 1;
}

fn bfloat_values(a: &mut [u16], n: usize) {
    for i in 0usize..n * 63 + 63 + n {
        a[i] = as16(f32::to_bits(real(u32::from(a[i]))) >> 16);
    }
}

fn bfloat_matrix(a: &mut [u16], n: usize) {
    for i in 0usize..n * 63 {
        a[i] = as16(f32::to_bits(real(u32::from(a[i]))) >> 16);
    }
}

fn prefix_pairs(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 256;
        for j in 0usize..256 {
            a[n * 256 + x + j] = a[x + j];
        }
        let at = n * 256 + x + index8(a[x]);
        a[at] = a[at] ^ 1;
    }
}

fn run_pairs(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        a[2 * i] = (16 * i) as u16;
        a[2 * i + 1] = a[2 * i + 1] & 7;
    }
}

fn sorted_values(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        a[i] = (4 * i) as u16 + (a[i] & 3);
    }
}

fn sorted_pairs(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = (4 * i) as u16;
        a[i] = x + (a[i] & 3);
        a[n + i] = x + (a[n + i] & 3);
    }
}

fn opaque_pixels(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        a[i * 4] = 255;
        a[i * 4 + 3] = 255;
    }
    a[n * 4 - 1] = 128;
}

fn inverse(a: &mut [u8], n: usize) {
    for i in 0usize..256 {
        let v = as_word(i);
        let factor = if i == 0 {
            0u32
        } else if i == 1 {
            65535
        } else if i == 255 {
            256
        } else {
            65536 / v
        };
        a[4 * n + i * 2] = as8(factor);
        a[4 * n + i * 2 + 1] = as8(factor >> 8);
    }
}

fn prefix(a: &mut [u32], n: usize) {
    for i in 0usize..4 {
        a[i] = 0;
        a[n + 4 + i] = 0;
    }
    for i in 0usize..n {
        let j = n + 4 + i;
        let upper = a[i + 4] & 255;
        a[i + 4] = a[i] + upper;
        a[j + 4] = a[j] + upper + (a[j + 4] & 2040);
    }
}

fn stats(a: &mut [u32], n: usize) {
    for i in 0usize..(n + 1) * 2 {
        let x = i * 4;
        let p = a[x] & 255;
        let q = a[x + 1] & 255;
        a[x] = 16 * p;
        a[x + 1] = 16 * q;
        a[x + 2] = 16 * (p * p + q * q);
        a[x + 3] = 16 * p * q;
    }
}

fn as_word(x: usize) -> u32 {
    x as u32
}

fn small(x: u8) -> u16 {
    x as u16
}
fn widen16(x: u16) -> u32 {
    x as u32
}

fn as16(x: u32) -> u16 {
    x as u16
}

fn as8(x: u32) -> u8 {
    x as u8
}

fn sample2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2 + 1];
    }
}

fn box2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 2;
        let y = x + n * 2;
        d[i] = as8((u32::from(a[x])
            + u32::from(a[x + 1])
            + u32::from(a[y])
            + u32::from(a[y + 1])
            + 2)
            >> 2);
    }
}

fn sample4_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 2];
    }
}

fn box4_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        for j in 0usize..1 {
            let mut total = 0u32;
            for y in 0usize..4 {
                let base = y * n * 4 + x + j;
                total += u32::from(a[base])
                    + u32::from(a[base + 1])
                    + u32::from(a[base + 2])
                    + u32::from(a[base + 3]);
            }
            d[i + j] = as8((total + 8) >> 4);
        }
    }
}

fn center_four_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4 + 1;
        let y = x + n * 4;
        let left = (u32::from(a[x]) + u32::from(a[y]) + 1) >> 1;
        let right = (u32::from(a[x + 1]) + u32::from(a[y + 1]) + 1) >> 1;
        d[i] = as8((left + right + 1) >> 1);
    }
}

fn three_of_4_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 4];
        d[i * 3 + 1] = a[i * 4 + 1];
        d[i * 3 + 2] = a[i * 4 + 3];
    }
}

fn three_of_8_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 8];
        d[i * 3 + 1] = a[i * 8 + 3];
        d[i * 3 + 2] = a[i * 8 + 6];
    }
}

fn quarter_three_of_four_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let x0 = (u32::from(a[x]) * 3 + u32::from(a[x + 1]) + 2) >> 2;
        let y0 = (u32::from(a[y]) * 3 + u32::from(a[y + 1]) + 2) >> 2;
        d[i * 3] = as8((x0 * 3 + y0 + 2) >> 2);
        let x1 = (u32::from(a[x + 1]) * 2 + u32::from(a[x + 2]) * 2 + 2) >> 2;
        let y1 = (u32::from(a[y + 1]) * 2 + u32::from(a[y + 2]) * 2 + 2) >> 2;
        d[i * 3 + 1] = as8((x1 * 3 + y1 + 2) >> 2);
        let x2 = (u32::from(a[x + 2]) + u32::from(a[x + 3]) * 3 + 2) >> 2;
        let y2 = (u32::from(a[y + 2]) + u32::from(a[y + 3]) * 3 + 2) >> 2;
        d[i * 3 + 2] = as8((x2 * 3 + y2 + 2) >> 2);
    }
}

fn half_three_of_four_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let x0 = (u32::from(a[x]) * 3 + u32::from(a[x + 1]) + 2) >> 2;
        let y0 = (u32::from(a[y]) * 3 + u32::from(a[y + 1]) + 2) >> 2;
        d[i * 3] = as8((x0 * 2 + y0 * 2 + 2) >> 2);
        let x1 = (u32::from(a[x + 1]) * 2 + u32::from(a[x + 2]) * 2 + 2) >> 2;
        let y1 = (u32::from(a[y + 1]) * 2 + u32::from(a[y + 2]) * 2 + 2) >> 2;
        d[i * 3 + 1] = as8((x1 * 2 + y1 * 2 + 2) >> 2);
        let x2 = (u32::from(a[x + 2]) + u32::from(a[x + 3]) * 3 + 2) >> 2;
        let y2 = (u32::from(a[y + 2]) + u32::from(a[y + 3]) * 3 + 2) >> 2;
        d[i * 3 + 2] = as8((x2 * 2 + y2 * 2 + 2) >> 2);
    }
}

fn box_three_of_eight_h2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut sum0 = 0u32;
        for y in 0usize..2 {
            let x = y * n * 8 + i * 8;
            sum0 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i] = as8((sum0 * 10922) >> 16);
        let mut sum1 = 0u32;
        for y in 0usize..2 {
            let x = y * n * 8 + i * 8 + 3;
            sum1 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i + 1] = as8((sum1 * 10922) >> 16);
        let mut sum2 = 0u32;
        for y in 0usize..2 {
            let x = y * n * 8 + i * 8 + 6;
            sum2 += u32::from(a[x]) + u32::from(a[x + 1]);
        }
        d[3 * i + 2] = as8((sum2 * 16384) >> 16);
    }
}

fn box_three_of_eight_h3_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut sum0 = 0u32;
        for y in 0usize..3 {
            let x = y * n * 8 + i * 8;
            sum0 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i] = as8((sum0 * 7281) >> 16);
        let mut sum1 = 0u32;
        for y in 0usize..3 {
            let x = y * n * 8 + i * 8 + 3;
            sum1 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i + 1] = as8((sum1 * 7281) >> 16);
        let mut sum2 = 0u32;
        for y in 0usize..3 {
            let x = y * n * 8 + i * 8 + 6;
            sum2 += u32::from(a[x]) + u32::from(a[x + 1]);
        }
        d[3 * i + 2] = as8((sum2 * 10922) >> 16);
    }
}

fn pair_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i * 2]) + u32::from(a[i * 2 + 1]) + 1) >> 1);
    }
}

fn linear2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i;
        d[i * 2] = as8((u32::from(a[x]) * 3 + u32::from(a[x + 1]) + 2) >> 2);
        d[i * 2 + 1] = as8((u32::from(a[x]) + u32::from(a[x + 1]) * 3 + 2) >> 2);
    }
}

fn bilinear2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i;
        let y = x + (n + 1);
        d[i * 2] = as8((u32::from(a[x]) * 9
            + u32::from(a[x + 1]) * 3
            + u32::from(a[y]) * 3
            + u32::from(a[y + 1])
            + 8)
            >> 4);
        d[i * 2 + 1] = as8((u32::from(a[x]) * 3
            + u32::from(a[x + 1]) * 9
            + u32::from(a[y])
            + u32::from(a[y + 1]) * 3
            + 8)
            >> 4);
        d[n * 2 + i * 2] = as8((u32::from(a[x]) * 3
            + u32::from(a[x + 1])
            + u32::from(a[y]) * 9
            + u32::from(a[y + 1]) * 3
            + 8)
            >> 4);
        d[n * 2 + i * 2 + 1] = as8((u32::from(a[x])
            + u32::from(a[x + 1]) * 3
            + u32::from(a[y]) * 3
            + u32::from(a[y + 1]) * 9
            + 8)
            >> 4);
    }
}

fn repeat2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[i];
    }
}

fn nearest_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = pos >> 16;
        d[i] = a[x];
    }
}

fn linear_cols_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = pos >> 16;
        let f = ((pos >> 9) & 127) as u32;
        d[i] = as8((u32::from(a[x]) * (128 - f) + u32::from(a[x + 1]) * f + 64) >> 7);
    }
}

fn sample2_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i * 4 + 2];
        d[i * 2 + 1] = a[i * 4 + 3];
    }
}

fn box2_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        d[i * 2] = as8((u32::from(a[x])
            + u32::from(a[x + 2])
            + u32::from(a[y])
            + u32::from(a[y + 2])
            + 2)
            >> 2);
        d[i * 2 + 1] = as8((u32::from(a[x + 1])
            + u32::from(a[x + 3])
            + u32::from(a[y + 1])
            + u32::from(a[y + 3])
            + 2)
            >> 2);
    }
}

fn box4_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 8;
        for j in 0usize..2 {
            let mut total = 0u32;
            for y in 0usize..4 {
                let base = y * n * 8 + x + j;
                total += u32::from(a[base])
                    + u32::from(a[base + 2])
                    + u32::from(a[base + 4])
                    + u32::from(a[base + 6]);
            }
            d[i * 2 + j] = as8((total + 8) >> 4);
        }
    }
}

fn sample6_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i * 12];
        d[i * 2 + 1] = a[i * 12 + 1];
    }
}

fn box6_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 12;
        let y = x + n * 12;
        d[i * 2] = as8((u32::from(a[x])
            + u32::from(a[x + 2])
            + u32::from(a[y])
            + u32::from(a[y + 2])
            + 2)
            >> 2);
        d[i * 2 + 1] = as8((u32::from(a[x + 1])
            + u32::from(a[x + 3])
            + u32::from(a[y + 1])
            + u32::from(a[y + 3])
            + 2)
            >> 2);
    }
}

fn pair_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as8((u32::from(a[i * 4]) + u32::from(a[i * 4 + 2]) + 1) >> 1);
        d[i * 2 + 1] = as8((u32::from(a[i * 4 + 1]) + u32::from(a[i * 4 + 3]) + 1) >> 1);
    }
}

fn linear2_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 2;
        d[i * 4] = as8((u32::from(a[x]) * 3 + u32::from(a[x + 2]) + 2) >> 2);
        d[i * 4 + 2] = as8((u32::from(a[x]) + u32::from(a[x + 2]) * 3 + 2) >> 2);
        d[i * 4 + 1] = as8((u32::from(a[x + 1]) * 3 + u32::from(a[x + 3]) + 2) >> 2);
        d[i * 4 + 3] = as8((u32::from(a[x + 1]) + u32::from(a[x + 3]) * 3 + 2) >> 2);
    }
}

fn bilinear2_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 2;
        let y = x + (n + 1) * 2;
        d[i * 4] = as8((u32::from(a[x]) * 9
            + u32::from(a[x + 2]) * 3
            + u32::from(a[y]) * 3
            + u32::from(a[y + 2])
            + 8)
            >> 4);
        d[i * 4 + 2] = as8((u32::from(a[x]) * 3
            + u32::from(a[x + 2]) * 9
            + u32::from(a[y])
            + u32::from(a[y + 2]) * 3
            + 8)
            >> 4);
        d[n * 4 + i * 4] = as8((u32::from(a[x]) * 3
            + u32::from(a[x + 2])
            + u32::from(a[y]) * 9
            + u32::from(a[y + 2]) * 3
            + 8)
            >> 4);
        d[n * 4 + i * 4 + 2] = as8((u32::from(a[x])
            + u32::from(a[x + 2]) * 3
            + u32::from(a[y]) * 3
            + u32::from(a[y + 2]) * 9
            + 8)
            >> 4);
        d[i * 4 + 1] = as8((u32::from(a[x + 1]) * 9
            + u32::from(a[x + 3]) * 3
            + u32::from(a[y + 1]) * 3
            + u32::from(a[y + 3])
            + 8)
            >> 4);
        d[i * 4 + 3] = as8((u32::from(a[x + 1]) * 3
            + u32::from(a[x + 3]) * 9
            + u32::from(a[y + 1])
            + u32::from(a[y + 3]) * 3
            + 8)
            >> 4);
        d[n * 4 + i * 4 + 1] = as8((u32::from(a[x + 1]) * 3
            + u32::from(a[x + 3])
            + u32::from(a[y + 1]) * 9
            + u32::from(a[y + 3]) * 3
            + 8)
            >> 4);
        d[n * 4 + i * 4 + 3] = as8((u32::from(a[x + 1])
            + u32::from(a[x + 3]) * 3
            + u32::from(a[y + 1]) * 3
            + u32::from(a[y + 3]) * 9
            + 8)
            >> 4);
    }
}

fn repeat2_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 2];
        d[i * 4 + 1] = a[i * 2 + 1];
        d[i * 4 + 2] = a[i * 2];
        d[i * 4 + 3] = a[i * 2 + 1];
    }
}

fn nearest_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = (pos >> 16) * 2;
        d[i * 2] = a[x];
        d[i * 2 + 1] = a[x + 1];
    }
}

fn linear_cols_uv_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = (pos >> 16) * 2;
        let f = ((pos >> 9) & 127) as u32;
        d[i * 2] = as8((u32::from(a[x]) * (128 - f) + u32::from(a[x + 2]) * f + 64) >> 7);
        d[i * 2 + 1] = as8((u32::from(a[x + 1]) * (128 - f) + u32::from(a[x + 3]) * f + 64) >> 7);
    }
}

fn sample2_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 8 + 4];
        d[i * 4 + 1] = a[i * 8 + 5];
        d[i * 4 + 2] = a[i * 8 + 6];
        d[i * 4 + 3] = a[i * 8 + 7];
    }
}

fn box2_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 8;
        let y = x + n * 8;
        d[i * 4] = as8((u32::from(a[x])
            + u32::from(a[x + 4])
            + u32::from(a[y])
            + u32::from(a[y + 4])
            + 2)
            >> 2);
        d[i * 4 + 1] = as8((u32::from(a[x + 1])
            + u32::from(a[x + 5])
            + u32::from(a[y + 1])
            + u32::from(a[y + 5])
            + 2)
            >> 2);
        d[i * 4 + 2] = as8((u32::from(a[x + 2])
            + u32::from(a[x + 6])
            + u32::from(a[y + 2])
            + u32::from(a[y + 6])
            + 2)
            >> 2);
        d[i * 4 + 3] = as8((u32::from(a[x + 3])
            + u32::from(a[x + 7])
            + u32::from(a[y + 3])
            + u32::from(a[y + 7])
            + 2)
            >> 2);
    }
}

fn box4_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 16;
        for j in 0usize..4 {
            let mut total = 0u32;
            for y in 0usize..4 {
                let base = y * n * 16 + x + j;
                total += u32::from(a[base])
                    + u32::from(a[base + 4])
                    + u32::from(a[base + 8])
                    + u32::from(a[base + 12]);
            }
            d[i * 4 + j] = as8((total + 8) >> 4);
        }
    }
}

fn sample6_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 24];
        d[i * 4 + 1] = a[i * 24 + 1];
        d[i * 4 + 2] = a[i * 24 + 2];
        d[i * 4 + 3] = a[i * 24 + 3];
    }
}

fn box6_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 24;
        let y = x + n * 24;
        d[i * 4] = as8((u32::from(a[x])
            + u32::from(a[x + 4])
            + u32::from(a[y])
            + u32::from(a[y + 4])
            + 2)
            >> 2);
        d[i * 4 + 1] = as8((u32::from(a[x + 1])
            + u32::from(a[x + 5])
            + u32::from(a[y + 1])
            + u32::from(a[y + 5])
            + 2)
            >> 2);
        d[i * 4 + 2] = as8((u32::from(a[x + 2])
            + u32::from(a[x + 6])
            + u32::from(a[y + 2])
            + u32::from(a[y + 6])
            + 2)
            >> 2);
        d[i * 4 + 3] = as8((u32::from(a[x + 3])
            + u32::from(a[x + 7])
            + u32::from(a[y + 3])
            + u32::from(a[y + 7])
            + 2)
            >> 2);
    }
}

fn repeat2_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 8] = a[i * 4];
        d[i * 8 + 1] = a[i * 4 + 1];
        d[i * 8 + 2] = a[i * 4 + 2];
        d[i * 8 + 3] = a[i * 4 + 3];
        d[i * 8 + 4] = a[i * 4];
        d[i * 8 + 5] = a[i * 4 + 1];
        d[i * 8 + 6] = a[i * 4 + 2];
        d[i * 8 + 7] = a[i * 4 + 3];
    }
}

fn nearest_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = (pos >> 16) * 4;
        d[i * 4] = a[x];
        d[i * 4 + 1] = a[x + 1];
        d[i * 4 + 2] = a[x + 2];
        d[i * 4 + 3] = a[x + 3];
    }
}

fn linear_cols_argb_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = (pos >> 16) * 4;
        let f = ((pos >> 9) & 127) as u32;
        d[i * 4] = as8((u32::from(a[x]) * (127 - f) + u32::from(a[x + 4]) * f + 0) >> 7);
        d[i * 4 + 1] = as8((u32::from(a[x + 1]) * (127 - f) + u32::from(a[x + 5]) * f + 0) >> 7);
        d[i * 4 + 2] = as8((u32::from(a[x + 2]) * (127 - f) + u32::from(a[x + 6]) * f + 0) >> 7);
        d[i * 4 + 3] = as8((u32::from(a[x + 3]) * (127 - f) + u32::from(a[x + 7]) * f + 0) >> 7);
    }
}

fn vertical_mean_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) + u32::from(a[n + i]) + 1) >> 1);
    }
}

fn vertical_mix_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * 173 + u32::from(a[n + i]) * 83 + 128) >> 8);
    }
}

fn accumulate_u8(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = u16::wrapping_add(d[i], u16::from(a[i]));
    }
}

fn sample2_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2 + 1];
    }
}

fn box2_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 2;
        let y = x + n * 2;
        d[i] = as16(
            (u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[y]) + u32::from(a[y + 1]) + 2)
                >> 2,
        );
    }
}

fn sample4_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 2];
    }
}

fn box4_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        for j in 0usize..1 {
            let mut total = 0u32;
            for y in 0usize..4 {
                let base = y * n * 4 + x + j;
                total += u32::from(a[base])
                    + u32::from(a[base + 1])
                    + u32::from(a[base + 2])
                    + u32::from(a[base + 3]);
            }
            d[i + j] = as16((total + 8) >> 4);
        }
    }
}

fn center_four_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 4 + 1;
        let y = x + n * 4;
        let left = (u32::from(a[x]) + u32::from(a[y]) + 1) >> 1;
        let right = (u32::from(a[x + 1]) + u32::from(a[y + 1]) + 1) >> 1;
        d[i] = as16((left + right + 1) >> 1);
    }
}

fn three_of_4_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 4];
        d[i * 3 + 1] = a[i * 4 + 1];
        d[i * 3 + 2] = a[i * 4 + 3];
    }
}

fn three_of_8_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 8];
        d[i * 3 + 1] = a[i * 8 + 3];
        d[i * 3 + 2] = a[i * 8 + 6];
    }
}

fn quarter_three_of_four_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let x0 = (u32::from(a[x]) * 3 + u32::from(a[x + 1]) + 2) >> 2;
        let y0 = (u32::from(a[y]) * 3 + u32::from(a[y + 1]) + 2) >> 2;
        d[i * 3] = as16((x0 * 3 + y0 + 2) >> 2);
        let x1 = (u32::from(a[x + 1]) * 2 + u32::from(a[x + 2]) * 2 + 2) >> 2;
        let y1 = (u32::from(a[y + 1]) * 2 + u32::from(a[y + 2]) * 2 + 2) >> 2;
        d[i * 3 + 1] = as16((x1 * 3 + y1 + 2) >> 2);
        let x2 = (u32::from(a[x + 2]) + u32::from(a[x + 3]) * 3 + 2) >> 2;
        let y2 = (u32::from(a[y + 2]) + u32::from(a[y + 3]) * 3 + 2) >> 2;
        d[i * 3 + 2] = as16((x2 * 3 + y2 + 2) >> 2);
    }
}

fn half_three_of_four_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let x0 = (u32::from(a[x]) * 3 + u32::from(a[x + 1]) + 2) >> 2;
        let y0 = (u32::from(a[y]) * 3 + u32::from(a[y + 1]) + 2) >> 2;
        d[i * 3] = as16((x0 * 2 + y0 * 2 + 2) >> 2);
        let x1 = (u32::from(a[x + 1]) * 2 + u32::from(a[x + 2]) * 2 + 2) >> 2;
        let y1 = (u32::from(a[y + 1]) * 2 + u32::from(a[y + 2]) * 2 + 2) >> 2;
        d[i * 3 + 1] = as16((x1 * 2 + y1 * 2 + 2) >> 2);
        let x2 = (u32::from(a[x + 2]) + u32::from(a[x + 3]) * 3 + 2) >> 2;
        let y2 = (u32::from(a[y + 2]) + u32::from(a[y + 3]) * 3 + 2) >> 2;
        d[i * 3 + 2] = as16((x2 * 2 + y2 * 2 + 2) >> 2);
    }
}

fn box_three_of_eight_h2_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let mut sum0 = 0u32;
        for y in 0usize..2 {
            let x = y * n * 8 + i * 8;
            sum0 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i] = as16((sum0 * 10922) >> 16);
        let mut sum1 = 0u32;
        for y in 0usize..2 {
            let x = y * n * 8 + i * 8 + 3;
            sum1 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i + 1] = as16((sum1 * 10922) >> 16);
        let mut sum2 = 0u32;
        for y in 0usize..2 {
            let x = y * n * 8 + i * 8 + 6;
            sum2 += u32::from(a[x]) + u32::from(a[x + 1]);
        }
        d[3 * i + 2] = as16((sum2 * 16384) >> 16);
    }
}

fn box_three_of_eight_h3_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let mut sum0 = 0u32;
        for y in 0usize..3 {
            let x = y * n * 8 + i * 8;
            sum0 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i] = as16((sum0 * 7281) >> 16);
        let mut sum1 = 0u32;
        for y in 0usize..3 {
            let x = y * n * 8 + i * 8 + 3;
            sum1 += u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]);
        }
        d[3 * i + 1] = as16((sum1 * 7281) >> 16);
        let mut sum2 = 0u32;
        for y in 0usize..3 {
            let x = y * n * 8 + i * 8 + 6;
            sum2 += u32::from(a[x]) + u32::from(a[x + 1]);
        }
        d[3 * i + 2] = as16((sum2 * 10922) >> 16);
    }
}

fn pair_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i * 2]) + u32::from(a[i * 2 + 1]) + 1) >> 1);
    }
}

fn linear2_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i;
        d[i * 2] = as16((u32::from(a[x]) * 3 + u32::from(a[x + 1]) + 2) >> 2);
        d[i * 2 + 1] = as16((u32::from(a[x]) + u32::from(a[x + 1]) * 3 + 2) >> 2);
    }
}

fn bilinear2_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i;
        let y = x + (n + 1);
        d[i * 2] = as16(
            (u32::from(a[x]) * 9
                + u32::from(a[x + 1]) * 3
                + u32::from(a[y]) * 3
                + u32::from(a[y + 1])
                + 8)
                >> 4,
        );
        d[i * 2 + 1] = as16(
            (u32::from(a[x]) * 3
                + u32::from(a[x + 1]) * 9
                + u32::from(a[y])
                + u32::from(a[y + 1]) * 3
                + 8)
                >> 4,
        );
        d[n * 2 + i * 2] = as16(
            (u32::from(a[x]) * 3
                + u32::from(a[x + 1])
                + u32::from(a[y]) * 9
                + u32::from(a[y + 1]) * 3
                + 8)
                >> 4,
        );
        d[n * 2 + i * 2 + 1] = as16(
            (u32::from(a[x])
                + u32::from(a[x + 1]) * 3
                + u32::from(a[y]) * 3
                + u32::from(a[y + 1]) * 9
                + 8)
                >> 4,
        );
    }
}

fn repeat2_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[i];
    }
}

fn nearest_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = pos >> 16;
        d[i] = a[x];
    }
}

fn linear_cols_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let pos = i * 93741 + 16384;
        let x = pos >> 16;
        let f = (pos & 65535) as u32;
        d[i] = as16((u32::from(a[x]) * (65536 - f) + u32::from(a[x + 1]) * f + 32768) >> 16);
    }
}

fn box2_uv_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        d[i * 2] = as16(
            (u32::from(a[x]) + u32::from(a[x + 2]) + u32::from(a[y]) + u32::from(a[y + 2]) + 2)
                >> 2,
        );
        d[i * 2 + 1] = as16(
            (u32::from(a[x + 1])
                + u32::from(a[x + 3])
                + u32::from(a[y + 1])
                + u32::from(a[y + 3])
                + 2)
                >> 2,
        );
    }
}

fn box4_uv_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 8;
        for j in 0usize..2 {
            let mut total = 0u32;
            for y in 0usize..4 {
                let base = y * n * 8 + x + j;
                total += u32::from(a[base])
                    + u32::from(a[base + 2])
                    + u32::from(a[base + 4])
                    + u32::from(a[base + 6]);
            }
            d[i * 2 + j] = as16((total + 8) >> 4);
        }
    }
}

fn box6_uv_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 12;
        let y = x + n * 12;
        d[i * 2] = as16(
            (u32::from(a[x]) + u32::from(a[x + 2]) + u32::from(a[y]) + u32::from(a[y + 2]) + 2)
                >> 2,
        );
        d[i * 2 + 1] = as16(
            (u32::from(a[x + 1])
                + u32::from(a[x + 3])
                + u32::from(a[y + 1])
                + u32::from(a[y + 3])
                + 2)
                >> 2,
        );
    }
}

fn pair_uv_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as16((u32::from(a[i * 4]) + u32::from(a[i * 4 + 2]) + 1) >> 1);
        d[i * 2 + 1] = as16((u32::from(a[i * 4 + 1]) + u32::from(a[i * 4 + 3]) + 1) >> 1);
    }
}

fn linear2_uv_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 2;
        d[i * 4] = as16((u32::from(a[x]) * 3 + u32::from(a[x + 2]) + 2) >> 2);
        d[i * 4 + 2] = as16((u32::from(a[x]) + u32::from(a[x + 2]) * 3 + 2) >> 2);
        d[i * 4 + 1] = as16((u32::from(a[x + 1]) * 3 + u32::from(a[x + 3]) + 2) >> 2);
        d[i * 4 + 3] = as16((u32::from(a[x + 1]) + u32::from(a[x + 3]) * 3 + 2) >> 2);
    }
}

fn bilinear2_uv_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 2;
        let y = x + (n + 1) * 2;
        d[i * 4] = as16(
            (u32::from(a[x]) * 9
                + u32::from(a[x + 2]) * 3
                + u32::from(a[y]) * 3
                + u32::from(a[y + 2])
                + 8)
                >> 4,
        );
        d[i * 4 + 2] = as16(
            (u32::from(a[x]) * 3
                + u32::from(a[x + 2]) * 9
                + u32::from(a[y])
                + u32::from(a[y + 2]) * 3
                + 8)
                >> 4,
        );
        d[n * 4 + i * 4] = as16(
            (u32::from(a[x]) * 3
                + u32::from(a[x + 2])
                + u32::from(a[y]) * 9
                + u32::from(a[y + 2]) * 3
                + 8)
                >> 4,
        );
        d[n * 4 + i * 4 + 2] = as16(
            (u32::from(a[x])
                + u32::from(a[x + 2]) * 3
                + u32::from(a[y]) * 3
                + u32::from(a[y + 2]) * 9
                + 8)
                >> 4,
        );
        d[i * 4 + 1] = as16(
            (u32::from(a[x + 1]) * 9
                + u32::from(a[x + 3]) * 3
                + u32::from(a[y + 1]) * 3
                + u32::from(a[y + 3])
                + 8)
                >> 4,
        );
        d[i * 4 + 3] = as16(
            (u32::from(a[x + 1]) * 3
                + u32::from(a[x + 3]) * 9
                + u32::from(a[y + 1])
                + u32::from(a[y + 3]) * 3
                + 8)
                >> 4,
        );
        d[n * 4 + i * 4 + 1] = as16(
            (u32::from(a[x + 1]) * 3
                + u32::from(a[x + 3])
                + u32::from(a[y + 1]) * 9
                + u32::from(a[y + 3]) * 3
                + 8)
                >> 4,
        );
        d[n * 4 + i * 4 + 3] = as16(
            (u32::from(a[x + 1])
                + u32::from(a[x + 3]) * 3
                + u32::from(a[y + 1]) * 3
                + u32::from(a[y + 3]) * 9
                + 8)
                >> 4,
        );
    }
}

fn vertical_mean_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) + u32::from(a[n + i]) + 1) >> 1);
    }
}

fn vertical_mix_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) * 173 + u32::from(a[n + i]) * 83 + 128) >> 8);
    }
}

fn accumulate_u16(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::wrapping_add(d[i], u32::from(a[i]));
    }
}

fn columns_5_u8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 5;
        let mut total0 = 0u64;
        for col in 0usize..5 {
            total0 += long16(a[x + col]);
        }
        let area = 5u64;
        d[i] = narrow8((total0 * (65536 / area)) >> 16);
    }
}

fn columns_varying_u8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 5 / 2;
        let width = (i + 1) * 5 / 2 - x;
        let mut total0 = 0u64;
        for col in 0usize..width {
            total0 += long16(a[x + col]);
        }
        let area = width as u64;
        d[i] = narrow8((total0 * (65536 / area)) >> 16);
    }
}

fn columns_3_u8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 3;
        let mut total0 = 0u64;
        for col in 0usize..3 {
            total0 += long16(a[x + col]);
        }
        let area = 3u64;
        d[i] = narrow8((total0 * (65536 / area)) >> 16);
    }
}

fn columns_4_u8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let mut total0 = 0u64;
        for col in 0usize..4 {
            total0 += long16(a[x + col]);
        }
        let area = 4u64;
        d[i] = narrow8((total0 * (65536 / area)) >> 16);
    }
}

fn columns_wide_u8(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 5 / 2;
        let width = (i + 1) * 5 / 2 - x;
        let mut total0 = 0u64;
        for col in 0usize..width {
            total0 += long32(a[x + col]);
        }
        let area = width as u64 * 257;
        d[i] = narrow8((total0 + area / 2) / area);
    }
}

fn columns_5_u16(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 5;
        let mut total0 = 0u64;
        for col in 0usize..5 {
            total0 += long32(a[x + col]);
        }
        let area = 5u64;
        d[i] = narrow16((total0 * (65536 / area)) >> 16);
    }
}

fn columns_varying_u16(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 5 / 2;
        let width = (i + 1) * 5 / 2 - x;
        let mut total0 = 0u64;
        for col in 0usize..width {
            total0 += long32(a[x + col]);
        }
        let area = width as u64;
        d[i] = narrow16((total0 * (65536 / area)) >> 16);
    }
}

fn columns_wide_u16(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 5 / 2;
        let width = (i + 1) * 5 / 2 - x;
        let mut total0 = 0u64;
        for col in 0usize..width {
            total0 += long32(a[x + col]);
        }
        let area = width as u64 * 257;
        d[i] = narrow16((total0 + area / 2) / area);
    }
}

fn columns_varying_uv_u8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 5 / 2;
        let width = (i + 1) * 5 / 2 - x;
        let mut total0 = 0u64;
        for col in 0usize..width {
            total0 += long16(a[(x + col) * 2]);
        }
        let area = width as u64;
        d[i * 2] = narrow8((total0 * (65536 / area)) >> 16);
        let mut total1 = 0u64;
        for col in 0usize..width {
            total1 += long16(a[(x + col) * 2 + 1]);
        }
        d[i * 2 + 1] = narrow8((total1 * (65536 / area)) >> 16);
    }
}

fn columns_3_uv_u8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 3;
        let mut total0 = 0u64;
        for col in 0usize..3 {
            total0 += long16(a[(x + col) * 2]);
        }
        let area = 3u64;
        d[i * 2] = narrow8((total0 * (65536 / area)) >> 16);
        let mut total1 = 0u64;
        for col in 0usize..3 {
            total1 += long16(a[(x + col) * 2 + 1]);
        }
        d[i * 2 + 1] = narrow8((total1 * (65536 / area)) >> 16);
    }
}

fn columns_varying_uv_u16(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 5 / 2;
        let width = (i + 1) * 5 / 2 - x;
        let mut total0 = 0u64;
        for col in 0usize..width {
            total0 += long32(a[(x + col) * 2]);
        }
        let area = width as u64;
        d[i * 2] = narrow16((total0 * (65536 / area)) >> 16);
        let mut total1 = 0u64;
        for col in 0usize..width {
            total1 += long32(a[(x + col) * 2 + 1]);
        }
        d[i * 2 + 1] = narrow16((total1 * (65536 / area)) >> 16);
    }
}

fn sum_tall_rows(a: &[u8], d: &mut [u32], n: usize) {
    let mut partial = vec![0u16; n];
    for block in 0usize..2 {
        for i in 0usize..n {
            partial[i] = 0;
        }
        let rows: usize = if block == 0 { 256 } else { 1 };
        for y in 0usize..rows {
            for i in 0usize..n {
                partial[i] += small(a[(block * 256 + y) * n + i]);
            }
        }
        for i in 0usize..n {
            let v = widen16(partial[i]);
            d[i] = if block == 0 { v } else { d[i] + v };
        }
    }
}

fn transpose_8_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..8 {
            let x = y * n + i;
            d[i * 8 + y] = a[x];
        }
    }
}

fn transpose_16_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..16 {
            let x = y * n + i;
            d[i * 16 + y] = a[x];
        }
    }
}

fn transpose_uv_8_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..8 {
            let x = (y * n + i) * 2;
            d[i * 8 + y] = a[x];
            d[n * 8 + i * 8 + y] = a[x + 1];
        }
    }
}

fn transpose_uv_16_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..16 {
            let x = (y * n + i) * 2;
            d[i * 16 + y] = a[x];
            d[n * 16 + i * 16 + y] = a[x + 1];
        }
    }
}

fn transpose_8_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for y in 0usize..8 {
            let x = y * n + i;
            d[i * 8 + y] = a[x];
        }
    }
}

fn transpose_4_u32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        for y in 0usize..4 {
            let x = y * n + i;
            d[i * 4 + y] = a[x];
        }
    }
}

fn transpose_7_u32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        for y in 0usize..7 {
            let x = y * n + i;
            d[i * 7 + y] = a[x];
        }
    }
}

fn transpose_rgb_7_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..7 {
            let x = (y * n + i) * 3;
            d[(i * 7 + y) * 3] = a[x];
            d[(i * 7 + y) * 3 + 1] = a[x + 1];
            d[(i * 7 + y) * 3 + 2] = a[x + 2];
        }
    }
}

fn mean_merge_uv_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as8((u32::from(a[i]) + u32::from(a[n + i]) + 1) >> 1);
        d[i * 2 + 1] = as8((u32::from(a[2 * n + i]) + u32::from(a[3 * n + i]) + 1) >> 1);
    }
}

fn mean_merge_uv_2(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as8((u32::from(a[i * 2])
            + u32::from(a[i * 2 + 1])
            + u32::from(a[n * 2 + i * 2])
            + u32::from(a[n * 2 + i * 2 + 1])
            + 2)
            >> 2);
        d[i * 2 + 1] = as8((u32::from(a[2 * n * 2 + i * 2])
            + u32::from(a[2 * n * 2 + i * 2 + 1])
            + u32::from(a[3 * n * 2 + i * 2])
            + u32::from(a[3 * n * 2 + i * 2 + 1])
            + 2)
            >> 2);
    }
}

fn reduce_depth_1(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let value = ((u32::from(a[i]) + u32::from(a[n + i]) + 1) >> 1) >> 4;
        d[i] = if value > 255 { 255 } else { as8(value) };
    }
}

fn reduce_depth_2(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let value = ((u32::from(a[i * 2])
            + u32::from(a[i * 2 + 1])
            + u32::from(a[n * 2 + i * 2])
            + u32::from(a[n * 2 + i * 2 + 1])
            + 2)
            >> 2)
            >> 4;
        d[i] = if value > 255 { 255 } else { as8(value) };
    }
}

fn expand_bgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 3];
        d[i * 4 + 1] = a[i * 3 + 1];
        d[i * 4 + 2] = a[i * 3 + 2];
        d[i * 4 + 3] = 255;
    }
}

fn expand_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 3 + 2];
        d[i * 4 + 1] = a[i * 3 + 1];
        d[i * 4 + 2] = a[i * 3];
        d[i * 4 + 3] = 255;
    }
}

fn alpha_first(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = 255;
        d[i * 4 + 1] = a[i * 3 + 2];
        d[i * 4 + 2] = a[i * 3 + 1];
        d[i * 4 + 3] = a[i * 3];
    }
}

fn swap_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 3 + 2];
        d[i * 3 + 1] = a[i * 3 + 1];
        d[i * 3 + 2] = a[i * 3];
    }
}

fn drop_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 4];
        d[i * 3 + 1] = a[i * 4 + 1];
        d[i * 3 + 2] = a[i * 4 + 2];
    }
}

fn reverse_drop_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 4 + 2];
        d[i * 3 + 1] = a[i * 4 + 1];
        d[i * 3 + 2] = a[i * 4];
    }
}

fn gray_to_bgra(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i];
        d[i * 4 + 1] = a[i];
        d[i * 4 + 2] = a[i];
        d[i * 4 + 3] = 255;
    }
}

fn swap_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i * 2 + 1];
        d[i * 2 + 1] = a[i * 2];
    }
}

fn copy_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4 + 3] = a[i * 4 + 3];
    }
}

fn extract_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 3];
    }
}

fn set_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4 + 3] = a[i];
    }
}

fn extract_luma(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 2];
    }
}

fn even_bytes(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2];
    }
}

fn odd_bytes(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2 + 1];
    }
}

fn shuffle_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 4 + index8(a[n * 4 + 0] & 3)];
        d[i * 4 + 1] = a[i * 4 + index8(a[n * 4 + 1] & 3)];
        d[i * 4 + 2] = a[i * 4 + index8(a[n * 4 + 2] & 3)];
        d[i * 4 + 3] = a[i * 4 + index8(a[n * 4 + 3] & 3)];
    }
}

fn shuffle_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 8] = a[i * 8 + index8(a[n * 8 + 0] & 7)];
        d[i * 8 + 1] = a[i * 8 + index8(a[n * 8 + 1] & 7)];
        d[i * 8 + 2] = a[i * 8 + index8(a[n * 8 + 2] & 7)];
        d[i * 8 + 3] = a[i * 8 + index8(a[n * 8 + 3] & 7)];
        d[i * 8 + 4] = a[i * 8 + index8(a[n * 8 + 4] & 7)];
        d[i * 8 + 5] = a[i * 8 + index8(a[n * 8 + 5] & 7)];
        d[i * 8 + 6] = a[i * 8 + index8(a[n * 8 + 6] & 7)];
        d[i * 8 + 7] = a[i * 8 + index8(a[n * 8 + 7] & 7)];
    }
}

fn unpack_565(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let word = u32::from(a[i]);
        let c0 = (word >> 0) & 31;
        let c1 = (word >> 5) & 63;
        let c2 = (word >> 11) & 31;
        d[i * 4] = as8((c0 << 3) | (c0 >> 2));
        d[i * 4 + 1] = as8((c1 << 2) | (c1 >> 4));
        d[i * 4 + 2] = as8((c2 << 3) | (c2 >> 2));
        d[i * 4 + 3] = 255;
    }
}

fn pack_565(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            ((u32::from(a[i * 4]) >> 3) << 0)
                | ((u32::from(a[i * 4 + 1]) >> 2) << 5)
                | ((u32::from(a[i * 4 + 2]) >> 3) << 11),
        );
    }
}

fn dither_565(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let noise = a[n * 4 + (i & 3)] & 7;
        d[i] = as16(
            ((u32::from(u8::saturating_add(a[i * 4], noise)) >> 3) << 0)
                | ((u32::from(u8::saturating_add(a[i * 4 + 1], noise)) >> 2) << 5)
                | ((u32::from(u8::saturating_add(a[i * 4 + 2], noise)) >> 3) << 11),
        );
    }
}

fn unpack_1555(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let word = u32::from(a[i]);
        let c0 = (word >> 0) & 31;
        let c1 = (word >> 5) & 31;
        let c2 = (word >> 10) & 31;
        let c3 = (word >> 15) & 1;
        d[i * 4] = as8((c0 << 3) | (c0 >> 2));
        d[i * 4 + 1] = as8((c1 << 3) | (c1 >> 2));
        d[i * 4 + 2] = as8((c2 << 3) | (c2 >> 2));
        d[i * 4 + 3] = as8(c3 * 255);
    }
}

fn pack_1555(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            ((u32::from(a[i * 4]) >> 3) << 0)
                | ((u32::from(a[i * 4 + 1]) >> 3) << 5)
                | ((u32::from(a[i * 4 + 2]) >> 3) << 10)
                | ((u32::from(a[i * 4 + 3]) >> 7) << 15),
        );
    }
}

fn unpack_4444(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let word = u32::from(a[i]);
        let c0 = (word >> 0) & 15;
        let c1 = (word >> 4) & 15;
        let c2 = (word >> 8) & 15;
        let c3 = (word >> 12) & 15;
        d[i * 4] = as8((c0 << 4) | (c0 >> 0));
        d[i * 4 + 1] = as8((c1 << 4) | (c1 >> 0));
        d[i * 4 + 2] = as8((c2 << 4) | (c2 >> 0));
        d[i * 4 + 3] = as8((c3 << 4) | (c3 >> 0));
    }
}

fn pack_4444(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            ((u32::from(a[i * 4]) >> 4) << 0)
                | ((u32::from(a[i * 4 + 1]) >> 4) << 4)
                | ((u32::from(a[i * 4 + 2]) >> 4) << 8)
                | ((u32::from(a[i * 4 + 3]) >> 4) << 12),
        );
    }
}

fn expand_channels(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 4] = small(a[i * 4]) * 257;
        d[i * 4 + 1] = small(a[i * 4 + 1]) * 257;
        d[i * 4 + 2] = small(a[i * 4 + 2]) * 257;
        d[i * 4 + 3] = small(a[i * 4 + 3]) * 257;
    }
}

fn reduce_channels(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = as8(u32::from(a[i * 4]) >> 8);
        d[i * 4 + 1] = as8(u32::from(a[i * 4 + 1]) >> 8);
        d[i * 4 + 2] = as8(u32::from(a[i * 4 + 2]) >> 8);
        d[i * 4 + 3] = as8(u32::from(a[i * 4 + 3]) >> 8);
    }
}

fn unpack_1010102(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = as8((a[i] >> 2) & 255);
        d[i * 4 + 1] = as8((a[i] >> 12) & 255);
        d[i * 4 + 2] = as8((a[i] >> 22) & 255);
        d[i * 4 + 3] = as8((a[i] >> 30) * 85);
    }
}

fn pack_1010102(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let c0 = u32::from(a[i * 4]);
        let c1 = u32::from(a[i * 4 + 1]);
        let c2 = u32::from(a[i * 4 + 2]);
        let c3 = u32::from(a[i * 4 + 3]);
        d[i] = (((c0 << 2) | (c0 >> 6)) << 0)
            | (((c1 << 2) | (c1 >> 6)) << 10)
            | (((c2 << 2) | (c2 >> 6)) << 20)
            | ((c3 >> 6) << 30);
    }
}

fn expand_channels_swap(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 4] = small(a[i * 4 + 2]) * 257;
        d[i * 4 + 1] = small(a[i * 4 + 1]) * 257;
        d[i * 4 + 2] = small(a[i * 4]) * 257;
        d[i * 4 + 3] = small(a[i * 4 + 3]) * 257;
    }
}

fn reduce_channels_swap(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = as8(u32::from(a[i * 4 + 2]) >> 8);
        d[i * 4 + 1] = as8(u32::from(a[i * 4 + 1]) >> 8);
        d[i * 4 + 2] = as8(u32::from(a[i * 4]) >> 8);
        d[i * 4 + 3] = as8(u32::from(a[i * 4 + 3]) >> 8);
    }
}

fn unpack_1010102_swap(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = as8((a[i] >> 22) & 255);
        d[i * 4 + 1] = as8((a[i] >> 12) & 255);
        d[i * 4 + 2] = as8((a[i] >> 2) & 255);
        d[i * 4 + 3] = as8((a[i] >> 30) * 85);
    }
}

fn pack_1010102_swap(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let c0 = u32::from(a[i * 4 + 2]);
        let c1 = u32::from(a[i * 4 + 1]);
        let c2 = u32::from(a[i * 4]);
        let c3 = u32::from(a[i * 4 + 3]);
        d[i] = (((c0 << 2) | (c0 >> 6)) << 0)
            | (((c1 << 2) | (c1 >> 6)) << 10)
            | (((c2 << 2) | (c2 >> 6)) << 20)
            | ((c3 >> 6) << 30);
    }
}

fn swap_10bit(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = (x & 0xc00ffc00) | ((x & 1023) << 20) | ((x >> 20) & 1023);
    }
}

fn split_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2];
        d[i + n] = a[i * 2 + 1];
    }
}

fn merge_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[i + n];
    }
}

fn split_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 3];
        d[i + n] = a[i * 3 + 1];
        d[i + n * 2] = a[i * 3 + 2];
    }
}

fn merge_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i];
        d[i * 3 + 1] = a[i + n];
        d[i * 3 + 2] = a[i + n * 2];
    }
}

fn split_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 2];
        d[i + n] = a[i * 4 + 1];
        d[i + n * 2] = a[i * 4];
        d[i + n * 3] = a[i * 4 + 3];
    }
}

fn merge_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i + n * 2];
        d[i * 4 + 1] = a[i + n];
        d[i * 4 + 2] = a[i];
        d[i * 4 + 3] = a[i + n * 3];
    }
}

fn split_xrgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 2];
        d[i + n] = a[i * 4 + 1];
        d[i + n * 2] = a[i * 4];
    }
}

fn merge_xrgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i + n * 2];
        d[i * 4 + 1] = a[i + n];
        d[i * 4 + 2] = a[i];
        d[i * 4 + 3] = 255;
    }
}

fn split_high10(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2] >> 6;
        d[n + i] = a[i * 2 + 1] >> 6;
    }
}

fn merge_high10(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 2] = (a[i] & 1023) << 6;
        d[i * 2 + 1] = (a[n + i] & 1023) << 6;
    }
}

fn merge_xr64(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let v0 = u32::from(a[n * 0 + i]);
        let c0 = if v0 > 1023 { 1023 } else { v0 };
        let v1 = u32::from(a[n + i]);
        let c1 = if v1 > 1023 { 1023 } else { v1 };
        let v2 = u32::from(a[n * 2 + i]);
        let c2 = if v2 > 1023 { 1023 } else { v2 };
        d[i * 4] = as16(c2 << 6);
        d[i * 4 + 1] = as16(c1 << 6);
        d[i * 4 + 2] = as16(c0 << 6);
        d[i * 4 + 3] = 65535;
    }
}

fn merge_ar64(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let v0 = u32::from(a[n * 0 + i]);
        let c0 = if v0 > 1023 { 1023 } else { v0 };
        let v1 = u32::from(a[n + i]);
        let c1 = if v1 > 1023 { 1023 } else { v1 };
        let v2 = u32::from(a[n * 2 + i]);
        let c2 = if v2 > 1023 { 1023 } else { v2 };
        let v3 = u32::from(a[n * 3 + i]);
        let c3 = if v3 > 1023 { 1023 } else { v3 };
        d[i * 4] = as16(c2 << 6);
        d[i * 4 + 1] = as16(c1 << 6);
        d[i * 4 + 2] = as16(c0 << 6);
        d[i * 4 + 3] = as16(c3 << 6);
    }
}

fn merge_xrgb16to8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let v0 = u32::from(a[n * 0 + i]);
        let c0 = if v0 > 1023 { 1023 } else { v0 };
        let v1 = u32::from(a[n + i]);
        let c1 = if v1 > 1023 { 1023 } else { v1 };
        let v2 = u32::from(a[n * 2 + i]);
        let c2 = if v2 > 1023 { 1023 } else { v2 };
        d[i * 4] = as8(c2 >> 2);
        d[i * 4 + 1] = as8(c1 >> 2);
        d[i * 4 + 2] = as8(c0 >> 2);
        d[i * 4 + 3] = 255;
    }
}

fn merge_argb16to8(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let v0 = u32::from(a[n * 0 + i]);
        let c0 = if v0 > 1023 { 1023 } else { v0 };
        let v1 = u32::from(a[n + i]);
        let c1 = if v1 > 1023 { 1023 } else { v1 };
        let v2 = u32::from(a[n * 2 + i]);
        let c2 = if v2 > 1023 { 1023 } else { v2 };
        let v3 = u32::from(a[n * 3 + i]);
        let c3 = if v3 > 1023 { 1023 } else { v3 };
        d[i * 4] = as8(c2 >> 2);
        d[i * 4 + 1] = as8(c1 >> 2);
        d[i * 4 + 2] = as8(c0 >> 2);
        d[i * 4 + 3] = as8(c3 >> 2);
    }
}

fn merge_xr30(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let v0 = u32::from(a[n * 0 + i]);
        let c0 = if v0 > 1023 { 1023 } else { v0 };
        let v1 = u32::from(a[n + i]);
        let c1 = if v1 > 1023 { 1023 } else { v1 };
        let v2 = u32::from(a[n * 2 + i]);
        let c2 = if v2 > 1023 { 1023 } else { v2 };
        d[i] = c2 | (c1 << 10) | (c0 << 20) | 0xc0000000;
    }
}

fn copy_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i];
    }
}

fn detile_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for j in 0usize..16 {
            d[i * 16 + j] = a[i * 64 + j];
        }
    }
}

fn copy_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i];
    }
}

fn detile_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for j in 0usize..16 {
            d[i * 16 + j] = a[i * 64 + j];
        }
    }
}

fn mirror_1_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = n - 1 - i;
        d[i] = a[x];
    }
}

fn mirror_1_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = n - 1 - i;
        d[i] = a[x];
    }
}

fn mirror_2_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = (n - 1 - i) * 2;
        d[i * 2] = a[x];
        d[i * 2 + 1] = a[x + 1];
    }
}

fn mirror_4_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = (n - 1 - i) * 4;
        d[i * 4] = a[x];
        d[i * 4 + 1] = a[x + 1];
        d[i * 4 + 2] = a[x + 2];
        d[i * 4 + 3] = a[x + 3];
    }
}

fn mirror_3_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = (n - 1 - i) * 3;
        d[i * 3] = a[x];
        d[i * 3 + 1] = a[x + 1];
        d[i * 3 + 2] = a[x + 2];
    }
}

fn reverse_split(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = (n - 1 - i) * 2;
        d[i] = a[x];
        d[n + i] = a[x + 1];
    }
}

fn detile_split(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for j in 0usize..8 {
            let x = i * 64 + j * 2;
            d[i * 8 + j] = a[x];
            d[(n + i) * 8 + j] = a[x + 1];
        }
    }
}

fn detile_interleave(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for j in 0usize..16 {
            let x = i * 64 + j;
            let y = i * 32 + j * 2;
            d[y] = a[x];
            d[y + 1] = a[n * 64 + x];
        }
    }
}

fn unpack_tile(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for j in 0usize..4 {
            for lane in 0usize..16 {
                let x = j * 16 + lane;
                let hi = u32::from(a[i * 80 + 16 + x]);
                let lo = (u32::from(a[i * 80 + lane]) >> (j * 2)) & 3;
                d[i * 64 + x] = as16((hi << 8) | (lo << 6) | (hi >> 2));
            }
        }
    }
}

fn fill_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[0];
    }
}

fn fill_u32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[0];
    }
}

fn multiply_low(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) * 64);
    }
}

fn multiply_high(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) * 1024) >> 16);
    }
}

fn clamp_depth(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = clip(u32::from(a[i]) >> 4);
    }
}

fn high_byte(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) >> 8);
    }
}

fn replicate_10(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) * 257) >> 6);
    }
}

fn video_range(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(((u32::from(a[i]) * 219) >> 8) + 16);
    }
}

fn or_pixel(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] | 0x80010100;
    }
}

fn interleave_yuy2(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i * 2];
        d[i * 4 + 1] = a[n * 2 + i];
        d[i * 4 + 2] = a[i * 2 + 1];
        d[i * 4 + 3] = a[n * 3 + i];
    }
}

fn chroma_yuy2(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4 + 1];
        d[n + i] = a[i * 4 + 3];
    }
}

fn chroma_yuy2_mean(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i * 4 + 1]) + u32::from(a[n * 4 + i * 4 + 1]) + 1) >> 1);
        d[n + i] = as8((u32::from(a[i * 4 + 3]) + u32::from(a[n * 4 + i * 4 + 3]) + 1) >> 1);
    }
}

fn chroma_pairs(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as8((u32::from(a[i * 4 + 1]) + u32::from(a[n * 4 + i * 4 + 1]) + 1) >> 1);
        d[i * 2 + 1] = as8((u32::from(a[i * 4 + 3]) + u32::from(a[n * 4 + i * 4 + 3]) + 1) >> 1);
    }
}

fn interleave_uyvy(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[n * 2 + i];
        d[i * 4 + 1] = a[i * 2];
        d[i * 4 + 2] = a[n * 3 + i];
        d[i * 4 + 3] = a[i * 2 + 1];
    }
}

fn chroma_uyvy(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4];
        d[n + i] = a[i * 4 + 2];
    }
}

fn chroma_uyvy_mean(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i * 4]) + u32::from(a[n * 4 + i * 4]) + 1) >> 1);
        d[n + i] = as8((u32::from(a[i * 4 + 2]) + u32::from(a[n * 4 + i * 4 + 2]) + 1) >> 1);
    }
}

fn chroma_box_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as8((u32::from(a[i * 8 + 1])
            + u32::from(a[i * 8 + 5])
            + u32::from(a[n * 8 + i * 8 + 1])
            + u32::from(a[n * 8 + i * 8 + 5])
            + 2)
            >> 2);
        d[i * 2 + 1] = as8((u32::from(a[i * 8])
            + u32::from(a[i * 8 + 4])
            + u32::from(a[n * 8 + i * 8])
            + u32::from(a[n * 8 + i * 8 + 4])
            + 2)
            >> 2);
    }
}

fn chroma_box_vu(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as8((u32::from(a[i * 8])
            + u32::from(a[i * 8 + 4])
            + u32::from(a[n * 8 + i * 8])
            + u32::from(a[n * 8 + i * 8 + 4])
            + 2)
            >> 2);
        d[i * 2 + 1] = as8((u32::from(a[i * 8 + 1])
            + u32::from(a[i * 8 + 5])
            + u32::from(a[n * 8 + i * 8 + 1])
            + u32::from(a[n * 8 + i * 8 + 5])
            + 2)
            >> 2);
    }
}

fn expand_chroma(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 6] = a[n * 2 + i * 2];
        d[i * 6 + 1] = a[n * 2 + i * 2 + 1];
        d[i * 6 + 2] = a[i * 2];
        d[i * 6 + 3] = a[n * 2 + i * 2];
        d[i * 6 + 4] = a[n * 2 + i * 2 + 1];
        d[i * 6 + 5] = a[i * 2 + 1];
    }
}

fn argb_to_y(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = u32::from(a[i * 4]);
        let g = u32::from(a[i * 4 + 1]);
        let r = u32::from(a[i * 4 + 2]);
        d[i] = as8((25 * b + 129 * g + 66 * r + 4224) >> 8);
    }
}

fn argb_to_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = (u32::from(a[i * 8])
            + u32::from(a[i * 8 + 4])
            + u32::from(a[n * 8 + i * 8])
            + u32::from(a[n * 8 + i * 8 + 4])
            + 2)
            >> 2;
        let g = (u32::from(a[i * 8 + 1])
            + u32::from(a[i * 8 + 5])
            + u32::from(a[n * 8 + i * 8 + 1])
            + u32::from(a[n * 8 + i * 8 + 5])
            + 2)
            >> 2;
        let r = (u32::from(a[i * 8 + 2])
            + u32::from(a[i * 8 + 6])
            + u32::from(a[n * 8 + i * 8 + 2])
            + u32::from(a[n * 8 + i * 8 + 6])
            + 2)
            >> 2;
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn argb_to_uv444(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = u32::from(a[i * 4]);
        let g = u32::from(a[i * 4 + 1]);
        let r = u32::from(a[i * 4 + 2]);
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn rgb_to_y(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = u32::from(a[i * 3]);
        let g = u32::from(a[i * 3 + 1]);
        let r = u32::from(a[i * 3 + 2]);
        d[i] = as8((25 * b + 129 * g + 66 * r + 4224) >> 8);
    }
}

fn rgb_to_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = (u32::from(a[i * 6])
            + u32::from(a[i * 6 + 3])
            + u32::from(a[n * 6 + i * 6])
            + u32::from(a[n * 6 + i * 6 + 3])
            + 2)
            >> 2;
        let g = (u32::from(a[i * 6 + 1])
            + u32::from(a[i * 6 + 4])
            + u32::from(a[n * 6 + i * 6 + 1])
            + u32::from(a[n * 6 + i * 6 + 4])
            + 2)
            >> 2;
        let r = (u32::from(a[i * 6 + 2])
            + u32::from(a[i * 6 + 5])
            + u32::from(a[n * 6 + i * 6 + 2])
            + u32::from(a[n * 6 + i * 6 + 5])
            + 2)
            >> 2;
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn rgb_to_uv444(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = u32::from(a[i * 3]);
        let g = u32::from(a[i * 3 + 1]);
        let r = u32::from(a[i * 3 + 2]);
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn rgb565_to_y(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b00 = (u32::from(a[i]) >> 0) & 31;
        let b = (b00 << 3) | (b00 >> 2);
        let g00 = (u32::from(a[i]) >> 5) & 63;
        let g = (g00 << 2) | (g00 >> 4);
        let r00 = (u32::from(a[i]) >> 11) & 31;
        let r = (r00 << 3) | (r00 >> 2);
        d[i] = as8((25 * b + 129 * g + 66 * r + 4224) >> 8);
    }
}

fn rgb565_to_uv(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b00 = (u32::from(a[i * 2]) >> 0) & 31;
        let b01 = (u32::from(a[i * 2 + 1]) >> 0) & 31;
        let b10 = (u32::from(a[n * 2 + i * 2]) >> 0) & 31;
        let b11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 0) & 31;
        let b = (((b00 << 3) | (b00 >> 2))
            + ((b01 << 3) | (b01 >> 2))
            + ((b10 << 3) | (b10 >> 2))
            + ((b11 << 3) | (b11 >> 2))
            + 2)
            >> 2;
        let g00 = (u32::from(a[i * 2]) >> 5) & 63;
        let g01 = (u32::from(a[i * 2 + 1]) >> 5) & 63;
        let g10 = (u32::from(a[n * 2 + i * 2]) >> 5) & 63;
        let g11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 5) & 63;
        let g = (((g00 << 2) | (g00 >> 4))
            + ((g01 << 2) | (g01 >> 4))
            + ((g10 << 2) | (g10 >> 4))
            + ((g11 << 2) | (g11 >> 4))
            + 2)
            >> 2;
        let r00 = (u32::from(a[i * 2]) >> 11) & 31;
        let r01 = (u32::from(a[i * 2 + 1]) >> 11) & 31;
        let r10 = (u32::from(a[n * 2 + i * 2]) >> 11) & 31;
        let r11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 11) & 31;
        let r = (((r00 << 3) | (r00 >> 2))
            + ((r01 << 3) | (r01 >> 2))
            + ((r10 << 3) | (r10 >> 2))
            + ((r11 << 3) | (r11 >> 2))
            + 2)
            >> 2;
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn argb1555_to_y(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b00 = (u32::from(a[i]) >> 0) & 31;
        let b = (b00 << 3) | (b00 >> 2);
        let g00 = (u32::from(a[i]) >> 5) & 31;
        let g = (g00 << 3) | (g00 >> 2);
        let r00 = (u32::from(a[i]) >> 10) & 31;
        let r = (r00 << 3) | (r00 >> 2);
        d[i] = as8((25 * b + 129 * g + 66 * r + 4224) >> 8);
    }
}

fn argb1555_to_uv(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b00 = (u32::from(a[i * 2]) >> 0) & 31;
        let b01 = (u32::from(a[i * 2 + 1]) >> 0) & 31;
        let b10 = (u32::from(a[n * 2 + i * 2]) >> 0) & 31;
        let b11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 0) & 31;
        let b = (((b00 << 3) | (b00 >> 2))
            + ((b01 << 3) | (b01 >> 2))
            + ((b10 << 3) | (b10 >> 2))
            + ((b11 << 3) | (b11 >> 2))
            + 2)
            >> 2;
        let g00 = (u32::from(a[i * 2]) >> 5) & 31;
        let g01 = (u32::from(a[i * 2 + 1]) >> 5) & 31;
        let g10 = (u32::from(a[n * 2 + i * 2]) >> 5) & 31;
        let g11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 5) & 31;
        let g = (((g00 << 3) | (g00 >> 2))
            + ((g01 << 3) | (g01 >> 2))
            + ((g10 << 3) | (g10 >> 2))
            + ((g11 << 3) | (g11 >> 2))
            + 2)
            >> 2;
        let r00 = (u32::from(a[i * 2]) >> 10) & 31;
        let r01 = (u32::from(a[i * 2 + 1]) >> 10) & 31;
        let r10 = (u32::from(a[n * 2 + i * 2]) >> 10) & 31;
        let r11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 10) & 31;
        let r = (((r00 << 3) | (r00 >> 2))
            + ((r01 << 3) | (r01 >> 2))
            + ((r10 << 3) | (r10 >> 2))
            + ((r11 << 3) | (r11 >> 2))
            + 2)
            >> 2;
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn argb4444_to_y(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b00 = (u32::from(a[i]) >> 0) & 15;
        let b = (b00 << 4) | (b00 >> 0);
        let g00 = (u32::from(a[i]) >> 4) & 15;
        let g = (g00 << 4) | (g00 >> 0);
        let r00 = (u32::from(a[i]) >> 8) & 15;
        let r = (r00 << 4) | (r00 >> 0);
        d[i] = as8((25 * b + 129 * g + 66 * r + 4224) >> 8);
    }
}

fn argb4444_to_uv(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b00 = (u32::from(a[i * 2]) >> 0) & 15;
        let b01 = (u32::from(a[i * 2 + 1]) >> 0) & 15;
        let b10 = (u32::from(a[n * 2 + i * 2]) >> 0) & 15;
        let b11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 0) & 15;
        let b = (((b00 << 4) | (b00 >> 0))
            + ((b01 << 4) | (b01 >> 0))
            + ((b10 << 4) | (b10 >> 0))
            + ((b11 << 4) | (b11 >> 0))
            + 2)
            >> 2;
        let g00 = (u32::from(a[i * 2]) >> 4) & 15;
        let g01 = (u32::from(a[i * 2 + 1]) >> 4) & 15;
        let g10 = (u32::from(a[n * 2 + i * 2]) >> 4) & 15;
        let g11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 4) & 15;
        let g = (((g00 << 4) | (g00 >> 0))
            + ((g01 << 4) | (g01 >> 0))
            + ((g10 << 4) | (g10 >> 0))
            + ((g11 << 4) | (g11 >> 0))
            + 2)
            >> 2;
        let r00 = (u32::from(a[i * 2]) >> 8) & 15;
        let r01 = (u32::from(a[i * 2 + 1]) >> 8) & 15;
        let r10 = (u32::from(a[n * 2 + i * 2]) >> 8) & 15;
        let r11 = (u32::from(a[n * 2 + i * 2 + 1]) >> 8) & 15;
        let r = (((r00 << 4) | (r00 >> 0))
            + ((r01 << 4) | (r01 >> 0))
            + ((r10 << 4) | (r10 >> 0))
            + ((r11 << 4) | (r11 >> 0))
            + 2)
            >> 2;
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn i444_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn i444_to_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 3] = byte(b >> 6);
        d[i * 3 + 1] = byte(g >> 6);
        d[i * 3 + 2] = byte(r >> 6);
    }
}

fn i422_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn i210_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2]) >> 2) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn i410_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i]) >> 2) - 128;
        let v = signed(u32::from(a[n * 2 + i]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn i210_alpha_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2]) >> 2) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = as8(u32::from(a[n * 2 + i]) >> 2);
    }
}

fn i410_alpha_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i]) >> 2) - 128;
        let v = signed(u32::from(a[n * 2 + i]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = as8(u32::from(a[n * 3 + i]) >> 2);
    }
}

fn i212_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 4) | (luma >> 8)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2]) >> 4) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2]) >> 4) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn i210_to_ar30(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2]) >> 2) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = ten(b >> 4) | (ten(g >> 4) << 10) | (ten(r >> 4) << 20) | 0xc0000000;
    }
}

fn i210_to_ab4h(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1192;
        let u = signed(u32::from(a[n + i / 2]) >> 2) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = half_channel(r);
        d[i * 4 + 1] = half_channel(g);
        d[i * 4 + 2] = half_channel(b);
        d[i * 4 + 3] = 15360;
    }
}

fn i212_to_ar30(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 4) | (luma >> 8)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2]) >> 4) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2]) >> 4) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = ten(b >> 4) | (ten(g >> 4) << 10) | (ten(r >> 4) << 20) | 0xc0000000;
    }
}

fn i410_to_ar30(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((((luma << 6) | (luma >> 4)) * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i]) >> 2) - 128;
        let v = signed(u32::from(a[n * 2 + i]) >> 2) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = ten(b >> 4) | (ten(g >> 4) << 10) | (ten(r >> 4) << 20) | 0xc0000000;
    }
}

fn p210_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2]) >> 8) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2 + 1]) >> 8) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn p410_to_argb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i * 2]) >> 8) - 128;
        let v = signed(u32::from(a[n + i * 2 + 1]) >> 8) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn p210_to_ar30(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2]) >> 8) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2 + 1]) >> 8) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = ten(b >> 4) | (ten(g >> 4) << 10) | (ten(r >> 4) << 20) | 0xc0000000;
    }
}

fn p410_to_ar30(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i * 2]) >> 8) - 128;
        let v = signed(u32::from(a[n + i * 2 + 1]) >> 8) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = ten(b >> 4) | (ten(g >> 4) << 10) | (ten(r >> 4) << 20) | 0xc0000000;
    }
}

fn i422_to_ar30(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1184;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = ten(b >> 4) | (ten(g >> 4) << 10) | (ten(r >> 4) << 20) | 0xc0000000;
    }
}

fn i444_alpha_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = as8(u32::from(a[n * 3 + i]) >> 0);
    }
}

fn i422_alpha_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = as8(u32::from(a[n * 2 + i]) >> 0);
    }
}

fn i422_to_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 3] = byte(b >> 6);
        d[i * 3 + 1] = byte(g >> 6);
        d[i * 3 + 2] = byte(r >> 6);
    }
}

fn i422_to_argb4444(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = as16(
            ((widen8(byte(b >> 6)) >> 4) << 0)
                | ((widen8(byte(g >> 6)) >> 4) << 4)
                | ((widen8(byte(r >> 6)) >> 4) << 8)
                | 0xf000,
        );
    }
}

fn i422_to_argb1555(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = as16(
            ((widen8(byte(b >> 6)) >> 3) << 0)
                | ((widen8(byte(g >> 6)) >> 3) << 5)
                | ((widen8(byte(r >> 6)) >> 3) << 10)
                | 0x8000,
        );
    }
}

fn i422_to_rgb565(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = as16(
            ((widen8(byte(b >> 6)) >> 3) << 0)
                | ((widen8(byte(g >> 6)) >> 2) << 5)
                | ((widen8(byte(r >> 6)) >> 3) << 11),
        );
    }
}

fn nv12_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2])) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2 + 1])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn nv21_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2 + 1])) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn nv12_to_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2])) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2 + 1])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 3] = byte(b >> 6);
        d[i * 3 + 1] = byte(g >> 6);
        d[i * 3 + 2] = byte(r >> 6);
    }
}

fn nv21_to_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2 + 1])) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 3] = byte(b >> 6);
        d[i * 3 + 1] = byte(g >> 6);
        d[i * 3 + 2] = byte(r >> 6);
    }
}

fn nv12_to_rgb565(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + (i / 2) * 2])) - 128;
        let v = signed(u32::from(a[n + (i / 2) * 2 + 1])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i] = as16(
            ((widen8(byte(b >> 6)) >> 3) << 0)
                | ((widen8(byte(g >> 6)) >> 2) << 5)
                | ((widen8(byte(r >> 6)) >> 3) << 11),
        );
    }
}

fn yuy2_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[2 * i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[(i / 2) * 4 + 1])) - 128;
        let v = signed(u32::from(a[(i / 2) * 4 + 3])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn uyvy_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[2 * i + 1]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[(i / 2) * 4])) - 128;
        let v = signed(u32::from(a[(i / 2) * 4 + 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = byte(b >> 6);
        d[i * 4 + 1] = byte(g >> 6);
        d[i * 4 + 2] = byte(r >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn i422_to_rgba(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        let u = signed(u32::from(a[n + i / 2])) - 128;
        let v = signed(u32::from(a[n + n / 2 + i / 2])) - 128;
        let b = y + u * 128;
        let g = y - u * 25 - v * 52;
        let r = y + v * 102;
        d[i * 4] = 255;
        d[i * 4 + 1] = byte(b >> 6);
        d[i * 4 + 2] = byte(g >> 6);
        d[i * 4 + 3] = byte(r >> 6);
    }
}

fn i400_to_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let luma = u32::from(a[i]);
        let y = signed((luma * 257 * 18997) >> 16) - 1160;
        d[i * 4] = byte(y >> 6);
        d[i * 4 + 1] = byte(y >> 6);
        d[i * 4 + 2] = byte(y >> 6);
        d[i * 4 + 3] = 255;
    }
}

fn add_channels(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = u8::saturating_add(a[i], a[n + i]);
    }
}

fn subtract_channels(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = u8::saturating_sub(a[i], a[n + i]);
    }
}

fn multiply_channels(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * u32::from(a[n + i]) + 128) >> 8);
    }
}

fn edge_x(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let d0 = signed(u32::from(a[i])) - signed(u32::from(a[i + 2]));
        let d1 = signed(u32::from(a[i + 1 * (n + 2)])) - signed(u32::from(a[i + 1 * (n + 2) + 2]));
        let d2 = signed(u32::from(a[i + 2 * (n + 2)])) - signed(u32::from(a[i + 2 * (n + 2) + 2]));
        d[i] = byte(i32::abs(d0 + d1 * 2 + d2));
    }
}

fn edge_y(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let d0 = signed(u32::from(a[i])) - signed(u32::from(a[i + 0 + 1 * (n + 2)]));
        let d1 = signed(u32::from(a[i + 1])) - signed(u32::from(a[i + 1 + 1 * (n + 2)]));
        let d2 = signed(u32::from(a[i + 2])) - signed(u32::from(a[i + 2 + 1 * (n + 2)]));
        d[i] = byte(i32::abs(d0 + d1 * 2 + d2));
    }
}

fn gradient_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let e = u8::saturating_add(a[i], a[n + i]);
        d[i * 4] = e;
        d[i * 4 + 1] = e;
        d[i * 4 + 2] = e;
        d[i * 4 + 3] = 255;
    }
}

fn gradient_xy(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let e = u8::saturating_add(a[i], a[n + i]);
        d[i * 4] = a[n + i];
        d[i * 4 + 1] = e;
        d[i * 4 + 2] = a[i];
        d[i * 4 + 3] = 255;
    }
}

fn gradient_plane(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let e = u8::saturating_add(a[i], a[n + i]);
        d[i] = e;
    }
}

fn luminance(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let y: u8 = as8((29 * b + 150 * g + 77 * r + 128) >> 8);
        d[i * 4] = y;
        d[i * 4 + 1] = y;
        d[i * 4 + 2] = y;
        d[i * 4 + 3] = a[x + 3];
    }
}

fn sepia(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        d[i * 4] = as8((17 * b + 68 * g + 35 * r) >> 7);
        d[i * 4 + 1] = clip((22 * b + 88 * g + 45 * r) >> 7);
        d[i * 4 + 2] = clip((24 * b + 98 * g + 50 * r) >> 7);
        d[i * 4 + 3] = a[x + 3];
    }
}

fn quantize_channels(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        d[i * 4] = as8(((b * 4096) >> 16) * 16 + 8);
        d[i * 4 + 1] = as8(((g * 4096) >> 16) * 16 + 8);
        d[i * 4 + 2] = as8(((r * 4096) >> 16) * 16 + 8);
        d[i * 4 + 3] = a[x + 3];
    }
}

fn shade(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let opacity = u32::from(a[x + 3]);
        d[i * 4] = as8((b * 257 * 10023) >> 24);
        d[i * 4 + 1] = as8((g * 257 * 28013) >> 24);
        d[i * 4 + 2] = as8((r * 257 * 48059) >> 24);
        d[i * 4 + 3] = as8((opacity * 257 * 56540) >> 24);
    }
}

fn color_matrix(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let opacity = u32::from(a[x + 3]);
        d[i * 4] = clip((42 * b + 14 * g + 9 * r + 3 * opacity) >> 6);
        d[i * 4 + 1] = clip((18 * b + 28 * g + 21 * r + 5 * opacity) >> 6);
        d[i * 4 + 2] = clip((21 * b + 19 * g + 24 * r + 7 * opacity) >> 6);
        d[i * 4 + 3] = clip((4 * b + 7 * g + 3 * r + 56 * opacity) >> 6);
    }
}

fn map_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[n * 4 + index8(a[i * 4]) * 4];
        d[i * 4 + 1] = a[n * 4 + index8(a[i * 4 + 1]) * 4 + 1];
        d[i * 4 + 2] = a[n * 4 + index8(a[i * 4 + 2]) * 4 + 2];
        d[i * 4 + 3] = a[i * 4 + 3];
    }
}

fn map_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[n * 4 + index8(a[i * 4]) * 4];
        d[i * 4 + 1] = a[n * 4 + index8(a[i * 4 + 1]) * 4 + 1];
        d[i * 4 + 2] = a[n * 4 + index8(a[i * 4 + 2]) * 4 + 2];
        d[i * 4 + 3] = a[n * 4 + index8(a[i * 4 + 3]) * 4 + 3];
    }
}

fn map_luma(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let base = n * 4 + index32((15 * b + 75 * g + 38 * r) & 32512);
        d[i * 4] = a[base + index32(b)];
        d[i * 4 + 1] = a[base + index32(g)];
        d[i * 4 + 2] = a[base + index32(r)];
        d[i * 4 + 3] = a[x + 3];
    }
}

fn premultiply(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let opacity = u32::from(a[x + 3]);
        d[i * 4] = as8((b * opacity + 255) >> 8);
        d[i * 4 + 1] = as8((g * opacity + 255) >> 8);
        d[i * 4 + 2] = as8((r * opacity + 255) >> 8);
        d[i * 4 + 3] = a[x + 3];
    }
}

fn unpremultiply(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let entry = n * 4 + 2 * index8(a[x + 3]);
        let factor = u32::from(a[entry]) | (u32::from(a[entry + 1]) << 8);
        d[i * 4] = clip((b * 257 * factor) >> 16);
        d[i * 4 + 1] = clip((g * 257 * factor) >> 16);
        d[i * 4 + 2] = clip((r * 257 * factor) >> 16);
        d[i * 4 + 3] = a[x + 3];
    }
}

fn over_opaque(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let b = u32::from(a[x]);
        let g = u32::from(a[x + 1]);
        let r = u32::from(a[x + 2]);
        let inv = 256 - u32::from(a[x + 3]);
        d[i * 4] = clip(b + ((inv * u32::from(a[n * 4 + x])) >> 8));
        d[i * 4 + 1] = clip(g + ((inv * u32::from(a[n * 4 + x + 1])) >> 8));
        d[i * 4 + 2] = clip(r + ((inv * u32::from(a[n * 4 + x + 2])) >> 8));
        d[i * 4 + 3] = 255;
    }
}

fn blend_plane(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let weight = u32::from(a[2 * n + i]);
        d[i] = as8((weight * u32::from(a[i]) + (255 - weight) * u32::from(a[n + i]) + 255) >> 8);
    }
}

fn over_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = n * 4 + x;
        let front = u32::from(a[x + 3]);
        let back = u32::from(a[y + 3]);
        if back == 0 || front == 0 {
            let source = if back == 0 { x } else { y };
            for j in 0usize..4 {
                d[x + j] = a[source + j];
            }
        } else {
            let opacity = front + back - front * back / 255;
            let ratio = front * 255 / opacity;
            for j in 0usize..3 {
                d[x + j] =
                    as8((u32::from(a[x + j]) * ratio + u32::from(a[y + j]) * (255 - ratio)) / 255);
            }
            d[x + 3] = as8(opacity);
        }
    }
}

fn integral_row(a: &[u8], d: &mut [u32], n: usize) {
    let mut s0 = 0u32;
    let mut s1 = 0u32;
    let mut s2 = 0u32;
    let mut s3 = 0u32;
    for i in 0usize..n {
        s0 += u32::from(a[i * 4]);
        d[i * 4] = u32::wrapping_add(d[i * 4], s0);
        s1 += u32::from(a[i * 4 + 1]);
        d[i * 4 + 1] = u32::wrapping_add(d[i * 4 + 1], s1);
        s2 += u32::from(a[i * 4 + 2]);
        d[i * 4 + 2] = u32::wrapping_add(d[i * 4 + 2], s2);
        s3 += u32::from(a[i * 4 + 3]);
        d[i * 4 + 3] = u32::wrapping_add(d[i * 4 + 3], s3);
    }
}

fn integral_average(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let bottom = n + 4;
        let lower = a[bottom + i + 4] - a[bottom + i];
        let upper = a[i + 4] - a[i];
        d[i] = from_real(real(lower - upper) * 0.125f32);
    }
}

fn cubic_channels(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let v = real(u32::from(a[i]));
        let square = v * v;
        let cube = square * v;
        let value = 5.0f32 + 0.75f32 * v + 0.001953125f32 * square - 0.000003814697265625f32 * cube;
        d[i] = from_real(value);
    }
}

fn scale_half(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let value = real(u32::from(a[i])) * (1.0f32 / 65535.0f32);
        d[i] = as16(f32::to_bits(value * f32::from_bits(0x07800000)) >> 13);
    }
}

fn scale_float(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = real(u32::from(a[i])) * (1.0f32 / 255.0f32);
    }
}

fn gauss_vertical_float(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] =
            a[i] + a[i + n] * 4.0f32 + a[i + n * 2] * 6.0f32 + a[i + n * 3] * 4.0f32 + a[i + n * 4];
    }
}

fn gauss_vertical(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i])
            + u32::from(a[i + n]) * 4
            + u32::from(a[i + n * 2]) * 6
            + u32::from(a[i + n * 3]) * 4
            + u32::from(a[i + n * 4]);
    }
}

fn gauss_horizontal_float(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = (a[i] + a[i + 1] * 4.0f32 + a[i + 2] * 6.0f32 + a[i + 3] * 4.0f32 + a[i + 4])
            * 0.00390625f32;
    }
}

fn gauss_horizontal(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((a[i] + a[i + 1] * 4 + a[i + 2] * 6 + a[i + 3] * 4 + a[i + 4] + 128) >> 8);
    }
}

fn hamming(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        total += u8::count_ones(a[i] ^ a[n + i]);
    }
    d[0] = total;
}

fn squared_error(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let delta = signed(u32::from(a[i])) - signed(u32::from(a[n + i]));
        total += positive(delta * delta);
    }
    d[0] = total;
}

fn hash_33(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 5381u32;
    for i in 0usize..n {
        total = u32::wrapping_add(u32::wrapping_mul(total, 33), u32::from(a[i]));
    }
    d[0] = total;
}

fn alpha_position(a: &[u8], d: &mut [u32], n: usize) {
    d[0] = 0;
    for i in 0usize..n {
        if a[i * 4] != 255 {
            d[0] = 0x41524742;
            break;
        }
        if a[i * 4 + 3] != 255 {
            d[0] = 0x42475241;
            break;
        }
    }
}

fn tile_statistics(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut left = 0u32;
        let mut right = 0u32;
        let mut squares = 0u32;
        let mut cross = 0u32;
        for y in 0usize..4 {
            for x in 0usize..4 {
                let j = (y * n + i) * 4 + x;
                let p = u32::from(a[j]);
                let q = u32::from(a[16 * n + j]);
                left += p;
                right += q;
                squares += p * p + q * q;
                cross += p * q;
            }
        }
        d[i * 4] = left;
        d[i * 4 + 1] = right;
        d[i * 4 + 2] = squares;
        d[i * 4 + 3] = cross;
    }
}

fn window_similarity(a: &[u32], d: &mut [f32], n: usize) {
    let mut total = 0.0f32;
    let stride = (n + 1) * 4;
    let mut prior0 = a[0] + a[stride + 0];
    let mut prior1 = a[1] + a[stride + 1];
    let mut prior2 = a[2] + a[stride + 2];
    let mut prior3 = a[3] + a[stride + 3];
    for i in 0usize..n {
        let x = (i + 1) * 4;
        let next0 = a[x] + a[stride + x];
        let p = signed(prior0 + next0);
        prior0 = next0;
        let next1 = a[x + 1] + a[stride + x + 1];
        let q = signed(prior1 + next1);
        prior1 = next1;
        let next2 = a[x + 2] + a[stride + x + 2];
        let squares = signed(prior2 + next2);
        prior2 = next2;
        let next3 = a[x + 3] + a[stride + x + 3];
        let cross = signed(prior3 + next3);
        prior3 = next3;
        let twice = 2 * p * q;
        let norms = p * p + q * q;
        let num = as_float(twice + 26634) * as_float(cross * 128 - twice + 239708);
        let den = as_float(norms + 26634) * as_float(squares * 64 - norms + 239708);
        total += num / den;
    }
    d[0] = total;
}

fn bitmap_or_count(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] | a[n + i];
        d[i] = value;
        total += count64(value);
    }
    d[n] = total;
}

fn bitmap_or_size(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] | a[n + i];
        total += count64(value);
    }
    d[0] = total;
}

fn bitmap_or(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let value = a[i] | a[n + i];
        d[i] = value;
    }
}

fn bitmap_and_count(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] & a[n + i];
        d[i] = value;
        total += count64(value);
    }
    d[n] = total;
}

fn bitmap_and_size(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] & a[n + i];
        total += count64(value);
    }
    d[0] = total;
}

fn bitmap_and(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let value = a[i] & a[n + i];
        d[i] = value;
    }
}

fn bitmap_xor_count(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] ^ a[n + i];
        d[i] = value;
        total += count64(value);
    }
    d[n] = total;
}

fn bitmap_xor_size(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] ^ a[n + i];
        total += count64(value);
    }
    d[0] = total;
}

fn bitmap_xor(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let value = a[i] ^ a[n + i];
        d[i] = value;
    }
}

fn bitmap_andnot_count(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] & !a[n + i];
        d[i] = value;
        total += count64(value);
    }
    d[n] = total;
}

fn bitmap_andnot_size(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        let value = a[i] & !a[n + i];
        total += count64(value);
    }
    d[0] = total;
}

fn bitmap_andnot(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let value = a[i] & !a[n + i];
        d[i] = value;
    }
}

fn bitmap_size(a: &[u64], d: &mut [u64], n: usize) {
    let mut total = 0u64;
    for i in 0usize..n {
        total += count64(a[i]);
    }
    d[0] = total;
}

fn bitmap_runs_until(a: &[u64], d: &mut [u64], n: usize) {
    let mut count = 0u64;
    let mut last = 0u64;
    for block in 0usize..n / 8 {
        for j in 0usize..8 {
            let v = a[block * 8 + j];
            count += count64(v & !(shift_one(v) | last));
            last = v >> 63;
        }
        if count > 14000 {
            break;
        }
    }
    d[0] = count;
}

fn bitmap_runs(a: &[u64], d: &mut [u64], n: usize) {
    let mut count = 0u64;
    let mut last = 0u64;
    for block in 0usize..n / 8 {
        for j in 0usize..8 {
            let v = a[block * 8 + j];
            count += count64(v & !(shift_one(v) | last));
            last = v >> 63;
        }
    }
    d[0] = count;
}

fn bitmap_equal(a: &[u64], d: &mut [u32], n: usize) {
    d[0] = 1;
    for i in 0usize..n {
        if a[i] != a[n + i] {
            d[0] = 0;
            break;
        }
    }
}

fn bytes_equal(a: &[u8], d: &mut [u32], n: usize) {
    d[0] = 1;
    for i in 0usize..n {
        if a[i] != a[n + i] {
            d[0] = 0;
            break;
        }
    }
}

fn positions_u16(a: &[u64], d: &mut [u16], n: usize) {
    let mut cursor = 0usize;
    for i in 0usize..n {
        let mut bits = a[i];
        while bits != 0 {
            let pos = i * 64 + low_bit(bits);
            d[cursor] = pos as u16;
            cursor += 1;
            bits = bits & (bits - 1);
        }
    }
    d[65536] = cursor as u16;
}

fn positions_u32(a: &[u64], d: &mut [u32], n: usize) {
    let mut cursor = 0usize;
    for i in 0usize..n {
        let mut bits = a[i];
        while bits != 0 {
            let pos = i * 64 + low_bit(bits);
            d[cursor] = as_word(pos) + 65536;
            cursor += 1;
            bits = bits & (bits - 1);
        }
    }
    d[65536] = as_word(cursor);
}

fn positions_intersection(a: &[u64], d: &mut [u16], n: usize) {
    let mut cursor = 0usize;
    for i in 0usize..n {
        let mut bits = a[i] & a[n + i];
        while bits != 0 {
            let pos = i * 64 + low_bit(bits);
            d[cursor] = pos as u16;
            cursor += 1;
            bits = bits & (bits - 1);
        }
    }
    d[65536] = cursor as u16;
}

fn scatter_set(a: &[u16], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let index = usize::from(a[i]) >> 6;
        let mask = bit_mask(a[i]);
        let old = d[index];
        let updated = old | mask;
        d[index] = updated;
    }
}

fn scatter_set_count(a: &[u16], d: &mut [u64], n: usize) {
    let mut count = d[1024];
    for i in 0usize..n {
        let index = usize::from(a[i]) >> 6;
        let mask = bit_mask(a[i]);
        let old = d[index];
        let updated = old | mask;
        d[index] = updated;
        count = count + count64(updated & mask) - count64(old & mask);
    }
    d[1024] = count;
}

fn scatter_clear_count(a: &[u16], d: &mut [u64], n: usize) {
    let mut count = d[1024];
    for i in 0usize..n {
        let index = usize::from(a[i]) >> 6;
        let mask = bit_mask(a[i]);
        let old = d[index];
        let updated = old & !mask;
        d[index] = updated;
        count = count + count64(updated & mask) - count64(old & mask);
    }
    d[1024] = count;
}

fn scatter_flip(a: &[u16], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let index = usize::from(a[i]) >> 6;
        let mask = bit_mask(a[i]);
        let old = d[index];
        let updated = old ^ mask;
        d[index] = updated;
    }
}

fn scatter_flip_count(a: &[u16], d: &mut [u64], n: usize) {
    let mut count = d[1024];
    for i in 0usize..n {
        let index = usize::from(a[i]) >> 6;
        let mask = bit_mask(a[i]);
        let old = d[index];
        let updated = old ^ mask;
        d[index] = updated;
        count = count + count64(updated & mask) - count64(old & mask);
    }
    d[1024] = count;
}

fn sum_runs(a: &[u16], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        total += u32::from(a[i * 2 + 1]) + 1;
    }
    d[0] = total;
}

fn expand_runs(a: &[u16], d: &mut [u32], n: usize) {
    let mut cursor = 0usize;
    for i in 0usize..n {
        let start = u32::from(a[i * 2]) + 65536;
        let count = usize::from(a[i * 2 + 1]) + 1;
        for j in 0usize..count {
            d[cursor] = start + as_word(j);
            cursor += 1;
        }
    }
    d[n * 8] = as_word(cursor);
}

fn add_base(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i]) + 65536;
    }
}

fn array_runs_until(a: &[u16], d: &mut [u32], n: usize) {
    let mut count = 1u32;
    for block in 0usize..(n - 1) / 256 {
        for j in 0usize..256 {
            let x = block * 256 + j;
            if u32::from(a[x + 1]) != u32::from(a[x]) + 1 {
                count += 1;
            }
        }
        if count > 3400 {
            break;
        }
    }
    d[0] = count;
}

fn array_runs(a: &[u16], d: &mut [u32], n: usize) {
    let mut count = 1u32;
    for block in 0usize..(n - 1) / 256 {
        for j in 0usize..256 {
            let x = block * 256 + j;
            if u32::from(a[x + 1]) != u32::from(a[x]) + 1 {
                count += 1;
            }
        }
    }
    d[0] = count;
}

fn sorted_and(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    while left < n && right < n {
        let x = a[left];
        let y = a[n + right];
        if x < y {
            left += 1;
        } else if y < x {
            right += 1;
        } else {
            d[used] = x;
            used += 1;
            left += 1;
            right += 1;
        }
    }
    d[n * 2] = used as u16;
}

fn sorted_or(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    while left < n && right < n {
        let x = a[left];
        let y = a[n + right];
        if x < y {
            d[used] = x;
            used += 1;
            left += 1;
        } else if y < x {
            d[used] = y;
            used += 1;
            right += 1;
        } else {
            d[used] = x;
            used += 1;
            left += 1;
            right += 1;
        }
    }
    while left < n {
        d[used] = a[left];
        used += 1;
        left += 1;
    }
    while right < n {
        d[used] = a[n + right];
        used += 1;
        right += 1;
    }
    d[n * 2] = used as u16;
}

fn sorted_xor(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    while left < n && right < n {
        let x = a[left];
        let y = a[n + right];
        if x < y {
            d[used] = x;
            used += 1;
            left += 1;
        } else if y < x {
            d[used] = y;
            used += 1;
            right += 1;
        } else {
            left += 1;
            right += 1;
        }
    }
    while left < n {
        d[used] = a[left];
        used += 1;
        left += 1;
    }
    while right < n {
        d[used] = a[n + right];
        used += 1;
        right += 1;
    }
    d[n * 2] = used as u16;
}

fn sorted_subtract(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    while left < n && right < n {
        let x = a[left];
        let y = a[n + right];
        if x < y {
            d[used] = x;
            used += 1;
            left += 1;
        } else if y < x {
            right += 1;
        } else {
            left += 1;
            right += 1;
        }
    }
    while left < n {
        d[used] = a[left];
        used += 1;
        left += 1;
    }
    d[n * 2] = used as u16;
}

fn sorted_size(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    while left < n && right < n {
        let x = a[left];
        let y = a[n + right];
        if x < y {
            left += 1;
        } else if y < x {
            right += 1;
        } else {
            used += 1;
            left += 1;
            right += 1;
        }
    }
    d[0] = used as u16;
}

fn sorted_inplace(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    for i in 0usize..n {
        d[i] = a[i];
    }
    while left < n && right < n {
        let x = d[left];
        let y = a[n + right];
        if x < y {
            left += 1;
        } else if y < x {
            right += 1;
        } else {
            d[used] = x;
            used += 1;
            left += 1;
            right += 1;
        }
    }
    d[n * 2] = used as u16;
}

fn sorted_any(a: &[u16], d: &mut [u16], n: usize) {
    let mut left = 0usize;
    let mut right = 0usize;
    let mut used = 0usize;
    while left < n && right < n {
        let x = a[left];
        let y = a[n + right];
        if x < y {
            left += 1;
        } else if y < x {
            right += 1;
        } else {
            used += 1;
            break;
        }
    }
    d[0] = used as u16;
}

fn first(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        let j = i;
        if a[j] == 0xffffffff {
            d[0] = as_word(j);
            break;
        }
    }
}

fn last(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        let j = n - i - 1;
        if a[j] == 0xffffffff {
            d[0] = as_word(j);
            break;
        }
    }
}

fn first_if(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        let j = i;
        if a[j] > 0xffffff00 {
            d[0] = as_word(j);
            break;
        }
    }
}

fn last_if(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        let j = n - i - 1;
        if a[j] > 0xffffff00 {
            d[0] = as_word(j);
            break;
        }
    }
}

fn any_high(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = 0;
    for i in 0usize..n {
        let j = i;
        if a[j] > 0xffffff00 {
            d[0] = 1;
            break;
        }
    }
}

fn all_low(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = 1;
    for i in 0usize..n {
        let j = i;
        if a[j] > 0xffffff00 {
            d[0] = 0;
            break;
        }
    }
}

fn no_high(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = 1;
    for i in 0usize..n {
        let j = i;
        if a[j] > 0xffffff00 {
            d[0] = 0;
            break;
        }
    }
}

fn distinct_adjacent(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = 1;
    for i in 0usize..n {
        let j = i;
        if j > 0 && a[j] == a[j - 1] {
            d[0] = 0;
            break;
        }
    }
}

fn equal_ranges(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = 1;
    for i in 0usize..n {
        let j = i;
        if a[j] != a[n + j] {
            d[0] = 0;
            break;
        }
    }
}

fn first_difference(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        let j = i;
        if a[j] != a[n + j] {
            d[0] = as_word(j);
            break;
        }
    }
}

fn unrolled_search(a: &[u32], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n / 4 {
        let j = 4 * i;
        if a[j] == 0xffffffff
            || a[j + 1] == 0xffffffff
            || a[j + 2] == 0xffffffff
            || a[j + 3] == 0xffffffff
        {
            for lane in 0usize..4 {
                if a[j + lane] == 0xffffffff {
                    d[0] = as_word(j + lane);
                    break;
                }
            }
            break;
        }
    }
}

fn compact_neighbors(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i];
    }
    let mut used = 0usize;
    for i in 0usize..n {
        if i == 0 || d[i] != d[used - 1] {
            d[used] = d[i];
            used += 1;
        }
    }
    d[n] = as_word(used);
}

fn adler(a: &[u8], d: &mut [u32], n: usize) {
    let mut lo = 1u32;
    let mut hi = 0u32;
    for i in 0usize..n {
        lo += u32::from(a[i]);
        hi += lo;
    }
    let value = ((hi % 65521) << 16) | (lo % 65521);
    d[0] = value;
}

fn adler_copy(a: &[u8], d: &mut [u8], n: usize) {
    let mut lo = 1u32;
    let mut hi = 0u32;
    for i in 0usize..n {
        d[i] = a[i];
        lo += u32::from(a[i]);
        hi += lo;
    }
    let value = ((hi % 65521) << 16) | (lo % 65521);
    d[n] = as8(value >> 0);
    d[n + 1] = as8(value >> 8);
    d[n + 2] = as8(value >> 16);
    d[n + 3] = as8(value >> 24);
}

fn slide_window(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = sub16(a[i], 32768);
    }
}

fn common_prefix_256(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = i * 256;
        let mut length = 256u16;
        for j in 0usize..256 {
            if a[x + j] != a[n * 256 + x + j] {
                length = j as u16;
                break;
            }
        }
        d[i] = length;
    }
}

fn alternating_mean_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i * 2]) + u32::from(a[i * 2 + 1]) + as_word(i & 1)) >> 1);
    }
}

fn alternating_mean_2(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i * 2])
            + u32::from(a[i * 2 + 1])
            + u32::from(a[n * 2 + i * 2])
            + u32::from(a[n * 2 + i * 2 + 1])
            + 1
            + as_word(i & 1))
            >> 2);
    }
}

fn replicate_square(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let v = a[i];
        d[i * 2] = v;
        d[i * 2 + 1] = v;
        d[(n + i) * 2] = v;
        d[(n + i) * 2 + 1] = v;
    }
}

fn triangle_horizontal(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let left = if i == 0 { i } else { i - 1 };
        let right = if i + 1 == n { i } else { i + 1 };
        let center = 3 * u32::from(a[i]);
        d[i * 2] = as8((center + u32::from(a[left]) + 1) >> 2);
        d[i * 2 + 1] = as8((center + u32::from(a[right]) + 2) >> 2);
    }
}

fn triangle_vertical(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let center = 3 * u32::from(a[n + i]);
        d[i] = as8((center + u32::from(a[i]) + 1) >> 2);
        d[n + i] = as8((center + u32::from(a[2 * n + i]) + 2) >> 2);
    }
}

fn triangle_square(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let left = if i == 0 { i } else { i - 1 };
        let right = if i + 1 == n { i } else { i + 1 };
        for side in 0usize..2 {
            let edge = side * 2 * n;
            let x = (side * n + i) * 2;
            let center = 3 * u32::from(a[n + i]) + u32::from(a[edge + i]);
            let before = 3 * u32::from(a[n + left]) + u32::from(a[edge + left]);
            let after = 3 * u32::from(a[n + right]) + u32::from(a[edge + right]);
            d[x] = as8((3 * center + before + 8) >> 4);
            d[x + 1] = as8((3 * center + after + 7) >> 4);
        }
    }
}

fn rgb_to_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 3]);
        let g = u32::from(a[i * 3 + 1]);
        let b = u32::from(a[i * 3 + 2]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
    }
}

fn rgb_to_ycc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 3]);
        let g = u32::from(a[i * 3 + 1]);
        let b = u32::from(a[i * 3 + 2]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
        d[n + i] = as8((8421375 + 32768 * b - 11059 * r - 21709 * g) >> 16);
        d[n * 2 + i] = as8((8421375 + 32768 * r - 27439 * g - 5329 * b) >> 16);
    }
}

fn ycc_to_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        d[i * 3] = byte(y0 + red);
        d[i * 3 + 1] = byte(y0 + green);
        d[i * 3 + 2] = byte(y0 + blue);
    }
}

fn merged_1_to_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 2 + i])) - 128;
        let v = signed(u32::from(a[n * 3 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 3] = byte(y0 + red);
        d[(i * 2) * 3 + 1] = byte(y0 + green);
        d[(i * 2) * 3 + 2] = byte(y0 + blue);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 3] = byte(y1 + red);
        d[(i * 2 + 1) * 3 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 3 + 2] = byte(y1 + blue);
    }
}

fn merged_2_to_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 4 + i])) - 128;
        let v = signed(u32::from(a[n * 5 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 3] = byte(y0 + red);
        d[(i * 2) * 3 + 1] = byte(y0 + green);
        d[(i * 2) * 3 + 2] = byte(y0 + blue);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 3] = byte(y1 + red);
        d[(i * 2 + 1) * 3 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 3 + 2] = byte(y1 + blue);
        let y2 = signed(u32::from(a[n * 2 + i * 2]));
        d[(n * 2 + i * 2) * 3] = byte(y2 + red);
        d[(n * 2 + i * 2) * 3 + 1] = byte(y2 + green);
        d[(n * 2 + i * 2) * 3 + 2] = byte(y2 + blue);
        let y3 = signed(u32::from(a[n * 2 + i * 2 + 1]));
        d[(n * 2 + i * 2 + 1) * 3] = byte(y3 + red);
        d[(n * 2 + i * 2 + 1) * 3 + 1] = byte(y3 + green);
        d[(n * 2 + i * 2 + 1) * 3 + 2] = byte(y3 + blue);
    }
}

fn rgbx_to_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4]);
        let g = u32::from(a[i * 4 + 1]);
        let b = u32::from(a[i * 4 + 2]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
    }
}

fn rgbx_to_ycc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4]);
        let g = u32::from(a[i * 4 + 1]);
        let b = u32::from(a[i * 4 + 2]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
        d[n + i] = as8((8421375 + 32768 * b - 11059 * r - 21709 * g) >> 16);
        d[n * 2 + i] = as8((8421375 + 32768 * r - 27439 * g - 5329 * b) >> 16);
    }
}

fn ycc_to_rgbx(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        d[i * 4] = byte(y0 + red);
        d[i * 4 + 1] = byte(y0 + green);
        d[i * 4 + 2] = byte(y0 + blue);
        d[i * 4 + 3] = 255;
    }
}

fn merged_1_to_rgbx(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 2 + i])) - 128;
        let v = signed(u32::from(a[n * 3 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = byte(y0 + red);
        d[(i * 2) * 4 + 1] = byte(y0 + green);
        d[(i * 2) * 4 + 2] = byte(y0 + blue);
        d[(i * 2) * 4 + 3] = 255;
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = byte(y1 + red);
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + blue);
        d[(i * 2 + 1) * 4 + 3] = 255;
    }
}

fn merged_2_to_rgbx(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 4 + i])) - 128;
        let v = signed(u32::from(a[n * 5 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = byte(y0 + red);
        d[(i * 2) * 4 + 1] = byte(y0 + green);
        d[(i * 2) * 4 + 2] = byte(y0 + blue);
        d[(i * 2) * 4 + 3] = 255;
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = byte(y1 + red);
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + blue);
        d[(i * 2 + 1) * 4 + 3] = 255;
        let y2 = signed(u32::from(a[n * 2 + i * 2]));
        d[(n * 2 + i * 2) * 4] = byte(y2 + red);
        d[(n * 2 + i * 2) * 4 + 1] = byte(y2 + green);
        d[(n * 2 + i * 2) * 4 + 2] = byte(y2 + blue);
        d[(n * 2 + i * 2) * 4 + 3] = 255;
        let y3 = signed(u32::from(a[n * 2 + i * 2 + 1]));
        d[(n * 2 + i * 2 + 1) * 4] = byte(y3 + red);
        d[(n * 2 + i * 2 + 1) * 4 + 1] = byte(y3 + green);
        d[(n * 2 + i * 2 + 1) * 4 + 2] = byte(y3 + blue);
        d[(n * 2 + i * 2 + 1) * 4 + 3] = 255;
    }
}

fn bgr_to_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 3 + 2]);
        let g = u32::from(a[i * 3 + 1]);
        let b = u32::from(a[i * 3]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
    }
}

fn bgr_to_ycc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 3 + 2]);
        let g = u32::from(a[i * 3 + 1]);
        let b = u32::from(a[i * 3]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
        d[n + i] = as8((8421375 + 32768 * b - 11059 * r - 21709 * g) >> 16);
        d[n * 2 + i] = as8((8421375 + 32768 * r - 27439 * g - 5329 * b) >> 16);
    }
}

fn ycc_to_bgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        d[i * 3] = byte(y0 + blue);
        d[i * 3 + 1] = byte(y0 + green);
        d[i * 3 + 2] = byte(y0 + red);
    }
}

fn merged_1_to_bgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 2 + i])) - 128;
        let v = signed(u32::from(a[n * 3 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 3] = byte(y0 + blue);
        d[(i * 2) * 3 + 1] = byte(y0 + green);
        d[(i * 2) * 3 + 2] = byte(y0 + red);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 3] = byte(y1 + blue);
        d[(i * 2 + 1) * 3 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 3 + 2] = byte(y1 + red);
    }
}

fn merged_2_to_bgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 4 + i])) - 128;
        let v = signed(u32::from(a[n * 5 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 3] = byte(y0 + blue);
        d[(i * 2) * 3 + 1] = byte(y0 + green);
        d[(i * 2) * 3 + 2] = byte(y0 + red);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 3] = byte(y1 + blue);
        d[(i * 2 + 1) * 3 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 3 + 2] = byte(y1 + red);
        let y2 = signed(u32::from(a[n * 2 + i * 2]));
        d[(n * 2 + i * 2) * 3] = byte(y2 + blue);
        d[(n * 2 + i * 2) * 3 + 1] = byte(y2 + green);
        d[(n * 2 + i * 2) * 3 + 2] = byte(y2 + red);
        let y3 = signed(u32::from(a[n * 2 + i * 2 + 1]));
        d[(n * 2 + i * 2 + 1) * 3] = byte(y3 + blue);
        d[(n * 2 + i * 2 + 1) * 3 + 1] = byte(y3 + green);
        d[(n * 2 + i * 2 + 1) * 3 + 2] = byte(y3 + red);
    }
}

fn bgrx_to_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4 + 2]);
        let g = u32::from(a[i * 4 + 1]);
        let b = u32::from(a[i * 4]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
    }
}

fn bgrx_to_ycc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4 + 2]);
        let g = u32::from(a[i * 4 + 1]);
        let b = u32::from(a[i * 4]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
        d[n + i] = as8((8421375 + 32768 * b - 11059 * r - 21709 * g) >> 16);
        d[n * 2 + i] = as8((8421375 + 32768 * r - 27439 * g - 5329 * b) >> 16);
    }
}

fn ycc_to_bgrx(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        d[i * 4] = byte(y0 + blue);
        d[i * 4 + 1] = byte(y0 + green);
        d[i * 4 + 2] = byte(y0 + red);
        d[i * 4 + 3] = 255;
    }
}

fn merged_1_to_bgrx(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 2 + i])) - 128;
        let v = signed(u32::from(a[n * 3 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = byte(y0 + blue);
        d[(i * 2) * 4 + 1] = byte(y0 + green);
        d[(i * 2) * 4 + 2] = byte(y0 + red);
        d[(i * 2) * 4 + 3] = 255;
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = byte(y1 + blue);
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + red);
        d[(i * 2 + 1) * 4 + 3] = 255;
    }
}

fn merged_2_to_bgrx(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 4 + i])) - 128;
        let v = signed(u32::from(a[n * 5 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = byte(y0 + blue);
        d[(i * 2) * 4 + 1] = byte(y0 + green);
        d[(i * 2) * 4 + 2] = byte(y0 + red);
        d[(i * 2) * 4 + 3] = 255;
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = byte(y1 + blue);
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + red);
        d[(i * 2 + 1) * 4 + 3] = 255;
        let y2 = signed(u32::from(a[n * 2 + i * 2]));
        d[(n * 2 + i * 2) * 4] = byte(y2 + blue);
        d[(n * 2 + i * 2) * 4 + 1] = byte(y2 + green);
        d[(n * 2 + i * 2) * 4 + 2] = byte(y2 + red);
        d[(n * 2 + i * 2) * 4 + 3] = 255;
        let y3 = signed(u32::from(a[n * 2 + i * 2 + 1]));
        d[(n * 2 + i * 2 + 1) * 4] = byte(y3 + blue);
        d[(n * 2 + i * 2 + 1) * 4 + 1] = byte(y3 + green);
        d[(n * 2 + i * 2 + 1) * 4 + 2] = byte(y3 + red);
        d[(n * 2 + i * 2 + 1) * 4 + 3] = 255;
    }
}

fn xbgr_to_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4 + 3]);
        let g = u32::from(a[i * 4 + 2]);
        let b = u32::from(a[i * 4 + 1]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
    }
}

fn xbgr_to_ycc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4 + 3]);
        let g = u32::from(a[i * 4 + 2]);
        let b = u32::from(a[i * 4 + 1]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
        d[n + i] = as8((8421375 + 32768 * b - 11059 * r - 21709 * g) >> 16);
        d[n * 2 + i] = as8((8421375 + 32768 * r - 27439 * g - 5329 * b) >> 16);
    }
}

fn ycc_to_xbgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        d[i * 4] = 255;
        d[i * 4 + 1] = byte(y0 + blue);
        d[i * 4 + 2] = byte(y0 + green);
        d[i * 4 + 3] = byte(y0 + red);
    }
}

fn merged_1_to_xbgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 2 + i])) - 128;
        let v = signed(u32::from(a[n * 3 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = 255;
        d[(i * 2) * 4 + 1] = byte(y0 + blue);
        d[(i * 2) * 4 + 2] = byte(y0 + green);
        d[(i * 2) * 4 + 3] = byte(y0 + red);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = 255;
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + blue);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 3] = byte(y1 + red);
    }
}

fn merged_2_to_xbgr(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 4 + i])) - 128;
        let v = signed(u32::from(a[n * 5 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = 255;
        d[(i * 2) * 4 + 1] = byte(y0 + blue);
        d[(i * 2) * 4 + 2] = byte(y0 + green);
        d[(i * 2) * 4 + 3] = byte(y0 + red);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = 255;
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + blue);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 3] = byte(y1 + red);
        let y2 = signed(u32::from(a[n * 2 + i * 2]));
        d[(n * 2 + i * 2) * 4] = 255;
        d[(n * 2 + i * 2) * 4 + 1] = byte(y2 + blue);
        d[(n * 2 + i * 2) * 4 + 2] = byte(y2 + green);
        d[(n * 2 + i * 2) * 4 + 3] = byte(y2 + red);
        let y3 = signed(u32::from(a[n * 2 + i * 2 + 1]));
        d[(n * 2 + i * 2 + 1) * 4] = 255;
        d[(n * 2 + i * 2 + 1) * 4 + 1] = byte(y3 + blue);
        d[(n * 2 + i * 2 + 1) * 4 + 2] = byte(y3 + green);
        d[(n * 2 + i * 2 + 1) * 4 + 3] = byte(y3 + red);
    }
}

fn xrgb_to_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4 + 1]);
        let g = u32::from(a[i * 4 + 2]);
        let b = u32::from(a[i * 4 + 3]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
    }
}

fn xrgb_to_ycc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = u32::from(a[i * 4 + 1]);
        let g = u32::from(a[i * 4 + 2]);
        let b = u32::from(a[i * 4 + 3]);
        d[i] = as8((19595 * r + 38470 * g + 7471 * b + 32768) >> 16);
        d[n + i] = as8((8421375 + 32768 * b - 11059 * r - 21709 * g) >> 16);
        d[n * 2 + i] = as8((8421375 + 32768 * r - 27439 * g - 5329 * b) >> 16);
    }
}

fn ycc_to_xrgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        d[i * 4] = 255;
        d[i * 4 + 1] = byte(y0 + red);
        d[i * 4 + 2] = byte(y0 + green);
        d[i * 4 + 3] = byte(y0 + blue);
    }
}

fn merged_1_to_xrgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 2 + i])) - 128;
        let v = signed(u32::from(a[n * 3 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = 255;
        d[(i * 2) * 4 + 1] = byte(y0 + red);
        d[(i * 2) * 4 + 2] = byte(y0 + green);
        d[(i * 2) * 4 + 3] = byte(y0 + blue);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = 255;
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + red);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 3] = byte(y1 + blue);
    }
}

fn merged_2_to_xrgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n * 4 + i])) - 128;
        let v = signed(u32::from(a[n * 5 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i * 2]));
        d[(i * 2) * 4] = 255;
        d[(i * 2) * 4 + 1] = byte(y0 + red);
        d[(i * 2) * 4 + 2] = byte(y0 + green);
        d[(i * 2) * 4 + 3] = byte(y0 + blue);
        let y1 = signed(u32::from(a[i * 2 + 1]));
        d[(i * 2 + 1) * 4] = 255;
        d[(i * 2 + 1) * 4 + 1] = byte(y1 + red);
        d[(i * 2 + 1) * 4 + 2] = byte(y1 + green);
        d[(i * 2 + 1) * 4 + 3] = byte(y1 + blue);
        let y2 = signed(u32::from(a[n * 2 + i * 2]));
        d[(n * 2 + i * 2) * 4] = 255;
        d[(n * 2 + i * 2) * 4 + 1] = byte(y2 + red);
        d[(n * 2 + i * 2) * 4 + 2] = byte(y2 + green);
        d[(n * 2 + i * 2) * 4 + 3] = byte(y2 + blue);
        let y3 = signed(u32::from(a[n * 2 + i * 2 + 1]));
        d[(n * 2 + i * 2 + 1) * 4] = 255;
        d[(n * 2 + i * 2 + 1) * 4 + 1] = byte(y3 + red);
        d[(n * 2 + i * 2 + 1) * 4 + 2] = byte(y3 + green);
        d[(n * 2 + i * 2 + 1) * 4 + 3] = byte(y3 + blue);
    }
}

fn center_samples(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = word16(signed(u32::from(a[i])) - 128);
    }
}

fn center_float(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = real(u32::from(a[i])) - 128.0f32;
    }
}

fn quantize_signed(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = signed(u32::from(a[i])) - 4096;
        let divisor = signed(u32::from(a[n + (i & 63)]) & 255) + 1;
        let level = (i32::abs(x) + divisor / 2) / divisor;
        let result = if x < 0 { -level } else { level };
        d[i] = word16(result);
    }
}

fn quantize_float(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = a[i] - 32768.0f32;
        let scale = 1.0f32 / (8.0f32 + a[n + (i & 63)] * 0.00390625f32);
        let value = x * scale + 16384.5f32;
        d[i] = word16(integer(value) - 16384);
    }
}

fn forward_q13(a: &[u8], d: &mut [u16], n: usize) {
    let mut tmp = [0i32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = signed(u32::from(a[base + line * 8])) - 128;
            let p1 = signed(u32::from(a[base + line * 8 + 1])) - 128;
            let p2 = signed(u32::from(a[base + line * 8 + 2])) - 128;
            let p3 = signed(u32::from(a[base + line * 8 + 3])) - 128;
            let p4 = signed(u32::from(a[base + line * 8 + 4])) - 128;
            let p5 = signed(u32::from(a[base + line * 8 + 5])) - 128;
            let p6 = signed(u32::from(a[base + line * 8 + 6])) - 128;
            let p7 = signed(u32::from(a[base + line * 8 + 7])) - 128;
            tmp[line * 8] = (p0 * 8192
                + p1 * 8192
                + p2 * 8192
                + p3 * 8192
                + p4 * 8192
                + p5 * 8192
                + p6 * 8192
                + p7 * 8192
                + 1024)
                >> 11;
            tmp[line * 8 + 1] = (p0 * 11363 + p1 * 9633 + p2 * 6437 + p3 * 2260
                - p4 * 2260
                - p5 * 6437
                - p6 * 9633
                - p7 * 11363
                + 1024)
                >> 11;
            tmp[line * 8 + 2] =
                (p0 * 10703 + p1 * 4433 - p2 * 4433 - p3 * 10703 - p4 * 10703 - p5 * 4433
                    + p6 * 4433
                    + p7 * 10703
                    + 1024)
                    >> 11;
            tmp[line * 8 + 3] = (p0 * 9633 - p1 * 2259 - p2 * 11362 - p3 * 6436
                + p4 * 6436
                + p5 * 11362
                + p6 * 2259
                - p7 * 9633
                + 1024)
                >> 11;
            tmp[line * 8 + 4] =
                (p0 * 8192 - p1 * 8192 - p2 * 8192 + p3 * 8192 + p4 * 8192 - p5 * 8192 - p6 * 8192
                    + p7 * 8192
                    + 1024)
                    >> 11;
            tmp[line * 8 + 5] =
                (p0 * 6437 - p1 * 11362 + p2 * 2261 + p3 * 9633 - p4 * 9633 - p5 * 2261
                    + p6 * 11362
                    - p7 * 6437
                    + 1024)
                    >> 11;
            tmp[line * 8 + 6] = (p0 * 4433 - p1 * 10704 + p2 * 10704 - p3 * 4433 - p4 * 4433
                + p5 * 10704
                - p6 * 10704
                + p7 * 4433
                + 1024)
                >> 11;
            tmp[line * 8 + 7] = (p0 * 2260 - p1 * 6436 + p2 * 9633 - p3 * 11363 + p4 * 11363
                - p5 * 9633
                + p6 * 6436
                - p7 * 2260
                + 1024)
                >> 11;
        }
        for line in 0usize..8 {
            let p0 = tmp[line];
            let p1 = tmp[8 + line];
            let p2 = tmp[16 + line];
            let p3 = tmp[24 + line];
            let p4 = tmp[32 + line];
            let p5 = tmp[40 + line];
            let p6 = tmp[48 + line];
            let p7 = tmp[56 + line];
            d[base + line] = word16(
                (p0 * 8192
                    + p1 * 8192
                    + p2 * 8192
                    + p3 * 8192
                    + p4 * 8192
                    + p5 * 8192
                    + p6 * 8192
                    + p7 * 8192
                    + 16384)
                    >> 15,
            );
            d[base + 8 + line] = word16(
                (p0 * 11363 + p1 * 9633 + p2 * 6437 + p3 * 2260
                    - p4 * 2260
                    - p5 * 6437
                    - p6 * 9633
                    - p7 * 11363
                    + 16384)
                    >> 15,
            );
            d[base + 16 + line] = word16(
                (p0 * 10703 + p1 * 4433 - p2 * 4433 - p3 * 10703 - p4 * 10703 - p5 * 4433
                    + p6 * 4433
                    + p7 * 10703
                    + 16384)
                    >> 15,
            );
            d[base + 24 + line] = word16(
                (p0 * 9633 - p1 * 2259 - p2 * 11362 - p3 * 6436
                    + p4 * 6436
                    + p5 * 11362
                    + p6 * 2259
                    - p7 * 9633
                    + 16384)
                    >> 15,
            );
            d[base + 32 + line] = word16(
                (p0 * 8192 - p1 * 8192 - p2 * 8192 + p3 * 8192 + p4 * 8192 - p5 * 8192 - p6 * 8192
                    + p7 * 8192
                    + 16384)
                    >> 15,
            );
            d[base + 40 + line] = word16(
                (p0 * 6437 - p1 * 11362 + p2 * 2261 + p3 * 9633 - p4 * 9633 - p5 * 2261
                    + p6 * 11362
                    - p7 * 6437
                    + 16384)
                    >> 15,
            );
            d[base + 48 + line] = word16(
                (p0 * 4433 - p1 * 10704 + p2 * 10704 - p3 * 4433 - p4 * 4433 + p5 * 10704
                    - p6 * 10704
                    + p7 * 4433
                    + 16384)
                    >> 15,
            );
            d[base + 56 + line] = word16(
                (p0 * 2260 - p1 * 6436 + p2 * 9633 - p3 * 11363 + p4 * 11363 - p5 * 9633
                    + p6 * 6436
                    - p7 * 2260
                    + 16384)
                    >> 15,
            );
        }
    }
}

fn forward_scaled_q8(a: &[u8], d: &mut [u16], n: usize) {
    let mut tmp = [0i32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = signed(u32::from(a[base + line * 8])) - 128;
            let p1 = signed(u32::from(a[base + line * 8 + 1])) - 128;
            let p2 = signed(u32::from(a[base + line * 8 + 2])) - 128;
            let p3 = signed(u32::from(a[base + line * 8 + 3])) - 128;
            let p4 = signed(u32::from(a[base + line * 8 + 4])) - 128;
            let p5 = signed(u32::from(a[base + line * 8 + 5])) - 128;
            let p6 = signed(u32::from(a[base + line * 8 + 6])) - 128;
            let p7 = signed(u32::from(a[base + line * 8 + 7])) - 128;
            let s0 = p0 + p7;
            let d0 = p0 - p7;
            let s1 = p1 + p6;
            let d1 = p1 - p6;
            let s2 = p2 + p5;
            let d2 = p2 - p5;
            let s3 = p3 + p4;
            let d3 = p3 - p4;
            let diagonal = (((s1 - s2) + (s0 - s3)) * 181) >> 8;
            let low = d3 + d2;
            let high = d1 + d0;
            let center = ((d2 + d1) * 181) >> 8;
            let rotation = ((low - high) * 98) >> 8;
            let outer = (((high) * 334) >> 8) + rotation;
            let inner = (((low) * 139) >> 8) + rotation;
            tmp[line * 8] = (s0 + s3) + (s1 + s2);
            tmp[line * 8 + 1] = d0 + center + outer;
            tmp[line * 8 + 2] = s0 - s3 + diagonal;
            tmp[line * 8 + 3] = d0 - center - inner;
            tmp[line * 8 + 4] = (s0 + s3) - (s1 + s2);
            tmp[line * 8 + 5] = d0 - center + inner;
            tmp[line * 8 + 6] = s0 - s3 - diagonal;
            tmp[line * 8 + 7] = d0 + center - outer;
        }
        for line in 0usize..8 {
            let p0 = tmp[line];
            let p1 = tmp[8 + line];
            let p2 = tmp[16 + line];
            let p3 = tmp[24 + line];
            let p4 = tmp[32 + line];
            let p5 = tmp[40 + line];
            let p6 = tmp[48 + line];
            let p7 = tmp[56 + line];
            let s0 = p0 + p7;
            let d0 = p0 - p7;
            let s1 = p1 + p6;
            let d1 = p1 - p6;
            let s2 = p2 + p5;
            let d2 = p2 - p5;
            let s3 = p3 + p4;
            let d3 = p3 - p4;
            let diagonal = (((s1 - s2) + (s0 - s3)) * 181) >> 8;
            let low = d3 + d2;
            let high = d1 + d0;
            let center = ((d2 + d1) * 181) >> 8;
            let rotation = ((low - high) * 98) >> 8;
            let outer = (((high) * 334) >> 8) + rotation;
            let inner = (((low) * 139) >> 8) + rotation;
            d[base + line] = word16((s0 + s3) + (s1 + s2));
            d[base + 8 + line] = word16(d0 + center + outer);
            d[base + 16 + line] = word16(s0 - s3 + diagonal);
            d[base + 24 + line] = word16(d0 - center - inner);
            d[base + 32 + line] = word16((s0 + s3) - (s1 + s2));
            d[base + 40 + line] = word16(d0 - center + inner);
            d[base + 48 + line] = word16(s0 - s3 - diagonal);
            d[base + 56 + line] = word16(d0 + center - outer);
        }
    }
}

fn forward_scaled_float(a: &[u8], d: &mut [f32], n: usize) {
    let mut tmp = [0.0f32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = real(u32::from(a[base + line * 8])) - 128.0f32;
            let p1 = real(u32::from(a[base + line * 8 + 1])) - 128.0f32;
            let p2 = real(u32::from(a[base + line * 8 + 2])) - 128.0f32;
            let p3 = real(u32::from(a[base + line * 8 + 3])) - 128.0f32;
            let p4 = real(u32::from(a[base + line * 8 + 4])) - 128.0f32;
            let p5 = real(u32::from(a[base + line * 8 + 5])) - 128.0f32;
            let p6 = real(u32::from(a[base + line * 8 + 6])) - 128.0f32;
            let p7 = real(u32::from(a[base + line * 8 + 7])) - 128.0f32;
            let s0 = p0 + p7;
            let d0 = p0 - p7;
            let s1 = p1 + p6;
            let d1 = p1 - p6;
            let s2 = p2 + p5;
            let d2 = p2 - p5;
            let s3 = p3 + p4;
            let d3 = p3 - p4;
            let diagonal = ((s1 - s2) + (s0 - s3)) * 0.707106781f32;
            let low = d3 + d2;
            let high = d1 + d0;
            let center = (d2 + d1) * 0.707106781f32;
            let rotation = (low - high) * 0.382683432f32;
            let outer = ((high) * 1.306562965f32) + rotation;
            let inner = ((low) * 0.541196100f32) + rotation;
            tmp[line * 8] = (s0 + s3) + (s1 + s2);
            tmp[line * 8 + 1] = d0 + center + outer;
            tmp[line * 8 + 2] = s0 - s3 + diagonal;
            tmp[line * 8 + 3] = d0 - center - inner;
            tmp[line * 8 + 4] = (s0 + s3) - (s1 + s2);
            tmp[line * 8 + 5] = d0 - center + inner;
            tmp[line * 8 + 6] = s0 - s3 - diagonal;
            tmp[line * 8 + 7] = d0 + center - outer;
        }
        for line in 0usize..8 {
            let p0 = tmp[line];
            let p1 = tmp[8 + line];
            let p2 = tmp[16 + line];
            let p3 = tmp[24 + line];
            let p4 = tmp[32 + line];
            let p5 = tmp[40 + line];
            let p6 = tmp[48 + line];
            let p7 = tmp[56 + line];
            let s0 = p0 + p7;
            let d0 = p0 - p7;
            let s1 = p1 + p6;
            let d1 = p1 - p6;
            let s2 = p2 + p5;
            let d2 = p2 - p5;
            let s3 = p3 + p4;
            let d3 = p3 - p4;
            let diagonal = ((s1 - s2) + (s0 - s3)) * 0.707106781f32;
            let low = d3 + d2;
            let high = d1 + d0;
            let center = (d2 + d1) * 0.707106781f32;
            let rotation = (low - high) * 0.382683432f32;
            let outer = ((high) * 1.306562965f32) + rotation;
            let inner = ((low) * 0.541196100f32) + rotation;
            d[base + line] = (s0 + s3) + (s1 + s2);
            d[base + 8 + line] = d0 + center + outer;
            d[base + 16 + line] = s0 - s3 + diagonal;
            d[base + 24 + line] = d0 - center - inner;
            d[base + 32 + line] = (s0 + s3) - (s1 + s2);
            d[base + 40 + line] = d0 - center + inner;
            d[base + 48 + line] = s0 - s3 - diagonal;
            d[base + 56 + line] = d0 + center - outer;
        }
    }
}

fn inverse_q13(a: &[u8], d: &mut [u8], n: usize) {
    let mut tmp = [0i32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = signed(u32::from(a[base + line])) - 8;
            let p1 = signed(u32::from(a[base + 8 + line])) - 8;
            let p2 = signed(u32::from(a[base + 16 + line])) - 8;
            let p3 = signed(u32::from(a[base + 24 + line])) - 8;
            let p4 = signed(u32::from(a[base + 32 + line])) - 8;
            let p5 = signed(u32::from(a[base + 40 + line])) - 8;
            let p6 = signed(u32::from(a[base + 48 + line])) - 8;
            let p7 = signed(u32::from(a[base + 56 + line])) - 8;
            tmp[line] = (p0 * 8192
                + p1 * 11363
                + p2 * 10703
                + p3 * 9633
                + p4 * 8192
                + p5 * 6437
                + p6 * 4433
                + p7 * 2260
                + 1024)
                >> 11;
            tmp[8 + line] = (p0 * 8192 + p1 * 9633 + p2 * 4433
                - p3 * 2259
                - p4 * 8192
                - p5 * 11362
                - p6 * 10704
                - p7 * 6436
                + 1024)
                >> 11;
            tmp[16 + line] = (p0 * 8192 + p1 * 6437 - p2 * 4433 - p3 * 11362 - p4 * 8192
                + p5 * 2261
                + p6 * 10704
                + p7 * 9633
                + 1024)
                >> 11;
            tmp[24 + line] =
                (p0 * 8192 + p1 * 2260 - p2 * 10703 - p3 * 6436 + p4 * 8192 + p5 * 9633
                    - p6 * 4433
                    - p7 * 11363
                    + 1024)
                    >> 11;
            tmp[32 + line] = (p0 * 8192 - p1 * 2260 - p2 * 10703 + p3 * 6436 + p4 * 8192
                - p5 * 9633
                - p6 * 4433
                + p7 * 11363
                + 1024)
                >> 11;
            tmp[40 + line] =
                (p0 * 8192 - p1 * 6437 - p2 * 4433 + p3 * 11362 - p4 * 8192 - p5 * 2261
                    + p6 * 10704
                    - p7 * 9633
                    + 1024)
                    >> 11;
            tmp[48 + line] = (p0 * 8192 - p1 * 9633 + p2 * 4433 + p3 * 2259 - p4 * 8192
                + p5 * 11362
                - p6 * 10704
                + p7 * 6436
                + 1024)
                >> 11;
            tmp[56 + line] = (p0 * 8192 - p1 * 11363 + p2 * 10703 - p3 * 9633 + p4 * 8192
                - p5 * 6437
                + p6 * 4433
                - p7 * 2260
                + 1024)
                >> 11;
        }
        for line in 0usize..8 {
            let p0 = tmp[line * 8];
            let p1 = tmp[line * 8 + 1];
            let p2 = tmp[line * 8 + 2];
            let p3 = tmp[line * 8 + 3];
            let p4 = tmp[line * 8 + 4];
            let p5 = tmp[line * 8 + 5];
            let p6 = tmp[line * 8 + 6];
            let p7 = tmp[line * 8 + 7];
            d[base + line * 8] = byte(
                ((p0 * 8192
                    + p1 * 11363
                    + p2 * 10703
                    + p3 * 9633
                    + p4 * 8192
                    + p5 * 6437
                    + p6 * 4433
                    + p7 * 2260
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 1] = byte(
                ((p0 * 8192 + p1 * 9633 + p2 * 4433
                    - p3 * 2259
                    - p4 * 8192
                    - p5 * 11362
                    - p6 * 10704
                    - p7 * 6436
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 2] = byte(
                ((p0 * 8192 + p1 * 6437 - p2 * 4433 - p3 * 11362 - p4 * 8192
                    + p5 * 2261
                    + p6 * 10704
                    + p7 * 9633
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 3] = byte(
                ((p0 * 8192 + p1 * 2260 - p2 * 10703 - p3 * 6436 + p4 * 8192 + p5 * 9633
                    - p6 * 4433
                    - p7 * 11363
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 4] = byte(
                ((p0 * 8192 - p1 * 2260 - p2 * 10703 + p3 * 6436 + p4 * 8192
                    - p5 * 9633
                    - p6 * 4433
                    + p7 * 11363
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 5] = byte(
                ((p0 * 8192 - p1 * 6437 - p2 * 4433 + p3 * 11362 - p4 * 8192 - p5 * 2261
                    + p6 * 10704
                    - p7 * 9633
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 6] = byte(
                ((p0 * 8192 - p1 * 9633 + p2 * 4433 + p3 * 2259 - p4 * 8192 + p5 * 11362
                    - p6 * 10704
                    + p7 * 6436
                    + 131072)
                    >> 18)
                    + 128,
            );
            d[base + line * 8 + 7] = byte(
                ((p0 * 8192 - p1 * 11363 + p2 * 10703 - p3 * 9633 + p4 * 8192 - p5 * 6437
                    + p6 * 4433
                    - p7 * 2260
                    + 131072)
                    >> 18)
                    + 128,
            );
        }
    }
}

fn inverse_scaled_q8(a: &[u8], d: &mut [u8], n: usize) {
    let mut tmp = [0i32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = (signed(u32::from(a[base + line])) - 8) * 4;
            let p1 = (signed(u32::from(a[base + 8 + line])) - 8) * 4;
            let p2 = (signed(u32::from(a[base + 16 + line])) - 8) * 4;
            let p3 = (signed(u32::from(a[base + 24 + line])) - 8) * 4;
            let p4 = (signed(u32::from(a[base + 32 + line])) - 8) * 4;
            let p5 = (signed(u32::from(a[base + 40 + line])) - 8) * 4;
            let p6 = (signed(u32::from(a[base + 48 + line])) - 8) * 4;
            let p7 = (signed(u32::from(a[base + 56 + line])) - 8) * 4;
            let even = p2 + p6;
            let skew = (((p2 - p6) * 362) >> 8) - even;
            let outer = p1 + p7;
            let inner = p5 + p3;
            let dx = p1 - p7;
            let dy = p5 - p3;
            let rotation = ((dx + dy) * 473) >> 8;
            let a0 = outer + inner;
            let a1 = rotation + (((dy) * -669) >> 8) - a0;
            let a2 = (((outer - inner) * 362) >> 8) - a1;
            let a3 = rotation - (((dx) * 277) >> 8) - a2;
            tmp[line] = p0 + p4 + even + a0;
            tmp[8 + line] = p0 - p4 + skew + a1;
            tmp[16 + line] = p0 - p4 - skew + a2;
            tmp[24 + line] = p0 + p4 - even + a3;
            tmp[32 + line] = p0 + p4 - even - a3;
            tmp[40 + line] = p0 - p4 - skew - a2;
            tmp[48 + line] = p0 - p4 + skew - a1;
            tmp[56 + line] = p0 + p4 + even - a0;
        }
        for line in 0usize..8 {
            let p0 = tmp[line * 8];
            let p1 = tmp[line * 8 + 1];
            let p2 = tmp[line * 8 + 2];
            let p3 = tmp[line * 8 + 3];
            let p4 = tmp[line * 8 + 4];
            let p5 = tmp[line * 8 + 5];
            let p6 = tmp[line * 8 + 6];
            let p7 = tmp[line * 8 + 7];
            let even = p2 + p6;
            let skew = (((p2 - p6) * 362) >> 8) - even;
            let outer = p1 + p7;
            let inner = p5 + p3;
            let dx = p1 - p7;
            let dy = p5 - p3;
            let rotation = ((dx + dy) * 473) >> 8;
            let a0 = outer + inner;
            let a1 = rotation + (((dy) * -669) >> 8) - a0;
            let a2 = (((outer - inner) * 362) >> 8) - a1;
            let a3 = rotation - (((dx) * 277) >> 8) - a2;
            d[base + line * 8] = byte(((p0 + p4 + even + a0) >> 5) + 128);
            d[base + line * 8 + 1] = byte(((p0 - p4 + skew + a1) >> 5) + 128);
            d[base + line * 8 + 2] = byte(((p0 - p4 - skew + a2) >> 5) + 128);
            d[base + line * 8 + 3] = byte(((p0 + p4 - even + a3) >> 5) + 128);
            d[base + line * 8 + 4] = byte(((p0 + p4 - even - a3) >> 5) + 128);
            d[base + line * 8 + 5] = byte(((p0 - p4 - skew - a2) >> 5) + 128);
            d[base + line * 8 + 6] = byte(((p0 - p4 + skew - a1) >> 5) + 128);
            d[base + line * 8 + 7] = byte(((p0 + p4 + even - a0) >> 5) + 128);
        }
    }
}

fn inverse_scaled_float(a: &[u8], d: &mut [u8], n: usize) {
    let mut tmp = [0.0f32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = (real(u32::from(a[base + line])) - 8.0f32) * 0.125f32;
            let p1 = (real(u32::from(a[base + 8 + line])) - 8.0f32) * 0.125f32;
            let p2 = (real(u32::from(a[base + 16 + line])) - 8.0f32) * 0.125f32;
            let p3 = (real(u32::from(a[base + 24 + line])) - 8.0f32) * 0.125f32;
            let p4 = (real(u32::from(a[base + 32 + line])) - 8.0f32) * 0.125f32;
            let p5 = (real(u32::from(a[base + 40 + line])) - 8.0f32) * 0.125f32;
            let p6 = (real(u32::from(a[base + 48 + line])) - 8.0f32) * 0.125f32;
            let p7 = (real(u32::from(a[base + 56 + line])) - 8.0f32) * 0.125f32;
            let even = p2 + p6;
            let skew = ((p2 - p6) * 1.414213562f32) - even;
            let outer = p1 + p7;
            let inner = p5 + p3;
            let dx = p1 - p7;
            let dy = p5 - p3;
            let rotation = (dx + dy) * 1.847759065f32;
            let a0 = outer + inner;
            let a1 = rotation - ((dy) * 2.613125930f32) - a0;
            let a2 = ((outer - inner) * 1.414213562f32) - a1;
            let a3 = rotation - ((dx) * 1.082392200f32) - a2;
            tmp[line] = p0 + p4 + even + a0;
            tmp[8 + line] = p0 - p4 + skew + a1;
            tmp[16 + line] = p0 - p4 - skew + a2;
            tmp[24 + line] = p0 + p4 - even + a3;
            tmp[32 + line] = p0 + p4 - even - a3;
            tmp[40 + line] = p0 - p4 - skew - a2;
            tmp[48 + line] = p0 - p4 + skew - a1;
            tmp[56 + line] = p0 + p4 + even - a0;
        }
        for line in 0usize..8 {
            let p0 = tmp[line * 8] + 128.5f32;
            let p1 = tmp[line * 8 + 1];
            let p2 = tmp[line * 8 + 2];
            let p3 = tmp[line * 8 + 3];
            let p4 = tmp[line * 8 + 4];
            let p5 = tmp[line * 8 + 5];
            let p6 = tmp[line * 8 + 6];
            let p7 = tmp[line * 8 + 7];
            let even = p2 + p6;
            let skew = ((p2 - p6) * 1.414213562f32) - even;
            let outer = p1 + p7;
            let inner = p5 + p3;
            let dx = p1 - p7;
            let dy = p5 - p3;
            let rotation = (dx + dy) * 1.847759065f32;
            let a0 = outer + inner;
            let a1 = rotation - ((dy) * 2.613125930f32) - a0;
            let a2 = ((outer - inner) * 1.414213562f32) - a1;
            let a3 = rotation - ((dx) * 1.082392200f32) - a2;
            d[base + line * 8] = from_real(p0 + p4 + even + a0);
            d[base + line * 8 + 1] = from_real(p0 - p4 + skew + a1);
            d[base + line * 8 + 2] = from_real(p0 - p4 - skew + a2);
            d[base + line * 8 + 3] = from_real(p0 + p4 - even + a3);
            d[base + line * 8 + 4] = from_real(p0 + p4 - even - a3);
            d[base + line * 8 + 5] = from_real(p0 - p4 - skew - a2);
            d[base + line * 8 + 6] = from_real(p0 - p4 + skew - a1);
            d[base + line * 8 + 7] = from_real(p0 + p4 + even - a0);
        }
    }
}

fn inverse_four(a: &[u8], d: &mut [u8], n: usize) {
    let mut tmp = [0i32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = signed(u32::from(a[base + line])) - 8;
            let p1 = signed(u32::from(a[base + 8 + line])) - 8;
            let p2 = signed(u32::from(a[base + 16 + line])) - 8;
            let p3 = signed(u32::from(a[base + 24 + line])) - 8;
            let p5 = signed(u32::from(a[base + 40 + line])) - 8;
            let p6 = signed(u32::from(a[base + 48 + line])) - 8;
            let p7 = signed(u32::from(a[base + 56 + line])) - 8;
            tmp[line] = (p0 * 16384 + p1 * 20995 + p2 * 15137 + p3 * 7373
                - p5 * 4926
                - p6 * 6270
                - p7 * 4176
                + 2048)
                >> 12;
            tmp[8 + line] =
                (p0 * 16384 + p1 * 8697 - p2 * 15137 - p3 * 17799 + p5 * 11893 + p6 * 6270
                    - p7 * 1730
                    + 2048)
                    >> 12;
            tmp[16 + line] = (p0 * 16384 - p1 * 8697 - p2 * 15137 + p3 * 17799 - p5 * 11893
                + p6 * 6270
                + p7 * 1730
                + 2048)
                >> 12;
            tmp[24 + line] = (p0 * 16384 - p1 * 20995 + p2 * 15137 - p3 * 7373 + p5 * 4926
                - p6 * 6270
                + p7 * 4176
                + 2048)
                >> 12;
        }
        for line in 0usize..4 {
            let p0 = tmp[line * 8];
            let p1 = tmp[line * 8 + 1];
            let p2 = tmp[line * 8 + 2];
            let p3 = tmp[line * 8 + 3];
            let p5 = tmp[line * 8 + 5];
            let p6 = tmp[line * 8 + 6];
            let p7 = tmp[line * 8 + 7];
            d[i * 16 + line * 4] = byte(
                ((p0 * 16384 + p1 * 20995 + p2 * 15137 + p3 * 7373
                    - p5 * 4926
                    - p6 * 6270
                    - p7 * 4176
                    + 262144)
                    >> 19)
                    + 128,
            );
            d[i * 16 + line * 4 + 1] = byte(
                ((p0 * 16384 + p1 * 8697 - p2 * 15137 - p3 * 17799 + p5 * 11893 + p6 * 6270
                    - p7 * 1730
                    + 262144)
                    >> 19)
                    + 128,
            );
            d[i * 16 + line * 4 + 2] = byte(
                ((p0 * 16384 - p1 * 8697 - p2 * 15137 + p3 * 17799 - p5 * 11893
                    + p6 * 6270
                    + p7 * 1730
                    + 262144)
                    >> 19)
                    + 128,
            );
            d[i * 16 + line * 4 + 3] = byte(
                ((p0 * 16384 - p1 * 20995 + p2 * 15137 - p3 * 7373 + p5 * 4926 - p6 * 6270
                    + p7 * 4176
                    + 262144)
                    >> 19)
                    + 128,
            );
        }
    }
}

fn inverse_two(a: &[u8], d: &mut [u8], n: usize) {
    let mut tmp = [0i32; 64];
    for i in 0usize..n {
        let base = i * 64;
        for line in 0usize..8 {
            let p0 = signed(u32::from(a[base + line])) - 8;
            let p1 = signed(u32::from(a[base + 8 + line])) - 8;
            let p3 = signed(u32::from(a[base + 24 + line])) - 8;
            let p5 = signed(u32::from(a[base + 40 + line])) - 8;
            let p7 = signed(u32::from(a[base + 56 + line])) - 8;
            tmp[line] = (p0 * 32768 + p1 * 29692 - p3 * 10426 + p5 * 6967 - p7 * 5906 + 4096) >> 13;
            tmp[8 + line] =
                (p0 * 32768 - p1 * 29692 + p3 * 10426 - p5 * 6967 + p7 * 5906 + 4096) >> 13;
        }
        for line in 0usize..2 {
            let p0 = tmp[line * 8];
            let p1 = tmp[line * 8 + 1];
            let p3 = tmp[line * 8 + 3];
            let p5 = tmp[line * 8 + 5];
            let p7 = tmp[line * 8 + 7];
            d[i * 4 + line * 2] = byte(
                ((p0 * 32768 + p1 * 29692 - p3 * 10426 + p5 * 6967 - p7 * 5906 + 524288) >> 20)
                    + 128,
            );
            d[i * 4 + line * 2 + 1] = byte(
                ((p0 * 32768 - p1 * 29692 + p3 * 10426 - p5 * 6967 + p7 * 5906 + 524288) >> 20)
                    + 128,
            );
        }
    }
}

fn byte_and(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] & a[n + i];
    }
}

fn byte_or(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] | a[n + i];
    }
}

fn byte_xor(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] ^ a[n + i];
    }
}

fn complement(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = !a[i];
    }
}

fn saturate_product(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[i] = clip(u32::from(x) * u32::from(y));
    }
}

fn byte_min(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[i] = if x < y { x } else { y };
    }
}

fn byte_max(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[i] = if x > y { x } else { y };
    }
}

fn absolute_difference(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[i] = if x > y { x - y } else { y - x };
    }
}

fn weighted_bytes(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[i] = rounded(real(u32::from(x)) * 0.75f32 + real(u32::from(y)) * 0.25f32 + 3.0f32);
    }
}

fn divide_bytes(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[i] = if y == 0 {
            0
        } else {
            rounded(real(u32::from(x)) / real(u32::from(y)))
        };
    }
}

fn mask_eq(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] == a[n + i] { 255 } else { 0 };
    }
}

fn mask_ne(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] != a[n + i] { 255 } else { 0 };
    }
}

fn mask_gt(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] > a[n + i] { 255 } else { 0 };
    }
}

fn mask_ge(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] >= a[n + i] { 255 } else { 0 };
    }
}

fn mask_lt(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] < a[n + i] { 255 } else { 0 };
    }
}

fn mask_le(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] <= a[n + i] { 255 } else { 0 };
    }
}

fn inclusive_range(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x >= a[n + i] && x <= a[n * 2 + i] {
            255
        } else {
            0
        };
    }
}

fn clamp_band(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x < 42 {
            42
        } else if x > 196 {
            196
        } else {
            x
        };
    }
}

fn select_mask(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] < 128 { a[n + i] } else { a[2 * n + i] };
    }
}

fn byte_lookup(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[n + index8(a[i])];
    }
}

fn word_lookup(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[n + usize::from(a[i])];
    }
}

fn absolute_scale(a: &[f32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = rounded(f32::abs(a[i] * 0.0078125f32 - 256.0f32));
    }
}

fn scale_add(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * 0.5f32 + a[n + i];
    }
}

fn square_root(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = f32::sqrt(a[i]);
    }
}

fn inverse_root(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = 1.0f32 / f32::sqrt(a[i]);
    }
}

fn magnitude(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = f32::sqrt(a[i] * a[i] + a[n + i] * a[n + i]);
    }
}

fn power_three(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * a[i] * a[i];
    }
}

fn replace_nan_bits(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let bits = a[i];
        d[i] = if (bits & 0x7fffffff) > 0x7f800000 {
            0
        } else {
            bits
        };
    }
}

fn finite_bits(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i] & 0x7f800000) == 0x7f800000 {
            0
        } else {
            255
        };
    }
}

fn count_nonzero(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        if a[i] != 0 {
            total += 1;
        }
    }
    d[0] = total;
}

fn any_nonzero(a: &[u8], d: &mut [u8], n: usize) {
    d[0] = 0;
    for i in 0usize..n {
        if a[i] != 0 {
            d[0] = 1;
            break;
        }
    }
}

fn sum_bytes(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let value = u32::from(a[i]);
        total += value;
    }
    d[0] = total;
}

fn moments(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    let mut squares = 0u32;
    for i in 0usize..n {
        let value = u32::from(a[i]);
        total += value;
        squares += value * value;
    }
    d[0] = total;
    d[1] = squares;
}

fn masked_sum_bytes(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        if a[n + i] >= 128 {
            let value = u32::from(a[i]);
            total += value;
        }
    }
    d[0] = total;
}

fn masked_moments(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    let mut squares = 0u32;
    for i in 0usize..n {
        if a[n + i] >= 128 {
            let value = u32::from(a[i]);
            total += value;
            squares += value * value;
        }
    }
    d[0] = total;
    d[1] = squares;
}

fn distance_l1(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = positive(i32::abs(
            signed(u32::from(a[i])) - signed(u32::from(a[n + i])),
        ));
        total += x;
    }
    d[0] = total;
}

fn distance_inf(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = positive(i32::abs(
            signed(u32::from(a[i])) - signed(u32::from(a[n + i])),
        ));
        if x > total {
            total = x;
        }
    }
    d[0] = total;
}

fn norm_l1(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = u32::from(a[i]);
        total += x;
    }
    d[0] = total;
}

fn norm_l2_squared(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = u32::from(a[i]);
        total += x * x;
    }
    d[0] = total;
}

fn norm_inf(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = u32::from(a[i]);
        if x > total {
            total = x;
        }
    }
    d[0] = total;
}

fn min_max_indices(a: &[u8], d: &mut [u32], n: usize) {
    let mut low = 0usize;
    let mut high = 0usize;
    for i in 0usize..n {
        if a[i] < a[low] {
            low = i;
        }
        if a[i] > a[high] {
            high = i;
        }
    }
    d[0] = as_word(low);
    d[1] = as_word(high);
    d[2] = u32::from(a[low]);
    d[3] = u32::from(a[high]);
}

fn columns_sum(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for j in 0usize..64 {
            let v = u32::from(a[j * n + i]);
            total += v;
        }
        d[i] = total;
    }
}

fn columns_sum_squares(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for j in 0usize..64 {
            let v = u32::from(a[j * n + i]);
            total += v * v;
        }
        d[i] = total;
    }
}

fn columns_min(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 255u32;
        for j in 0usize..64 {
            let v = u32::from(a[j * n + i]);
            if v < total {
                total = v;
            }
        }
        d[i] = total;
    }
}

fn columns_max(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for j in 0usize..64 {
            let v = u32::from(a[j * n + i]);
            if v > total {
                total = v;
            }
        }
        d[i] = total;
    }
}

fn rows_sum(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for j in 0usize..64 {
            let v = u32::from(a[i * 64 + j]);
            total += v;
        }
        d[i] = total;
    }
}

fn rows_sum_squares(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for j in 0usize..64 {
            let v = u32::from(a[i * 64 + j]);
            total += v * v;
        }
        d[i] = total;
    }
}

fn rows_min(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 255u32;
        for j in 0usize..64 {
            let v = u32::from(a[i * 64 + j]);
            if v < total {
                total = v;
            }
        }
        d[i] = total;
    }
}

fn rows_max(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for j in 0usize..64 {
            let v = u32::from(a[i * 64 + j]);
            if v > total {
                total = v;
            }
        }
        d[i] = total;
    }
}

fn row_arg_min(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut at = 0usize;
        for j in 0usize..64 {
            if a[i * 64 + j] < a[i * 64 + at] {
                at = j;
            }
        }
        d[i] = as_word(at);
    }
}

fn row_arg_max(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut at = 0usize;
        for j in 0usize..64 {
            if a[i * 64 + j] > a[i * 64 + at] {
                at = j;
            }
        }
        d[i] = as_word(at);
    }
}

fn transpose_square(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        for j in 0usize..n {
            d[j * n + i] = a[i * n + j];
        }
    }
}

fn threshold_binary(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x > 127 { 240 } else { 0 };
    }
}

fn threshold_binary_inv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x > 127 { 0 } else { 240 };
    }
}

fn threshold_trunc(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x > 127 { 127 } else { x };
    }
}

fn threshold_tozero(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x > 127 { x } else { 0 };
    }
}

fn threshold_tozero_inv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        d[i] = if x > 127 { 0 } else { x };
    }
}

fn accumulate_float(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let v = real(u32::from(a[i]));
        d[i] = d[i] + v;
    }
}

fn accumulate_float_masked(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        if a[n + i] >= 128 {
            let v = real(u32::from(a[i]));
            d[i] = d[i] + v;
        }
    }
}

fn accumulate_square(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let v = real(u32::from(a[i]));
        d[i] = d[i] + v * v;
    }
}

fn accumulate_square_masked(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        if a[n + i] >= 128 {
            let v = real(u32::from(a[i]));
            d[i] = d[i] + v * v;
        }
    }
}

fn accumulate_product(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let v = real(u32::from(a[i]));
        d[i] = d[i] + v * real(u32::from(a[n + i]));
    }
}

fn accumulate_product_masked(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        if a[n * 2 + i] >= 128 {
            let v = real(u32::from(a[i]));
            d[i] = d[i] + v * real(u32::from(a[n + i]));
        }
    }
}

fn accumulate_weighted(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let v = real(u32::from(a[i]));
        d[i] = v * 0.25f32 + d[i] * 0.75f32;
    }
}

fn accumulate_weighted_masked(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        if a[n + i] >= 128 {
            let v = real(u32::from(a[i]));
            d[i] = v * 0.25f32 + d[i] * 0.75f32;
        }
    }
}

fn linear_two_pass(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let left = if i == 0 { i } else { i - 1 };
        let right = if i + 1 == n { i } else { i + 1 };
        let f = 3 * u32::from(a[i]);
        let m = 3 * u32::from(a[n + i]);
        let fl = (f + u32::from(a[left])) >> 2;
        let fr = (f + u32::from(a[right])) >> 2;
        let ml = (3 * (m + u32::from(a[n + left]))) >> 2;
        let mr = (3 * (m + u32::from(a[n + right]))) >> 2;
        d[i * 2] = as8((fl + ml + 2) >> 2);
        d[i * 2 + 1] = as8((fr + mr + 2) >> 2);
    }
}

fn gather_pixels(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[index32(a[n + i] & 4095)];
    }
}

fn gray_q15(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 3;
        d[i] = as8((3735 * u32::from(a[x])
            + 19235 * u32::from(a[x + 1])
            + 9798 * u32::from(a[x + 2])
            + 16384)
            >> 15);
    }
}

fn blend_linear(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i * 4];
        let y = a[i * 4 + 1];
        let u = a[i * 4 + 2];
        let v = a[i * 4 + 3];
        d[i] = (x * u + y * v) / (u + v + 0.00001f32);
    }
}

fn composite_over(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let front = u32::from(a[x + 3]);
        for j in 0usize..4 {
            d[x + j] =
                clip(u32::from(a[x + j]) + (u32::from(a[y + j]) * (255 - front) + 128) / 255);
        }
    }
}

fn composite_dest_over(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let back = u32::from(a[y + 3]);
        for j in 0usize..4 {
            d[x + j] = clip((u32::from(a[x + j]) * (255 - back) + 128) / 255 + u32::from(a[y + j]));
        }
    }
}

fn composite_in(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let back = u32::from(a[y + 3]);
        for j in 0usize..4 {
            d[x + j] = clip((u32::from(a[x + j]) * (back) + 128) / 255);
        }
    }
}

fn composite_dest_in(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let front = u32::from(a[x + 3]);
        for j in 0usize..4 {
            d[x + j] = clip((u32::from(a[y + j]) * (front) + 128) / 255);
        }
    }
}

fn composite_out(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let back = u32::from(a[y + 3]);
        for j in 0usize..4 {
            d[x + j] = clip((u32::from(a[x + j]) * (255 - back) + 128) / 255);
        }
    }
}

fn composite_dest_out(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let front = u32::from(a[x + 3]);
        for j in 0usize..4 {
            d[x + j] = clip((u32::from(a[y + j]) * (255 - front) + 128) / 255);
        }
    }
}

fn composite_atop(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let front = u32::from(a[x + 3]);
        let back = u32::from(a[y + 3]);
        for j in 0usize..4 {
            d[x + j] = clip(
                (u32::from(a[x + j]) * (back) + 128) / 255
                    + (u32::from(a[y + j]) * (255 - front) + 128) / 255,
            );
        }
    }
}

fn composite_dest_atop(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let front = u32::from(a[x + 3]);
        let back = u32::from(a[y + 3]);
        for j in 0usize..4 {
            d[x + j] = clip(
                (u32::from(a[x + j]) * (255 - back) + 128) / 255
                    + (u32::from(a[y + j]) * (front) + 128) / 255,
            );
        }
    }
}

fn composite_xor(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        let front = u32::from(a[x + 3]);
        let back = u32::from(a[y + 3]);
        for j in 0usize..4 {
            d[x + j] = clip(
                (u32::from(a[x + j]) * (255 - back) + 128) / 255
                    + (u32::from(a[y + j]) * (255 - front) + 128) / 255,
            );
        }
    }
}

fn composite_plus(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 4;
        let y = x + n * 4;
        for j in 0usize..4 {
            d[x + j] = clip(u32::from(a[x + j]) + u32::from(a[y + j]));
        }
    }
}

fn area_round_even(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut total = 0u32;
        for y in 0usize..4 {
            let x = y * n * 4 + i * 4;
            total +=
                u32::from(a[x]) + u32::from(a[x + 1]) + u32::from(a[x + 2]) + u32::from(a[x + 3]);
        }
        d[i] = rounded(real(total) * 0.0625f32);
    }
}

fn clear_pixels(_: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = 0;
    }
}

fn pack_1_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 1)
            | ((u32::from(a[i + n]) & 1) << 1)
            | ((u32::from(a[i + n * 2]) & 1) << 2)
            | ((u32::from(a[i + n * 3]) & 1) << 3)
            | ((u32::from(a[i + n * 4]) & 1) << 4)
            | ((u32::from(a[i + n * 5]) & 1) << 5)
            | ((u32::from(a[i + n * 6]) & 1) << 6)
            | ((u32::from(a[i + n * 7]) & 1) << 7));
    }
}

fn unpack_1_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 1);
        d[i + n] = as8((u32::from(a[i]) >> 1) & 1);
        d[i + n * 2] = as8((u32::from(a[i]) >> 2) & 1);
        d[i + n * 3] = as8((u32::from(a[i]) >> 3) & 1);
        d[i + n * 4] = as8((u32::from(a[i]) >> 4) & 1);
        d[i + n * 5] = as8((u32::from(a[i]) >> 5) & 1);
        d[i + n * 6] = as8((u32::from(a[i]) >> 6) & 1);
        d[i + n * 7] = as8(u32::from(a[i]) >> 7);
    }
}

fn pack_2_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 3)
            | ((u32::from(a[i + n * 2]) & 3) << 2)
            | ((u32::from(a[i + n * 4]) & 3) << 4)
            | ((u32::from(a[i + n * 6]) & 3) << 6));
        d[i + n] = as8((u32::from(a[i + n]) & 3)
            | ((u32::from(a[i + n * 3]) & 3) << 2)
            | ((u32::from(a[i + n * 5]) & 3) << 4)
            | ((u32::from(a[i + n * 7]) & 3) << 6));
    }
}

fn unpack_2_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 3);
        d[i + n] = as8(u32::from(a[i + n]) & 3);
        d[i + n * 2] = as8((u32::from(a[i]) >> 2) & 3);
        d[i + n * 3] = as8((u32::from(a[i + n]) >> 2) & 3);
        d[i + n * 4] = as8((u32::from(a[i]) >> 4) & 3);
        d[i + n * 5] = as8((u32::from(a[i + n]) >> 4) & 3);
        d[i + n * 6] = as8(u32::from(a[i]) >> 6);
        d[i + n * 7] = as8(u32::from(a[i + n]) >> 6);
    }
}

fn pack_3_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 7)
            | ((u32::from(a[i + n * 4]) & 7) << 3)
            | (((u32::from(a[i + n * 7]) >> 1) & 3) << 6));
        d[i + n] = as8((u32::from(a[i + n]) & 7)
            | ((u32::from(a[i + n * 5]) & 7) << 3)
            | (((u32::from(a[i + n * 3]) >> 2) & 1) << 6)
            | ((u32::from(a[i + n * 7]) & 1) << 7));
        d[i + n * 2] = as8((u32::from(a[i + n * 2]) & 7)
            | ((u32::from(a[i + n * 6]) & 7) << 3)
            | ((u32::from(a[i + n * 3]) & 3) << 6));
    }
}

fn unpack_3_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 7);
        d[i + n] = as8(u32::from(a[i + n]) & 7);
        d[i + n * 2] = as8(u32::from(a[i + n * 2]) & 7);
        d[i + n * 3] =
            as8((u32::from(a[i + n * 2]) >> 6) | (((u32::from(a[i + n]) >> 6) & 1) << 2));
        d[i + n * 4] = as8((u32::from(a[i]) >> 3) & 7);
        d[i + n * 5] = as8((u32::from(a[i + n]) >> 3) & 7);
        d[i + n * 6] = as8((u32::from(a[i + n * 2]) >> 3) & 7);
        d[i + n * 7] = as8((u32::from(a[i + n]) >> 7) | ((u32::from(a[i]) >> 6) << 1));
    }
}

fn pack_4_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 15) | ((u32::from(a[i + n * 2]) & 15) << 4));
        d[i + n] = as8((u32::from(a[i + n]) & 15) | ((u32::from(a[i + n * 3]) & 15) << 4));
        d[i + n * 2] = as8((u32::from(a[i + n * 4]) & 15) | ((u32::from(a[i + n * 6]) & 15) << 4));
        d[i + n * 3] = as8((u32::from(a[i + n * 5]) & 15) | ((u32::from(a[i + n * 7]) & 15) << 4));
    }
}

fn unpack_4_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 15);
        d[i + n] = as8(u32::from(a[i + n]) & 15);
        d[i + n * 2] = as8(u32::from(a[i]) >> 4);
        d[i + n * 3] = as8(u32::from(a[i + n]) >> 4);
        d[i + n * 4] = as8(u32::from(a[i + n * 2]) & 15);
        d[i + n * 5] = as8(u32::from(a[i + n * 3]) & 15);
        d[i + n * 6] = as8(u32::from(a[i + n * 2]) >> 4);
        d[i + n * 7] = as8(u32::from(a[i + n * 3]) >> 4);
    }
}

fn pack_5_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 31) | (((u32::from(a[i + n * 4]) >> 2) & 7) << 5));
        d[i + n] = as8((u32::from(a[i + n]) & 31) | (((u32::from(a[i + n * 5]) >> 2) & 7) << 5));
        d[i + n * 2] =
            as8((u32::from(a[i + n * 2]) & 31) | (((u32::from(a[i + n * 6]) >> 2) & 7) << 5));
        d[i + n * 3] =
            as8((u32::from(a[i + n * 3]) & 31) | (((u32::from(a[i + n * 7]) >> 2) & 7) << 5));
        d[i + n * 4] = as8((u32::from(a[i + n * 4]) & 3)
            | ((u32::from(a[i + n * 5]) & 3) << 2)
            | ((u32::from(a[i + n * 6]) & 3) << 4)
            | ((u32::from(a[i + n * 7]) & 3) << 6));
    }
}

fn unpack_5_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 31);
        d[i + n] = as8(u32::from(a[i + n]) & 31);
        d[i + n * 2] = as8(u32::from(a[i + n * 2]) & 31);
        d[i + n * 3] = as8(u32::from(a[i + n * 3]) & 31);
        d[i + n * 4] = as8((u32::from(a[i + n * 4]) & 3) | ((u32::from(a[i]) >> 5) << 2));
        d[i + n * 5] =
            as8(((u32::from(a[i + n * 4]) >> 2) & 3) | ((u32::from(a[i + n]) >> 5) << 2));
        d[i + n * 6] =
            as8(((u32::from(a[i + n * 4]) >> 4) & 3) | ((u32::from(a[i + n * 2]) >> 5) << 2));
        d[i + n * 7] = as8((u32::from(a[i + n * 4]) >> 6) | ((u32::from(a[i + n * 3]) >> 5) << 2));
    }
}

fn pack_6_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 63) | (((u32::from(a[i + n * 3]) >> 4) & 3) << 6));
        d[i + n] = as8((u32::from(a[i + n]) & 63) | (((u32::from(a[i + n * 3]) >> 2) & 3) << 6));
        d[i + n * 2] = as8((u32::from(a[i + n * 2]) & 63) | ((u32::from(a[i + n * 3]) & 3) << 6));
        d[i + n * 3] =
            as8((u32::from(a[i + n * 4]) & 63) | (((u32::from(a[i + n * 7]) >> 4) & 3) << 6));
        d[i + n * 4] =
            as8((u32::from(a[i + n * 5]) & 63) | (((u32::from(a[i + n * 7]) >> 2) & 3) << 6));
        d[i + n * 5] = as8((u32::from(a[i + n * 6]) & 63) | ((u32::from(a[i + n * 7]) & 3) << 6));
    }
}

fn unpack_6_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 63);
        d[i + n] = as8(u32::from(a[i + n]) & 63);
        d[i + n * 2] = as8(u32::from(a[i + n * 2]) & 63);
        d[i + n * 3] = as8((u32::from(a[i + n * 2]) >> 6)
            | ((u32::from(a[i + n]) >> 6) << 2)
            | ((u32::from(a[i]) >> 6) << 4));
        d[i + n * 4] = as8(u32::from(a[i + n * 3]) & 63);
        d[i + n * 5] = as8(u32::from(a[i + n * 4]) & 63);
        d[i + n * 6] = as8(u32::from(a[i + n * 5]) & 63);
        d[i + n * 7] = as8((u32::from(a[i + n * 5]) >> 6)
            | ((u32::from(a[i + n * 4]) >> 6) << 2)
            | ((u32::from(a[i + n * 3]) >> 6) << 4));
    }
}

fn pack_7_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) & 127) | (((u32::from(a[i + n * 7]) >> 6) & 1) << 7));
        d[i + n] = as8((u32::from(a[i + n]) & 127) | (((u32::from(a[i + n * 7]) >> 5) & 1) << 7));
        d[i + n * 2] =
            as8((u32::from(a[i + n * 2]) & 127) | (((u32::from(a[i + n * 7]) >> 4) & 1) << 7));
        d[i + n * 3] =
            as8((u32::from(a[i + n * 3]) & 127) | (((u32::from(a[i + n * 7]) >> 3) & 1) << 7));
        d[i + n * 4] =
            as8((u32::from(a[i + n * 4]) & 127) | (((u32::from(a[i + n * 7]) >> 2) & 1) << 7));
        d[i + n * 5] =
            as8((u32::from(a[i + n * 5]) & 127) | (((u32::from(a[i + n * 7]) >> 1) & 1) << 7));
        d[i + n * 6] = as8((u32::from(a[i + n * 6]) & 127) | ((u32::from(a[i + n * 7]) & 1) << 7));
    }
}

fn unpack_7_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]) & 127);
        d[i + n] = as8(u32::from(a[i + n]) & 127);
        d[i + n * 2] = as8(u32::from(a[i + n * 2]) & 127);
        d[i + n * 3] = as8(u32::from(a[i + n * 3]) & 127);
        d[i + n * 4] = as8(u32::from(a[i + n * 4]) & 127);
        d[i + n * 5] = as8(u32::from(a[i + n * 5]) & 127);
        d[i + n * 6] = as8(u32::from(a[i + n * 6]) & 127);
        d[i + n * 7] = as8((u32::from(a[i + n * 6]) >> 7)
            | ((u32::from(a[i + n * 5]) >> 7) << 1)
            | ((u32::from(a[i + n * 4]) >> 7) << 2)
            | ((u32::from(a[i + n * 3]) >> 7) << 3)
            | ((u32::from(a[i + n * 2]) >> 7) << 4)
            | ((u32::from(a[i + n]) >> 7) << 5)
            | ((u32::from(a[i]) >> 7) << 6));
    }
}

fn pack_8_in_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]));
        d[i + n] = as8(u32::from(a[i + n]));
        d[i + n * 2] = as8(u32::from(a[i + n * 2]));
        d[i + n * 3] = as8(u32::from(a[i + n * 3]));
        d[i + n * 4] = as8(u32::from(a[i + n * 4]));
        d[i + n * 5] = as8(u32::from(a[i + n * 5]));
        d[i + n * 6] = as8(u32::from(a[i + n * 6]));
        d[i + n * 7] = as8(u32::from(a[i + n * 7]));
    }
}

fn unpack_8_from_8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8(u32::from(a[i]));
        d[i + n] = as8(u32::from(a[i + n]));
        d[i + n * 2] = as8(u32::from(a[i + n * 2]));
        d[i + n * 3] = as8(u32::from(a[i + n * 3]));
        d[i + n * 4] = as8(u32::from(a[i + n * 4]));
        d[i + n * 5] = as8(u32::from(a[i + n * 5]));
        d[i + n * 6] = as8(u32::from(a[i + n * 6]));
        d[i + n * 7] = as8(u32::from(a[i + n * 7]));
    }
}

fn pack_1_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 1)
                | ((u32::from(a[i + n]) & 1) << 1)
                | ((u32::from(a[i + n * 2]) & 1) << 2)
                | ((u32::from(a[i + n * 3]) & 1) << 3)
                | ((u32::from(a[i + n * 4]) & 1) << 4)
                | ((u32::from(a[i + n * 5]) & 1) << 5)
                | ((u32::from(a[i + n * 6]) & 1) << 6)
                | ((u32::from(a[i + n * 7]) & 1) << 7)
                | ((u32::from(a[i + n * 8]) & 1) << 8)
                | ((u32::from(a[i + n * 9]) & 1) << 9)
                | ((u32::from(a[i + n * 10]) & 1) << 10)
                | ((u32::from(a[i + n * 11]) & 1) << 11)
                | ((u32::from(a[i + n * 12]) & 1) << 12)
                | ((u32::from(a[i + n * 13]) & 1) << 13)
                | ((u32::from(a[i + n * 14]) & 1) << 14)
                | ((u32::from(a[i + n * 15]) & 1) << 15),
        );
    }
}

fn unpack_1_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 1);
        d[i + n] = as16((u32::from(a[i]) >> 1) & 1);
        d[i + n * 2] = as16((u32::from(a[i]) >> 2) & 1);
        d[i + n * 3] = as16((u32::from(a[i]) >> 3) & 1);
        d[i + n * 4] = as16((u32::from(a[i]) >> 4) & 1);
        d[i + n * 5] = as16((u32::from(a[i]) >> 5) & 1);
        d[i + n * 6] = as16((u32::from(a[i]) >> 6) & 1);
        d[i + n * 7] = as16((u32::from(a[i]) >> 7) & 1);
        d[i + n * 8] = as16((u32::from(a[i]) >> 8) & 1);
        d[i + n * 9] = as16((u32::from(a[i]) >> 9) & 1);
        d[i + n * 10] = as16((u32::from(a[i]) >> 10) & 1);
        d[i + n * 11] = as16((u32::from(a[i]) >> 11) & 1);
        d[i + n * 12] = as16((u32::from(a[i]) >> 12) & 1);
        d[i + n * 13] = as16((u32::from(a[i]) >> 13) & 1);
        d[i + n * 14] = as16((u32::from(a[i]) >> 14) & 1);
        d[i + n * 15] = as16(u32::from(a[i]) >> 15);
    }
}

fn pack_2_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 3)
                | ((u32::from(a[i + n * 2]) & 3) << 2)
                | ((u32::from(a[i + n * 4]) & 3) << 4)
                | ((u32::from(a[i + n * 6]) & 3) << 6)
                | ((u32::from(a[i + n * 8]) & 3) << 8)
                | ((u32::from(a[i + n * 10]) & 3) << 10)
                | ((u32::from(a[i + n * 12]) & 3) << 12)
                | ((u32::from(a[i + n * 14]) & 3) << 14),
        );
        d[i + n] = as16(
            (u32::from(a[i + n]) & 3)
                | ((u32::from(a[i + n * 3]) & 3) << 2)
                | ((u32::from(a[i + n * 5]) & 3) << 4)
                | ((u32::from(a[i + n * 7]) & 3) << 6)
                | ((u32::from(a[i + n * 9]) & 3) << 8)
                | ((u32::from(a[i + n * 11]) & 3) << 10)
                | ((u32::from(a[i + n * 13]) & 3) << 12)
                | ((u32::from(a[i + n * 15]) & 3) << 14),
        );
    }
}

fn unpack_2_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 3);
        d[i + n] = as16(u32::from(a[i + n]) & 3);
        d[i + n * 2] = as16((u32::from(a[i]) >> 2) & 3);
        d[i + n * 3] = as16((u32::from(a[i + n]) >> 2) & 3);
        d[i + n * 4] = as16((u32::from(a[i]) >> 4) & 3);
        d[i + n * 5] = as16((u32::from(a[i + n]) >> 4) & 3);
        d[i + n * 6] = as16((u32::from(a[i]) >> 6) & 3);
        d[i + n * 7] = as16((u32::from(a[i + n]) >> 6) & 3);
        d[i + n * 8] = as16((u32::from(a[i]) >> 8) & 3);
        d[i + n * 9] = as16((u32::from(a[i + n]) >> 8) & 3);
        d[i + n * 10] = as16((u32::from(a[i]) >> 10) & 3);
        d[i + n * 11] = as16((u32::from(a[i + n]) >> 10) & 3);
        d[i + n * 12] = as16((u32::from(a[i]) >> 12) & 3);
        d[i + n * 13] = as16((u32::from(a[i + n]) >> 12) & 3);
        d[i + n * 14] = as16(u32::from(a[i]) >> 14);
        d[i + n * 15] = as16(u32::from(a[i + n]) >> 14);
    }
}

fn pack_3_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 7)
                | ((u32::from(a[i + n * 3]) & 7) << 3)
                | ((u32::from(a[i + n * 6]) & 7) << 6)
                | ((u32::from(a[i + n * 9]) & 7) << 9)
                | ((u32::from(a[i + n * 12]) & 7) << 12)
                | ((u32::from(a[i + n * 15]) & 1) << 15),
        );
        d[i + n] = as16(
            (u32::from(a[i + n]) & 7)
                | ((u32::from(a[i + n * 4]) & 7) << 3)
                | ((u32::from(a[i + n * 7]) & 7) << 6)
                | ((u32::from(a[i + n * 10]) & 7) << 9)
                | ((u32::from(a[i + n * 13]) & 7) << 12)
                | (((u32::from(a[i + n * 15]) >> 1) & 1) << 15),
        );
        d[i + n * 2] = as16(
            (u32::from(a[i + n * 2]) & 7)
                | ((u32::from(a[i + n * 5]) & 7) << 3)
                | ((u32::from(a[i + n * 8]) & 7) << 6)
                | ((u32::from(a[i + n * 11]) & 7) << 9)
                | ((u32::from(a[i + n * 14]) & 7) << 12)
                | (((u32::from(a[i + n * 15]) >> 2) & 1) << 15),
        );
    }
}

fn unpack_3_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 7);
        d[i + n] = as16(u32::from(a[i + n]) & 7);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 7);
        d[i + n * 3] = as16((u32::from(a[i]) >> 3) & 7);
        d[i + n * 4] = as16((u32::from(a[i + n]) >> 3) & 7);
        d[i + n * 5] = as16((u32::from(a[i + n * 2]) >> 3) & 7);
        d[i + n * 6] = as16((u32::from(a[i]) >> 6) & 7);
        d[i + n * 7] = as16((u32::from(a[i + n]) >> 6) & 7);
        d[i + n * 8] = as16((u32::from(a[i + n * 2]) >> 6) & 7);
        d[i + n * 9] = as16((u32::from(a[i]) >> 9) & 7);
        d[i + n * 10] = as16((u32::from(a[i + n]) >> 9) & 7);
        d[i + n * 11] = as16((u32::from(a[i + n * 2]) >> 9) & 7);
        d[i + n * 12] = as16((u32::from(a[i]) >> 12) & 7);
        d[i + n * 13] = as16((u32::from(a[i + n]) >> 12) & 7);
        d[i + n * 14] = as16((u32::from(a[i + n * 2]) >> 12) & 7);
        d[i + n * 15] = as16(
            (u32::from(a[i]) >> 15)
                | ((u32::from(a[i + n]) >> 15) << 1)
                | ((u32::from(a[i + n * 2]) >> 15) << 2),
        );
    }
}

fn pack_4_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 15)
                | ((u32::from(a[i + n * 2]) & 15) << 4)
                | ((u32::from(a[i + n * 4]) & 15) << 8)
                | ((u32::from(a[i + n * 6]) & 15) << 12),
        );
        d[i + n] = as16(
            (u32::from(a[i + n]) & 15)
                | ((u32::from(a[i + n * 3]) & 15) << 4)
                | ((u32::from(a[i + n * 5]) & 15) << 8)
                | ((u32::from(a[i + n * 7]) & 15) << 12),
        );
        d[i + n * 2] = as16(
            (u32::from(a[i + n * 8]) & 15)
                | ((u32::from(a[i + n * 10]) & 15) << 4)
                | ((u32::from(a[i + n * 12]) & 15) << 8)
                | ((u32::from(a[i + n * 14]) & 15) << 12),
        );
        d[i + n * 3] = as16(
            (u32::from(a[i + n * 9]) & 15)
                | ((u32::from(a[i + n * 11]) & 15) << 4)
                | ((u32::from(a[i + n * 13]) & 15) << 8)
                | ((u32::from(a[i + n * 15]) & 15) << 12),
        );
    }
}

fn unpack_4_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 15);
        d[i + n] = as16(u32::from(a[i + n]) & 15);
        d[i + n * 2] = as16((u32::from(a[i]) >> 4) & 15);
        d[i + n * 3] = as16((u32::from(a[i + n]) >> 4) & 15);
        d[i + n * 4] = as16((u32::from(a[i]) >> 8) & 15);
        d[i + n * 5] = as16((u32::from(a[i + n]) >> 8) & 15);
        d[i + n * 6] = as16(u32::from(a[i]) >> 12);
        d[i + n * 7] = as16(u32::from(a[i + n]) >> 12);
        d[i + n * 8] = as16(u32::from(a[i + n * 2]) & 15);
        d[i + n * 9] = as16(u32::from(a[i + n * 3]) & 15);
        d[i + n * 10] = as16((u32::from(a[i + n * 2]) >> 4) & 15);
        d[i + n * 11] = as16((u32::from(a[i + n * 3]) >> 4) & 15);
        d[i + n * 12] = as16((u32::from(a[i + n * 2]) >> 8) & 15);
        d[i + n * 13] = as16((u32::from(a[i + n * 3]) >> 8) & 15);
        d[i + n * 14] = as16(u32::from(a[i + n * 2]) >> 12);
        d[i + n * 15] = as16(u32::from(a[i + n * 3]) >> 12);
    }
}

fn pack_5_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 31)
                | ((u32::from(a[i + n * 5]) & 31) << 5)
                | ((u32::from(a[i + n * 10]) & 31) << 10)
                | ((u32::from(a[i + n * 15]) & 1) << 15),
        );
        d[i + n] = as16(
            (u32::from(a[i + n]) & 31)
                | ((u32::from(a[i + n * 6]) & 31) << 5)
                | ((u32::from(a[i + n * 11]) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 1) & 1) << 15),
        );
        d[i + n * 2] = as16(
            (u32::from(a[i + n * 2]) & 31)
                | ((u32::from(a[i + n * 7]) & 31) << 5)
                | ((u32::from(a[i + n * 12]) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 2) & 1) << 15),
        );
        d[i + n * 3] = as16(
            (u32::from(a[i + n * 3]) & 31)
                | ((u32::from(a[i + n * 8]) & 31) << 5)
                | ((u32::from(a[i + n * 13]) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 3) & 1) << 15),
        );
        d[i + n * 4] = as16(
            (u32::from(a[i + n * 4]) & 31)
                | ((u32::from(a[i + n * 9]) & 31) << 5)
                | ((u32::from(a[i + n * 14]) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 4) & 1) << 15),
        );
    }
}

fn unpack_5_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 31);
        d[i + n] = as16(u32::from(a[i + n]) & 31);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 31);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 31);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 31);
        d[i + n * 5] = as16((u32::from(a[i]) >> 5) & 31);
        d[i + n * 6] = as16((u32::from(a[i + n]) >> 5) & 31);
        d[i + n * 7] = as16((u32::from(a[i + n * 2]) >> 5) & 31);
        d[i + n * 8] = as16((u32::from(a[i + n * 3]) >> 5) & 31);
        d[i + n * 9] = as16((u32::from(a[i + n * 4]) >> 5) & 31);
        d[i + n * 10] = as16((u32::from(a[i]) >> 10) & 31);
        d[i + n * 11] = as16((u32::from(a[i + n]) >> 10) & 31);
        d[i + n * 12] = as16((u32::from(a[i + n * 2]) >> 10) & 31);
        d[i + n * 13] = as16((u32::from(a[i + n * 3]) >> 10) & 31);
        d[i + n * 14] = as16((u32::from(a[i + n * 4]) >> 10) & 31);
        d[i + n * 15] = as16(
            (u32::from(a[i]) >> 15)
                | ((u32::from(a[i + n]) >> 15) << 1)
                | ((u32::from(a[i + n * 2]) >> 15) << 2)
                | ((u32::from(a[i + n * 3]) >> 15) << 3)
                | ((u32::from(a[i + n * 4]) >> 15) << 4),
        );
    }
}

fn pack_6_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 63)
                | ((u32::from(a[i + n * 4]) & 63) << 6)
                | ((u32::from(a[i + n * 3]) & 15) << 12),
        );
        d[i + n] = as16(
            (u32::from(a[i + n]) & 63)
                | ((u32::from(a[i + n * 5]) & 63) << 6)
                | (((u32::from(a[i + n * 3]) >> 4) & 3) << 12)
                | ((u32::from(a[i + n * 7]) & 3) << 14),
        );
        d[i + n * 2] = as16(
            (u32::from(a[i + n * 2]) & 63)
                | ((u32::from(a[i + n * 6]) & 63) << 6)
                | (((u32::from(a[i + n * 7]) >> 2) & 15) << 12),
        );
        d[i + n * 3] = as16(
            (u32::from(a[i + n * 8]) & 63)
                | ((u32::from(a[i + n * 12]) & 63) << 6)
                | ((u32::from(a[i + n * 11]) & 15) << 12),
        );
        d[i + n * 4] = as16(
            (u32::from(a[i + n * 9]) & 63)
                | ((u32::from(a[i + n * 13]) & 63) << 6)
                | (((u32::from(a[i + n * 11]) >> 4) & 3) << 12)
                | ((u32::from(a[i + n * 15]) & 3) << 14),
        );
        d[i + n * 5] = as16(
            (u32::from(a[i + n * 10]) & 63)
                | ((u32::from(a[i + n * 14]) & 63) << 6)
                | (((u32::from(a[i + n * 15]) >> 2) & 15) << 12),
        );
    }
}

fn unpack_6_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 63);
        d[i + n] = as16(u32::from(a[i + n]) & 63);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 63);
        d[i + n * 3] = as16((u32::from(a[i]) >> 12) | (((u32::from(a[i + n]) >> 12) & 3) << 4));
        d[i + n * 4] = as16((u32::from(a[i]) >> 6) & 63);
        d[i + n * 5] = as16((u32::from(a[i + n]) >> 6) & 63);
        d[i + n * 6] = as16((u32::from(a[i + n * 2]) >> 6) & 63);
        d[i + n * 7] = as16((u32::from(a[i + n]) >> 14) | ((u32::from(a[i + n * 2]) >> 12) << 2));
        d[i + n * 8] = as16(u32::from(a[i + n * 3]) & 63);
        d[i + n * 9] = as16(u32::from(a[i + n * 4]) & 63);
        d[i + n * 10] = as16(u32::from(a[i + n * 5]) & 63);
        d[i + n * 11] =
            as16((u32::from(a[i + n * 3]) >> 12) | (((u32::from(a[i + n * 4]) >> 12) & 3) << 4));
        d[i + n * 12] = as16((u32::from(a[i + n * 3]) >> 6) & 63);
        d[i + n * 13] = as16((u32::from(a[i + n * 4]) >> 6) & 63);
        d[i + n * 14] = as16((u32::from(a[i + n * 5]) >> 6) & 63);
        d[i + n * 15] =
            as16((u32::from(a[i + n * 4]) >> 14) | ((u32::from(a[i + n * 5]) >> 12) << 2));
    }
}

fn pack_7_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            (u32::from(a[i]) & 127)
                | ((u32::from(a[i + n * 8]) & 127) << 7)
                | ((u32::from(a[i + n * 7]) & 3) << 14),
        );
        d[i + n] = as16(
            (u32::from(a[i + n]) & 127)
                | ((u32::from(a[i + n * 9]) & 127) << 7)
                | (((u32::from(a[i + n * 7]) >> 2) & 3) << 14),
        );
        d[i + n * 2] = as16(
            (u32::from(a[i + n * 2]) & 127)
                | ((u32::from(a[i + n * 10]) & 127) << 7)
                | (((u32::from(a[i + n * 7]) >> 4) & 3) << 14),
        );
        d[i + n * 3] = as16(
            (u32::from(a[i + n * 3]) & 127)
                | ((u32::from(a[i + n * 11]) & 127) << 7)
                | (((u32::from(a[i + n * 7]) >> 6) & 1) << 14)
                | ((u32::from(a[i + n * 15]) & 1) << 15),
        );
        d[i + n * 4] = as16(
            (u32::from(a[i + n * 4]) & 127)
                | ((u32::from(a[i + n * 12]) & 127) << 7)
                | (((u32::from(a[i + n * 15]) >> 1) & 3) << 14),
        );
        d[i + n * 5] = as16(
            (u32::from(a[i + n * 5]) & 127)
                | ((u32::from(a[i + n * 13]) & 127) << 7)
                | (((u32::from(a[i + n * 15]) >> 3) & 3) << 14),
        );
        d[i + n * 6] = as16(
            (u32::from(a[i + n * 6]) & 127)
                | ((u32::from(a[i + n * 14]) & 127) << 7)
                | (((u32::from(a[i + n * 15]) >> 5) & 3) << 14),
        );
    }
}

fn unpack_7_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 127);
        d[i + n] = as16(u32::from(a[i + n]) & 127);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 127);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 127);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 127);
        d[i + n * 5] = as16(u32::from(a[i + n * 5]) & 127);
        d[i + n * 6] = as16(u32::from(a[i + n * 6]) & 127);
        d[i + n * 7] = as16(
            (u32::from(a[i]) >> 14)
                | ((u32::from(a[i + n]) >> 14) << 2)
                | ((u32::from(a[i + n * 2]) >> 14) << 4)
                | (((u32::from(a[i + n * 3]) >> 14) & 1) << 6),
        );
        d[i + n * 8] = as16((u32::from(a[i]) >> 7) & 127);
        d[i + n * 9] = as16((u32::from(a[i + n]) >> 7) & 127);
        d[i + n * 10] = as16((u32::from(a[i + n * 2]) >> 7) & 127);
        d[i + n * 11] = as16((u32::from(a[i + n * 3]) >> 7) & 127);
        d[i + n * 12] = as16((u32::from(a[i + n * 4]) >> 7) & 127);
        d[i + n * 13] = as16((u32::from(a[i + n * 5]) >> 7) & 127);
        d[i + n * 14] = as16((u32::from(a[i + n * 6]) >> 7) & 127);
        d[i + n * 15] = as16(
            (u32::from(a[i + n * 3]) >> 15)
                | ((u32::from(a[i + n * 4]) >> 14) << 1)
                | ((u32::from(a[i + n * 5]) >> 14) << 3)
                | ((u32::from(a[i + n * 6]) >> 14) << 5),
        );
    }
}

fn pack_8_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 255) | ((u32::from(a[i + n * 2]) & 255) << 8));
        d[i + n] = as16((u32::from(a[i + n]) & 255) | ((u32::from(a[i + n * 3]) & 255) << 8));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 4]) & 255) | ((u32::from(a[i + n * 6]) & 255) << 8));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 5]) & 255) | ((u32::from(a[i + n * 7]) & 255) << 8));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 8]) & 255) | ((u32::from(a[i + n * 10]) & 255) << 8));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 9]) & 255) | ((u32::from(a[i + n * 11]) & 255) << 8));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 12]) & 255) | ((u32::from(a[i + n * 14]) & 255) << 8));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 13]) & 255) | ((u32::from(a[i + n * 15]) & 255) << 8));
    }
}

fn unpack_8_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 255);
        d[i + n] = as16(u32::from(a[i + n]) & 255);
        d[i + n * 2] = as16(u32::from(a[i]) >> 8);
        d[i + n * 3] = as16(u32::from(a[i + n]) >> 8);
        d[i + n * 4] = as16(u32::from(a[i + n * 2]) & 255);
        d[i + n * 5] = as16(u32::from(a[i + n * 3]) & 255);
        d[i + n * 6] = as16(u32::from(a[i + n * 2]) >> 8);
        d[i + n * 7] = as16(u32::from(a[i + n * 3]) >> 8);
        d[i + n * 8] = as16(u32::from(a[i + n * 4]) & 255);
        d[i + n * 9] = as16(u32::from(a[i + n * 5]) & 255);
        d[i + n * 10] = as16(u32::from(a[i + n * 4]) >> 8);
        d[i + n * 11] = as16(u32::from(a[i + n * 5]) >> 8);
        d[i + n * 12] = as16(u32::from(a[i + n * 6]) & 255);
        d[i + n * 13] = as16(u32::from(a[i + n * 7]) & 255);
        d[i + n * 14] = as16(u32::from(a[i + n * 6]) >> 8);
        d[i + n * 15] = as16(u32::from(a[i + n * 7]) >> 8);
    }
}

fn pack_9_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 511) | ((u32::from(a[i + n * 8]) & 127) << 9));
        d[i + n] = as16((u32::from(a[i + n]) & 511) | ((u32::from(a[i + n * 9]) & 127) << 9));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 2]) & 511) | ((u32::from(a[i + n * 10]) & 127) << 9));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 3]) & 511) | ((u32::from(a[i + n * 11]) & 127) << 9));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 4]) & 511) | ((u32::from(a[i + n * 12]) & 127) << 9));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 5]) & 511) | ((u32::from(a[i + n * 13]) & 127) << 9));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 6]) & 511) | ((u32::from(a[i + n * 14]) & 127) << 9));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 7]) & 511) | ((u32::from(a[i + n * 15]) & 127) << 9));
        d[i + n * 8] = as16(
            ((u32::from(a[i + n * 8]) >> 7) & 3)
                | (((u32::from(a[i + n * 9]) >> 7) & 3) << 2)
                | (((u32::from(a[i + n * 10]) >> 7) & 3) << 4)
                | (((u32::from(a[i + n * 11]) >> 7) & 3) << 6)
                | (((u32::from(a[i + n * 12]) >> 7) & 3) << 8)
                | (((u32::from(a[i + n * 13]) >> 7) & 3) << 10)
                | (((u32::from(a[i + n * 14]) >> 7) & 3) << 12)
                | (((u32::from(a[i + n * 15]) >> 7) & 3) << 14),
        );
    }
}

fn unpack_9_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 511);
        d[i + n] = as16(u32::from(a[i + n]) & 511);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 511);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 511);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 511);
        d[i + n * 5] = as16(u32::from(a[i + n * 5]) & 511);
        d[i + n * 6] = as16(u32::from(a[i + n * 6]) & 511);
        d[i + n * 7] = as16(u32::from(a[i + n * 7]) & 511);
        d[i + n * 8] = as16((u32::from(a[i]) >> 9) | ((u32::from(a[i + n * 8]) & 3) << 7));
        d[i + n * 9] =
            as16((u32::from(a[i + n]) >> 9) | (((u32::from(a[i + n * 8]) >> 2) & 3) << 7));
        d[i + n * 10] =
            as16((u32::from(a[i + n * 2]) >> 9) | (((u32::from(a[i + n * 8]) >> 4) & 3) << 7));
        d[i + n * 11] =
            as16((u32::from(a[i + n * 3]) >> 9) | (((u32::from(a[i + n * 8]) >> 6) & 3) << 7));
        d[i + n * 12] =
            as16((u32::from(a[i + n * 4]) >> 9) | (((u32::from(a[i + n * 8]) >> 8) & 3) << 7));
        d[i + n * 13] =
            as16((u32::from(a[i + n * 5]) >> 9) | (((u32::from(a[i + n * 8]) >> 10) & 3) << 7));
        d[i + n * 14] =
            as16((u32::from(a[i + n * 6]) >> 9) | (((u32::from(a[i + n * 8]) >> 12) & 3) << 7));
        d[i + n * 15] =
            as16((u32::from(a[i + n * 7]) >> 9) | ((u32::from(a[i + n * 8]) >> 14) << 7));
    }
}

fn pack_10_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 1023) | ((u32::from(a[i + n * 8]) & 63) << 10));
        d[i + n] = as16((u32::from(a[i + n]) & 1023) | ((u32::from(a[i + n * 9]) & 63) << 10));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 2]) & 1023) | ((u32::from(a[i + n * 10]) & 63) << 10));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 3]) & 1023) | ((u32::from(a[i + n * 11]) & 63) << 10));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 4]) & 1023) | ((u32::from(a[i + n * 12]) & 63) << 10));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 5]) & 1023) | ((u32::from(a[i + n * 13]) & 63) << 10));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 6]) & 1023) | ((u32::from(a[i + n * 14]) & 63) << 10));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 7]) & 1023) | ((u32::from(a[i + n * 15]) & 63) << 10));
        d[i + n * 8] = as16(
            ((u32::from(a[i + n * 8]) >> 6) & 15)
                | (((u32::from(a[i + n * 9]) >> 6) & 15) << 4)
                | (((u32::from(a[i + n * 10]) >> 6) & 15) << 8)
                | (((u32::from(a[i + n * 11]) >> 6) & 15) << 12),
        );
        d[i + n * 9] = as16(
            ((u32::from(a[i + n * 12]) >> 6) & 15)
                | (((u32::from(a[i + n * 13]) >> 6) & 15) << 4)
                | (((u32::from(a[i + n * 14]) >> 6) & 15) << 8)
                | (((u32::from(a[i + n * 15]) >> 6) & 15) << 12),
        );
    }
}

fn unpack_10_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 1023);
        d[i + n] = as16(u32::from(a[i + n]) & 1023);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 1023);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 1023);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 1023);
        d[i + n * 5] = as16(u32::from(a[i + n * 5]) & 1023);
        d[i + n * 6] = as16(u32::from(a[i + n * 6]) & 1023);
        d[i + n * 7] = as16(u32::from(a[i + n * 7]) & 1023);
        d[i + n * 8] = as16((u32::from(a[i]) >> 10) | ((u32::from(a[i + n * 8]) & 15) << 6));
        d[i + n * 9] =
            as16((u32::from(a[i + n]) >> 10) | (((u32::from(a[i + n * 8]) >> 4) & 15) << 6));
        d[i + n * 10] =
            as16((u32::from(a[i + n * 2]) >> 10) | (((u32::from(a[i + n * 8]) >> 8) & 15) << 6));
        d[i + n * 11] =
            as16((u32::from(a[i + n * 3]) >> 10) | ((u32::from(a[i + n * 8]) >> 12) << 6));
        d[i + n * 12] =
            as16((u32::from(a[i + n * 4]) >> 10) | ((u32::from(a[i + n * 9]) & 15) << 6));
        d[i + n * 13] =
            as16((u32::from(a[i + n * 5]) >> 10) | (((u32::from(a[i + n * 9]) >> 4) & 15) << 6));
        d[i + n * 14] =
            as16((u32::from(a[i + n * 6]) >> 10) | (((u32::from(a[i + n * 9]) >> 8) & 15) << 6));
        d[i + n * 15] =
            as16((u32::from(a[i + n * 7]) >> 10) | ((u32::from(a[i + n * 9]) >> 12) << 6));
    }
}

fn pack_11_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 255) | ((u32::from(a[i + n]) & 255) << 8));
        d[i + n] = as16((u32::from(a[i + n * 2]) & 255) | ((u32::from(a[i + n * 3]) & 255) << 8));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 4]) & 255) | ((u32::from(a[i + n * 5]) & 255) << 8));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 6]) & 255) | ((u32::from(a[i + n * 7]) & 255) << 8));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 8]) & 255) | ((u32::from(a[i + n * 9]) & 255) << 8));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 10]) & 255) | ((u32::from(a[i + n * 11]) & 255) << 8));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 12]) & 255) | ((u32::from(a[i + n * 13]) & 255) << 8));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 14]) & 255) | ((u32::from(a[i + n * 15]) & 255) << 8));
        d[i + n * 8] = as16(
            ((u32::from(a[i]) >> 8) & 7)
                | (((u32::from(a[i + n * 3]) >> 8) & 7) << 3)
                | (((u32::from(a[i + n * 6]) >> 8) & 7) << 6)
                | (((u32::from(a[i + n * 9]) >> 8) & 7) << 9)
                | (((u32::from(a[i + n * 12]) >> 8) & 7) << 12)
                | (((u32::from(a[i + n * 15]) >> 8) & 1) << 15),
        );
        d[i + n * 9] = as16(
            ((u32::from(a[i + n]) >> 8) & 7)
                | (((u32::from(a[i + n * 4]) >> 8) & 7) << 3)
                | (((u32::from(a[i + n * 7]) >> 8) & 7) << 6)
                | (((u32::from(a[i + n * 10]) >> 8) & 7) << 9)
                | (((u32::from(a[i + n * 13]) >> 8) & 7) << 12)
                | (((u32::from(a[i + n * 15]) >> 9) & 1) << 15),
        );
        d[i + n * 10] = as16(
            ((u32::from(a[i + n * 2]) >> 8) & 7)
                | (((u32::from(a[i + n * 5]) >> 8) & 7) << 3)
                | (((u32::from(a[i + n * 8]) >> 8) & 7) << 6)
                | (((u32::from(a[i + n * 11]) >> 8) & 7) << 9)
                | (((u32::from(a[i + n * 14]) >> 8) & 7) << 12)
                | (((u32::from(a[i + n * 15]) >> 10) & 1) << 15),
        );
    }
}

fn unpack_11_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 255) | ((u32::from(a[i + n * 8]) & 7) << 8));
        d[i + n] = as16((u32::from(a[i]) >> 8) | ((u32::from(a[i + n * 9]) & 7) << 8));
        d[i + n * 2] = as16((u32::from(a[i + n]) & 255) | ((u32::from(a[i + n * 10]) & 7) << 8));
        d[i + n * 3] =
            as16((u32::from(a[i + n]) >> 8) | (((u32::from(a[i + n * 8]) >> 3) & 7) << 8));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 2]) & 255) | (((u32::from(a[i + n * 9]) >> 3) & 7) << 8));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 2]) >> 8) | (((u32::from(a[i + n * 10]) >> 3) & 7) << 8));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 3]) & 255) | (((u32::from(a[i + n * 8]) >> 6) & 7) << 8));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 3]) >> 8) | (((u32::from(a[i + n * 9]) >> 6) & 7) << 8));
        d[i + n * 8] =
            as16((u32::from(a[i + n * 4]) & 255) | (((u32::from(a[i + n * 10]) >> 6) & 7) << 8));
        d[i + n * 9] =
            as16((u32::from(a[i + n * 4]) >> 8) | (((u32::from(a[i + n * 8]) >> 9) & 7) << 8));
        d[i + n * 10] =
            as16((u32::from(a[i + n * 5]) & 255) | (((u32::from(a[i + n * 9]) >> 9) & 7) << 8));
        d[i + n * 11] =
            as16((u32::from(a[i + n * 5]) >> 8) | (((u32::from(a[i + n * 10]) >> 9) & 7) << 8));
        d[i + n * 12] =
            as16((u32::from(a[i + n * 6]) & 255) | (((u32::from(a[i + n * 8]) >> 12) & 7) << 8));
        d[i + n * 13] =
            as16((u32::from(a[i + n * 6]) >> 8) | (((u32::from(a[i + n * 9]) >> 12) & 7) << 8));
        d[i + n * 14] =
            as16((u32::from(a[i + n * 7]) & 255) | (((u32::from(a[i + n * 10]) >> 12) & 7) << 8));
        d[i + n * 15] = as16(
            (u32::from(a[i + n * 7]) >> 8)
                | ((u32::from(a[i + n * 8]) >> 15) << 8)
                | ((u32::from(a[i + n * 9]) >> 15) << 9)
                | ((u32::from(a[i + n * 10]) >> 15) << 10),
        );
    }
}

fn pack_12_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 4095) | ((u32::from(a[i + n * 8]) & 15) << 12));
        d[i + n] = as16((u32::from(a[i + n]) & 4095) | ((u32::from(a[i + n * 9]) & 15) << 12));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 2]) & 4095) | ((u32::from(a[i + n * 10]) & 15) << 12));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 3]) & 4095) | ((u32::from(a[i + n * 11]) & 15) << 12));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 4]) & 4095) | ((u32::from(a[i + n * 12]) & 15) << 12));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 5]) & 4095) | ((u32::from(a[i + n * 13]) & 15) << 12));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 6]) & 4095) | ((u32::from(a[i + n * 14]) & 15) << 12));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 7]) & 4095) | ((u32::from(a[i + n * 15]) & 15) << 12));
        d[i + n * 8] = as16(
            ((u32::from(a[i + n * 8]) >> 4) & 255) | (((u32::from(a[i + n * 9]) >> 4) & 255) << 8),
        );
        d[i + n * 9] = as16(
            ((u32::from(a[i + n * 10]) >> 4) & 255)
                | (((u32::from(a[i + n * 11]) >> 4) & 255) << 8),
        );
        d[i + n * 10] = as16(
            ((u32::from(a[i + n * 12]) >> 4) & 255)
                | (((u32::from(a[i + n * 13]) >> 4) & 255) << 8),
        );
        d[i + n * 11] = as16(
            ((u32::from(a[i + n * 14]) >> 4) & 255)
                | (((u32::from(a[i + n * 15]) >> 4) & 255) << 8),
        );
    }
}

fn unpack_12_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 4095);
        d[i + n] = as16(u32::from(a[i + n]) & 4095);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 4095);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 4095);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 4095);
        d[i + n * 5] = as16(u32::from(a[i + n * 5]) & 4095);
        d[i + n * 6] = as16(u32::from(a[i + n * 6]) & 4095);
        d[i + n * 7] = as16(u32::from(a[i + n * 7]) & 4095);
        d[i + n * 8] = as16((u32::from(a[i]) >> 12) | ((u32::from(a[i + n * 8]) & 255) << 4));
        d[i + n * 9] = as16((u32::from(a[i + n]) >> 12) | ((u32::from(a[i + n * 8]) >> 8) << 4));
        d[i + n * 10] =
            as16((u32::from(a[i + n * 2]) >> 12) | ((u32::from(a[i + n * 9]) & 255) << 4));
        d[i + n * 11] =
            as16((u32::from(a[i + n * 3]) >> 12) | ((u32::from(a[i + n * 9]) >> 8) << 4));
        d[i + n * 12] =
            as16((u32::from(a[i + n * 4]) >> 12) | ((u32::from(a[i + n * 10]) & 255) << 4));
        d[i + n * 13] =
            as16((u32::from(a[i + n * 5]) >> 12) | ((u32::from(a[i + n * 10]) >> 8) << 4));
        d[i + n * 14] =
            as16((u32::from(a[i + n * 6]) >> 12) | ((u32::from(a[i + n * 11]) & 255) << 4));
        d[i + n * 15] =
            as16((u32::from(a[i + n * 7]) >> 12) | ((u32::from(a[i + n * 11]) >> 8) << 4));
    }
}

fn pack_13_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 255) | ((u32::from(a[i + n]) & 255) << 8));
        d[i + n] = as16((u32::from(a[i + n * 2]) & 255) | ((u32::from(a[i + n * 3]) & 255) << 8));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 4]) & 255) | ((u32::from(a[i + n * 5]) & 255) << 8));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 6]) & 255) | ((u32::from(a[i + n * 7]) & 255) << 8));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 8]) & 255) | ((u32::from(a[i + n * 9]) & 255) << 8));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 10]) & 255) | ((u32::from(a[i + n * 11]) & 255) << 8));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 12]) & 255) | ((u32::from(a[i + n * 13]) & 255) << 8));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 14]) & 255) | ((u32::from(a[i + n * 15]) & 255) << 8));
        d[i + n * 8] = as16(
            ((u32::from(a[i]) >> 8) & 31)
                | (((u32::from(a[i + n * 5]) >> 8) & 31) << 5)
                | (((u32::from(a[i + n * 10]) >> 8) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 8) & 1) << 15),
        );
        d[i + n * 9] = as16(
            ((u32::from(a[i + n]) >> 8) & 31)
                | (((u32::from(a[i + n * 6]) >> 8) & 31) << 5)
                | (((u32::from(a[i + n * 11]) >> 8) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 9) & 1) << 15),
        );
        d[i + n * 10] = as16(
            ((u32::from(a[i + n * 2]) >> 8) & 31)
                | (((u32::from(a[i + n * 7]) >> 8) & 31) << 5)
                | (((u32::from(a[i + n * 12]) >> 8) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 10) & 1) << 15),
        );
        d[i + n * 11] = as16(
            ((u32::from(a[i + n * 3]) >> 8) & 31)
                | (((u32::from(a[i + n * 8]) >> 8) & 31) << 5)
                | (((u32::from(a[i + n * 13]) >> 8) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 11) & 1) << 15),
        );
        d[i + n * 12] = as16(
            ((u32::from(a[i + n * 4]) >> 8) & 31)
                | (((u32::from(a[i + n * 9]) >> 8) & 31) << 5)
                | (((u32::from(a[i + n * 14]) >> 8) & 31) << 10)
                | (((u32::from(a[i + n * 15]) >> 12) & 1) << 15),
        );
    }
}

fn unpack_13_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 255) | ((u32::from(a[i + n * 8]) & 31) << 8));
        d[i + n] = as16((u32::from(a[i]) >> 8) | ((u32::from(a[i + n * 9]) & 31) << 8));
        d[i + n * 2] = as16((u32::from(a[i + n]) & 255) | ((u32::from(a[i + n * 10]) & 31) << 8));
        d[i + n * 3] = as16((u32::from(a[i + n]) >> 8) | ((u32::from(a[i + n * 11]) & 31) << 8));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 2]) & 255) | ((u32::from(a[i + n * 12]) & 31) << 8));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 2]) >> 8) | (((u32::from(a[i + n * 8]) >> 5) & 31) << 8));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 3]) & 255) | (((u32::from(a[i + n * 9]) >> 5) & 31) << 8));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 3]) >> 8) | (((u32::from(a[i + n * 10]) >> 5) & 31) << 8));
        d[i + n * 8] =
            as16((u32::from(a[i + n * 4]) & 255) | (((u32::from(a[i + n * 11]) >> 5) & 31) << 8));
        d[i + n * 9] =
            as16((u32::from(a[i + n * 4]) >> 8) | (((u32::from(a[i + n * 12]) >> 5) & 31) << 8));
        d[i + n * 10] =
            as16((u32::from(a[i + n * 5]) & 255) | (((u32::from(a[i + n * 8]) >> 10) & 31) << 8));
        d[i + n * 11] =
            as16((u32::from(a[i + n * 5]) >> 8) | (((u32::from(a[i + n * 9]) >> 10) & 31) << 8));
        d[i + n * 12] =
            as16((u32::from(a[i + n * 6]) & 255) | (((u32::from(a[i + n * 10]) >> 10) & 31) << 8));
        d[i + n * 13] =
            as16((u32::from(a[i + n * 6]) >> 8) | (((u32::from(a[i + n * 11]) >> 10) & 31) << 8));
        d[i + n * 14] =
            as16((u32::from(a[i + n * 7]) & 255) | (((u32::from(a[i + n * 12]) >> 10) & 31) << 8));
        d[i + n * 15] = as16(
            (u32::from(a[i + n * 7]) >> 8)
                | ((u32::from(a[i + n * 8]) >> 15) << 8)
                | ((u32::from(a[i + n * 9]) >> 15) << 9)
                | ((u32::from(a[i + n * 10]) >> 15) << 10)
                | ((u32::from(a[i + n * 11]) >> 15) << 11)
                | ((u32::from(a[i + n * 12]) >> 15) << 12),
        );
    }
}

fn pack_14_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 16383) | ((u32::from(a[i + n * 14]) & 3) << 14));
        d[i + n] =
            as16((u32::from(a[i + n]) & 16383) | (((u32::from(a[i + n * 14]) >> 2) & 3) << 14));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 2]) & 16383) | (((u32::from(a[i + n * 14]) >> 4) & 3) << 14));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 3]) & 16383) | (((u32::from(a[i + n * 14]) >> 6) & 3) << 14));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 4]) & 16383) | (((u32::from(a[i + n * 14]) >> 8) & 3) << 14));
        d[i + n * 5] = as16(
            (u32::from(a[i + n * 5]) & 16383) | (((u32::from(a[i + n * 14]) >> 10) & 3) << 14),
        );
        d[i + n * 6] = as16(
            (u32::from(a[i + n * 6]) & 16383) | (((u32::from(a[i + n * 14]) >> 12) & 3) << 14),
        );
        d[i + n * 7] =
            as16((u32::from(a[i + n * 7]) & 16383) | ((u32::from(a[i + n * 15]) & 3) << 14));
        d[i + n * 8] =
            as16((u32::from(a[i + n * 8]) & 16383) | (((u32::from(a[i + n * 15]) >> 2) & 3) << 14));
        d[i + n * 9] =
            as16((u32::from(a[i + n * 9]) & 16383) | (((u32::from(a[i + n * 15]) >> 4) & 3) << 14));
        d[i + n * 10] = as16(
            (u32::from(a[i + n * 10]) & 16383) | (((u32::from(a[i + n * 15]) >> 6) & 3) << 14),
        );
        d[i + n * 11] = as16(
            (u32::from(a[i + n * 11]) & 16383) | (((u32::from(a[i + n * 15]) >> 8) & 3) << 14),
        );
        d[i + n * 12] = as16(
            (u32::from(a[i + n * 12]) & 16383) | (((u32::from(a[i + n * 15]) >> 10) & 3) << 14),
        );
        d[i + n * 13] = as16(
            (u32::from(a[i + n * 13]) & 16383) | (((u32::from(a[i + n * 15]) >> 12) & 3) << 14),
        );
    }
}

fn unpack_14_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 16383);
        d[i + n] = as16(u32::from(a[i + n]) & 16383);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 16383);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 16383);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 16383);
        d[i + n * 5] = as16(u32::from(a[i + n * 5]) & 16383);
        d[i + n * 6] = as16(u32::from(a[i + n * 6]) & 16383);
        d[i + n * 7] = as16(u32::from(a[i + n * 7]) & 16383);
        d[i + n * 8] = as16(u32::from(a[i + n * 8]) & 16383);
        d[i + n * 9] = as16(u32::from(a[i + n * 9]) & 16383);
        d[i + n * 10] = as16(u32::from(a[i + n * 10]) & 16383);
        d[i + n * 11] = as16(u32::from(a[i + n * 11]) & 16383);
        d[i + n * 12] = as16(u32::from(a[i + n * 12]) & 16383);
        d[i + n * 13] = as16(u32::from(a[i + n * 13]) & 16383);
        d[i + n * 14] = as16(
            (u32::from(a[i]) >> 14)
                | ((u32::from(a[i + n]) >> 14) << 2)
                | ((u32::from(a[i + n * 2]) >> 14) << 4)
                | ((u32::from(a[i + n * 3]) >> 14) << 6)
                | ((u32::from(a[i + n * 4]) >> 14) << 8)
                | ((u32::from(a[i + n * 5]) >> 14) << 10)
                | ((u32::from(a[i + n * 6]) >> 14) << 12),
        );
        d[i + n * 15] = as16(
            (u32::from(a[i + n * 7]) >> 14)
                | ((u32::from(a[i + n * 8]) >> 14) << 2)
                | ((u32::from(a[i + n * 9]) >> 14) << 4)
                | ((u32::from(a[i + n * 10]) >> 14) << 6)
                | ((u32::from(a[i + n * 11]) >> 14) << 8)
                | ((u32::from(a[i + n * 12]) >> 14) << 10)
                | ((u32::from(a[i + n * 13]) >> 14) << 12),
        );
    }
}

fn pack_15_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16((u32::from(a[i]) & 32767) | ((u32::from(a[i + n * 15]) & 1) << 15));
        d[i + n] =
            as16((u32::from(a[i + n]) & 32767) | (((u32::from(a[i + n * 15]) >> 1) & 1) << 15));
        d[i + n * 2] =
            as16((u32::from(a[i + n * 2]) & 32767) | (((u32::from(a[i + n * 15]) >> 2) & 1) << 15));
        d[i + n * 3] =
            as16((u32::from(a[i + n * 3]) & 32767) | (((u32::from(a[i + n * 15]) >> 3) & 1) << 15));
        d[i + n * 4] =
            as16((u32::from(a[i + n * 4]) & 32767) | (((u32::from(a[i + n * 15]) >> 4) & 1) << 15));
        d[i + n * 5] =
            as16((u32::from(a[i + n * 5]) & 32767) | (((u32::from(a[i + n * 15]) >> 5) & 1) << 15));
        d[i + n * 6] =
            as16((u32::from(a[i + n * 6]) & 32767) | (((u32::from(a[i + n * 15]) >> 6) & 1) << 15));
        d[i + n * 7] =
            as16((u32::from(a[i + n * 7]) & 32767) | (((u32::from(a[i + n * 15]) >> 7) & 1) << 15));
        d[i + n * 8] =
            as16((u32::from(a[i + n * 8]) & 32767) | (((u32::from(a[i + n * 15]) >> 8) & 1) << 15));
        d[i + n * 9] =
            as16((u32::from(a[i + n * 9]) & 32767) | (((u32::from(a[i + n * 15]) >> 9) & 1) << 15));
        d[i + n * 10] = as16(
            (u32::from(a[i + n * 10]) & 32767) | (((u32::from(a[i + n * 15]) >> 10) & 1) << 15),
        );
        d[i + n * 11] = as16(
            (u32::from(a[i + n * 11]) & 32767) | (((u32::from(a[i + n * 15]) >> 11) & 1) << 15),
        );
        d[i + n * 12] = as16(
            (u32::from(a[i + n * 12]) & 32767) | (((u32::from(a[i + n * 15]) >> 12) & 1) << 15),
        );
        d[i + n * 13] = as16(
            (u32::from(a[i + n * 13]) & 32767) | (((u32::from(a[i + n * 15]) >> 13) & 1) << 15),
        );
        d[i + n * 14] = as16(
            (u32::from(a[i + n * 14]) & 32767) | (((u32::from(a[i + n * 15]) >> 14) & 1) << 15),
        );
    }
}

fn unpack_15_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) & 32767);
        d[i + n] = as16(u32::from(a[i + n]) & 32767);
        d[i + n * 2] = as16(u32::from(a[i + n * 2]) & 32767);
        d[i + n * 3] = as16(u32::from(a[i + n * 3]) & 32767);
        d[i + n * 4] = as16(u32::from(a[i + n * 4]) & 32767);
        d[i + n * 5] = as16(u32::from(a[i + n * 5]) & 32767);
        d[i + n * 6] = as16(u32::from(a[i + n * 6]) & 32767);
        d[i + n * 7] = as16(u32::from(a[i + n * 7]) & 32767);
        d[i + n * 8] = as16(u32::from(a[i + n * 8]) & 32767);
        d[i + n * 9] = as16(u32::from(a[i + n * 9]) & 32767);
        d[i + n * 10] = as16(u32::from(a[i + n * 10]) & 32767);
        d[i + n * 11] = as16(u32::from(a[i + n * 11]) & 32767);
        d[i + n * 12] = as16(u32::from(a[i + n * 12]) & 32767);
        d[i + n * 13] = as16(u32::from(a[i + n * 13]) & 32767);
        d[i + n * 14] = as16(u32::from(a[i + n * 14]) & 32767);
        d[i + n * 15] = as16(
            (u32::from(a[i]) >> 15)
                | ((u32::from(a[i + n]) >> 15) << 1)
                | ((u32::from(a[i + n * 2]) >> 15) << 2)
                | ((u32::from(a[i + n * 3]) >> 15) << 3)
                | ((u32::from(a[i + n * 4]) >> 15) << 4)
                | ((u32::from(a[i + n * 5]) >> 15) << 5)
                | ((u32::from(a[i + n * 6]) >> 15) << 6)
                | ((u32::from(a[i + n * 7]) >> 15) << 7)
                | ((u32::from(a[i + n * 8]) >> 15) << 8)
                | ((u32::from(a[i + n * 9]) >> 15) << 9)
                | ((u32::from(a[i + n * 10]) >> 15) << 10)
                | ((u32::from(a[i + n * 11]) >> 15) << 11)
                | ((u32::from(a[i + n * 12]) >> 15) << 12)
                | ((u32::from(a[i + n * 13]) >> 15) << 13)
                | ((u32::from(a[i + n * 14]) >> 15) << 14),
        );
    }
}

fn pack_16_in_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]));
        d[i + n] = as16(u32::from(a[i + n]));
        d[i + n * 2] = as16(u32::from(a[i + n * 2]));
        d[i + n * 3] = as16(u32::from(a[i + n * 3]));
        d[i + n * 4] = as16(u32::from(a[i + n * 4]));
        d[i + n * 5] = as16(u32::from(a[i + n * 5]));
        d[i + n * 6] = as16(u32::from(a[i + n * 6]));
        d[i + n * 7] = as16(u32::from(a[i + n * 7]));
        d[i + n * 8] = as16(u32::from(a[i + n * 8]));
        d[i + n * 9] = as16(u32::from(a[i + n * 9]));
        d[i + n * 10] = as16(u32::from(a[i + n * 10]));
        d[i + n * 11] = as16(u32::from(a[i + n * 11]));
        d[i + n * 12] = as16(u32::from(a[i + n * 12]));
        d[i + n * 13] = as16(u32::from(a[i + n * 13]));
        d[i + n * 14] = as16(u32::from(a[i + n * 14]));
        d[i + n * 15] = as16(u32::from(a[i + n * 15]));
    }
}

fn unpack_16_from_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]));
        d[i + n] = as16(u32::from(a[i + n]));
        d[i + n * 2] = as16(u32::from(a[i + n * 2]));
        d[i + n * 3] = as16(u32::from(a[i + n * 3]));
        d[i + n * 4] = as16(u32::from(a[i + n * 4]));
        d[i + n * 5] = as16(u32::from(a[i + n * 5]));
        d[i + n * 6] = as16(u32::from(a[i + n * 6]));
        d[i + n * 7] = as16(u32::from(a[i + n * 7]));
        d[i + n * 8] = as16(u32::from(a[i + n * 8]));
        d[i + n * 9] = as16(u32::from(a[i + n * 9]));
        d[i + n * 10] = as16(u32::from(a[i + n * 10]));
        d[i + n * 11] = as16(u32::from(a[i + n * 11]));
        d[i + n * 12] = as16(u32::from(a[i + n * 12]));
        d[i + n * 13] = as16(u32::from(a[i + n * 13]));
        d[i + n * 14] = as16(u32::from(a[i + n * 14]));
        d[i + n * 15] = as16(u32::from(a[i + n * 15]));
    }
}

fn pack_stream_32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let start = i * 32;
        let width = i % 32 + 1;
        let mask = top32() >> as_word(32 - width);
        let mut output = start;
        let mut buffer = 0u32;
        let mut shift = 0usize;
        for j in 0usize..32 {
            let value = a[start + j] & mask;
            buffer = buffer | left32(value, as_word(shift));
            shift += width;
            if shift >= 32 {
                d[output] = buffer;
                output += 1;
                shift -= 32;
                buffer = if shift == 0 {
                    0
                } else {
                    value >> as_word(width - shift)
                };
            }
        }
    }
}

fn unpack_stream_32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let start = i * 32;
        let width = i % 32 + 1;
        let mask = top32() >> as_word(32 - width);
        for j in 0usize..32 {
            let bit = j * width;
            let x = start + bit / 32;
            let offset = bit % 32;
            let mut value = a[x] >> as_word(offset);
            if offset + width > 32 {
                value = value | left32(a[x + 1], as_word(32 - offset));
            }
            d[start + j] = value & mask;
        }
    }
}

fn pack_stream_32_base(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let start = i * 32;
        let width = i % 32 + 1;
        let mask = top32() >> as_word(32 - width);
        let mut output = start;
        let mut buffer = 0u32;
        let mut shift = 0usize;
        for j in 0usize..32 {
            let value = delta32(a[start + j]) & mask;
            buffer = buffer | left32(value, as_word(shift));
            shift += width;
            if shift >= 32 {
                d[output] = buffer;
                output += 1;
                shift -= 32;
                buffer = if shift == 0 {
                    0
                } else {
                    value >> as_word(width - shift)
                };
            }
        }
    }
}

fn unpack_stream_32_base(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let start = i * 32;
        let width = i % 32 + 1;
        let mask = top32() >> as_word(32 - width);
        for j in 0usize..32 {
            let bit = j * width;
            let x = start + bit / 32;
            let offset = bit % 32;
            let mut value = a[x] >> as_word(offset);
            if offset + width > 32 {
                value = value | left32(a[x + 1], as_word(32 - offset));
            }
            d[start + j] = restore32(value & mask);
        }
    }
}

fn pack_stream_64(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let start = i * 64;
        let width = i % 64 + 1;
        let mask = top64() >> (64 - width);
        let mut output = start;
        let mut buffer = 0u64;
        let mut shift = 0usize;
        for j in 0usize..64 {
            let value = a[start + j] & mask;
            buffer = buffer | left64(value, as_word(shift));
            shift += width;
            if shift >= 64 {
                d[output] = buffer;
                output += 1;
                shift -= 64;
                buffer = if shift == 0 {
                    0
                } else {
                    value >> (width - shift)
                };
            }
        }
    }
}

fn unpack_stream_64(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let start = i * 64;
        let width = i % 64 + 1;
        let mask = top64() >> (64 - width);
        for j in 0usize..64 {
            let bit = j * width;
            let x = start + bit / 64;
            let offset = bit % 64;
            let mut value = a[x] >> offset;
            if offset + width > 64 {
                value = value | left64(a[x + 1], as_word(64 - offset));
            }
            d[start + j] = value & mask;
        }
    }
}

fn pack_stream_64_base(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let start = i * 64;
        let width = i % 64 + 1;
        let mask = top64() >> (64 - width);
        let mut output = start;
        let mut buffer = 0u64;
        let mut shift = 0usize;
        for j in 0usize..64 {
            let value = delta64(a[start + j]) & mask;
            buffer = buffer | left64(value, as_word(shift));
            shift += width;
            if shift >= 64 {
                d[output] = buffer;
                output += 1;
                shift -= 64;
                buffer = if shift == 0 {
                    0
                } else {
                    value >> (width - shift)
                };
            }
        }
    }
}

fn unpack_stream_64_base(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let start = i * 64;
        let width = i % 64 + 1;
        let mask = top64() >> (64 - width);
        for j in 0usize..64 {
            let bit = j * width;
            let x = start + bit / 64;
            let offset = bit % 64;
            let mut value = a[x] >> offset;
            if offset + width > 64 {
                value = value | left64(a[x + 1], as_word(64 - offset));
            }
            d[start + j] = restore64(value & mask);
        }
    }
}

fn matvec_float(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let mut total = 0.0f32;
        for j in 0usize..63 {
            total += a[i * 63 + j] * a[n * 63 + j];
        }
        d[i] = total;
    }
}

fn matvec_float_bias(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let mut total = 0.0f32;
        for j in 0usize..63 {
            total += a[i * 63 + j] * a[n * 63 + j];
        }
        d[i] = total + a[n * 63 + 63 + i];
    }
}

fn matvec_mixed(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let mut total = 0.0f32;
        for j in 0usize..63 {
            total += bf(a[i * 63 + j]) * real(u32::from(a[n * 63 + j]));
        }
        d[i] = total;
    }
}

fn matvec_mixed_bias(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let mut total = 0.0f32;
        for j in 0usize..63 {
            total += bf(a[i * 63 + j]) * real(u32::from(a[n * 63 + j]));
        }
        d[i] = total + real(u32::from(a[n * 63 + 63 + i]));
    }
}

fn matvec_bfloat(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let mut total = 0.0f32;
        for j in 0usize..63 {
            total += bf(a[i * 63 + j]) * bf(a[n * 63 + j]);
        }
        d[i] = total;
    }
}

fn matvec_bfloat_bias(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let mut total = 0.0f32;
        for j in 0usize..63 {
            total += bf(a[i * 63 + j]) * bf(a[n * 63 + j]);
        }
        d[i] = total + bf(a[n * 63 + 63 + i]);
    }
}

fn key_sort(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i];
    }
    let mut stack = [0usize; 128];
    let mut depth = 0usize;
    let mut lo = 0usize;
    let mut hi = n;
    loop {
        if hi <= lo + 1 {
            if depth == 0 {
                break;
            }
            depth -= 2;
            lo = stack[depth];
            hi = stack[depth + 1];
            continue;
        }
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if value < pivot {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at - lo < end - at {
            stack[depth] = at + 1;
            stack[depth + 1] = hi;
            hi = at;
        } else {
            stack[depth] = lo;
            stack[depth + 1] = at;
            lo = at + 1;
        }
        depth += 2;
    }
}

fn key_partial(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i];
    }
    let mut stack = [0usize; 128];
    let mut depth = 0usize;
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    loop {
        if hi <= lo + 1 {
            if depth == 0 {
                break;
            }
            depth -= 2;
            lo = stack[depth];
            hi = stack[depth + 1];
            continue;
        }
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if value < pivot {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at >= target {
            hi = at;
            continue;
        }
        if at - lo < end - at {
            stack[depth] = at + 1;
            stack[depth + 1] = hi;
            hi = at;
        } else {
            stack[depth] = lo;
            stack[depth + 1] = at;
            lo = at + 1;
        }
        depth += 2;
    }
}

fn key_select(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i];
    }
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    while hi > lo + 1 {
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if value < pivot {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at == target {
            break;
        }
        if at < target {
            lo = at + 1;
        } else {
            hi = at;
        }
    }
}

fn index_sort(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = as_word(i);
    }
    let mut stack = [0usize; 128];
    let mut depth = 0usize;
    let mut lo = 0usize;
    let mut hi = n;
    loop {
        if hi <= lo + 1 {
            if depth == 0 {
                break;
            }
            depth -= 2;
            lo = stack[depth];
            hi = stack[depth + 1];
            continue;
        }
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if a[index32(value)] < a[index32(pivot)] {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at - lo < end - at {
            stack[depth] = at + 1;
            stack[depth + 1] = hi;
            hi = at;
        } else {
            stack[depth] = lo;
            stack[depth + 1] = at;
            lo = at + 1;
        }
        depth += 2;
    }
}

fn index_partial(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = as_word(i);
    }
    let mut stack = [0usize; 128];
    let mut depth = 0usize;
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    loop {
        if hi <= lo + 1 {
            if depth == 0 {
                break;
            }
            depth -= 2;
            lo = stack[depth];
            hi = stack[depth + 1];
            continue;
        }
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if a[index32(value)] < a[index32(pivot)] {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at >= target {
            hi = at;
            continue;
        }
        if at - lo < end - at {
            stack[depth] = at + 1;
            stack[depth + 1] = hi;
            hi = at;
        } else {
            stack[depth] = lo;
            stack[depth + 1] = at;
            lo = at + 1;
        }
        depth += 2;
    }
}

fn index_select(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = as_word(i);
    }
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    while hi > lo + 1 {
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if a[index32(value)] < a[index32(pivot)] {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at == target {
            break;
        }
        if at < target {
            lo = at + 1;
        } else {
            hi = at;
        }
    }
}

fn stable_index_sort(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = as_word(i);
    }
    let mut stack = [0usize; 128];
    let mut depth = 0usize;
    let mut lo = 0usize;
    let mut hi = n;
    loop {
        if hi <= lo + 1 {
            if depth == 0 {
                break;
            }
            depth -= 2;
            lo = stack[depth];
            hi = stack[depth + 1];
            continue;
        }
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if a[index32(value)] < a[index32(pivot)]
                || (a[index32(value)] == a[index32(pivot)] && value < pivot)
            {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at - lo < end - at {
            stack[depth] = at + 1;
            stack[depth + 1] = hi;
            hi = at;
        } else {
            stack[depth] = lo;
            stack[depth + 1] = at;
            lo = at + 1;
        }
        depth += 2;
    }
}

fn stable_index_partial(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = as_word(i);
    }
    let mut stack = [0usize; 128];
    let mut depth = 0usize;
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    loop {
        if hi <= lo + 1 {
            if depth == 0 {
                break;
            }
            depth -= 2;
            lo = stack[depth];
            hi = stack[depth + 1];
            continue;
        }
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if a[index32(value)] < a[index32(pivot)]
                || (a[index32(value)] == a[index32(pivot)] && value < pivot)
            {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at >= target {
            hi = at;
            continue;
        }
        if at - lo < end - at {
            stack[depth] = at + 1;
            stack[depth + 1] = hi;
            hi = at;
        } else {
            stack[depth] = lo;
            stack[depth + 1] = at;
            lo = at + 1;
        }
        depth += 2;
    }
}

fn stable_index_select(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = as_word(i);
    }
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    while hi > lo + 1 {
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid];
        d[mid] = d[end];
        let mut at = lo;
        for j in lo..end {
            let value = d[j];
            if a[index32(value)] < a[index32(pivot)]
                || (a[index32(value)] == a[index32(pivot)] && value < pivot)
            {
                d[j] = d[at];
                d[at] = value;
                at += 1;
            }
        }
        d[end] = d[at];
        d[at] = pivot;
        if at == target {
            break;
        }
        if at < target {
            lo = at + 1;
        } else {
            hi = at;
        }
    }
}

trait Digest {
    fn digest(self) -> u64;
    fn value(x: u64) -> Self;
}

impl Digest for u8 {
    fn digest(self) -> u64 {
        self as u64
    }
    fn value(x: u64) -> Self {
        x as u8
    }
}

impl Digest for u16 {
    fn digest(self) -> u64 {
        self as u64
    }
    fn value(x: u64) -> Self {
        x as u16
    }
}

impl Digest for u32 {
    fn digest(self) -> u64 {
        self as u64
    }
    fn value(x: u64) -> Self {
        x as u32
    }
}

impl Digest for u64 {
    fn digest(self) -> u64 {
        self as u64
    }
    fn value(x: u64) -> Self {
        x as u64
    }
}

impl Digest for f32 {
    fn digest(self) -> u64 {
        self.to_bits() as u64
    }
    fn value(x: u64) -> Self {
        x as f32
    }
}

fn run<A: Copy, B: Copy + Default + Digest>(
    rounds: usize,
    n: usize,
    size: usize,
    count: usize,
    limit: u64,
    full_bitmap: bool,
    prepare: Option<fn(&mut [A], usize)>,
    kernel: fn(&[A], &mut [B], usize),
    cast: fn(u64) -> A,
) -> (u128, u64) {
    let mut seed = 12648430;
    let mut a: Vec<_> = (0..size)
        .map(|_| {
            seed = next(seed);
            cast(if std::mem::size_of::<A>() == 8 {
                seed
            } else {
                (seed >> 32) & limit
            })
        })
        .collect();
    if let Some(init) = prepare {
        init(&mut a, n)
    }
    let mut d = vec![B::default(); count];
    if full_bitmap {
        d[..1024].fill(B::value(u64::MAX));
        d[1024] = B::value(65536);
    }
    let start = Instant::now();
    for r in 0..rounds {
        if prepare.is_none() {
            a[r % size] = cast((r as u64) & limit);
        }
        kernel(std::hint::black_box(&a), &mut d, n);
        std::hint::black_box(&d);
    }
    let ns = start.elapsed().as_nanos();
    let digest = d.into_iter().fold(14695981039346656037u64, |h, x| {
        (h ^ x.digest()).wrapping_mul(1099511628211)
    });
    (ns * 1000 / (rounds * n) as u128, digest)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let arg = args.next().unwrap();
    if arg == "list" {
        print!("sample2_u8\t1903\nbox2_u8\t633\nsample4_u8\t2031\nbox4_u8\t95\ncenter_four_u8\t449\nthree_of_4_u8\t936\nthree_of_8_u8\t950\nquarter_three_of_four_u8\t175\nhalf_three_of_four_u8\t171\nbox_three_of_eight_h2_u8\t185\nbox_three_of_eight_h3_u8\t132\npair_u8\t935\nlinear2_u8\t709\nbilinear2_u8\t153\nrepeat2_u8\t1231\nnearest_u8\t1071\nlinear_cols_u8\t439\nsample2_uv_u8\t1122\nbox2_uv_u8\t339\nbox4_uv_u8\t75\nsample6_uv_u8\t1153\nbox6_uv_u8\t371\npair_uv_u8\t692\nlinear2_uv_u8\t298\nbilinear2_uv_u8\t83\nrepeat2_uv_u8\t713\nnearest_uv_u8\t576\nlinear_cols_uv_u8\t241\nsample2_argb_u8\t708\nbox2_argb_u8\t180\nbox4_argb_u8\t40\nsample6_argb_u8\t696\nbox6_argb_u8\t183\nrepeat2_argb_u8\t359\nnearest_argb_u8\t432\nlinear_cols_argb_u8\t157\nvertical_mean_u8\t1255\nvertical_mix_u8\t899\naccumulate_u8\t1411\nsample2_u16\t2141\nbox2_u16\t575\nsample4_u16\t2029\nbox4_u16\t157\ncenter_four_u16\t502\nthree_of_4_u16\t869\nthree_of_8_u16\t915\nquarter_three_of_four_u16\t186\nhalf_three_of_four_u16\t139\nbox_three_of_eight_h2_u16\t196\nbox_three_of_eight_h3_u16\t145\npair_u16\t1221\nlinear2_u16\t630\nbilinear2_u16\t156\nrepeat2_u16\t1375\nnearest_u16\t1075\nlinear_cols_u16\t411\nbox2_uv_u16\t379\nbox4_uv_u16\t76\nbox6_uv_u16\t412\npair_uv_u16\t706\nlinear2_uv_u16\t341\nbilinear2_uv_u16\t82\nvertical_mean_u16\t1108\nvertical_mix_u16\t893\naccumulate_u16\t2123\ncolumns_5_u8\t698\ncolumns_varying_u8\t138\ncolumns_3_u8\t879\ncolumns_4_u8\t861\ncolumns_wide_u8\t168\ncolumns_5_u16\t717\ncolumns_varying_u16\t134\ncolumns_wide_u16\t137\ncolumns_varying_uv_u8\t103\ncolumns_3_uv_u8\t395\ncolumns_varying_uv_u16\t104\nsum_tall_rows\t70\ntranspose_8_u8\t382\ntranspose_16_u8\t170\ntranspose_uv_8_u8\t328\ntranspose_uv_16_u8\t138\ntranspose_8_u16\t410\ntranspose_4_u32\t1629\ntranspose_7_u32\t1002\ntranspose_rgb_7_u8\t120\nmean_merge_uv_1\t500\nmean_merge_uv_2\t307\nreduce_depth_1\t839\nreduce_depth_2\t587\nexpand_bgr\t624\nexpand_rgb\t709\nalpha_first\t669\nswap_rgb\t939\ndrop_alpha\t965\nreverse_drop_alpha\t935\ngray_to_bgra\t657\nswap_uv\t1115\ncopy_alpha\t2026\nextract_alpha\t1938\nset_alpha\t1659\nextract_luma\t2026\neven_bytes\t1961\nodd_bytes\t1904\nshuffle_4\t439\nshuffle_8\t227\nunpack_565\t433\npack_565\t825\ndither_565\t316\nunpack_1555\t384\npack_1555\t646\nunpack_4444\t429\npack_4444\t672\nexpand_channels\t556\nreduce_channels\t696\nunpack_1010102\t714\npack_1010102\t418\nexpand_channels_swap\t556\nreduce_channels_swap\t696\nunpack_1010102_swap\t706\npack_1010102_swap\t454\nswap_10bit\t874\nsplit_uv\t670\nmerge_uv\t1116\nsplit_rgb\t441\nmerge_rgb\t272\nsplit_argb\t268\nmerge_argb\t165\nsplit_xrgb\t472\nmerge_xrgb\t223\nsplit_high10\t758\nmerge_high10\t756\nmerge_xr64\t387\nmerge_ar64\t322\nmerge_xrgb16to8\t391\nmerge_argb16to8\t288\nmerge_xr30\t424\ncopy_u8\t26556\ndetile_u8\t1437\ncopy_u16\t17328\ndetile_u16\t1370\nmirror_1_u8\t1433\nmirror_1_u16\t1495\nmirror_2_u8\t655\nmirror_4_u8\t452\nmirror_3_u8\t502\nreverse_split\t672\ndetile_split\t332\ndetile_interleave\t129\nunpack_tile\t55\nfill_u8\t25718\nfill_u32\t9695\nmultiply_low\t17085\nmultiply_high\t1420\nclamp_depth\t1142\nhigh_byte\t2029\nreplicate_10\t1249\nvideo_range\t976\nor_pixel\t9581\ninterleave_yuy2\t200\nchroma_yuy2\t685\nchroma_yuy2_mean\t507\nchroma_pairs\t497\ninterleave_uyvy\t219\nchroma_uyvy\t672\nchroma_uyvy_mean\t539\nchroma_box_uv\t354\nchroma_box_vu\t347\nexpand_chroma\t337\nargb_to_y\t679\nargb_to_uv\t173\nargb_to_uv444\t379\nrgb_to_y\t596\nrgb_to_uv\t84\nrgb_to_uv444\t360\nrgb565_to_y\t333\nrgb565_to_uv\t88\nargb1555_to_y\t323\nargb1555_to_uv\t87\nargb4444_to_y\t355\nargb4444_to_uv\t97\ni444_to_argb\t111\ni444_to_rgb24\t109\ni422_to_argb\t97\ni210_to_argb\t86\ni410_to_argb\t99\ni210_alpha_to_argb\t87\ni410_alpha_to_argb\t88\ni212_to_argb\t86\ni210_to_ar30\t88\ni210_to_ab4h\t73\ni212_to_ar30\t89\ni410_to_ar30\t91\np210_to_argb\t98\np410_to_argb\t108\np210_to_ar30\t102\np410_to_ar30\t98\ni422_to_ar30\t103\ni444_alpha_to_argb\t98\ni422_alpha_to_argb\t60\ni422_to_rgb24\t96\ni422_to_argb4444\t97\ni422_to_argb1555\t100\ni422_to_rgb565\t100\nnv12_to_argb\t97\nnv21_to_argb\t98\nnv12_to_rgb24\t96\nnv21_to_rgb24\t94\nnv12_to_rgb565\t105\nyuy2_to_argb\t95\nuyvy_to_argb\t108\ni422_to_rgba\t96\ni400_to_argb\t287\nadd_channels\t479\nsubtract_channels\t1355\nmultiply_channels\t1003\nedge_x\t266\nedge_y\t350\ngradient_gray\t378\ngradient_xy\t373\ngradient_plane\t437\nluminance\t513\nsepia\t230\nquantize_channels\t467\nshade\t330\ncolor_matrix\t145\nmap_3\t406\nmap_4\t341\nmap_luma\t328\npremultiply\t420\nunpremultiply\t169\nover_opaque\t175\nblend_plane\t545\nover_alpha\t106\nintegral_row\t501\nintegral_average\t246\ncubic_channels\t238\nscale_half\t1014\nscale_float\t1376\ngauss_vertical_float\t522\ngauss_vertical\t424\ngauss_horizontal_float\t703\ngauss_horizontal\t421\nhamming\t1161\nsquared_error\t1030\nhash_33\t938\nalpha_position\t1553\ntile_statistics\t81\nwindow_similarity\t109\nbitmap_or_count\t4315\nbitmap_or_size\t4722\nbitmap_or\t14489\nbitmap_and_count\t4115\nbitmap_and_size\t4637\nbitmap_and\t12766\nbitmap_xor_count\t4261\nbitmap_xor_size\t4653\nbitmap_xor\t14532\nbitmap_andnot_count\t4101\nbitmap_andnot_size\t4538\nbitmap_andnot\t14576\nbitmap_size\t5844\nbitmap_runs_until\t4766\nbitmap_runs\t3913\nbitmap_equal\t10215\nbytes_equal\t957\npositions_u16\t89\npositions_u32\t45\npositions_intersection\t148\nscatter_set\t1422\nscatter_set_count\t491\nscatter_clear_count\t514\nscatter_flip\t1339\nscatter_flip_count\t490\nsum_runs\t1210\nexpand_runs\t94\nadd_base\t2003\narray_runs_until\t886\narray_runs\t827\nsorted_and\t235\nsorted_or\t144\nsorted_xor\t128\nsorted_subtract\t174\nsorted_size\t222\nsorted_inplace\t230\nsorted_any\t464\nfirst\t7123\nlast\t1357\nfirst_if\t1904\nlast_if\t1369\nany_high\t1906\nall_low\t1791\nno_high\t1907\ndistinct_adjacent\t1378\nequal_ranges\t943\nfirst_difference\t6379\nunrolled_search\t2819\ncompact_neighbors\t445\nadler\t1034\nadler_copy\t911\nslide_window\t31\ncommon_prefix_256\t848\nalternating_mean_1\t961\nalternating_mean_2\t490\nreplicate_square\t523\ntriangle_horizontal\t497\ntriangle_vertical\t546\ntriangle_square\t125\nrgb_to_gray\t633\nrgb_to_ycc\t241\nycc_to_rgb\t108\nmerged_1_to_rgb\t54\nmerged_2_to_rgb\t30\nrgbx_to_gray\t797\nrgbx_to_ycc\t271\nycc_to_rgbx\t110\nmerged_1_to_rgbx\t53\nmerged_2_to_rgbx\t30\nbgr_to_gray\t607\nbgr_to_ycc\t242\nycc_to_bgr\t115\nmerged_1_to_bgr\t53\nmerged_2_to_bgr\t31\nbgrx_to_gray\t799\nbgrx_to_ycc\t272\nycc_to_bgrx\t108\nmerged_1_to_bgrx\t53\nmerged_2_to_bgrx\t30\nxbgr_to_gray\t780\nxbgr_to_ycc\t267\nycc_to_xbgr\t109\nmerged_1_to_xbgr\t53\nmerged_2_to_xbgr\t31\nxrgb_to_gray\t778\nxrgb_to_ycc\t269\nycc_to_xrgb\t115\nmerged_1_to_xrgb\t53\nmerged_2_to_xrgb\t30\ncenter_samples\t1983\ncenter_float\t1384\nquantize_signed\t182\nquantize_float\t256\nforward_q13\t49\nforward_scaled_q8\t115\nforward_scaled_float\t174\ninverse_q13\t55\ninverse_scaled_q8\t89\ninverse_scaled_float\t69\ninverse_four\t163\ninverse_two\t489\nbyte_and\t18233\nbyte_or\t18370\nbyte_xor\t13882\ncomplement\t23720\nsaturate_product\t970\nbyte_min\t1287\nbyte_max\t1205\nabsolute_difference\t837\nweighted_bytes\t227\ndivide_bytes\t220\nmask_eq\t1313\nmask_ne\t1387\nmask_gt\t1115\nmask_ge\t1334\nmask_lt\t1374\nmask_le\t1124\ninclusive_range\t420\nclamp_band\t559\nselect_mask\t421\nbyte_lookup\t1397\nword_lookup\t1517\nabsolute_scale\t249\nscale_add\t4946\nsquare_root\t579\ninverse_root\t287\nmagnitude\t577\npower_three\t5393\nreplace_nan_bits\t1210\nfinite_bits\t1291\ncount_nonzero\t1584\nany_nonzero\t1798\nsum_bytes\t1739\nmoments\t1058\nmasked_sum_bytes\t471\nmasked_moments\t434\ndistance_l1\t820\ndistance_inf\t741\nnorm_l1\t1741\nnorm_l2_squared\t1423\nnorm_inf\t841\nmin_max_indices\t413\ncolumns_sum\t179\ncolumns_sum_squares\t162\ncolumns_min\t166\ncolumns_max\t124\nrows_sum\t1533\nrows_sum_squares\t152\nrows_min\t131\nrows_max\t123\nrow_arg_min\t56\nrow_arg_max\t49\ntranspose_square\t361\nthreshold_binary\t1314\nthreshold_binary_inv\t1314\nthreshold_trunc\t1278\nthreshold_tozero\t1324\nthreshold_tozero_inv\t1331\naccumulate_float\t1247\naccumulate_float_masked\t409\naccumulate_square\t1043\naccumulate_square_masked\t388\naccumulate_product\t796\naccumulate_product_masked\t405\naccumulate_weighted\t908\naccumulate_weighted_masked\t382\nlinear_two_pass\t239\ngather_pixels\t1274\ngray_q15\t731\nblend_linear\t514\ncomposite_over\t139\ncomposite_dest_over\t143\ncomposite_in\t269\ncomposite_dest_in\t271\ncomposite_out\t258\ncomposite_dest_out\t266\ncomposite_atop\t90\ncomposite_dest_atop\t87\ncomposite_xor\t87\ncomposite_plus\t272\narea_round_even\t102\nclear_pixels\t25718\npack_1_in_8\t962\nunpack_1_from_8\t854\npack_2_in_8\t681\nunpack_2_from_8\t857\npack_3_in_8\t699\nunpack_3_from_8\t468\npack_4_in_8\t808\nunpack_4_from_8\t873\npack_5_in_8\t459\nunpack_5_from_8\t555\npack_6_in_8\t572\nunpack_6_from_8\t544\npack_7_in_8\t577\nunpack_7_from_8\t288\npack_8_in_8\t780\nunpack_8_from_8\t800\npack_1_in_16\t211\nunpack_1_from_16\t114\npack_2_in_16\t262\nunpack_2_from_16\t265\npack_3_in_16\t274\nunpack_3_from_16\t270\npack_4_in_16\t301\nunpack_4_from_16\t272\npack_5_in_16\t265\nunpack_5_from_16\t265\npack_6_in_16\t285\nunpack_6_from_16\t313\npack_7_in_16\t239\nunpack_7_from_16\t270\npack_8_in_16\t264\nunpack_8_from_16\t299\npack_9_in_16\t238\nunpack_9_from_16\t236\npack_10_in_16\t243\nunpack_10_from_16\t237\npack_11_in_16\t184\nunpack_11_from_16\t188\npack_12_in_16\t242\nunpack_12_from_16\t235\npack_13_in_16\t171\nunpack_13_from_16\t152\npack_14_in_16\t182\nunpack_14_from_16\t193\npack_15_in_16\t285\nunpack_15_from_16\t185\npack_16_in_16\t198\nunpack_16_from_16\t198\npack_stream_32\t340\nunpack_stream_32\t232\npack_stream_32_base\t305\nunpack_stream_32_base\t235\npack_stream_64\t152\nunpack_stream_64\t109\npack_stream_64_base\t141\nunpack_stream_64_base\t104\nmatvec_float\t297\nmatvec_float_bias\t290\nmatvec_mixed\t206\nmatvec_mixed_bias\t211\nmatvec_bfloat\t216\nmatvec_bfloat_bias\t220\nkey_sort\t36\nkey_partial\t83\nkey_select\t214\nindex_sort\t33\nindex_partial\t72\nindex_select\t192\nstable_index_sort\t23\nstable_index_partial\t56\nstable_index_select\t197\n");
        return;
    }
    let rounds: usize = arg.parse().unwrap();
    let name = args.next().unwrap();
    let (ps, digest) = match name.as_str() {
        "sample2_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            sample2_u8,
            |s| s as u8,
        ),
        "box2_u8" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            box2_u8,
            |s| s as u8,
        ),
        "sample4_u8" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            sample4_u8,
            |s| s as u8,
        ),
        "box4_u8" => run(
            rounds,
            4093,
            65488,
            4093,
            4294967295,
            false,
            None,
            box4_u8,
            |s| s as u8,
        ),
        "center_four_u8" => run(
            rounds,
            4093,
            32744,
            4093,
            4294967295,
            false,
            None,
            center_four_u8,
            |s| s as u8,
        ),
        "three_of_4_u8" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            three_of_4_u8,
            |s| s as u8,
        ),
        "three_of_8_u8" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            false,
            None,
            three_of_8_u8,
            |s| s as u8,
        ),
        "quarter_three_of_four_u8" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            false,
            None,
            quarter_three_of_four_u8,
            |s| s as u8,
        ),
        "half_three_of_four_u8" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            false,
            None,
            half_three_of_four_u8,
            |s| s as u8,
        ),
        "box_three_of_eight_h2_u8" => run(
            rounds,
            4093,
            65488,
            12279,
            4294967295,
            false,
            None,
            box_three_of_eight_h2_u8,
            |s| s as u8,
        ),
        "box_three_of_eight_h3_u8" => run(
            rounds,
            4093,
            98232,
            12279,
            4294967295,
            false,
            None,
            box_three_of_eight_h3_u8,
            |s| s as u8,
        ),
        "pair_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            pair_u8,
            |s| s as u8,
        ),
        "linear2_u8" => run(
            rounds,
            4093,
            4094,
            8186,
            4294967295,
            false,
            None,
            linear2_u8,
            |s| s as u8,
        ),
        "bilinear2_u8" => run(
            rounds,
            4093,
            8188,
            16372,
            4294967295,
            false,
            None,
            bilinear2_u8,
            |s| s as u8,
        ),
        "repeat2_u8" => run(
            rounds,
            4093,
            4093,
            8186,
            4294967295,
            false,
            None,
            repeat2_u8,
            |s| s as u8,
        ),
        "nearest_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            nearest_u8,
            |s| s as u8,
        ),
        "linear_cols_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            linear_cols_u8,
            |s| s as u8,
        ),
        "sample2_uv_u8" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            sample2_uv_u8,
            |s| s as u8,
        ),
        "box2_uv_u8" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            box2_uv_u8,
            |s| s as u8,
        ),
        "box4_uv_u8" => run(
            rounds,
            4093,
            130976,
            8186,
            4294967295,
            false,
            None,
            box4_uv_u8,
            |s| s as u8,
        ),
        "sample6_uv_u8" => run(
            rounds,
            4093,
            49116,
            8186,
            4294967295,
            false,
            None,
            sample6_uv_u8,
            |s| s as u8,
        ),
        "box6_uv_u8" => run(
            rounds,
            4093,
            98232,
            8186,
            4294967295,
            false,
            None,
            box6_uv_u8,
            |s| s as u8,
        ),
        "pair_uv_u8" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            pair_uv_u8,
            |s| s as u8,
        ),
        "linear2_uv_u8" => run(
            rounds,
            4093,
            8188,
            16372,
            4294967295,
            false,
            None,
            linear2_uv_u8,
            |s| s as u8,
        ),
        "bilinear2_uv_u8" => run(
            rounds,
            4093,
            16376,
            32744,
            4294967295,
            false,
            None,
            bilinear2_uv_u8,
            |s| s as u8,
        ),
        "repeat2_uv_u8" => run(
            rounds,
            4093,
            8186,
            16372,
            4294967295,
            false,
            None,
            repeat2_uv_u8,
            |s| s as u8,
        ),
        "nearest_uv_u8" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            nearest_uv_u8,
            |s| s as u8,
        ),
        "linear_cols_uv_u8" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            linear_cols_uv_u8,
            |s| s as u8,
        ),
        "sample2_argb_u8" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            sample2_argb_u8,
            |s| s as u8,
        ),
        "box2_argb_u8" => run(
            rounds,
            4093,
            65488,
            16372,
            4294967295,
            false,
            None,
            box2_argb_u8,
            |s| s as u8,
        ),
        "box4_argb_u8" => run(
            rounds,
            4093,
            261952,
            16372,
            4294967295,
            false,
            None,
            box4_argb_u8,
            |s| s as u8,
        ),
        "sample6_argb_u8" => run(
            rounds,
            4093,
            98232,
            16372,
            4294967295,
            false,
            None,
            sample6_argb_u8,
            |s| s as u8,
        ),
        "box6_argb_u8" => run(
            rounds,
            4093,
            196464,
            16372,
            4294967295,
            false,
            None,
            box6_argb_u8,
            |s| s as u8,
        ),
        "repeat2_argb_u8" => run(
            rounds,
            4093,
            16372,
            32744,
            4294967295,
            false,
            None,
            repeat2_argb_u8,
            |s| s as u8,
        ),
        "nearest_argb_u8" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            nearest_argb_u8,
            |s| s as u8,
        ),
        "linear_cols_argb_u8" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            linear_cols_argb_u8,
            |s| s as u8,
        ),
        "vertical_mean_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            vertical_mean_u8,
            |s| s as u8,
        ),
        "vertical_mix_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            vertical_mix_u8,
            |s| s as u8,
        ),
        "accumulate_u8" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            accumulate_u8,
            |s| s as u8,
        ),
        "sample2_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            sample2_u16,
            |s| s as u16,
        ),
        "box2_u16" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            box2_u16,
            |s| s as u16,
        ),
        "sample4_u16" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            sample4_u16,
            |s| s as u16,
        ),
        "box4_u16" => run(
            rounds,
            4093,
            65488,
            4093,
            4294967295,
            false,
            None,
            box4_u16,
            |s| s as u16,
        ),
        "center_four_u16" => run(
            rounds,
            4093,
            32744,
            4093,
            4294967295,
            false,
            None,
            center_four_u16,
            |s| s as u16,
        ),
        "three_of_4_u16" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            three_of_4_u16,
            |s| s as u16,
        ),
        "three_of_8_u16" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            false,
            None,
            three_of_8_u16,
            |s| s as u16,
        ),
        "quarter_three_of_four_u16" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            false,
            None,
            quarter_three_of_four_u16,
            |s| s as u16,
        ),
        "half_three_of_four_u16" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            false,
            None,
            half_three_of_four_u16,
            |s| s as u16,
        ),
        "box_three_of_eight_h2_u16" => run(
            rounds,
            4093,
            65488,
            12279,
            4294967295,
            false,
            None,
            box_three_of_eight_h2_u16,
            |s| s as u16,
        ),
        "box_three_of_eight_h3_u16" => run(
            rounds,
            4093,
            98232,
            12279,
            4294967295,
            false,
            None,
            box_three_of_eight_h3_u16,
            |s| s as u16,
        ),
        "pair_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            pair_u16,
            |s| s as u16,
        ),
        "linear2_u16" => run(
            rounds,
            4093,
            4094,
            8186,
            4294967295,
            false,
            None,
            linear2_u16,
            |s| s as u16,
        ),
        "bilinear2_u16" => run(
            rounds,
            4093,
            8188,
            16372,
            4294967295,
            false,
            None,
            bilinear2_u16,
            |s| s as u16,
        ),
        "repeat2_u16" => run(
            rounds,
            4093,
            4093,
            8186,
            4294967295,
            false,
            None,
            repeat2_u16,
            |s| s as u16,
        ),
        "nearest_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            nearest_u16,
            |s| s as u16,
        ),
        "linear_cols_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            linear_cols_u16,
            |s| s as u16,
        ),
        "box2_uv_u16" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            box2_uv_u16,
            |s| s as u16,
        ),
        "box4_uv_u16" => run(
            rounds,
            4093,
            130976,
            8186,
            4294967295,
            false,
            None,
            box4_uv_u16,
            |s| s as u16,
        ),
        "box6_uv_u16" => run(
            rounds,
            4093,
            98232,
            8186,
            4294967295,
            false,
            None,
            box6_uv_u16,
            |s| s as u16,
        ),
        "pair_uv_u16" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            pair_uv_u16,
            |s| s as u16,
        ),
        "linear2_uv_u16" => run(
            rounds,
            4093,
            8188,
            16372,
            4294967295,
            false,
            None,
            linear2_uv_u16,
            |s| s as u16,
        ),
        "bilinear2_uv_u16" => run(
            rounds,
            4093,
            16376,
            32744,
            4294967295,
            false,
            None,
            bilinear2_uv_u16,
            |s| s as u16,
        ),
        "vertical_mean_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            vertical_mean_u16,
            |s| s as u16,
        ),
        "vertical_mix_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            vertical_mix_u16,
            |s| s as u16,
        ),
        "accumulate_u16" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            accumulate_u16,
            |s| s as u16,
        ),
        "columns_5_u8" => run(
            rounds,
            4093,
            20465,
            4093,
            255,
            false,
            None,
            columns_5_u8,
            |s| s as u16,
        ),
        "columns_varying_u8" => run(
            rounds,
            4093,
            12279,
            4093,
            255,
            false,
            None,
            columns_varying_u8,
            |s| s as u16,
        ),
        "columns_3_u8" => run(
            rounds,
            4093,
            12279,
            4093,
            255,
            false,
            None,
            columns_3_u8,
            |s| s as u16,
        ),
        "columns_4_u8" => run(
            rounds,
            4093,
            16372,
            4093,
            255,
            false,
            None,
            columns_4_u8,
            |s| s as u16,
        ),
        "columns_wide_u8" => run(
            rounds,
            4093,
            12279,
            4093,
            65535,
            false,
            None,
            columns_wide_u8,
            |s| s as u32,
        ),
        "columns_5_u16" => run(
            rounds,
            4093,
            20465,
            4093,
            65535,
            false,
            None,
            columns_5_u16,
            |s| s as u32,
        ),
        "columns_varying_u16" => run(
            rounds,
            4093,
            12279,
            4093,
            65535,
            false,
            None,
            columns_varying_u16,
            |s| s as u32,
        ),
        "columns_wide_u16" => run(
            rounds,
            4093,
            12279,
            4093,
            16777215,
            false,
            None,
            columns_wide_u16,
            |s| s as u32,
        ),
        "columns_varying_uv_u8" => run(
            rounds,
            4093,
            24558,
            8186,
            255,
            false,
            None,
            columns_varying_uv_u8,
            |s| s as u16,
        ),
        "columns_3_uv_u8" => run(
            rounds,
            4093,
            24558,
            8186,
            255,
            false,
            None,
            columns_3_uv_u8,
            |s| s as u16,
        ),
        "columns_varying_uv_u16" => run(
            rounds,
            4093,
            24558,
            8186,
            65535,
            false,
            None,
            columns_varying_uv_u16,
            |s| s as u32,
        ),
        "sum_tall_rows" => run(
            rounds,
            251,
            64507,
            251,
            4294967295,
            false,
            None,
            sum_tall_rows,
            |s| s as u8,
        ),
        "transpose_8_u8" => run(
            rounds,
            1021,
            8168,
            8168,
            4294967295,
            false,
            None,
            transpose_8_u8,
            |s| s as u8,
        ),
        "transpose_16_u8" => run(
            rounds,
            1021,
            16336,
            16336,
            4294967295,
            false,
            None,
            transpose_16_u8,
            |s| s as u8,
        ),
        "transpose_uv_8_u8" => run(
            rounds,
            1021,
            16336,
            16336,
            4294967295,
            false,
            None,
            transpose_uv_8_u8,
            |s| s as u8,
        ),
        "transpose_uv_16_u8" => run(
            rounds,
            1021,
            32672,
            32672,
            4294967295,
            false,
            None,
            transpose_uv_16_u8,
            |s| s as u8,
        ),
        "transpose_8_u16" => run(
            rounds,
            1021,
            8168,
            8168,
            4294967295,
            false,
            None,
            transpose_8_u16,
            |s| s as u16,
        ),
        "transpose_4_u32" => run(
            rounds,
            1021,
            4084,
            4084,
            4294967295,
            false,
            None,
            transpose_4_u32,
            |s| s as u32,
        ),
        "transpose_7_u32" => run(
            rounds,
            1021,
            7147,
            7147,
            4294967295,
            false,
            None,
            transpose_7_u32,
            |s| s as u32,
        ),
        "transpose_rgb_7_u8" => run(
            rounds,
            1021,
            21441,
            21441,
            4294967295,
            false,
            None,
            transpose_rgb_7_u8,
            |s| s as u8,
        ),
        "mean_merge_uv_1" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            mean_merge_uv_1,
            |s| s as u8,
        ),
        "mean_merge_uv_2" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            mean_merge_uv_2,
            |s| s as u8,
        ),
        "reduce_depth_1" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            reduce_depth_1,
            |s| s as u16,
        ),
        "reduce_depth_2" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            reduce_depth_2,
            |s| s as u16,
        ),
        "expand_bgr" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            expand_bgr,
            |s| s as u8,
        ),
        "expand_rgb" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            expand_rgb,
            |s| s as u8,
        ),
        "alpha_first" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            alpha_first,
            |s| s as u8,
        ),
        "swap_rgb" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            swap_rgb,
            |s| s as u8,
        ),
        "drop_alpha" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            drop_alpha,
            |s| s as u8,
        ),
        "reverse_drop_alpha" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            reverse_drop_alpha,
            |s| s as u8,
        ),
        "gray_to_bgra" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            gray_to_bgra,
            |s| s as u8,
        ),
        "swap_uv" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            swap_uv,
            |s| s as u8,
        ),
        "copy_alpha" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            copy_alpha,
            |s| s as u8,
        ),
        "extract_alpha" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            extract_alpha,
            |s| s as u8,
        ),
        "set_alpha" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            set_alpha,
            |s| s as u8,
        ),
        "extract_luma" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            extract_luma,
            |s| s as u8,
        ),
        "even_bytes" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            even_bytes,
            |s| s as u8,
        ),
        "odd_bytes" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            odd_bytes,
            |s| s as u8,
        ),
        "shuffle_4" => run(
            rounds,
            4093,
            16376,
            16372,
            4294967295,
            false,
            None,
            shuffle_4,
            |s| s as u8,
        ),
        "shuffle_8" => run(
            rounds,
            4093,
            32752,
            32744,
            4294967295,
            false,
            None,
            shuffle_8,
            |s| s as u8,
        ),
        "unpack_565" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            unpack_565,
            |s| s as u16,
        ),
        "pack_565" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            pack_565,
            |s| s as u8,
        ),
        "dither_565" => run(
            rounds,
            4093,
            16376,
            4093,
            4294967295,
            false,
            None,
            dither_565,
            |s| s as u8,
        ),
        "unpack_1555" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            unpack_1555,
            |s| s as u16,
        ),
        "pack_1555" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            pack_1555,
            |s| s as u8,
        ),
        "unpack_4444" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            unpack_4444,
            |s| s as u16,
        ),
        "pack_4444" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            pack_4444,
            |s| s as u8,
        ),
        "expand_channels" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            expand_channels,
            |s| s as u8,
        ),
        "reduce_channels" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            reduce_channels,
            |s| s as u16,
        ),
        "unpack_1010102" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            unpack_1010102,
            |s| s as u32,
        ),
        "pack_1010102" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            pack_1010102,
            |s| s as u8,
        ),
        "expand_channels_swap" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            expand_channels_swap,
            |s| s as u8,
        ),
        "reduce_channels_swap" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            reduce_channels_swap,
            |s| s as u16,
        ),
        "unpack_1010102_swap" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            unpack_1010102_swap,
            |s| s as u32,
        ),
        "pack_1010102_swap" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            pack_1010102_swap,
            |s| s as u8,
        ),
        "swap_10bit" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            swap_10bit,
            |s| s as u32,
        ),
        "split_uv" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            split_uv,
            |s| s as u8,
        ),
        "merge_uv" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            merge_uv,
            |s| s as u8,
        ),
        "split_rgb" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            split_rgb,
            |s| s as u8,
        ),
        "merge_rgb" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            merge_rgb,
            |s| s as u8,
        ),
        "split_argb" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            split_argb,
            |s| s as u8,
        ),
        "merge_argb" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            merge_argb,
            |s| s as u8,
        ),
        "split_xrgb" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            split_xrgb,
            |s| s as u8,
        ),
        "merge_xrgb" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            merge_xrgb,
            |s| s as u8,
        ),
        "split_high10" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            split_high10,
            |s| s as u16,
        ),
        "merge_high10" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            merge_high10,
            |s| s as u16,
        ),
        "merge_xr64" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            merge_xr64,
            |s| s as u16,
        ),
        "merge_ar64" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            merge_ar64,
            |s| s as u16,
        ),
        "merge_xrgb16to8" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            merge_xrgb16to8,
            |s| s as u16,
        ),
        "merge_argb16to8" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            merge_argb16to8,
            |s| s as u16,
        ),
        "merge_xr30" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            merge_xr30,
            |s| s as u16,
        ),
        "copy_u8" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            copy_u8,
            |s| s as u8,
        ),
        "detile_u8" => run(
            rounds,
            1021,
            65344,
            16336,
            4294967295,
            false,
            None,
            detile_u8,
            |s| s as u8,
        ),
        "copy_u16" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            copy_u16,
            |s| s as u16,
        ),
        "detile_u16" => run(
            rounds,
            1021,
            65344,
            16336,
            4294967295,
            false,
            None,
            detile_u16,
            |s| s as u16,
        ),
        "mirror_1_u8" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            mirror_1_u8,
            |s| s as u8,
        ),
        "mirror_1_u16" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            mirror_1_u16,
            |s| s as u16,
        ),
        "mirror_2_u8" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            mirror_2_u8,
            |s| s as u8,
        ),
        "mirror_4_u8" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            mirror_4_u8,
            |s| s as u8,
        ),
        "mirror_3_u8" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            mirror_3_u8,
            |s| s as u8,
        ),
        "reverse_split" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            reverse_split,
            |s| s as u8,
        ),
        "detile_split" => run(
            rounds,
            1021,
            65344,
            16336,
            4294967295,
            false,
            None,
            detile_split,
            |s| s as u8,
        ),
        "detile_interleave" => run(
            rounds,
            1021,
            130688,
            32672,
            4294967295,
            false,
            None,
            detile_interleave,
            |s| s as u8,
        ),
        "unpack_tile" => run(
            rounds,
            509,
            40720,
            32576,
            4294967295,
            false,
            None,
            unpack_tile,
            |s| s as u8,
        ),
        "fill_u8" => run(
            rounds,
            4093,
            1,
            4093,
            4294967295,
            false,
            None,
            fill_u8,
            |s| s as u8,
        ),
        "fill_u32" => run(
            rounds,
            4093,
            1,
            4093,
            4294967295,
            false,
            None,
            fill_u32,
            |s| s as u32,
        ),
        "multiply_low" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            multiply_low,
            |s| s as u16,
        ),
        "multiply_high" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            multiply_high,
            |s| s as u16,
        ),
        "clamp_depth" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            clamp_depth,
            |s| s as u16,
        ),
        "high_byte" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            high_byte,
            |s| s as u16,
        ),
        "replicate_10" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            replicate_10,
            |s| s as u8,
        ),
        "video_range" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            video_range,
            |s| s as u8,
        ),
        "or_pixel" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            or_pixel,
            |s| s as u32,
        ),
        "interleave_yuy2" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            interleave_yuy2,
            |s| s as u8,
        ),
        "chroma_yuy2" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            chroma_yuy2,
            |s| s as u8,
        ),
        "chroma_yuy2_mean" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            chroma_yuy2_mean,
            |s| s as u8,
        ),
        "chroma_pairs" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            chroma_pairs,
            |s| s as u8,
        ),
        "interleave_uyvy" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            interleave_uyvy,
            |s| s as u8,
        ),
        "chroma_uyvy" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            chroma_uyvy,
            |s| s as u8,
        ),
        "chroma_uyvy_mean" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            chroma_uyvy_mean,
            |s| s as u8,
        ),
        "chroma_box_uv" => run(
            rounds,
            4093,
            65488,
            8186,
            4294967295,
            false,
            None,
            chroma_box_uv,
            |s| s as u8,
        ),
        "chroma_box_vu" => run(
            rounds,
            4093,
            65488,
            8186,
            4294967295,
            false,
            None,
            chroma_box_vu,
            |s| s as u8,
        ),
        "expand_chroma" => run(
            rounds,
            4093,
            16372,
            24558,
            4294967295,
            false,
            None,
            expand_chroma,
            |s| s as u8,
        ),
        "argb_to_y" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            argb_to_y,
            |s| s as u8,
        ),
        "argb_to_uv" => run(
            rounds,
            4093,
            65488,
            8186,
            4294967295,
            false,
            None,
            argb_to_uv,
            |s| s as u8,
        ),
        "argb_to_uv444" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            argb_to_uv444,
            |s| s as u8,
        ),
        "rgb_to_y" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            rgb_to_y,
            |s| s as u8,
        ),
        "rgb_to_uv" => run(
            rounds,
            4093,
            49116,
            8186,
            4294967295,
            false,
            None,
            rgb_to_uv,
            |s| s as u8,
        ),
        "rgb_to_uv444" => run(
            rounds,
            4093,
            12279,
            8186,
            4294967295,
            false,
            None,
            rgb_to_uv444,
            |s| s as u8,
        ),
        "rgb565_to_y" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            rgb565_to_y,
            |s| s as u16,
        ),
        "rgb565_to_uv" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            rgb565_to_uv,
            |s| s as u16,
        ),
        "argb1555_to_y" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            argb1555_to_y,
            |s| s as u16,
        ),
        "argb1555_to_uv" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            argb1555_to_uv,
            |s| s as u16,
        ),
        "argb4444_to_y" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            argb4444_to_y,
            |s| s as u16,
        ),
        "argb4444_to_uv" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            false,
            None,
            argb4444_to_uv,
            |s| s as u16,
        ),
        "i444_to_argb" => run(
            rounds,
            4096,
            12288,
            16384,
            4294967295,
            false,
            None,
            i444_to_argb,
            |s| s as u8,
        ),
        "i444_to_rgb24" => run(
            rounds,
            4096,
            12288,
            12288,
            4294967295,
            false,
            None,
            i444_to_rgb24,
            |s| s as u8,
        ),
        "i422_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            i422_to_argb,
            |s| s as u8,
        ),
        "i210_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            1023,
            false,
            None,
            i210_to_argb,
            |s| s as u16,
        ),
        "i410_to_argb" => run(
            rounds,
            4096,
            12288,
            16384,
            1023,
            false,
            None,
            i410_to_argb,
            |s| s as u16,
        ),
        "i210_alpha_to_argb" => run(
            rounds,
            4096,
            12288,
            16384,
            1023,
            false,
            None,
            i210_alpha_to_argb,
            |s| s as u16,
        ),
        "i410_alpha_to_argb" => run(
            rounds,
            4096,
            16384,
            16384,
            1023,
            false,
            None,
            i410_alpha_to_argb,
            |s| s as u16,
        ),
        "i212_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4095,
            false,
            None,
            i212_to_argb,
            |s| s as u16,
        ),
        "i210_to_ar30" => run(
            rounds,
            4096,
            8192,
            4096,
            1023,
            false,
            None,
            i210_to_ar30,
            |s| s as u16,
        ),
        "i210_to_ab4h" => run(
            rounds,
            4096,
            8192,
            16384,
            1023,
            false,
            None,
            i210_to_ab4h,
            |s| s as u16,
        ),
        "i212_to_ar30" => run(
            rounds,
            4096,
            8192,
            4096,
            4095,
            false,
            None,
            i212_to_ar30,
            |s| s as u16,
        ),
        "i410_to_ar30" => run(
            rounds,
            4096,
            12288,
            4096,
            1023,
            false,
            None,
            i410_to_ar30,
            |s| s as u16,
        ),
        "p210_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            p210_to_argb,
            |s| s as u16,
        ),
        "p410_to_argb" => run(
            rounds,
            4096,
            12288,
            16384,
            4294967295,
            false,
            None,
            p410_to_argb,
            |s| s as u16,
        ),
        "p210_to_ar30" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            p210_to_ar30,
            |s| s as u16,
        ),
        "p410_to_ar30" => run(
            rounds,
            4096,
            12288,
            4096,
            4294967295,
            false,
            None,
            p410_to_ar30,
            |s| s as u16,
        ),
        "i422_to_ar30" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            i422_to_ar30,
            |s| s as u8,
        ),
        "i444_alpha_to_argb" => run(
            rounds,
            4096,
            16384,
            16384,
            4294967295,
            false,
            None,
            i444_alpha_to_argb,
            |s| s as u8,
        ),
        "i422_alpha_to_argb" => run(
            rounds,
            4096,
            12288,
            16384,
            4294967295,
            false,
            None,
            i422_alpha_to_argb,
            |s| s as u8,
        ),
        "i422_to_rgb24" => run(
            rounds,
            4096,
            8192,
            12288,
            4294967295,
            false,
            None,
            i422_to_rgb24,
            |s| s as u8,
        ),
        "i422_to_argb4444" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            i422_to_argb4444,
            |s| s as u8,
        ),
        "i422_to_argb1555" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            i422_to_argb1555,
            |s| s as u8,
        ),
        "i422_to_rgb565" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            i422_to_rgb565,
            |s| s as u8,
        ),
        "nv12_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            nv12_to_argb,
            |s| s as u8,
        ),
        "nv21_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            nv21_to_argb,
            |s| s as u8,
        ),
        "nv12_to_rgb24" => run(
            rounds,
            4096,
            8192,
            12288,
            4294967295,
            false,
            None,
            nv12_to_rgb24,
            |s| s as u8,
        ),
        "nv21_to_rgb24" => run(
            rounds,
            4096,
            8192,
            12288,
            4294967295,
            false,
            None,
            nv21_to_rgb24,
            |s| s as u8,
        ),
        "nv12_to_rgb565" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            nv12_to_rgb565,
            |s| s as u8,
        ),
        "yuy2_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            yuy2_to_argb,
            |s| s as u8,
        ),
        "uyvy_to_argb" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            uyvy_to_argb,
            |s| s as u8,
        ),
        "i422_to_rgba" => run(
            rounds,
            4096,
            8192,
            16384,
            4294967295,
            false,
            None,
            i422_to_rgba,
            |s| s as u8,
        ),
        "i400_to_argb" => run(
            rounds,
            4096,
            4096,
            16384,
            4294967295,
            false,
            None,
            i400_to_argb,
            |s| s as u8,
        ),
        "add_channels" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            add_channels,
            |s| s as u8,
        ),
        "subtract_channels" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            subtract_channels,
            |s| s as u8,
        ),
        "multiply_channels" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            multiply_channels,
            |s| s as u8,
        ),
        "edge_x" => run(
            rounds,
            4093,
            12285,
            4093,
            4294967295,
            false,
            None,
            edge_x,
            |s| s as u8,
        ),
        "edge_y" => run(
            rounds,
            4093,
            8190,
            4093,
            4294967295,
            false,
            None,
            edge_y,
            |s| s as u8,
        ),
        "gradient_gray" => run(
            rounds,
            4093,
            8186,
            16372,
            4294967295,
            false,
            None,
            gradient_gray,
            |s| s as u8,
        ),
        "gradient_xy" => run(
            rounds,
            4093,
            8186,
            16372,
            4294967295,
            false,
            None,
            gradient_xy,
            |s| s as u8,
        ),
        "gradient_plane" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            gradient_plane,
            |s| s as u8,
        ),
        "luminance" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            luminance,
            |s| s as u8,
        ),
        "sepia" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            sepia,
            |s| s as u8,
        ),
        "quantize_channels" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            quantize_channels,
            |s| s as u8,
        ),
        "shade" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            shade,
            |s| s as u8,
        ),
        "color_matrix" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            color_matrix,
            |s| s as u8,
        ),
        "map_3" => run(
            rounds,
            4093,
            17396,
            16372,
            4294967295,
            false,
            None,
            map_3,
            |s| s as u8,
        ),
        "map_4" => run(
            rounds,
            4093,
            17396,
            16372,
            4294967295,
            false,
            None,
            map_4,
            |s| s as u8,
        ),
        "map_luma" => run(
            rounds,
            4093,
            49140,
            16372,
            4294967295,
            false,
            None,
            map_luma,
            |s| s as u8,
        ),
        "premultiply" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            premultiply,
            |s| s as u8,
        ),
        "unpremultiply" => run(
            rounds,
            4093,
            16884,
            16372,
            4294967295,
            false,
            Some(inverse),
            unpremultiply,
            |s| s as u8,
        ),
        "over_opaque" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            over_opaque,
            |s| s as u8,
        ),
        "blend_plane" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            blend_plane,
            |s| s as u8,
        ),
        "over_alpha" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            over_alpha,
            |s| s as u8,
        ),
        "integral_row" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            integral_row,
            |s| s as u8,
        ),
        "integral_average" => run(
            rounds,
            4093,
            8194,
            4093,
            4294967295,
            false,
            Some(prefix),
            integral_average,
            |s| s as u32,
        ),
        "cubic_channels" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            cubic_channels,
            |s| s as u8,
        ),
        "scale_half" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            scale_half,
            |s| s as u16,
        ),
        "scale_float" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            scale_float,
            |s| s as u8,
        ),
        "gauss_vertical_float" => run(
            rounds,
            4093,
            20465,
            4093,
            65535,
            false,
            None,
            gauss_vertical_float,
            |s| s as f32,
        ),
        "gauss_vertical" => run(
            rounds,
            4093,
            20465,
            4093,
            4294967295,
            false,
            None,
            gauss_vertical,
            |s| s as u16,
        ),
        "gauss_horizontal_float" => run(
            rounds,
            4093,
            4097,
            4093,
            65535,
            false,
            None,
            gauss_horizontal_float,
            |s| s as f32,
        ),
        "gauss_horizontal" => run(
            rounds,
            4093,
            4097,
            4093,
            1048575,
            false,
            None,
            gauss_horizontal,
            |s| s as u32,
        ),
        "hamming" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            hamming,
            |s| s as u8,
        ),
        "squared_error" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            squared_error,
            |s| s as u8,
        ),
        "hash_33" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            hash_33,
            |s| s as u8,
        ),
        "alpha_position" => run(
            rounds,
            4093,
            16372,
            1,
            4294967295,
            false,
            Some(opaque_pixels),
            alpha_position,
            |s| s as u8,
        ),
        "tile_statistics" => run(
            rounds,
            1021,
            32672,
            4084,
            4294967295,
            false,
            None,
            tile_statistics,
            |s| s as u8,
        ),
        "window_similarity" => run(
            rounds,
            4093,
            32752,
            1,
            4294967295,
            false,
            Some(stats),
            window_similarity,
            |s| s as u32,
        ),
        "bitmap_or_count" => run(
            rounds,
            1024,
            2048,
            1025,
            4294967295,
            false,
            None,
            bitmap_or_count,
            |s| s as u64,
        ),
        "bitmap_or_size" => run(
            rounds,
            1024,
            2048,
            1,
            4294967295,
            false,
            None,
            bitmap_or_size,
            |s| s as u64,
        ),
        "bitmap_or" => run(
            rounds,
            1024,
            2048,
            1024,
            4294967295,
            false,
            None,
            bitmap_or,
            |s| s as u64,
        ),
        "bitmap_and_count" => run(
            rounds,
            1024,
            2048,
            1025,
            4294967295,
            false,
            None,
            bitmap_and_count,
            |s| s as u64,
        ),
        "bitmap_and_size" => run(
            rounds,
            1024,
            2048,
            1,
            4294967295,
            false,
            None,
            bitmap_and_size,
            |s| s as u64,
        ),
        "bitmap_and" => run(
            rounds,
            1024,
            2048,
            1024,
            4294967295,
            false,
            None,
            bitmap_and,
            |s| s as u64,
        ),
        "bitmap_xor_count" => run(
            rounds,
            1024,
            2048,
            1025,
            4294967295,
            false,
            None,
            bitmap_xor_count,
            |s| s as u64,
        ),
        "bitmap_xor_size" => run(
            rounds,
            1024,
            2048,
            1,
            4294967295,
            false,
            None,
            bitmap_xor_size,
            |s| s as u64,
        ),
        "bitmap_xor" => run(
            rounds,
            1024,
            2048,
            1024,
            4294967295,
            false,
            None,
            bitmap_xor,
            |s| s as u64,
        ),
        "bitmap_andnot_count" => run(
            rounds,
            1024,
            2048,
            1025,
            4294967295,
            false,
            None,
            bitmap_andnot_count,
            |s| s as u64,
        ),
        "bitmap_andnot_size" => run(
            rounds,
            1024,
            2048,
            1,
            4294967295,
            false,
            None,
            bitmap_andnot_size,
            |s| s as u64,
        ),
        "bitmap_andnot" => run(
            rounds,
            1024,
            2048,
            1024,
            4294967295,
            false,
            None,
            bitmap_andnot,
            |s| s as u64,
        ),
        "bitmap_size" => run(
            rounds,
            1024,
            1024,
            1,
            4294967295,
            false,
            None,
            bitmap_size,
            |s| s as u64,
        ),
        "bitmap_runs_until" => run(
            rounds,
            1024,
            1024,
            1,
            4294967295,
            false,
            None,
            bitmap_runs_until,
            |s| s as u64,
        ),
        "bitmap_runs" => run(
            rounds,
            1024,
            1024,
            1,
            4294967295,
            false,
            None,
            bitmap_runs,
            |s| s as u64,
        ),
        "bitmap_equal" => run(
            rounds,
            1024,
            2048,
            1,
            4294967295,
            false,
            Some(two_rows64),
            bitmap_equal,
            |s| s as u64,
        ),
        "bytes_equal" => run(
            rounds,
            8192,
            16384,
            1,
            4294967295,
            false,
            Some(two_rows8),
            bytes_equal,
            |s| s as u8,
        ),
        "positions_u16" => run(
            rounds,
            1024,
            1024,
            65537,
            4294967295,
            false,
            None,
            positions_u16,
            |s| s as u64,
        ),
        "positions_u32" => run(
            rounds,
            1024,
            1024,
            65537,
            4294967295,
            false,
            None,
            positions_u32,
            |s| s as u64,
        ),
        "positions_intersection" => run(
            rounds,
            1024,
            2048,
            65537,
            4294967295,
            false,
            None,
            positions_intersection,
            |s| s as u64,
        ),
        "scatter_set" => run(
            rounds,
            4093,
            4093,
            1024,
            4294967295,
            false,
            None,
            scatter_set,
            |s| s as u16,
        ),
        "scatter_set_count" => run(
            rounds,
            4093,
            4093,
            1025,
            4294967295,
            false,
            None,
            scatter_set_count,
            |s| s as u16,
        ),
        "scatter_clear_count" => run(
            rounds,
            4093,
            4093,
            1025,
            4294967295,
            true,
            None,
            scatter_clear_count,
            |s| s as u16,
        ),
        "scatter_flip" => run(
            rounds,
            4093,
            4093,
            1024,
            4294967295,
            false,
            None,
            scatter_flip,
            |s| s as u16,
        ),
        "scatter_flip_count" => run(
            rounds,
            4093,
            4093,
            1025,
            4294967295,
            false,
            None,
            scatter_flip_count,
            |s| s as u16,
        ),
        "sum_runs" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            Some(run_pairs),
            sum_runs,
            |s| s as u16,
        ),
        "expand_runs" => run(
            rounds,
            4093,
            8186,
            32745,
            4294967295,
            false,
            Some(run_pairs),
            expand_runs,
            |s| s as u16,
        ),
        "add_base" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            add_base,
            |s| s as u16,
        ),
        "array_runs_until" => run(
            rounds,
            4097,
            4097,
            1,
            4294967295,
            false,
            Some(sorted_values),
            array_runs_until,
            |s| s as u16,
        ),
        "array_runs" => run(
            rounds,
            4097,
            4097,
            1,
            4294967295,
            false,
            Some(sorted_values),
            array_runs,
            |s| s as u16,
        ),
        "sorted_and" => run(
            rounds,
            4093,
            8186,
            8187,
            4294967295,
            false,
            Some(sorted_pairs),
            sorted_and,
            |s| s as u16,
        ),
        "sorted_or" => run(
            rounds,
            4093,
            8186,
            8187,
            4294967295,
            false,
            Some(sorted_pairs),
            sorted_or,
            |s| s as u16,
        ),
        "sorted_xor" => run(
            rounds,
            4093,
            8186,
            8187,
            4294967295,
            false,
            Some(sorted_pairs),
            sorted_xor,
            |s| s as u16,
        ),
        "sorted_subtract" => run(
            rounds,
            4093,
            8186,
            8187,
            4294967295,
            false,
            Some(sorted_pairs),
            sorted_subtract,
            |s| s as u16,
        ),
        "sorted_size" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            Some(sorted_pairs),
            sorted_size,
            |s| s as u16,
        ),
        "sorted_inplace" => run(
            rounds,
            4093,
            8186,
            8187,
            4294967295,
            false,
            Some(sorted_pairs),
            sorted_inplace,
            |s| s as u16,
        ),
        "sorted_any" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            Some(nearly_disjoint),
            sorted_any,
            |s| s as u16,
        ),
        "first" => run(rounds, 4093, 4093, 1, 4294967295, false, None, first, |s| {
            s as u32
        }),
        "last" => run(rounds, 4093, 4093, 1, 4294967295, false, None, last, |s| {
            s as u32
        }),
        "first_if" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            first_if,
            |s| s as u32,
        ),
        "last_if" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            last_if,
            |s| s as u32,
        ),
        "any_high" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            any_high,
            |s| s as u32,
        ),
        "all_low" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            all_low,
            |s| s as u32,
        ),
        "no_high" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            no_high,
            |s| s as u32,
        ),
        "distinct_adjacent" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            distinct_adjacent,
            |s| s as u32,
        ),
        "equal_ranges" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            Some(two_rows32),
            equal_ranges,
            |s| s as u32,
        ),
        "first_difference" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            Some(two_rows32),
            first_difference,
            |s| s as u32,
        ),
        "unrolled_search" => run(
            rounds,
            4096,
            4096,
            1,
            4294967295,
            false,
            None,
            unrolled_search,
            |s| s as u32,
        ),
        "compact_neighbors" => run(
            rounds,
            4093,
            4093,
            4094,
            7,
            false,
            None,
            compact_neighbors,
            |s| s as u32,
        ),
        "adler" => run(rounds, 5552, 5552, 1, 4294967295, false, None, adler, |s| {
            s as u8
        }),
        "adler_copy" => run(
            rounds,
            5552,
            5552,
            5556,
            4294967295,
            false,
            None,
            adler_copy,
            |s| s as u8,
        ),
        "slide_window" => run(
            rounds,
            32768,
            32768,
            32768,
            4294967295,
            false,
            None,
            slide_window,
            |s| s as u16,
        ),
        "common_prefix_256" => run(
            rounds,
            251,
            128512,
            251,
            4294967295,
            false,
            Some(prefix_pairs),
            common_prefix_256,
            |s| s as u8,
        ),
        "alternating_mean_1" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            alternating_mean_1,
            |s| s as u8,
        ),
        "alternating_mean_2" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            alternating_mean_2,
            |s| s as u8,
        ),
        "replicate_square" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            false,
            None,
            replicate_square,
            |s| s as u8,
        ),
        "triangle_horizontal" => run(
            rounds,
            4093,
            4093,
            8186,
            4294967295,
            false,
            None,
            triangle_horizontal,
            |s| s as u8,
        ),
        "triangle_vertical" => run(
            rounds,
            4093,
            12279,
            8186,
            4294967295,
            false,
            None,
            triangle_vertical,
            |s| s as u8,
        ),
        "triangle_square" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            triangle_square,
            |s| s as u8,
        ),
        "rgb_to_gray" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            rgb_to_gray,
            |s| s as u8,
        ),
        "rgb_to_ycc" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            rgb_to_ycc,
            |s| s as u8,
        ),
        "ycc_to_rgb" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            ycc_to_rgb,
            |s| s as u8,
        ),
        "merged_1_to_rgb" => run(
            rounds,
            4093,
            16372,
            24558,
            4294967295,
            false,
            None,
            merged_1_to_rgb,
            |s| s as u8,
        ),
        "merged_2_to_rgb" => run(
            rounds,
            4093,
            24558,
            49116,
            4294967295,
            false,
            None,
            merged_2_to_rgb,
            |s| s as u8,
        ),
        "rgbx_to_gray" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            rgbx_to_gray,
            |s| s as u8,
        ),
        "rgbx_to_ycc" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            rgbx_to_ycc,
            |s| s as u8,
        ),
        "ycc_to_rgbx" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            ycc_to_rgbx,
            |s| s as u8,
        ),
        "merged_1_to_rgbx" => run(
            rounds,
            4093,
            16372,
            32744,
            4294967295,
            false,
            None,
            merged_1_to_rgbx,
            |s| s as u8,
        ),
        "merged_2_to_rgbx" => run(
            rounds,
            4093,
            24558,
            65488,
            4294967295,
            false,
            None,
            merged_2_to_rgbx,
            |s| s as u8,
        ),
        "bgr_to_gray" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            bgr_to_gray,
            |s| s as u8,
        ),
        "bgr_to_ycc" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            bgr_to_ycc,
            |s| s as u8,
        ),
        "ycc_to_bgr" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            ycc_to_bgr,
            |s| s as u8,
        ),
        "merged_1_to_bgr" => run(
            rounds,
            4093,
            16372,
            24558,
            4294967295,
            false,
            None,
            merged_1_to_bgr,
            |s| s as u8,
        ),
        "merged_2_to_bgr" => run(
            rounds,
            4093,
            24558,
            49116,
            4294967295,
            false,
            None,
            merged_2_to_bgr,
            |s| s as u8,
        ),
        "bgrx_to_gray" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            bgrx_to_gray,
            |s| s as u8,
        ),
        "bgrx_to_ycc" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            bgrx_to_ycc,
            |s| s as u8,
        ),
        "ycc_to_bgrx" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            ycc_to_bgrx,
            |s| s as u8,
        ),
        "merged_1_to_bgrx" => run(
            rounds,
            4093,
            16372,
            32744,
            4294967295,
            false,
            None,
            merged_1_to_bgrx,
            |s| s as u8,
        ),
        "merged_2_to_bgrx" => run(
            rounds,
            4093,
            24558,
            65488,
            4294967295,
            false,
            None,
            merged_2_to_bgrx,
            |s| s as u8,
        ),
        "xbgr_to_gray" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            xbgr_to_gray,
            |s| s as u8,
        ),
        "xbgr_to_ycc" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            xbgr_to_ycc,
            |s| s as u8,
        ),
        "ycc_to_xbgr" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            ycc_to_xbgr,
            |s| s as u8,
        ),
        "merged_1_to_xbgr" => run(
            rounds,
            4093,
            16372,
            32744,
            4294967295,
            false,
            None,
            merged_1_to_xbgr,
            |s| s as u8,
        ),
        "merged_2_to_xbgr" => run(
            rounds,
            4093,
            24558,
            65488,
            4294967295,
            false,
            None,
            merged_2_to_xbgr,
            |s| s as u8,
        ),
        "xrgb_to_gray" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            xrgb_to_gray,
            |s| s as u8,
        ),
        "xrgb_to_ycc" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            xrgb_to_ycc,
            |s| s as u8,
        ),
        "ycc_to_xrgb" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            false,
            None,
            ycc_to_xrgb,
            |s| s as u8,
        ),
        "merged_1_to_xrgb" => run(
            rounds,
            4093,
            16372,
            32744,
            4294967295,
            false,
            None,
            merged_1_to_xrgb,
            |s| s as u8,
        ),
        "merged_2_to_xrgb" => run(
            rounds,
            4093,
            24558,
            65488,
            4294967295,
            false,
            None,
            merged_2_to_xrgb,
            |s| s as u8,
        ),
        "center_samples" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            center_samples,
            |s| s as u8,
        ),
        "center_float" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            center_float,
            |s| s as u8,
        ),
        "quantize_signed" => run(
            rounds,
            4096,
            4160,
            4096,
            8191,
            false,
            None,
            quantize_signed,
            |s| s as u16,
        ),
        "quantize_float" => run(
            rounds,
            4096,
            4160,
            4096,
            65535,
            false,
            None,
            quantize_float,
            |s| s as f32,
        ),
        "forward_q13" => run(
            rounds,
            127,
            8128,
            8128,
            4294967295,
            false,
            None,
            forward_q13,
            |s| s as u8,
        ),
        "forward_scaled_q8" => run(
            rounds,
            127,
            8128,
            8128,
            4294967295,
            false,
            None,
            forward_scaled_q8,
            |s| s as u8,
        ),
        "forward_scaled_float" => run(
            rounds,
            127,
            8128,
            8128,
            4294967295,
            false,
            None,
            forward_scaled_float,
            |s| s as u8,
        ),
        "inverse_q13" => run(rounds, 127, 8128, 8128, 15, false, None, inverse_q13, |s| {
            s as u8
        }),
        "inverse_scaled_q8" => run(
            rounds,
            127,
            8128,
            8128,
            15,
            false,
            None,
            inverse_scaled_q8,
            |s| s as u8,
        ),
        "inverse_scaled_float" => run(
            rounds,
            127,
            8128,
            8128,
            15,
            false,
            None,
            inverse_scaled_float,
            |s| s as u8,
        ),
        "inverse_four" => run(
            rounds,
            127,
            8128,
            2032,
            15,
            false,
            None,
            inverse_four,
            |s| s as u8,
        ),
        "inverse_two" => run(rounds, 127, 8128, 508, 15, false, None, inverse_two, |s| {
            s as u8
        }),
        "byte_and" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            byte_and,
            |s| s as u8,
        ),
        "byte_or" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            byte_or,
            |s| s as u8,
        ),
        "byte_xor" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            byte_xor,
            |s| s as u8,
        ),
        "complement" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            complement,
            |s| s as u8,
        ),
        "saturate_product" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            saturate_product,
            |s| s as u8,
        ),
        "byte_min" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            byte_min,
            |s| s as u8,
        ),
        "byte_max" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            byte_max,
            |s| s as u8,
        ),
        "absolute_difference" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            absolute_difference,
            |s| s as u8,
        ),
        "weighted_bytes" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            weighted_bytes,
            |s| s as u8,
        ),
        "divide_bytes" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            divide_bytes,
            |s| s as u8,
        ),
        "mask_eq" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            mask_eq,
            |s| s as u8,
        ),
        "mask_ne" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            mask_ne,
            |s| s as u8,
        ),
        "mask_gt" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            mask_gt,
            |s| s as u8,
        ),
        "mask_ge" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            mask_ge,
            |s| s as u8,
        ),
        "mask_lt" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            mask_lt,
            |s| s as u8,
        ),
        "mask_le" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            mask_le,
            |s| s as u8,
        ),
        "inclusive_range" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            inclusive_range,
            |s| s as u8,
        ),
        "clamp_band" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            clamp_band,
            |s| s as u8,
        ),
        "select_mask" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            select_mask,
            |s| s as u8,
        ),
        "byte_lookup" => run(
            rounds,
            4093,
            4349,
            4093,
            4294967295,
            false,
            None,
            byte_lookup,
            |s| s as u8,
        ),
        "word_lookup" => run(
            rounds,
            4093,
            69629,
            4093,
            4294967295,
            false,
            None,
            word_lookup,
            |s| s as u16,
        ),
        "absolute_scale" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            absolute_scale,
            |s| s as f32,
        ),
        "scale_add" => run(
            rounds,
            4093,
            8186,
            4093,
            65535,
            false,
            None,
            scale_add,
            |s| s as f32,
        ),
        "square_root" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            square_root,
            |s| s as f32,
        ),
        "inverse_root" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            inverse_root,
            |s| s as f32,
        ),
        "magnitude" => run(
            rounds,
            4093,
            8186,
            4093,
            65535,
            false,
            None,
            magnitude,
            |s| s as f32,
        ),
        "power_three" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            power_three,
            |s| s as f32,
        ),
        "replace_nan_bits" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            replace_nan_bits,
            |s| s as u32,
        ),
        "finite_bits" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            finite_bits,
            |s| s as u32,
        ),
        "count_nonzero" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            count_nonzero,
            |s| s as u8,
        ),
        "any_nonzero" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            Some(sparse_tail),
            any_nonzero,
            |s| s as u8,
        ),
        "sum_bytes" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            sum_bytes,
            |s| s as u8,
        ),
        "moments" => run(
            rounds,
            4093,
            4093,
            2,
            4294967295,
            false,
            None,
            moments,
            |s| s as u8,
        ),
        "masked_sum_bytes" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            masked_sum_bytes,
            |s| s as u8,
        ),
        "masked_moments" => run(
            rounds,
            4093,
            8186,
            2,
            4294967295,
            false,
            None,
            masked_moments,
            |s| s as u8,
        ),
        "distance_l1" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            distance_l1,
            |s| s as u8,
        ),
        "distance_inf" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            distance_inf,
            |s| s as u8,
        ),
        "norm_l1" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            norm_l1,
            |s| s as u8,
        ),
        "norm_l2_squared" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            norm_l2_squared,
            |s| s as u8,
        ),
        "norm_inf" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            norm_inf,
            |s| s as u8,
        ),
        "min_max_indices" => run(
            rounds,
            4093,
            4093,
            4,
            4294967295,
            false,
            None,
            min_max_indices,
            |s| s as u8,
        ),
        "columns_sum" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            columns_sum,
            |s| s as u8,
        ),
        "columns_sum_squares" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            columns_sum_squares,
            |s| s as u8,
        ),
        "columns_min" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            columns_min,
            |s| s as u8,
        ),
        "columns_max" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            columns_max,
            |s| s as u8,
        ),
        "rows_sum" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            rows_sum,
            |s| s as u8,
        ),
        "rows_sum_squares" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            rows_sum_squares,
            |s| s as u8,
        ),
        "rows_min" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            rows_min,
            |s| s as u8,
        ),
        "rows_max" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            rows_max,
            |s| s as u8,
        ),
        "row_arg_min" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            row_arg_min,
            |s| s as u8,
        ),
        "row_arg_max" => run(
            rounds,
            509,
            32576,
            509,
            4294967295,
            false,
            None,
            row_arg_max,
            |s| s as u8,
        ),
        "transpose_square" => run(
            rounds,
            127,
            16129,
            16129,
            4294967295,
            false,
            None,
            transpose_square,
            |s| s as u32,
        ),
        "threshold_binary" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            threshold_binary,
            |s| s as u8,
        ),
        "threshold_binary_inv" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            threshold_binary_inv,
            |s| s as u8,
        ),
        "threshold_trunc" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            threshold_trunc,
            |s| s as u8,
        ),
        "threshold_tozero" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            threshold_tozero,
            |s| s as u8,
        ),
        "threshold_tozero_inv" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            threshold_tozero_inv,
            |s| s as u8,
        ),
        "accumulate_float" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            accumulate_float,
            |s| s as u8,
        ),
        "accumulate_float_masked" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            accumulate_float_masked,
            |s| s as u8,
        ),
        "accumulate_square" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            accumulate_square,
            |s| s as u8,
        ),
        "accumulate_square_masked" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            accumulate_square_masked,
            |s| s as u8,
        ),
        "accumulate_product" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            accumulate_product,
            |s| s as u8,
        ),
        "accumulate_product_masked" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            accumulate_product_masked,
            |s| s as u8,
        ),
        "accumulate_weighted" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            accumulate_weighted,
            |s| s as u8,
        ),
        "accumulate_weighted_masked" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            accumulate_weighted_masked,
            |s| s as u8,
        ),
        "linear_two_pass" => run(
            rounds,
            4093,
            8186,
            8186,
            4294967295,
            false,
            None,
            linear_two_pass,
            |s| s as u8,
        ),
        "gather_pixels" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            None,
            gather_pixels,
            |s| s as u32,
        ),
        "gray_q15" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            gray_q15,
            |s| s as u8,
        ),
        "blend_linear" => run(
            rounds,
            4093,
            16372,
            4093,
            65535,
            false,
            None,
            blend_linear,
            |s| s as f32,
        ),
        "composite_over" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_over,
            |s| s as u8,
        ),
        "composite_dest_over" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_dest_over,
            |s| s as u8,
        ),
        "composite_in" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_in,
            |s| s as u8,
        ),
        "composite_dest_in" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_dest_in,
            |s| s as u8,
        ),
        "composite_out" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_out,
            |s| s as u8,
        ),
        "composite_dest_out" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_dest_out,
            |s| s as u8,
        ),
        "composite_atop" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_atop,
            |s| s as u8,
        ),
        "composite_dest_atop" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_dest_atop,
            |s| s as u8,
        ),
        "composite_xor" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_xor,
            |s| s as u8,
        ),
        "composite_plus" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            false,
            None,
            composite_plus,
            |s| s as u8,
        ),
        "area_round_even" => run(
            rounds,
            4093,
            65488,
            4093,
            4294967295,
            false,
            None,
            area_round_even,
            |s| s as u8,
        ),
        "clear_pixels" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            clear_pixels,
            |s| s as u8,
        ),
        "pack_1_in_8" => run(rounds, 1021, 8168, 1021, 1, false, None, pack_1_in_8, |s| {
            s as u8
        }),
        "unpack_1_from_8" => run(
            rounds,
            1021,
            1021,
            8168,
            4294967295,
            false,
            None,
            unpack_1_from_8,
            |s| s as u8,
        ),
        "pack_2_in_8" => run(rounds, 1021, 8168, 2042, 3, false, None, pack_2_in_8, |s| {
            s as u8
        }),
        "unpack_2_from_8" => run(
            rounds,
            1021,
            2042,
            8168,
            4294967295,
            false,
            None,
            unpack_2_from_8,
            |s| s as u8,
        ),
        "pack_3_in_8" => run(rounds, 1021, 8168, 3063, 7, false, None, pack_3_in_8, |s| {
            s as u8
        }),
        "unpack_3_from_8" => run(
            rounds,
            1021,
            3063,
            8168,
            4294967295,
            false,
            None,
            unpack_3_from_8,
            |s| s as u8,
        ),
        "pack_4_in_8" => run(
            rounds,
            1021,
            8168,
            4084,
            15,
            false,
            None,
            pack_4_in_8,
            |s| s as u8,
        ),
        "unpack_4_from_8" => run(
            rounds,
            1021,
            4084,
            8168,
            4294967295,
            false,
            None,
            unpack_4_from_8,
            |s| s as u8,
        ),
        "pack_5_in_8" => run(
            rounds,
            1021,
            8168,
            5105,
            31,
            false,
            None,
            pack_5_in_8,
            |s| s as u8,
        ),
        "unpack_5_from_8" => run(
            rounds,
            1021,
            5105,
            8168,
            4294967295,
            false,
            None,
            unpack_5_from_8,
            |s| s as u8,
        ),
        "pack_6_in_8" => run(
            rounds,
            1021,
            8168,
            6126,
            63,
            false,
            None,
            pack_6_in_8,
            |s| s as u8,
        ),
        "unpack_6_from_8" => run(
            rounds,
            1021,
            6126,
            8168,
            4294967295,
            false,
            None,
            unpack_6_from_8,
            |s| s as u8,
        ),
        "pack_7_in_8" => run(
            rounds,
            1021,
            8168,
            7147,
            127,
            false,
            None,
            pack_7_in_8,
            |s| s as u8,
        ),
        "unpack_7_from_8" => run(
            rounds,
            1021,
            7147,
            8168,
            4294967295,
            false,
            None,
            unpack_7_from_8,
            |s| s as u8,
        ),
        "pack_8_in_8" => run(
            rounds,
            1021,
            8168,
            8168,
            255,
            false,
            None,
            pack_8_in_8,
            |s| s as u8,
        ),
        "unpack_8_from_8" => run(
            rounds,
            1021,
            8168,
            8168,
            4294967295,
            false,
            None,
            unpack_8_from_8,
            |s| s as u8,
        ),
        "pack_1_in_16" => run(
            rounds,
            1021,
            16336,
            1021,
            1,
            false,
            None,
            pack_1_in_16,
            |s| s as u16,
        ),
        "unpack_1_from_16" => run(
            rounds,
            1021,
            1021,
            16336,
            4294967295,
            false,
            None,
            unpack_1_from_16,
            |s| s as u16,
        ),
        "pack_2_in_16" => run(
            rounds,
            1021,
            16336,
            2042,
            3,
            false,
            None,
            pack_2_in_16,
            |s| s as u16,
        ),
        "unpack_2_from_16" => run(
            rounds,
            1021,
            2042,
            16336,
            4294967295,
            false,
            None,
            unpack_2_from_16,
            |s| s as u16,
        ),
        "pack_3_in_16" => run(
            rounds,
            1021,
            16336,
            3063,
            7,
            false,
            None,
            pack_3_in_16,
            |s| s as u16,
        ),
        "unpack_3_from_16" => run(
            rounds,
            1021,
            3063,
            16336,
            4294967295,
            false,
            None,
            unpack_3_from_16,
            |s| s as u16,
        ),
        "pack_4_in_16" => run(
            rounds,
            1021,
            16336,
            4084,
            15,
            false,
            None,
            pack_4_in_16,
            |s| s as u16,
        ),
        "unpack_4_from_16" => run(
            rounds,
            1021,
            4084,
            16336,
            4294967295,
            false,
            None,
            unpack_4_from_16,
            |s| s as u16,
        ),
        "pack_5_in_16" => run(
            rounds,
            1021,
            16336,
            5105,
            31,
            false,
            None,
            pack_5_in_16,
            |s| s as u16,
        ),
        "unpack_5_from_16" => run(
            rounds,
            1021,
            5105,
            16336,
            4294967295,
            false,
            None,
            unpack_5_from_16,
            |s| s as u16,
        ),
        "pack_6_in_16" => run(
            rounds,
            1021,
            16336,
            6126,
            63,
            false,
            None,
            pack_6_in_16,
            |s| s as u16,
        ),
        "unpack_6_from_16" => run(
            rounds,
            1021,
            6126,
            16336,
            4294967295,
            false,
            None,
            unpack_6_from_16,
            |s| s as u16,
        ),
        "pack_7_in_16" => run(
            rounds,
            1021,
            16336,
            7147,
            127,
            false,
            None,
            pack_7_in_16,
            |s| s as u16,
        ),
        "unpack_7_from_16" => run(
            rounds,
            1021,
            7147,
            16336,
            4294967295,
            false,
            None,
            unpack_7_from_16,
            |s| s as u16,
        ),
        "pack_8_in_16" => run(
            rounds,
            1021,
            16336,
            8168,
            255,
            false,
            None,
            pack_8_in_16,
            |s| s as u16,
        ),
        "unpack_8_from_16" => run(
            rounds,
            1021,
            8168,
            16336,
            4294967295,
            false,
            None,
            unpack_8_from_16,
            |s| s as u16,
        ),
        "pack_9_in_16" => run(
            rounds,
            1021,
            16336,
            9189,
            511,
            false,
            None,
            pack_9_in_16,
            |s| s as u16,
        ),
        "unpack_9_from_16" => run(
            rounds,
            1021,
            9189,
            16336,
            4294967295,
            false,
            None,
            unpack_9_from_16,
            |s| s as u16,
        ),
        "pack_10_in_16" => run(
            rounds,
            1021,
            16336,
            10210,
            1023,
            false,
            None,
            pack_10_in_16,
            |s| s as u16,
        ),
        "unpack_10_from_16" => run(
            rounds,
            1021,
            10210,
            16336,
            4294967295,
            false,
            None,
            unpack_10_from_16,
            |s| s as u16,
        ),
        "pack_11_in_16" => run(
            rounds,
            1021,
            16336,
            11231,
            2047,
            false,
            None,
            pack_11_in_16,
            |s| s as u16,
        ),
        "unpack_11_from_16" => run(
            rounds,
            1021,
            11231,
            16336,
            4294967295,
            false,
            None,
            unpack_11_from_16,
            |s| s as u16,
        ),
        "pack_12_in_16" => run(
            rounds,
            1021,
            16336,
            12252,
            4095,
            false,
            None,
            pack_12_in_16,
            |s| s as u16,
        ),
        "unpack_12_from_16" => run(
            rounds,
            1021,
            12252,
            16336,
            4294967295,
            false,
            None,
            unpack_12_from_16,
            |s| s as u16,
        ),
        "pack_13_in_16" => run(
            rounds,
            1021,
            16336,
            13273,
            8191,
            false,
            None,
            pack_13_in_16,
            |s| s as u16,
        ),
        "unpack_13_from_16" => run(
            rounds,
            1021,
            13273,
            16336,
            4294967295,
            false,
            None,
            unpack_13_from_16,
            |s| s as u16,
        ),
        "pack_14_in_16" => run(
            rounds,
            1021,
            16336,
            14294,
            16383,
            false,
            None,
            pack_14_in_16,
            |s| s as u16,
        ),
        "unpack_14_from_16" => run(
            rounds,
            1021,
            14294,
            16336,
            4294967295,
            false,
            None,
            unpack_14_from_16,
            |s| s as u16,
        ),
        "pack_15_in_16" => run(
            rounds,
            1021,
            16336,
            15315,
            32767,
            false,
            None,
            pack_15_in_16,
            |s| s as u16,
        ),
        "unpack_15_from_16" => run(
            rounds,
            1021,
            15315,
            16336,
            4294967295,
            false,
            None,
            unpack_15_from_16,
            |s| s as u16,
        ),
        "pack_16_in_16" => run(
            rounds,
            1021,
            16336,
            16336,
            65535,
            false,
            None,
            pack_16_in_16,
            |s| s as u16,
        ),
        "unpack_16_from_16" => run(
            rounds,
            1021,
            16336,
            16336,
            4294967295,
            false,
            None,
            unpack_16_from_16,
            |s| s as u16,
        ),
        "pack_stream_32" => run(
            rounds,
            256,
            8192,
            8192,
            4294967295,
            false,
            None,
            pack_stream_32,
            |s| s as u32,
        ),
        "unpack_stream_32" => run(
            rounds,
            256,
            8192,
            8192,
            4294967295,
            false,
            None,
            unpack_stream_32,
            |s| s as u32,
        ),
        "pack_stream_32_base" => run(
            rounds,
            256,
            8192,
            8192,
            4294967295,
            false,
            None,
            pack_stream_32_base,
            |s| s as u32,
        ),
        "unpack_stream_32_base" => run(
            rounds,
            256,
            8192,
            8192,
            4294967295,
            false,
            None,
            unpack_stream_32_base,
            |s| s as u32,
        ),
        "pack_stream_64" => run(
            rounds,
            256,
            16384,
            16384,
            4294967295,
            false,
            None,
            pack_stream_64,
            |s| s as u64,
        ),
        "unpack_stream_64" => run(
            rounds,
            256,
            16384,
            16384,
            4294967295,
            false,
            None,
            unpack_stream_64,
            |s| s as u64,
        ),
        "pack_stream_64_base" => run(
            rounds,
            256,
            16384,
            16384,
            4294967295,
            false,
            None,
            pack_stream_64_base,
            |s| s as u64,
        ),
        "unpack_stream_64_base" => run(
            rounds,
            256,
            16384,
            16384,
            4294967295,
            false,
            None,
            unpack_stream_64_base,
            |s| s as u64,
        ),
        "matvec_float" => run(
            rounds,
            251,
            15876,
            251,
            63,
            false,
            None,
            matvec_float,
            |s| s as f32,
        ),
        "matvec_float_bias" => run(
            rounds,
            251,
            16127,
            251,
            63,
            false,
            None,
            matvec_float_bias,
            |s| s as f32,
        ),
        "matvec_mixed" => run(
            rounds,
            251,
            16127,
            251,
            63,
            false,
            Some(bfloat_matrix),
            matvec_mixed,
            |s| s as u16,
        ),
        "matvec_mixed_bias" => run(
            rounds,
            251,
            16127,
            251,
            63,
            false,
            Some(bfloat_matrix),
            matvec_mixed_bias,
            |s| s as u16,
        ),
        "matvec_bfloat" => run(
            rounds,
            251,
            16127,
            251,
            63,
            false,
            Some(bfloat_values),
            matvec_bfloat,
            |s| s as u16,
        ),
        "matvec_bfloat_bias" => run(
            rounds,
            251,
            16127,
            251,
            63,
            false,
            Some(bfloat_values),
            matvec_bfloat_bias,
            |s| s as u16,
        ),
        "key_sort" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            key_sort,
            |s| s as u32,
        ),
        "key_partial" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            key_partial,
            |s| s as u32,
        ),
        "key_select" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            key_select,
            |s| s as u32,
        ),
        "index_sort" => run(
            rounds,
            2047,
            2047,
            2047,
            255,
            false,
            None,
            index_sort,
            |s| s as u32,
        ),
        "index_partial" => run(
            rounds,
            2047,
            2047,
            2047,
            255,
            false,
            None,
            index_partial,
            |s| s as u32,
        ),
        "index_select" => run(
            rounds,
            2047,
            2047,
            2047,
            255,
            false,
            None,
            index_select,
            |s| s as u32,
        ),
        "stable_index_sort" => run(
            rounds,
            2047,
            2047,
            2047,
            255,
            false,
            None,
            stable_index_sort,
            |s| s as u32,
        ),
        "stable_index_partial" => run(
            rounds,
            2047,
            2047,
            2047,
            255,
            false,
            None,
            stable_index_partial,
            |s| s as u32,
        ),
        "stable_index_select" => run(
            rounds,
            2047,
            2047,
            2047,
            255,
            false,
            None,
            stable_index_select,
            |s| s as u32,
        ),
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
