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
        print!("sample2_u8\t1102\nbox2_u8\t332\nsample4_u8\t1345\nbox4_u8\t115\ncenter_four_u8\t291\nthree_of_4_u8\t565\nthree_of_8_u8\t579\nquarter_three_of_four_u8\t93\nhalf_three_of_four_u8\t87\nbox_three_of_eight_h2_u8\t90\nbox_three_of_eight_h3_u8\t65\npair_u8\t604\nlinear2_u8\t453\nbilinear2_u8\t113\nrepeat2_u8\t784\nnearest_u8\t566\nlinear_cols_u8\t283\nsample2_uv_u8\t741\nbox2_uv_u8\t188\nbox4_uv_u8\t46\nsample6_uv_u8\t675\nbox6_uv_u8\t168\npair_uv_u8\t452\nlinear2_uv_u8\t196\nbilinear2_uv_u8\t54\nrepeat2_uv_u8\t424\nnearest_uv_u8\t380\nlinear_cols_uv_u8\t169\nsample2_argb_u8\t400\nbox2_argb_u8\t105\nbox4_argb_u8\t24\nsample6_argb_u8\t419\nbox6_argb_u8\t100\nrepeat2_argb_u8\t220\nnearest_argb_u8\t250\nlinear_cols_argb_u8\t110\nvertical_mean_u8\t741\nvertical_mix_u8\t578\naccumulate_u8\t1070\nsample2_u16\t1373\nbox2_u16\t368\nsample4_u16\t1298\nbox4_u16\t89\ncenter_four_u16\t259\nthree_of_4_u16\t536\nthree_of_8_u16\t552\nquarter_three_of_four_u16\t88\nhalf_three_of_four_u16\t90\nbox_three_of_eight_h2_u16\t94\nbox_three_of_eight_h3_u16\t68\npair_u16\t748\nlinear2_u16\t421\nbilinear2_u16\t109\nrepeat2_u16\t865\nnearest_u16\t582\nlinear_cols_u16\t271\nbox2_uv_u16\t176\nbox4_uv_u16\t45\nbox6_uv_u16\t171\npair_uv_u16\t400\nlinear2_uv_u16\t236\nbilinear2_uv_u16\t54\nvertical_mean_u16\t754\nvertical_mix_u16\t616\naccumulate_u16\t1085\ncolumns_5_u8\t430\ncolumns_varying_u8\t125\ncolumns_3_u8\t587\ncolumns_4_u8\t591\ncolumns_wide_u8\t116\ncolumns_5_u16\t472\ncolumns_varying_u16\t126\ncolumns_wide_u16\t122\ncolumns_varying_uv_u8\t68\ncolumns_3_uv_u8\t243\ncolumns_varying_uv_u16\t68\nsum_tall_rows\t28\ntranspose_8_u8\t524\ntranspose_16_u8\t154\ntranspose_uv_8_u8\t188\ntranspose_uv_16_u8\t72\ntranspose_8_u16\t508\ntranspose_4_u32\t1186\ntranspose_7_u32\t524\ntranspose_rgb_7_u8\t98\nmean_merge_uv_1\t217\nmean_merge_uv_2\t123\nreduce_depth_1\t576\nreduce_depth_2\t299\nexpand_bgr\t456\nexpand_rgb\t438\nalpha_first\t460\nswap_rgb\t545\ndrop_alpha\t522\nreverse_drop_alpha\t536\ngray_to_bgra\t454\nswap_uv\t805\ncopy_alpha\t1321\nextract_alpha\t1339\nset_alpha\t1297\nextract_luma\t1004\neven_bytes\t1281\nodd_bytes\t1162\nshuffle_4\t214\nshuffle_8\t109\nunpack_565\t293\npack_565\t524\ndither_565\t155\nunpack_1555\t244\npack_1555\t392\nunpack_4444\t282\npack_4444\t402\nexpand_channels\t322\nreduce_channels\t437\nunpack_1010102\t368\npack_1010102\t259\nexpand_channels_swap\t336\nreduce_channels_swap\t378\nunpack_1010102_swap\t349\npack_1010102_swap\t295\nswap_10bit\t594\nsplit_uv\t604\nmerge_uv\t702\nsplit_rgb\t388\nmerge_rgb\t474\nsplit_argb\t287\nmerge_argb\t328\nsplit_xrgb\t396\nmerge_xrgb\t420\nsplit_high10\t547\nmerge_high10\t489\nmerge_xr64\t223\nmerge_ar64\t182\nmerge_xrgb16to8\t258\nmerge_argb16to8\t201\nmerge_xr30\t259\ncopy_u8\t14041\ndetile_u8\t107\ncopy_u16\t10223\ndetile_u16\t105\nmirror_1_u8\t1125\nmirror_1_u16\t1044\nmirror_2_u8\t417\nmirror_4_u8\t284\nmirror_3_u8\t358\nreverse_split\t480\ndetile_split\t312\ndetile_interleave\t77\nunpack_tile\t29\nfill_u8\t16734\nfill_u32\t7426\nmultiply_low\t10956\nmultiply_high\t1181\nclamp_depth\t838\nhigh_byte\t1311\nreplicate_10\t851\nvideo_range\t925\nor_pixel\t5079\ninterleave_yuy2\t328\nchroma_yuy2\t621\nchroma_yuy2_mean\t249\nchroma_pairs\t251\ninterleave_uyvy\t359\nchroma_uyvy\t614\nchroma_uyvy_mean\t263\nchroma_box_uv\t177\nchroma_box_vu\t155\nexpand_chroma\t289\nargb_to_y\t653\nargb_to_uv\t165\nargb_to_uv444\t377\nrgb_to_y\t573\nrgb_to_uv\t143\nrgb_to_uv444\t361\nrgb565_to_y\t335\nrgb565_to_uv\t88\nargb1555_to_y\t324\nargb1555_to_uv\t90\nargb4444_to_y\t356\nargb4444_to_uv\t92\ni444_to_argb\t112\ni444_to_rgb24\t116\ni422_to_argb\t96\ni210_to_argb\t87\ni410_to_argb\t90\ni210_alpha_to_argb\t83\ni410_alpha_to_argb\t84\ni212_to_argb\t86\ni210_to_ar30\t89\ni210_to_ab4h\t73\ni212_to_ar30\t90\ni410_to_ar30\t93\np210_to_argb\t94\np410_to_argb\t79\np210_to_ar30\t73\np410_to_ar30\t71\ni422_to_ar30\t70\ni444_alpha_to_argb\t61\ni422_alpha_to_argb\t63\ni422_to_rgb24\t69\ni422_to_argb4444\t70\ni422_to_argb1555\t70\ni422_to_rgb565\t71\nnv12_to_argb\t72\nnv21_to_argb\t70\nnv12_to_rgb24\t71\nnv21_to_rgb24\t71\nnv12_to_rgb565\t73\nyuy2_to_argb\t66\nuyvy_to_argb\t77\ni422_to_rgba\t70\ni400_to_argb\t199\nadd_channels\t307\nsubtract_channels\t796\nmultiply_channels\t770\nedge_x\t182\nedge_y\t216\ngradient_gray\t284\ngradient_xy\t266\ngradient_plane\t309\nluminance\t315\nsepia\t143\nquantize_channels\t307\nshade\t230\ncolor_matrix\t106\nmap_3\t215\nmap_4\t176\nmap_luma\t135\npremultiply\t256\nunpremultiply\t101\nover_opaque\t103\nblend_plane\t381\nover_alpha\t67\nintegral_row\t324\nintegral_average\t136\ncubic_channels\t136\nscale_half\t514\nscale_float\t823\ngauss_vertical_float\t416\ngauss_vertical\t329\ngauss_horizontal_float\t495\ngauss_horizontal\t412\nhamming\t1183\nsquared_error\t1043\nhash_33\t858\nalpha_position\t1643\ntile_statistics\t81\nwindow_similarity\t107\nbitmap_or_count\t4255\nbitmap_or_size\t4695\nbitmap_or\t14532\nbitmap_and_count\t4279\nbitmap_and_size\t4718\nbitmap_and\t14576\nbitmap_xor_count\t3723\nbitmap_xor_size\t4706\nbitmap_xor\t11503\nbitmap_andnot_count\t3641\nbitmap_andnot_size\t4511\nbitmap_andnot\t14532\nbitmap_size\t6189\nbitmap_runs_until\t4523\nbitmap_runs\t3891\nbitmap_equal\t10109\nbytes_equal\t950\npositions_u16\t87\npositions_u32\t75\npositions_intersection\t144\nscatter_set\t1354\nscatter_set_count\t491\nscatter_clear_count\t498\nscatter_flip\t1418\nscatter_flip_count\t464\nsum_runs\t1082\nexpand_runs\t95\nadd_base\t2115\narray_runs_until\t896\narray_runs\t900\nsorted_and\t239\nsorted_or\t134\nsorted_xor\t134\nsorted_subtract\t176\nsorted_size\t220\nsorted_inplace\t236\nsorted_any\t481\nfirst\t6712\nlast\t1230\nfirst_if\t1938\nlast_if\t1399\nany_high\t1936\nall_low\t1617\nno_high\t1934\ndistinct_adjacent\t1455\nequal_ranges\t948\nfirst_difference\t6712\nunrolled_search\t2659\ncompact_neighbors\t451\nadler\t1061\nadler_copy\t832\nslide_window\t31\ncommon_prefix_256\t105\n");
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
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
