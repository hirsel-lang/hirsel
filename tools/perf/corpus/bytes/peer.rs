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
        print!("sample2_u8\t1326\nbox2_u8\t388\nsample4_u8\t1404\nbox4_u8\t110\ncenter_four_u8\t280\nthree_of_4_u8\t572\nthree_of_8_u8\t585\nquarter_three_of_four_u8\t98\nhalf_three_of_four_u8\t97\nbox_three_of_eight_h2_u8\t97\nbox_three_of_eight_h3_u8\t66\npair_u8\t767\nlinear2_u8\t477\nbilinear2_u8\t115\nrepeat2_u8\t808\nnearest_u8\t607\nlinear_cols_u8\t276\nsample2_uv_u8\t614\nbox2_uv_u8\t189\nbox4_uv_u8\t46\nsample6_uv_u8\t731\nbox6_uv_u8\t182\npair_uv_u8\t408\nlinear2_uv_u8\t221\nbilinear2_uv_u8\t55\nrepeat2_uv_u8\t443\nnearest_uv_u8\t354\nlinear_cols_uv_u8\t177\nsample2_argb_u8\t432\nbox2_argb_u8\t108\nbox4_argb_u8\t24\nsample6_argb_u8\t431\nbox6_argb_u8\t101\nrepeat2_argb_u8\t223\nnearest_argb_u8\t245\nlinear_cols_argb_u8\t112\nvertical_mean_u8\t810\nvertical_mix_u8\t656\naccumulate_u8\t1218\nsample2_u16\t1307\nbox2_u16\t367\nsample4_u16\t1285\nbox4_u16\t96\ncenter_four_u16\t271\nthree_of_4_u16\t563\nthree_of_8_u16\t547\nquarter_three_of_four_u16\t97\nhalf_three_of_four_u16\t92\nbox_three_of_eight_h2_u16\t92\nbox_three_of_eight_h3_u16\t65\npair_u16\t801\nlinear2_u16\t442\nbilinear2_u16\t109\nrepeat2_u16\t840\nnearest_u16\t599\nlinear_cols_u16\t243\nbox2_uv_u16\t168\nbox4_uv_u16\t44\nbox6_uv_u16\t168\npair_uv_u16\t406\nlinear2_uv_u16\t229\nbilinear2_uv_u16\t54\nvertical_mean_u16\t740\nvertical_mix_u16\t609\naccumulate_u16\t1363\ncolumns_5_u8\t348\ncolumns_varying_u8\t119\ncolumns_3_u8\t498\ncolumns_4_u8\t422\ncolumns_wide_u8\t122\ncolumns_5_u16\t351\ncolumns_varying_u16\t114\ncolumns_wide_u16\t113\ncolumns_varying_uv_u8\t66\ncolumns_3_uv_u8\t214\ncolumns_varying_uv_u16\t59\nsum_tall_rows\t28\ntranspose_8_u8\t480\ntranspose_16_u8\t150\ntranspose_uv_8_u8\t208\ntranspose_uv_16_u8\t68\ntranspose_8_u16\t458\ntranspose_4_u32\t1233\ntranspose_7_u32\t650\ntranspose_rgb_7_u8\t96\nmean_merge_uv_1\t400\nmean_merge_uv_2\t400\nreduce_depth_1\t400\nreduce_depth_2\t400\n");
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
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
