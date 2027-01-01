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

fn run<A: Copy, B: Copy + Default + Into<u64>>(
    rounds: usize,
    n: usize,
    size: usize,
    count: usize,
    limit: u64,
    kernel: fn(&[A], &mut [B], usize),
    cast: fn(u64) -> A,
) -> (u128, u64) {
    let mut seed = 12648430;
    let mut a: Vec<_> = (0..size)
        .map(|_| {
            seed = next(seed);
            cast((seed >> 32) & limit)
        })
        .collect();
    let mut d = vec![B::default(); count];
    let start = Instant::now();
    for r in 0..rounds {
        a[r % size] = cast((r as u64) & limit);
        kernel(std::hint::black_box(&a), &mut d, n);
        std::hint::black_box(&d);
    }
    let ns = start.elapsed().as_nanos();
    let digest = d.into_iter().fold(14695981039346656037u64, |h, x| {
        (h ^ x.into()).wrapping_mul(1099511628211)
    });
    (ns * 1000 / (rounds * n) as u128, digest)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let arg = args.next().unwrap();
    if arg == "list" {
        print!("sample2_u8\t1938\nbox2_u8\t575\nsample4_u8\t2050\nbox4_u8\t188\ncenter_four_u8\t447\nthree_of_4_u8\t965\nthree_of_8_u8\t956\nquarter_three_of_four_u8\t145\nhalf_three_of_four_u8\t139\nbox_three_of_eight_h2_u8\t150\nbox_three_of_eight_h3_u8\t115\npair_u8\t1059\nlinear2_u8\t692\nbilinear2_u8\t160\nrepeat2_u8\t1189\nnearest_u8\t755\nlinear_cols_u8\t397\nsample2_uv_u8\t1154\nbox2_uv_u8\t288\nbox4_uv_u8\t76\nsample6_uv_u8\t1129\nbox6_uv_u8\t258\npair_uv_u8\t697\nlinear2_uv_u8\t311\nbilinear2_uv_u8\t83\nrepeat2_uv_u8\t731\nnearest_uv_u8\t491\nlinear_cols_uv_u8\t240\nsample2_argb_u8\t720\nbox2_argb_u8\t184\nbox4_argb_u8\t40\nsample6_argb_u8\t704\nbox6_argb_u8\t168\nrepeat2_argb_u8\t345\nnearest_argb_u8\t385\nlinear_cols_argb_u8\t159\nvertical_mean_u8\t1252\nvertical_mix_u8\t902\naccumulate_u8\t1770\nsample2_u16\t2143\nbox2_u16\t569\nsample4_u16\t1928\nbox4_u16\t157\ncenter_four_u16\t435\nthree_of_4_u16\t923\nthree_of_8_u16\t935\nquarter_three_of_four_u16\t144\nhalf_three_of_four_u16\t136\nbox_three_of_eight_h2_u16\t154\nbox_three_of_eight_h3_u16\t112\npair_u16\t1196\nlinear2_u16\t634\nbilinear2_u16\t161\nrepeat2_u16\t1436\nnearest_u16\t707\nlinear_cols_u16\t352\nbox2_uv_u16\t318\nbox4_uv_u16\t76\nbox6_uv_u16\t269\npair_uv_u16\t703\nlinear2_uv_u16\t341\nbilinear2_uv_u16\t83\nvertical_mean_u16\t1178\nvertical_mix_u16\t910\naccumulate_u16\t2104\ncolumns_5_u8\t708\ncolumns_varying_u8\t134\ncolumns_3_u8\t879\ncolumns_4_u8\t867\ncolumns_wide_u8\t171\ncolumns_5_u16\t782\ncolumns_varying_u16\t135\ncolumns_wide_u16\t136\ncolumns_varying_uv_u8\t103\ncolumns_3_uv_u8\t383\ncolumns_varying_uv_u16\t100\nsum_tall_rows\t39\ntranspose_8_u8\t781\ntranspose_16_u8\t258\ntranspose_uv_8_u8\t342\ntranspose_uv_16_u8\t124\ntranspose_8_u16\t756\ntranspose_4_u32\t1822\ntranspose_7_u32\t1030\ntranspose_rgb_7_u8\t119\nmean_merge_uv_1\t373\nmean_merge_uv_2\t200\nreduce_depth_1\t836\nreduce_depth_2\t487\nexpand_bgr\t711\nexpand_rgb\t704\nalpha_first\t710\nswap_rgb\t965\ndrop_alpha\t960\nreverse_drop_alpha\t964\ngray_to_bgra\t714\nswap_uv\t1154\ncopy_alpha\t1925\nextract_alpha\t1999\nset_alpha\t1847\nextract_luma\t2031\neven_bytes\t2003\nodd_bytes\t1903\nshuffle_4\t337\nshuffle_8\t198\nunpack_565\t435\npack_565\t854\ndither_565\t254\nunpack_1555\t363\npack_1555\t645\nunpack_4444\t429\npack_4444\t597\nexpand_channels\t557\nreduce_channels\t702\nunpack_1010102\t704\npack_1010102\t447\nexpand_channels_swap\t554\nreduce_channels_swap\t702\nunpack_1010102_swap\t702\npack_1010102_swap\t453\nswap_10bit\t863\nsplit_uv\t676\nmerge_uv\t1093\nsplit_rgb\t510\nmerge_rgb\t892\nsplit_argb\t505\nmerge_argb\t633\nsplit_xrgb\t509\nmerge_xrgb\t714\nsplit_high10\t759\nmerge_high10\t754\nmerge_xr64\t371\nmerge_ar64\t300\nmerge_xrgb16to8\t398\nmerge_argb16to8\t291\nmerge_xr30\t389\ncopy_u8\t27147\ndetile_u8\t186\ncopy_u16\t20360\ndetile_u16\t186\nmirror_1_u8\t1497\nmirror_1_u16\t1475\nmirror_2_u8\t656\nmirror_4_u8\t485\nmirror_3_u8\t543\nreverse_split\t667\ndetile_split\t320\ndetile_interleave\t139\nunpack_tile\t43\nfill_u8\t22834\nfill_u32\t11105\nmultiply_low\t19703\nmultiply_high\t1152\nclamp_depth\t1192\nhigh_byte\t2138\nreplicate_10\t1267\nvideo_range\t1210\nor_pixel\t9695\ninterleave_yuy2\t614\nchroma_yuy2\t611\nchroma_yuy2_mean\t440\nchroma_pairs\t410\ninterleave_uyvy\t633\nchroma_uyvy\t662\nchroma_uyvy_mean\t439\nchroma_box_uv\t280\nchroma_box_vu\t267\nexpand_chroma\t470\n");
        return;
    }
    let rounds: usize = arg.parse().unwrap();
    let name = args.next().unwrap();
    let (ps, digest) = match name.as_str() {
        "sample2_u8" => run(rounds, 4093, 8186, 4093, 4294967295, sample2_u8, |s| {
            s as u8
        }),
        "box2_u8" => run(rounds, 4093, 16372, 4093, 4294967295, box2_u8, |s| s as u8),
        "sample4_u8" => run(rounds, 4093, 16372, 4093, 4294967295, sample4_u8, |s| {
            s as u8
        }),
        "box4_u8" => run(rounds, 4093, 65488, 4093, 4294967295, box4_u8, |s| s as u8),
        "center_four_u8" => run(rounds, 4093, 32744, 4093, 4294967295, center_four_u8, |s| {
            s as u8
        }),
        "three_of_4_u8" => run(rounds, 4093, 16372, 12279, 4294967295, three_of_4_u8, |s| {
            s as u8
        }),
        "three_of_8_u8" => run(rounds, 4093, 32744, 12279, 4294967295, three_of_8_u8, |s| {
            s as u8
        }),
        "quarter_three_of_four_u8" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            quarter_three_of_four_u8,
            |s| s as u8,
        ),
        "half_three_of_four_u8" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            half_three_of_four_u8,
            |s| s as u8,
        ),
        "box_three_of_eight_h2_u8" => run(
            rounds,
            4093,
            65488,
            12279,
            4294967295,
            box_three_of_eight_h2_u8,
            |s| s as u8,
        ),
        "box_three_of_eight_h3_u8" => run(
            rounds,
            4093,
            98232,
            12279,
            4294967295,
            box_three_of_eight_h3_u8,
            |s| s as u8,
        ),
        "pair_u8" => run(rounds, 4093, 8186, 4093, 4294967295, pair_u8, |s| s as u8),
        "linear2_u8" => run(rounds, 4093, 4094, 8186, 4294967295, linear2_u8, |s| {
            s as u8
        }),
        "bilinear2_u8" => run(rounds, 4093, 8188, 16372, 4294967295, bilinear2_u8, |s| {
            s as u8
        }),
        "repeat2_u8" => run(rounds, 4093, 4093, 8186, 4294967295, repeat2_u8, |s| {
            s as u8
        }),
        "nearest_u8" => run(rounds, 4093, 8186, 4093, 4294967295, nearest_u8, |s| {
            s as u8
        }),
        "linear_cols_u8" => run(rounds, 4093, 8186, 4093, 4294967295, linear_cols_u8, |s| {
            s as u8
        }),
        "sample2_uv_u8" => run(rounds, 4093, 16372, 8186, 4294967295, sample2_uv_u8, |s| {
            s as u8
        }),
        "box2_uv_u8" => run(rounds, 4093, 32744, 8186, 4294967295, box2_uv_u8, |s| {
            s as u8
        }),
        "box4_uv_u8" => run(rounds, 4093, 130976, 8186, 4294967295, box4_uv_u8, |s| {
            s as u8
        }),
        "sample6_uv_u8" => run(rounds, 4093, 49116, 8186, 4294967295, sample6_uv_u8, |s| {
            s as u8
        }),
        "box6_uv_u8" => run(rounds, 4093, 98232, 8186, 4294967295, box6_uv_u8, |s| {
            s as u8
        }),
        "pair_uv_u8" => run(rounds, 4093, 16372, 8186, 4294967295, pair_uv_u8, |s| {
            s as u8
        }),
        "linear2_uv_u8" => run(rounds, 4093, 8188, 16372, 4294967295, linear2_uv_u8, |s| {
            s as u8
        }),
        "bilinear2_uv_u8" => run(
            rounds,
            4093,
            16376,
            32744,
            4294967295,
            bilinear2_uv_u8,
            |s| s as u8,
        ),
        "repeat2_uv_u8" => run(rounds, 4093, 8186, 16372, 4294967295, repeat2_uv_u8, |s| {
            s as u8
        }),
        "nearest_uv_u8" => run(rounds, 4093, 16372, 8186, 4294967295, nearest_uv_u8, |s| {
            s as u8
        }),
        "linear_cols_uv_u8" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            linear_cols_uv_u8,
            |s| s as u8,
        ),
        "sample2_argb_u8" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            sample2_argb_u8,
            |s| s as u8,
        ),
        "box2_argb_u8" => run(rounds, 4093, 65488, 16372, 4294967295, box2_argb_u8, |s| {
            s as u8
        }),
        "box4_argb_u8" => run(rounds, 4093, 261952, 16372, 4294967295, box4_argb_u8, |s| {
            s as u8
        }),
        "sample6_argb_u8" => run(
            rounds,
            4093,
            98232,
            16372,
            4294967295,
            sample6_argb_u8,
            |s| s as u8,
        ),
        "box6_argb_u8" => run(rounds, 4093, 196464, 16372, 4294967295, box6_argb_u8, |s| {
            s as u8
        }),
        "repeat2_argb_u8" => run(
            rounds,
            4093,
            16372,
            32744,
            4294967295,
            repeat2_argb_u8,
            |s| s as u8,
        ),
        "nearest_argb_u8" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            nearest_argb_u8,
            |s| s as u8,
        ),
        "linear_cols_argb_u8" => run(
            rounds,
            4093,
            32744,
            16372,
            4294967295,
            linear_cols_argb_u8,
            |s| s as u8,
        ),
        "vertical_mean_u8" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            vertical_mean_u8,
            |s| s as u8,
        ),
        "vertical_mix_u8" => run(rounds, 4093, 8186, 4093, 4294967295, vertical_mix_u8, |s| {
            s as u8
        }),
        "accumulate_u8" => run(rounds, 4093, 4093, 4093, 4294967295, accumulate_u8, |s| {
            s as u8
        }),
        "sample2_u16" => run(rounds, 4093, 8186, 4093, 4294967295, sample2_u16, |s| {
            s as u16
        }),
        "box2_u16" => run(rounds, 4093, 16372, 4093, 4294967295, box2_u16, |s| {
            s as u16
        }),
        "sample4_u16" => run(rounds, 4093, 16372, 4093, 4294967295, sample4_u16, |s| {
            s as u16
        }),
        "box4_u16" => run(rounds, 4093, 65488, 4093, 4294967295, box4_u16, |s| {
            s as u16
        }),
        "center_four_u16" => run(
            rounds,
            4093,
            32744,
            4093,
            4294967295,
            center_four_u16,
            |s| s as u16,
        ),
        "three_of_4_u16" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            three_of_4_u16,
            |s| s as u16,
        ),
        "three_of_8_u16" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            three_of_8_u16,
            |s| s as u16,
        ),
        "quarter_three_of_four_u16" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            quarter_three_of_four_u16,
            |s| s as u16,
        ),
        "half_three_of_four_u16" => run(
            rounds,
            4093,
            32744,
            12279,
            4294967295,
            half_three_of_four_u16,
            |s| s as u16,
        ),
        "box_three_of_eight_h2_u16" => run(
            rounds,
            4093,
            65488,
            12279,
            4294967295,
            box_three_of_eight_h2_u16,
            |s| s as u16,
        ),
        "box_three_of_eight_h3_u16" => run(
            rounds,
            4093,
            98232,
            12279,
            4294967295,
            box_three_of_eight_h3_u16,
            |s| s as u16,
        ),
        "pair_u16" => run(rounds, 4093, 8186, 4093, 4294967295, pair_u16, |s| s as u16),
        "linear2_u16" => run(rounds, 4093, 4094, 8186, 4294967295, linear2_u16, |s| {
            s as u16
        }),
        "bilinear2_u16" => run(rounds, 4093, 8188, 16372, 4294967295, bilinear2_u16, |s| {
            s as u16
        }),
        "repeat2_u16" => run(rounds, 4093, 4093, 8186, 4294967295, repeat2_u16, |s| {
            s as u16
        }),
        "nearest_u16" => run(rounds, 4093, 8186, 4093, 4294967295, nearest_u16, |s| {
            s as u16
        }),
        "linear_cols_u16" => run(rounds, 4093, 8186, 4093, 4294967295, linear_cols_u16, |s| {
            s as u16
        }),
        "box2_uv_u16" => run(rounds, 4093, 32744, 8186, 4294967295, box2_uv_u16, |s| {
            s as u16
        }),
        "box4_uv_u16" => run(rounds, 4093, 130976, 8186, 4294967295, box4_uv_u16, |s| {
            s as u16
        }),
        "box6_uv_u16" => run(rounds, 4093, 98232, 8186, 4294967295, box6_uv_u16, |s| {
            s as u16
        }),
        "pair_uv_u16" => run(rounds, 4093, 16372, 8186, 4294967295, pair_uv_u16, |s| {
            s as u16
        }),
        "linear2_uv_u16" => run(rounds, 4093, 8188, 16372, 4294967295, linear2_uv_u16, |s| {
            s as u16
        }),
        "bilinear2_uv_u16" => run(
            rounds,
            4093,
            16376,
            32744,
            4294967295,
            bilinear2_uv_u16,
            |s| s as u16,
        ),
        "vertical_mean_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            vertical_mean_u16,
            |s| s as u16,
        ),
        "vertical_mix_u16" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            vertical_mix_u16,
            |s| s as u16,
        ),
        "accumulate_u16" => run(rounds, 4093, 4093, 4093, 4294967295, accumulate_u16, |s| {
            s as u16
        }),
        "columns_5_u8" => run(rounds, 4093, 20465, 4093, 255, columns_5_u8, |s| s as u16),
        "columns_varying_u8" => run(rounds, 4093, 12279, 4093, 255, columns_varying_u8, |s| {
            s as u16
        }),
        "columns_3_u8" => run(rounds, 4093, 12279, 4093, 255, columns_3_u8, |s| s as u16),
        "columns_4_u8" => run(rounds, 4093, 16372, 4093, 255, columns_4_u8, |s| s as u16),
        "columns_wide_u8" => run(rounds, 4093, 12279, 4093, 65535, columns_wide_u8, |s| {
            s as u32
        }),
        "columns_5_u16" => run(rounds, 4093, 20465, 4093, 65535, columns_5_u16, |s| {
            s as u32
        }),
        "columns_varying_u16" => run(rounds, 4093, 12279, 4093, 65535, columns_varying_u16, |s| {
            s as u32
        }),
        "columns_wide_u16" => run(rounds, 4093, 12279, 4093, 16777215, columns_wide_u16, |s| {
            s as u32
        }),
        "columns_varying_uv_u8" => {
            run(rounds, 4093, 24558, 8186, 255, columns_varying_uv_u8, |s| {
                s as u16
            })
        }
        "columns_3_uv_u8" => run(rounds, 4093, 24558, 8186, 255, columns_3_uv_u8, |s| {
            s as u16
        }),
        "columns_varying_uv_u16" => run(
            rounds,
            4093,
            24558,
            8186,
            65535,
            columns_varying_uv_u16,
            |s| s as u32,
        ),
        "sum_tall_rows" => run(rounds, 251, 64507, 251, 4294967295, sum_tall_rows, |s| {
            s as u8
        }),
        "transpose_8_u8" => run(rounds, 1021, 8168, 8168, 4294967295, transpose_8_u8, |s| {
            s as u8
        }),
        "transpose_16_u8" => run(
            rounds,
            1021,
            16336,
            16336,
            4294967295,
            transpose_16_u8,
            |s| s as u8,
        ),
        "transpose_uv_8_u8" => run(
            rounds,
            1021,
            16336,
            16336,
            4294967295,
            transpose_uv_8_u8,
            |s| s as u8,
        ),
        "transpose_uv_16_u8" => run(
            rounds,
            1021,
            32672,
            32672,
            4294967295,
            transpose_uv_16_u8,
            |s| s as u8,
        ),
        "transpose_8_u16" => run(rounds, 1021, 8168, 8168, 4294967295, transpose_8_u16, |s| {
            s as u16
        }),
        "transpose_4_u32" => run(rounds, 1021, 4084, 4084, 4294967295, transpose_4_u32, |s| {
            s as u32
        }),
        "transpose_7_u32" => run(rounds, 1021, 7147, 7147, 4294967295, transpose_7_u32, |s| {
            s as u32
        }),
        "transpose_rgb_7_u8" => run(
            rounds,
            1021,
            21441,
            21441,
            4294967295,
            transpose_rgb_7_u8,
            |s| s as u8,
        ),
        "mean_merge_uv_1" => run(
            rounds,
            4093,
            16372,
            8186,
            4294967295,
            mean_merge_uv_1,
            |s| s as u8,
        ),
        "mean_merge_uv_2" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            mean_merge_uv_2,
            |s| s as u8,
        ),
        "reduce_depth_1" => run(rounds, 4093, 8186, 4093, 4294967295, reduce_depth_1, |s| {
            s as u16
        }),
        "reduce_depth_2" => run(rounds, 4093, 16372, 4093, 4294967295, reduce_depth_2, |s| {
            s as u16
        }),
        "expand_bgr" => run(rounds, 4093, 12279, 16372, 4294967295, expand_bgr, |s| {
            s as u8
        }),
        "expand_rgb" => run(rounds, 4093, 12279, 16372, 4294967295, expand_rgb, |s| {
            s as u8
        }),
        "alpha_first" => run(rounds, 4093, 12279, 16372, 4294967295, alpha_first, |s| {
            s as u8
        }),
        "swap_rgb" => run(rounds, 4093, 12279, 12279, 4294967295, swap_rgb, |s| {
            s as u8
        }),
        "drop_alpha" => run(rounds, 4093, 16372, 12279, 4294967295, drop_alpha, |s| {
            s as u8
        }),
        "reverse_drop_alpha" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            reverse_drop_alpha,
            |s| s as u8,
        ),
        "gray_to_bgra" => run(rounds, 4093, 4093, 16372, 4294967295, gray_to_bgra, |s| {
            s as u8
        }),
        "swap_uv" => run(rounds, 4093, 8186, 8186, 4294967295, swap_uv, |s| s as u8),
        "copy_alpha" => run(rounds, 4093, 16372, 16372, 4294967295, copy_alpha, |s| {
            s as u8
        }),
        "extract_alpha" => run(rounds, 4093, 16372, 4093, 4294967295, extract_alpha, |s| {
            s as u8
        }),
        "set_alpha" => run(rounds, 4093, 4093, 16372, 4294967295, set_alpha, |s| {
            s as u8
        }),
        "extract_luma" => run(rounds, 4093, 16372, 4093, 4294967295, extract_luma, |s| {
            s as u8
        }),
        "even_bytes" => run(rounds, 4093, 8186, 4093, 4294967295, even_bytes, |s| {
            s as u8
        }),
        "odd_bytes" => run(rounds, 4093, 8186, 4093, 4294967295, odd_bytes, |s| s as u8),
        "shuffle_4" => run(rounds, 4093, 16376, 16372, 4294967295, shuffle_4, |s| {
            s as u8
        }),
        "shuffle_8" => run(rounds, 4093, 32752, 32744, 4294967295, shuffle_8, |s| {
            s as u8
        }),
        "unpack_565" => run(rounds, 4093, 4093, 16372, 4294967295, unpack_565, |s| {
            s as u16
        }),
        "pack_565" => run(rounds, 4093, 16372, 4093, 4294967295, pack_565, |s| s as u8),
        "dither_565" => run(rounds, 4093, 16376, 4093, 4294967295, dither_565, |s| {
            s as u8
        }),
        "unpack_1555" => run(rounds, 4093, 4093, 16372, 4294967295, unpack_1555, |s| {
            s as u16
        }),
        "pack_1555" => run(rounds, 4093, 16372, 4093, 4294967295, pack_1555, |s| {
            s as u8
        }),
        "unpack_4444" => run(rounds, 4093, 4093, 16372, 4294967295, unpack_4444, |s| {
            s as u16
        }),
        "pack_4444" => run(rounds, 4093, 16372, 4093, 4294967295, pack_4444, |s| {
            s as u8
        }),
        "expand_channels" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            expand_channels,
            |s| s as u8,
        ),
        "reduce_channels" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            reduce_channels,
            |s| s as u16,
        ),
        "unpack_1010102" => run(rounds, 4093, 4093, 16372, 4294967295, unpack_1010102, |s| {
            s as u32
        }),
        "pack_1010102" => run(rounds, 4093, 16372, 4093, 4294967295, pack_1010102, |s| {
            s as u8
        }),
        "expand_channels_swap" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            expand_channels_swap,
            |s| s as u8,
        ),
        "reduce_channels_swap" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            reduce_channels_swap,
            |s| s as u16,
        ),
        "unpack_1010102_swap" => run(
            rounds,
            4093,
            4093,
            16372,
            4294967295,
            unpack_1010102_swap,
            |s| s as u32,
        ),
        "pack_1010102_swap" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            pack_1010102_swap,
            |s| s as u8,
        ),
        "swap_10bit" => run(rounds, 4093, 4093, 4093, 4294967295, swap_10bit, |s| {
            s as u32
        }),
        "split_uv" => run(rounds, 4093, 8186, 8186, 4294967295, split_uv, |s| s as u8),
        "merge_uv" => run(rounds, 4093, 8186, 8186, 4294967295, merge_uv, |s| s as u8),
        "split_rgb" => run(rounds, 4093, 12279, 12279, 4294967295, split_rgb, |s| {
            s as u8
        }),
        "merge_rgb" => run(rounds, 4093, 12279, 12279, 4294967295, merge_rgb, |s| {
            s as u8
        }),
        "split_argb" => run(rounds, 4093, 16372, 16372, 4294967295, split_argb, |s| {
            s as u8
        }),
        "merge_argb" => run(rounds, 4093, 16372, 16372, 4294967295, merge_argb, |s| {
            s as u8
        }),
        "split_xrgb" => run(rounds, 4093, 16372, 12279, 4294967295, split_xrgb, |s| {
            s as u8
        }),
        "merge_xrgb" => run(rounds, 4093, 12279, 16372, 4294967295, merge_xrgb, |s| {
            s as u8
        }),
        "split_high10" => run(rounds, 4093, 8186, 8186, 4294967295, split_high10, |s| {
            s as u16
        }),
        "merge_high10" => run(rounds, 4093, 8186, 8186, 4294967295, merge_high10, |s| {
            s as u16
        }),
        "merge_xr64" => run(rounds, 4093, 12279, 16372, 4294967295, merge_xr64, |s| {
            s as u16
        }),
        "merge_ar64" => run(rounds, 4093, 16372, 16372, 4294967295, merge_ar64, |s| {
            s as u16
        }),
        "merge_xrgb16to8" => run(
            rounds,
            4093,
            12279,
            16372,
            4294967295,
            merge_xrgb16to8,
            |s| s as u16,
        ),
        "merge_argb16to8" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            merge_argb16to8,
            |s| s as u16,
        ),
        "merge_xr30" => run(rounds, 4093, 12279, 4093, 4294967295, merge_xr30, |s| {
            s as u16
        }),
        "copy_u8" => run(rounds, 4093, 4093, 4093, 4294967295, copy_u8, |s| s as u8),
        "detile_u8" => run(rounds, 1021, 65344, 16336, 4294967295, detile_u8, |s| {
            s as u8
        }),
        "copy_u16" => run(rounds, 4093, 4093, 4093, 4294967295, copy_u16, |s| s as u16),
        "detile_u16" => run(rounds, 1021, 65344, 16336, 4294967295, detile_u16, |s| {
            s as u16
        }),
        "mirror_1_u8" => run(rounds, 4093, 4093, 4093, 4294967295, mirror_1_u8, |s| {
            s as u8
        }),
        "mirror_1_u16" => run(rounds, 4093, 4093, 4093, 4294967295, mirror_1_u16, |s| {
            s as u16
        }),
        "mirror_2_u8" => run(rounds, 4093, 8186, 8186, 4294967295, mirror_2_u8, |s| {
            s as u8
        }),
        "mirror_4_u8" => run(rounds, 4093, 16372, 16372, 4294967295, mirror_4_u8, |s| {
            s as u8
        }),
        "mirror_3_u8" => run(rounds, 4093, 12279, 12279, 4294967295, mirror_3_u8, |s| {
            s as u8
        }),
        "reverse_split" => run(rounds, 4093, 8186, 8186, 4294967295, reverse_split, |s| {
            s as u8
        }),
        "detile_split" => run(rounds, 1021, 65344, 16336, 4294967295, detile_split, |s| {
            s as u8
        }),
        "detile_interleave" => run(
            rounds,
            1021,
            130688,
            32672,
            4294967295,
            detile_interleave,
            |s| s as u8,
        ),
        "unpack_tile" => run(rounds, 509, 40720, 32576, 4294967295, unpack_tile, |s| {
            s as u8
        }),
        "fill_u8" => run(rounds, 4093, 1, 4093, 4294967295, fill_u8, |s| s as u8),
        "fill_u32" => run(rounds, 4093, 1, 4093, 4294967295, fill_u32, |s| s as u32),
        "multiply_low" => run(rounds, 4093, 4093, 4093, 4294967295, multiply_low, |s| {
            s as u16
        }),
        "multiply_high" => run(rounds, 4093, 4093, 4093, 4294967295, multiply_high, |s| {
            s as u16
        }),
        "clamp_depth" => run(rounds, 4093, 4093, 4093, 4294967295, clamp_depth, |s| {
            s as u16
        }),
        "high_byte" => run(rounds, 4093, 4093, 4093, 4294967295, high_byte, |s| {
            s as u16
        }),
        "replicate_10" => run(rounds, 4093, 4093, 4093, 4294967295, replicate_10, |s| {
            s as u8
        }),
        "video_range" => run(rounds, 4093, 4093, 4093, 4294967295, video_range, |s| {
            s as u8
        }),
        "or_pixel" => run(rounds, 4093, 4093, 4093, 4294967295, or_pixel, |s| s as u32),
        "interleave_yuy2" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            interleave_yuy2,
            |s| s as u8,
        ),
        "chroma_yuy2" => run(rounds, 4093, 16372, 8186, 4294967295, chroma_yuy2, |s| {
            s as u8
        }),
        "chroma_yuy2_mean" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            chroma_yuy2_mean,
            |s| s as u8,
        ),
        "chroma_pairs" => run(rounds, 4093, 32744, 8186, 4294967295, chroma_pairs, |s| {
            s as u8
        }),
        "interleave_uyvy" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            interleave_uyvy,
            |s| s as u8,
        ),
        "chroma_uyvy" => run(rounds, 4093, 16372, 8186, 4294967295, chroma_uyvy, |s| {
            s as u8
        }),
        "chroma_uyvy_mean" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            chroma_uyvy_mean,
            |s| s as u8,
        ),
        "chroma_box_uv" => run(rounds, 4093, 65488, 8186, 4294967295, chroma_box_uv, |s| {
            s as u8
        }),
        "chroma_box_vu" => run(rounds, 4093, 65488, 8186, 4294967295, chroma_box_vu, |s| {
            s as u8
        }),
        "expand_chroma" => run(rounds, 4093, 16372, 24558, 4294967295, expand_chroma, |s| {
            s as u8
        }),
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
