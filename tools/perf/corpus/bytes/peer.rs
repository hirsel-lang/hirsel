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

fn uneven_sets(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        a[i] = (4 * i) as u16 + (a[i] & 1);
    }
    for i in 0usize..n / 64 {
        a[n + i] = (4 * i) as u16 * 64 + 2 + (a[n + i] & 1);
    }
    a[n + n / 64 - 1] = a[n - 1];
}

fn uneven_matches(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        a[i] = (4 * i) as u16 + (a[i] & 1);
    }
    for i in 0usize..n / 64 {
        a[n + i] = (4 * i) as u16 * 64 + (a[n + i] & 1);
    }
    a[n + n / 64 - 1] = a[n - 1];
}

fn polynomial(a: &mut [u32], n: usize) {
    for i in 0usize..n {
        a[i] = a[i] & 255;
    }
    for i in 0usize..256 {
        let mut value = as_word(i);
        for _ in 0usize..8 {
            let poly = if (value & 1) == 1 { 0xedb88320u32 } else { 0 };
            value = (value >> 1) ^ poly;
        }
        a[n + i] = value;
    }
}

fn fixed_codes(a: &mut [u8], n: usize) {
    for i in 0usize..n / 5 {
        let j = 5 * i;
        let mut bits = 0u32;
        for b in 0usize..8 {
            bits = bits * 2 + ((u32::from(a[j] % 144) + 48) >> as_word(b) & 1);
        }
        for b in 0usize..7 {
            bits = bits * 2 + (((u32::from(a[j + 1]) & 7) + 1) >> as_word(b) & 1);
        }
        let mut pair = 0u32;
        for b in 0usize..8 {
            pair = pair * 2 + ((u32::from(a[j + 2] % 144) + 48) >> as_word(b) & 1);
        }
        for b in 0usize..7 {
            pair = pair * 2 + (((u32::from(a[j + 3]) & 7) + 1) >> as_word(b) & 1);
        }
        a[j] = as8(bits >> 7);
        a[j + 1] = as8(bits & 127);
        a[j + 2] = as8((pair >> 7) << 4);
        a[j + 3] = as8((pair >> 11) | ((pair & 127) << 4));
        a[j + 4] = as8((pair & 127) >> 4);
    }
    for i in 0usize..256 {
        let mut value = as_word(i);
        let mut reversed = 0u32;
        for _ in 0usize..8 {
            reversed = reversed * 2 + (value & 1);
            value = value >> 1;
        }
        a[n + i] = as8(reversed);
    }
}

fn chain(a: &mut [u32], n: usize) {
    for i in 0usize..n + 258 {
        a[i] = a[i] & 7;
    }
    for i in 0usize..4096 {
        a[n * 2 + 258 + i] = 0;
    }
    for i in 0usize..n {
        let slot = n * 2 + 258 + index32(((a[i] << 10) ^ (a[i + 1] << 5) ^ a[i + 2]) & 4095);
        a[n + 258 + i] = a[slot];
        a[slot] = as_word(i);
    }
}

fn chain_slow_roll(a: &mut [u32], n: usize) {
    for i in 0usize..n + 258 {
        a[i] = a[i] & 7;
    }
    for i in 0usize..4096 {
        a[n * 2 + 258 + i] = 0;
    }
    for i in 0usize..n {
        let slot = n * 2 + 258 + index32(((a[i] << 10) ^ (a[i + 1] << 5) ^ a[i + 2]) & 4095);
        a[n + 258 + i] = a[slot];
        a[slot] = as_word(i);
    }
}

fn chain_slow_knuth(a: &mut [u32], n: usize) {
    for i in 0usize..n + 258 {
        a[i] = a[i] & 7;
    }
    for i in 0usize..4096 {
        a[n * 2 + 258 + i] = 0;
    }
    for i in 0usize..n {
        let slot = n * 2
            + 258
            + index32(
                u32::wrapping_mul(
                    a[i] | (a[i + 1] << 8) | (a[i + 2] << 16) | (a[i + 3] << 24),
                    2654435761,
                ) >> 20,
            );
        a[n + 258 + i] = a[slot];
        a[slot] = as_word(i);
    }
}

fn documents(a: &mut [u8], n: usize) {
    for i in 0usize..n / 42 {
        let x = i * 42;
        a[x] = 32;
        a[x + 1] = 91;
        a[x + 2] = 32;
        a[x + 3] = 123;
        a[x + 4] = 34;
        a[x + 5] = 120;
        a[x + 6] = 34;
        a[x + 7] = 32;
        a[x + 8] = 58;
        a[x + 9] = 32;
        a[x + 10] = 34;
        a[x + 11] = 97;
        a[x + 12] = 32;
        a[x + 13] = 92;
        a[x + 14] = 34;
        a[x + 15] = 98;
        a[x + 16] = 34;
        a[x + 17] = 44;
        a[x + 18] = 32;
        a[x + 19] = 34;
        a[x + 20] = 121;
        a[x + 21] = 34;
        a[x + 22] = 58;
        a[x + 23] = 49;
        a[x + 24] = 48 + (a[x + 24] % 10);
        a[x + 25] = 48 + (a[x + 25] % 10);
        a[x + 26] = 125;
        a[x + 27] = 44;
        a[x + 28] = 32;
        a[x + 29] = 116;
        a[x + 30] = 114;
        a[x + 31] = 117;
        a[x + 32] = 101;
        a[x + 33] = 44;
        a[x + 34] = 32;
        a[x + 35] = 110;
        a[x + 36] = 117;
        a[x + 37] = 108;
        a[x + 38] = 108;
        a[x + 39] = 32;
        a[x + 40] = 93;
        a[x + 41] = 10;
    }
}

fn comments(a: &mut [u8], n: usize) {
    for i in 0usize..n / 32 {
        let x = i * 32;
        a[x] = 32;
        a[x + 1] = 91;
        a[x + 2] = 32;
        a[x + 3] = 47;
        a[x + 4] = 42;
        a[x + 5] = 32;
        a[x + 6] = 48 + (a[x + 6] % 10);
        a[x + 7] = 32;
        a[x + 8] = 42;
        a[x + 9] = 47;
        a[x + 10] = 32;
        a[x + 11] = 34;
        a[x + 12] = 97;
        a[x + 13] = 47;
        a[x + 14] = 47;
        a[x + 15] = 98;
        a[x + 16] = 34;
        a[x + 17] = 44;
        a[x + 18] = 32;
        a[x + 19] = 47;
        a[x + 20] = 47;
        a[x + 21] = 32;
        a[x + 22] = 48 + (a[x + 22] % 10);
        a[x + 23] = 10;
        a[x + 24] = 32;
        a[x + 25] = 49;
        a[x + 26] = 48 + (a[x + 26] % 10);
        a[x + 27] = 48 + (a[x + 27] % 10);
        a[x + 28] = 44;
        a[x + 29] = 32;
        a[x + 30] = 93;
        a[x + 31] = 10;
    }
}

fn multilingual(a: &mut [u8], n: usize) {
    for i in 0usize..n / 12 {
        let x = i * 12;
        a[x] = 97;
        a[x + 1] = 98;
        a[x + 2] = 48 + (a[x + 2] % 10);
        a[x + 3] = 206;
        a[x + 4] = 169;
        a[x + 5] = 226;
        a[x + 6] = 130;
        a[x + 7] = 172;
        a[x + 8] = 240;
        a[x + 9] = 159;
        a[x + 10] = 166;
        a[x + 11] = 138;
    }
}

fn digits_four(a: &mut [u8], n: usize) {
    for i in 0usize..n * 4 {
        a[i] = 48 + a[i] % 10;
    }
}

fn almost_four(a: &mut [u8], n: usize) {
    for i in 0usize..n * 4 {
        a[i] = 48 + a[i] % 11;
    }
}

fn digits_eight(a: &mut [u8], n: usize) {
    for i in 0usize..n * 8 {
        a[i] = 48 + a[i] % 10;
    }
}

fn almost_eight(a: &mut [u8], n: usize) {
    for i in 0usize..n * 8 {
        a[i] = 48 + a[i] % 11;
    }
}

fn escaped_text(a: &mut [u8], n: usize) {
    for i in 0usize..n / 24 {
        let x = i * 24;
        a[x] = 97;
        a[x + 1] = 98;
        a[x + 2] = 99;
        a[x + 3] = 48 + (a[x + 3] % 10);
        a[x + 4] = 92;
        a[x + 5] = 110;
        a[x + 6] = 48 + (a[x + 6] % 10);
        a[x + 7] = 92;
        a[x + 8] = 34;
        a[x + 9] = 92;
        a[x + 10] = 116;
        a[x + 11] = 48 + (a[x + 11] % 10);
        a[x + 12] = 92;
        a[x + 13] = 92;
        a[x + 14] = 92;
        a[x + 15] = 47;
        a[x + 16] = 92;
        a[x + 17] = 98;
        a[x + 18] = 92;
        a[x + 19] = 114;
        a[x + 20] = 92;
        a[x + 21] = 102;
        a[x + 22] = 48 + (a[x + 22] % 10);
        a[x + 23] = 34;
    }
}

fn encode_scalar_text(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 6;
        a[x] = 92;
        a[x + 1] = 117;
        a[x + 2] = 50;
        a[x + 3] = 65;
        a[x + 4] = 48 + (a[x + 4] % 10);
        a[x + 5] = 48 + (a[x + 5] % 10);
    }
}

fn encode_surrogate_text(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 6;
        a[x] = 92;
        a[x + 1] = 117;
        a[x + 2] = 68;
        a[x + 3] = 56;
        a[x + 4] = 48 + (a[x + 4] % 10);
        a[x + 5] = 48 + (a[x + 5] % 10);
    }
}

fn literal_array(a: &mut [u8], n: usize) {
    a[0] = 91;
    for i in 0usize..n {
        let x = 1 + i * 5;
        let truth = a[x] < 128;
        a[x] = if truth { 116 } else { 110 };
        a[x + 1] = if truth { 114 } else { 117 };
        a[x + 2] = if truth { 117 } else { 108 };
        a[x + 3] = if truth { 101 } else { 108 };
        a[x + 4] = if i + 1 == n { 93 } else { 44 };
    }
}

fn integral_inputs(a: &mut [u32], n: usize) {
    let mut prior = 0u32;
    let mut square = 0u32;
    for i in 0usize..n {
        a[i] = a[i] & 255;
        let x = a[n + i] & 255;
        prior += x;
        square += x * x;
        a[n + i] = prior;
        a[2 * n + i] = square;
    }
}

fn unit_pixels(a: &mut [f32], n: usize) {
    for i in 0usize..n * 3 {
        a[i] = a[i] / 65535.0f32;
    }
}

fn hue_pixels(a: &mut [f32], n: usize) {
    for i in 0usize..n {
        a[i * 3] = a[i * 3] * (360.0f32 / 65536.0f32);
        a[i * 3 + 1] = a[i * 3 + 1] / 65535.0f32;
        a[i * 3 + 2] = a[i * 3 + 2] / 65535.0f32;
    }
}

fn dense_tail(a: &mut [u8], n: usize) {
    for i in 0usize..n - 1 {
        a[i] = a[i] | 1;
    }
    a[n - 1] = 0;
}

fn bilateral_bytes_input(a: &mut [f32], n: usize) {
    for i in 0usize..(n + 4) * 3 {
        a[i] = f32::floor(a[i] / 256.0f32);
    }
    for i in 0usize..257 {
        let v = f64::from(real(as_word(i)));
        a[3 * (n + 4) + i] = to_single(f64::exp(v * v * (-0.00048828125f64)));
    }
}

fn bilateral_float_input(a: &mut [f32], n: usize) {
    for i in 0usize..(n + 4) * 3 {
        a[i] = a[i] / 256.0f32;
    }
    for i in 0usize..257 {
        let v = f64::from(real(as_word(i)));
        a[3 * (n + 4) + i] = to_single(f64::exp(v * v * (-0.00048828125f64)));
    }
}

fn finite_half(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        if (a[i] & 32767) > 31743 {
            a[i] = 0;
        }
    }
}

fn finite_bfloat(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        if (a[i] & 32767) > 32639 {
            a[i] = 0;
        }
    }
}

fn finite_tiny(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        if (a[i] & 127) > 126 {
            a[i] = 0;
        }
    }
}

fn finite_tiny_unsigned_zero(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        if a[i] == 128 {
            a[i] = 0;
        }
    }
}

fn signed_reals(a: &mut [f32], n: usize) {
    for i in 0usize..n {
        a[i] = (a[i] - 32768.0f32) / 1.0f32;
    }
}

fn small_reals(a: &mut [f32], n: usize) {
    for i in 0usize..n {
        a[i] = (a[i] - 32768.0f32) / 128.0f32;
    }
}

fn roots_3(a: &mut [f32], n: usize) {
    for j in 0usize..2 {
        for i in 0usize..n {
            let angle = -6.283185307179586f64 * f64::from(real(as_word((j + 1) * i)))
                / f64::from(real(as_word(3 * n)));
            a[(6 + j) * n + i] = to_single(f64::cos(angle));
            a[(8 + j) * n + i] = to_single(f64::sin(angle));
        }
    }
}

fn roots_4(a: &mut [f32], n: usize) {
    for j in 0usize..3 {
        for i in 0usize..n {
            let angle = -6.283185307179586f64 * f64::from(real(as_word((j + 1) * i)))
                / f64::from(real(as_word(4 * n)));
            a[(8 + j) * n + i] = to_single(f64::cos(angle));
            a[(11 + j) * n + i] = to_single(f64::sin(angle));
        }
    }
}

fn roots_5(a: &mut [f32], n: usize) {
    for j in 0usize..4 {
        for i in 0usize..n {
            let angle = -6.283185307179586f64 * f64::from(real(as_word((j + 1) * i)))
                / f64::from(real(as_word(5 * n)));
            a[(10 + j) * n + i] = to_single(f64::cos(angle));
            a[(14 + j) * n + i] = to_single(f64::sin(angle));
        }
    }
}

fn roots_7(a: &mut [f32], n: usize) {
    for j in 0usize..6 {
        for i in 0usize..n {
            let angle = -6.283185307179586f64 * f64::from(real(as_word((j + 1) * i)))
                / f64::from(real(as_word(7 * n)));
            a[(14 + j) * n + i] = to_single(f64::cos(angle));
            a[(20 + j) * n + i] = to_single(f64::sin(angle));
        }
    }
}

fn roots_8(a: &mut [f32], n: usize) {
    for j in 0usize..7 {
        for i in 0usize..n {
            let angle = -6.283185307179586f64 * f64::from(real(as_word((j + 1) * i)))
                / f64::from(real(as_word(8 * n)));
            a[(16 + j) * n + i] = to_single(f64::cos(angle));
            a[(23 + j) * n + i] = to_single(f64::sin(angle));
        }
    }
}

fn mix_roots(a: &mut [f32], n: usize) {
    for i in 0usize..2 * n {
        let theta = -6.283185307179586f64 * f64::from(real(as_word(i + 1)))
            / f64::from(real(as_word(4 * n + 2)));
        if i < n {
            a[4 * n + i] = to_single(f64::cos(theta));
            a[5 * n + i] = to_single(f64::sin(theta));
        }
        a[6 * n + i] = to_single(f64::cos(theta * 0.25f64));
        a[8 * n + i] = to_single(f64::sin(theta * 0.25f64));
    }
}

fn probe_inputs(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        a[i] = (4 * i) as u16 + (a[i] & 3);
        a[n + i] = a[n + i] & 16383;
    }
}

fn object_keys(a: &mut [u8], n: usize) {
    for i in 0usize..n {
        let length = index8(a[64 * i] & 31);
        for j in 0usize..32 {
            let p = 64 * i + j;
            let c = 97 + a[p] % 26;
            a[p] = if j == length { 34 } else { c };
            a[p + 32] = if j < length { c } else { 0 };
        }
        if i % 2 == 1 && length > 0 {
            a[i * 64 + 32 + length - 1] = 65;
        }
        a[64 * n + i] = length as u8;
    }
}

fn light_values(a: &mut [f32], n: usize) {
    for i in 0usize..n {
        a[3 * i] = 5.0f32 + 95.0f32 * (a[3 * i] / 65535.0f32);
        a[3 * i + 1] = a[3 * i + 1] / 2048.0f32 - 16.0f32;
        a[3 * i + 2] = a[3 * i + 2] / 2048.0f32 - 16.0f32;
    }
}

fn finite_column(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        if (a[16 * i] & 32767) > 31744 {
            a[16 * i] = 0;
        }
    }
}

fn ordered_f16(a: &mut [u16], n: usize) {
    for i in 0usize..n {
        let magnitude = a[i] & 0x7fff;
        if magnitude >= 0x7c00 || magnitude == 0 {
            a[i] = 0;
        }
    }
}

fn ordered_f32(a: &mut [u32], n: usize) {
    for i in 0usize..n {
        let magnitude = a[i] & 0x7fffffff;
        if magnitude >= 0x7f800000 || magnitude == 0 {
            a[i] = 0;
        }
    }
}

fn ordered_f64(a: &mut [u64], n: usize) {
    for i in 0usize..n {
        let magnitude = a[i] & 0x7fffffffffffffff;
        if magnitude >= 0x7ff0000000000000 || magnitude == 0 {
            a[i] = 0;
        }
    }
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

fn to_single(x: f64) -> f32 {
    x as f32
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

fn partition_keys_sort<T: Copy>(a: &[T], d: &mut [T], n: usize, before: fn(T, T) -> bool) {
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
            if before(value, pivot) {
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

fn partition_records_sort<T: Copy>(a: &[T], d: &mut [T], n: usize, before: fn(T, T, T, T) -> bool) {
    for i in 0usize..n {
        d[i * 2] = a[i * 2];
        d[i * 2 + 1] = a[i * 2 + 1];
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
        let pivot = d[mid * 2 + 1];
        let pivot_low = d[mid * 2];
        d[mid * 2] = d[end * 2];
        d[mid * 2 + 1] = d[end * 2 + 1];
        let mut at = lo;
        for j in lo..end {
            let value = d[j * 2 + 1];
            let low = d[j * 2];
            if before(value, low, pivot, pivot_low) {
                d[j * 2] = d[at * 2];
                d[j * 2 + 1] = d[at * 2 + 1];
                d[at * 2] = low;
                d[at * 2 + 1] = value;
                at += 1;
            }
        }
        d[end * 2] = d[at * 2];
        d[end * 2 + 1] = d[at * 2 + 1];
        d[at * 2] = pivot_low;
        d[at * 2 + 1] = pivot;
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

fn partition_keys_partial<T: Copy>(a: &[T], d: &mut [T], n: usize, before: fn(T, T) -> bool) {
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
            if before(value, pivot) {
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

fn partition_records_partial<T: Copy>(
    a: &[T],
    d: &mut [T],
    n: usize,
    before: fn(T, T, T, T) -> bool,
) {
    for i in 0usize..n {
        d[i * 2] = a[i * 2];
        d[i * 2 + 1] = a[i * 2 + 1];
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
        let pivot = d[mid * 2 + 1];
        let pivot_low = d[mid * 2];
        d[mid * 2] = d[end * 2];
        d[mid * 2 + 1] = d[end * 2 + 1];
        let mut at = lo;
        for j in lo..end {
            let value = d[j * 2 + 1];
            let low = d[j * 2];
            if before(value, low, pivot, pivot_low) {
                d[j * 2] = d[at * 2];
                d[j * 2 + 1] = d[at * 2 + 1];
                d[at * 2] = low;
                d[at * 2 + 1] = value;
                at += 1;
            }
        }
        d[end * 2] = d[at * 2];
        d[end * 2 + 1] = d[at * 2 + 1];
        d[at * 2] = pivot_low;
        d[at * 2 + 1] = pivot;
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

fn partition_keys_select<T: Copy>(a: &[T], d: &mut [T], n: usize, before: fn(T, T) -> bool) {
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
            if before(value, pivot) {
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

fn partition_records_select<T: Copy>(
    a: &[T],
    d: &mut [T],
    n: usize,
    before: fn(T, T, T, T) -> bool,
) {
    for i in 0usize..n {
        d[i * 2] = a[i * 2];
        d[i * 2 + 1] = a[i * 2 + 1];
    }
    let mut lo = 0usize;
    let mut hi = n;
    let target = n / 3;
    while hi > lo + 1 {
        let end = hi - 1;
        let mid = lo + (hi - lo) / 2;
        let pivot = d[mid * 2 + 1];
        let pivot_low = d[mid * 2];
        d[mid * 2] = d[end * 2];
        d[mid * 2 + 1] = d[end * 2 + 1];
        let mut at = lo;
        for j in lo..end {
            let value = d[j * 2 + 1];
            let low = d[j * 2];
            if before(value, low, pivot, pivot_low) {
                d[j * 2] = d[at * 2];
                d[j * 2 + 1] = d[at * 2 + 1];
                d[at * 2] = low;
                d[at * 2 + 1] = value;
                at += 1;
            }
        }
        d[end * 2] = d[at * 2];
        d[end * 2 + 1] = d[at * 2 + 1];
        d[at * 2] = pivot_low;
        d[at * 2 + 1] = pivot;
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

fn before_u16_up(x: u16, y: u16) -> bool {
    x < y
}

fn before_u16_down(x: u16, y: u16) -> bool {
    x > y
}

fn before_u32_down(x: u32, y: u32) -> bool {
    x > y
}

fn before_u64_up(x: u64, y: u64) -> bool {
    x < y
}

fn before_u64_down(x: u64, y: u64) -> bool {
    x > y
}

fn before_i16_up(x: u16, y: u16) -> bool {
    (x ^ 0x8000) < (y ^ 0x8000)
}

fn before_i16_down(x: u16, y: u16) -> bool {
    (x ^ 0x8000) > (y ^ 0x8000)
}

fn before_i32_up(x: u32, y: u32) -> bool {
    (x ^ 0x80000000) < (y ^ 0x80000000)
}

fn before_i32_down(x: u32, y: u32) -> bool {
    (x ^ 0x80000000) > (y ^ 0x80000000)
}

fn before_i64_up(x: u64, y: u64) -> bool {
    (x ^ 0x8000000000000000) < (y ^ 0x8000000000000000)
}

fn before_i64_down(x: u64, y: u64) -> bool {
    (x ^ 0x8000000000000000) > (y ^ 0x8000000000000000)
}

fn before_f16_up(x: u16, y: u16) -> bool {
    let left = if x < 0x8000 { x | 0x8000 } else { !x };
    let right = if y < 0x8000 { y | 0x8000 } else { !y };
    left < right
}

fn before_f16_down(x: u16, y: u16) -> bool {
    let left = if x < 0x8000 { x | 0x8000 } else { !x };
    let right = if y < 0x8000 { y | 0x8000 } else { !y };
    left > right
}

fn before_f32_up(x: u32, y: u32) -> bool {
    let left = if x < 0x80000000 { x | 0x80000000 } else { !x };
    let right = if y < 0x80000000 { y | 0x80000000 } else { !y };
    left < right
}

fn before_f32_down(x: u32, y: u32) -> bool {
    let left = if x < 0x80000000 { x | 0x80000000 } else { !x };
    let right = if y < 0x80000000 { y | 0x80000000 } else { !y };
    left > right
}

fn before_f64_up(x: u64, y: u64) -> bool {
    let left = if x < 0x8000000000000000 {
        x | 0x8000000000000000
    } else {
        !x
    };
    let right = if y < 0x8000000000000000 {
        y | 0x8000000000000000
    } else {
        !y
    };
    left < right
}

fn before_f64_down(x: u64, y: u64) -> bool {
    let left = if x < 0x8000000000000000 {
        x | 0x8000000000000000
    } else {
        !x
    };
    let right = if y < 0x8000000000000000 {
        y | 0x8000000000000000
    } else {
        !y
    };
    left > right
}

fn before_k32v32_up(x: u32, _: u32, y: u32, _: u32) -> bool {
    x < y
}

fn before_k32v32_down(x: u32, _: u32, y: u32, _: u32) -> bool {
    x > y
}

fn before_k64v64_up(x: u64, _: u64, y: u64, _: u64) -> bool {
    x < y
}

fn before_k64v64_down(x: u64, _: u64, y: u64, _: u64) -> bool {
    x > y
}

fn before_u128_up(x: u64, xl: u64, y: u64, yl: u64) -> bool {
    x < y || (x == y && xl < yl)
}

fn before_u128_down(x: u64, xl: u64, y: u64, yl: u64) -> bool {
    x > y || (x == y && xl > yl)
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

fn sparse_probe_values(a: &[u16], d: &mut [u16], n: usize) {
    let mut used = 0usize;
    let mut start = 0usize;
    for i in 0usize..n / 64 {
        let candidate = a[n + i];
        let mut end = n;
        while start < end {
            let mid = start + (end - start) / 2;
            if a[mid] < candidate {
                start = mid + 1;
            } else {
                end = mid;
            }
        }
        if start < n && a[start] == candidate {
            d[used] = candidate;
            used += 1;
        }
    }
    d[n / 64] = used as u16;
}

fn sparse_probe_cardinality(a: &[u16], d: &mut [u16], n: usize) {
    let mut used = 0usize;
    let mut start = 0usize;
    for i in 0usize..n / 64 {
        let candidate = a[n + i];
        let mut end = n;
        while start < end {
            let mid = start + (end - start) / 2;
            if a[mid] < candidate {
                start = mid + 1;
            } else {
                end = mid;
            }
        }
        if start < n && a[start] == candidate {
            used += 1;
        }
    }
    d[0] = used as u16;
}

fn sparse_probe_nonempty(a: &[u16], d: &mut [u16], n: usize) {
    let mut used = 0usize;
    let mut start = 0usize;
    for i in 0usize..n / 64 {
        let candidate = a[n + i];
        let mut end = n;
        while start < end {
            let mid = start + (end - start) / 2;
            if a[mid] < candidate {
                start = mid + 1;
            } else {
                end = mid;
            }
        }
        if start < n && a[start] == candidate {
            used += 1;
            break;
        }
    }
    d[0] = used as u16;
}

fn checksum(a: &[u32], d: &mut [u32], n: usize) {
    let mut crc = 0xffffffffu32;
    for i in 0usize..n {
        let slot = index32((crc ^ a[i]) & 255);
        crc = (crc >> 8) ^ a[n + slot];
    }
    d[0] = !crc;
}

fn checksum_copy(a: &[u32], d: &mut [u32], n: usize) {
    let mut crc = 0xffffffffu32;
    for i in 0usize..n {
        d[i] = a[i];
        let slot = index32((crc ^ a[i]) & 255);
        crc = (crc >> 8) ^ a[n + slot];
    }
    d[n] = !crc;
}

fn repeat_previous(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..13 {
        d[i] = a[i];
    }
    for i in 0usize..n {
        d[i + 13] = d[i];
    }
}

fn inflate_fixed(a: &[u8], d: &mut [u8], n: usize) {
    let mut used = 0usize;
    let mut bits = 0u32;
    let mut available = 0u32;
    let mut at = 0usize;
    while at < n {
        while available < 20 {
            bits = bits | (u32::from(a[at]) << available);
            available += 8;
            at += 1;
        }
        let literal = a[n + index32(bits & 255)] - 48;
        let length = index8(a[n + index32((bits >> 8) & 127)] >> 1) + 2;
        d[used] = literal;
        used += 1;
        for _ in 0usize..length {
            d[used] = d[used - 1];
            used += 1;
        }
        bits = bits >> 20;
        available -= 20;
    }
}

fn hash_chain(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut candidate = index32(a[n + 258 + i]);
        let mut best = 2u32;
        let mut distance = 0u32;
        let mut tries = 0u32;
        while candidate > 0 && tries < 4 {
            if a[candidate + index32(best)] == a[i + index32(best)] {
                let mut length = 0u32;
                while length < 258 && a[candidate + index32(length)] == a[i + index32(length)] {
                    length += 1;
                }
                if length > best {
                    distance = as_word(i - candidate);
                    best = length;
                    if best >= 128 {
                        break;
                    }
                }
            }
            candidate = index32(a[n + 258 + candidate]);
            tries += 1;
        }
        d[i] = (distance << 16) | best;
    }
}

fn hash_chain_slow_roll(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut candidate = index32(a[n + 258 + i]);
        let mut best = 2u32;
        let mut distance = 0u32;
        let mut tries = 0u32;
        while candidate > 0 && tries < 32 {
            if a[candidate + index32(best)] == a[i + index32(best)] {
                let mut length = 0u32;
                while length < 258 && a[candidate + index32(length)] == a[i + index32(length)] {
                    length += 1;
                }
                if length > best {
                    distance = as_word(i - candidate);
                    best = length;
                    if best >= 128 {
                        break;
                    }
                }
            }
            candidate = index32(a[n + 258 + candidate]);
            tries += 1;
        }
        d[i] = (distance << 16) | best;
    }
}

fn hash_chain_slow_knuth(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut candidate = index32(a[n + 258 + i]);
        let mut best = 2u32;
        let mut distance = 0u32;
        let mut tries = 0u32;
        while candidate > 0 && tries < 32 {
            if a[candidate + index32(best)] == a[i + index32(best)] {
                let mut length = 0u32;
                while length < 258 && a[candidate + index32(length)] == a[i + index32(length)] {
                    length += 1;
                }
                if length > best {
                    distance = as_word(i - candidate);
                    best = length;
                    if best >= 128 {
                        break;
                    }
                }
            }
            candidate = index32(a[n + 258 + candidate]);
            tries += 1;
        }
        d[i] = (distance << 16) | best;
    }
}

fn token_masks(a: &[u8], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let mut spaces = 0u64;
        let mut syntax = 0u64;
        for j in 0usize..64 {
            let c = a[64 * i + j];
            let bit = 1u64 << j;
            if c == 32 || c == 9 || c == 10 || c == 13 {
                spaces = spaces | bit;
            }
            if c == 44
                || c == 58
                || c == 91
                || c == 93
                || c == 123
                || c == 125
                || c == 12
                || c == 26
            {
                syntax = syntax | bit;
            }
        }
        d[2 * i] = spaces;
        d[2 * i + 1] = syntax;
    }
}

fn ascii_block(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut high = 0u8;
        for j in 0usize..64 {
            high = high | a[i * 64 + j];
        }
        d[i] = if high < 128 { 1 } else { 0 };
    }
}

fn continuation(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = u8::saturating_sub(a[i + 1], 96) | u8::saturating_sub(a[i], 112);
    }
}

fn parity_mask(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let mut x = a[i];
        x = x ^ left64(x, 1);
        x = x ^ left64(x, 2);
        x = x ^ left64(x, 4);
        x = x ^ left64(x, 8);
        x = x ^ left64(x, 16);
        x = x ^ left64(x, 32);
        d[i] = x;
    }
}

fn compact_block(a: &[u8], d: &mut [u8], n: usize) {
    let mut used = 0usize;
    for i in 0usize..n {
        for j in 0usize..64 {
            let x = i * 64 + j;
            if (a[n * 64 + i * 8 + j / 8] & (1u8 << (j % 8) as u8)) == 0 {
                d[used] = a[x];
                used += 1;
            }
        }
    }
}

fn escape_pairs(a: &[u8], d: &mut [u8], n: usize) {
    let mut escaped = false;
    for i in 0usize..n {
        let slash = !escaped && a[i] == 92;
        d[i] = if escaped {
            2
        } else if slash {
            1
        } else {
            0
        };
        escaped = slash;
    }
}

fn string_spans(a: &[u8], d: &mut [u8], n: usize) {
    let mut escaped = false;
    let mut inside = false;
    for i in 0usize..n {
        let c = a[i];
        let quote = c == 34 && !escaped;
        escaped = c == 92 && !escaped;
        if quote {
            inside = !inside;
        }
        d[i] = if quote {
            2
        } else if inside {
            1
        } else {
            0
        };
    }
}

fn token_starts(a: &[u8], d: &mut [u8], n: usize) {
    let mut escaped = false;
    let mut inside = false;
    let mut continuing = false;
    for i in 0usize..n {
        let c = a[i];
        let quote = c == 34 && !escaped;
        escaped = c == 92 && !escaped;
        let ordinary = !(c == 32
            || c == 9
            || c == 10
            || c == 13
            || c == 44
            || c == 58
            || c == 91
            || c == 93
            || c == 123
            || c == 125);
        d[i] = if !inside
            && ((c == 44 || c == 58 || c == 91 || c == 93 || c == 123 || c == 125)
                || (ordinary && !continuing))
        {
            1
        } else {
            0
        };
        continuing = ordinary && !quote;
        if quote {
            inside = !inside;
        }
    }
}

fn remove_spaces(a: &[u8], d: &mut [u8], n: usize) {
    let mut escaped = false;
    let mut inside = false;
    let mut used = 0usize;
    for i in 0usize..n {
        let c = a[i];
        let quote = c == 34 && !escaped;
        escaped = c == 92 && !escaped;
        if inside || !(c == 32 || c == 9 || c == 10 || c == 13) {
            d[used] = c;
            used += 1;
        }
        if quote {
            inside = !inside;
        }
    }
}

fn structural_offsets(a: &[u8], d: &mut [u32], n: usize) {
    let mut escaped = false;
    let mut inside = false;
    let mut continuing = false;
    let mut used = 0usize;
    for i in 0usize..n {
        let c = a[i];
        let quote = c == 34 && !escaped;
        escaped = c == 92 && !escaped;
        let ordinary = !(c == 32
            || c == 9
            || c == 10
            || c == 13
            || c == 44
            || c == 58
            || c == 91
            || c == 93
            || c == 123
            || c == 125);
        if !inside
            && ((c == 44 || c == 58 || c == 91 || c == 93 || c == 123 || c == 125)
                || (ordinary && !continuing))
        {
            d[used] = as_word(i);
            used += 1;
        }
        continuing = ordinary && !quote;
        if quote {
            inside = !inside;
        }
    }
    d[n] = as_word(used);
}

fn strip_annotations(a: &[u8], d: &mut [u8], n: usize) {
    let mut escaped = false;
    let mut inside = false;
    let mut comma = n;
    let mut i = 0usize;
    while i < n {
        let c = a[i];
        if !inside && c == 47 && i + 1 < n && (a[i + 1] == 47 || a[i + 1] == 42) {
            let block = a[i + 1] == 42;
            d[i] = 32;
            d[i + 1] = 32;
            i += 2;
            while i < n {
                if block && a[i] == 42 && i + 1 < n && a[i + 1] == 47 {
                    d[i] = 32;
                    d[i + 1] = 32;
                    i += 2;
                    break;
                }
                if a[i] == 10 || a[i] == 13 {
                    if !block {
                        break;
                    }
                    d[i] = a[i];
                } else {
                    d[i] = 32;
                }
                i += 1;
            }
        } else {
            d[i] = c;
            if !inside && c > 32 {
                if (c == 93 || c == 125) && comma < n {
                    d[comma] = 32;
                }
                comma = if c == 44 { i } else { n };
            }
            if c == 34 && !escaped {
                inside = !inside;
            }
            escaped = c == 92 && !escaped;
            i += 1;
        }
    }
}

fn valid_encoding(a: &[u8], d: &mut [u8], n: usize) {
    let mut needed = 0u8;
    let mut lo = 128u8;
    let mut hi = 191u8;
    let mut ok = true;
    for i in 0usize..n {
        let c = a[i];
        if needed != 0 {
            if c < lo || c > hi {
                ok = false;
                break;
            }
            needed -= 1;
            lo = 128;
            hi = 191;
        } else if c >= 128 {
            if c < 194 || c > 244 {
                ok = false;
                break;
            }
            needed = if c < 224 {
                1
            } else if c < 240 {
                2
            } else {
                3
            };
            lo = if c == 224 {
                160
            } else if c == 240 {
                144
            } else {
                128
            };
            hi = if c == 237 {
                159
            } else if c == 244 {
                143
            } else {
                191
            };
        }
    }
    d[0] = if ok && needed == 0 { 1 } else { 0 };
}

fn encoding_pairs(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let prev = a[i];
        let c = a[i + 1];
        let follow = c >= 128 && c < 192;
        let mut flags = 0u8;
        if prev >= 192 && !follow {
            flags = 1;
        } else if follow {
            if prev < 128 {
                flags = 2;
            } else if prev < 192 {
                flags = 128;
            } else if prev < 194 {
                flags = 32;
            } else if prev == 224 && c < 160 {
                flags = 4;
            } else if prev == 237 && c >= 160 {
                flags = 16;
            } else if prev >= 244 && c >= 144 {
                flags = 8;
            } else if (prev == 240 || prev > 244) && c < 144 {
                flags = 64;
            }
        }
        d[i] = flags;
    }
}

fn encoding_lengths(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let extra = a[i] >= 240 || a[i + 1] >= 224;
        d[i] = if extra {
            a[n + 2 + i] ^ 128
        } else {
            a[n + 2 + i]
        };
    }
}

fn unfinished_sequence(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = i * 64;
        d[i] = if a[x + 61] >= 240 || a[x + 62] >= 224 || a[x + 63] >= 192 {
            1
        } else {
            0
        };
    }
}

fn decimal_four(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut value = 0u32;
        for j in 0usize..4 {
            value = value * 10 + (u32::from(a[i * 4 + j]) - 48);
        }
        d[i] = value;
    }
}

fn digits_only_four(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut ok = true;
        for j in 0usize..4 {
            let c = a[i * 4 + j];
            ok = ok && c >= 48 && c <= 57;
        }
        d[i] = if ok { 1 } else { 0 };
    }
}

fn decimal_eight(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut value = 0u32;
        for j in 0usize..8 {
            value = value * 10 + (u32::from(a[i * 8 + j]) - 48);
        }
        d[i] = value;
    }
}

fn digits_only_eight(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut ok = true;
        for j in 0usize..8 {
            let c = a[i * 8 + j];
            ok = ok && c >= 48 && c <= 57;
        }
        d[i] = if ok { 1 } else { 0 };
    }
}

fn non_digit_bits(a: &[u8], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let mut mask = 0u64;
        for j in 0usize..8 {
            let c = a[8 * i + j];
            if c < 48 || c > 57 {
                mask = mask | (128u64 << (8 * j));
            }
        }
        d[i] = mask;
    }
}

fn copy_and_mark(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut quotes = 0u32;
        let mut slashes = 0u32;
        for j in 0usize..32 {
            let c = a[i * 32 + j];
            d[i * 32 + j] = c;
            let bit = 1u32 << as_word(j);
            if c == 34 {
                quotes = quotes | bit;
            } else if c == 92 {
                slashes = slashes | bit;
            }
        }
        for j in 0usize..4 {
            d[n * 32 + i * 8 + j] = as8(quotes >> as_word(8 * j));
            d[n * 32 + i * 8 + j + 4] = as8(slashes >> as_word(8 * j));
        }
    }
}

fn unescape_short(a: &[u8], d: &mut [u8], n: usize) {
    let mut i = 0usize;
    let mut used = 0usize;
    while i < n {
        let c = a[i];
        i += 1;
        if c == 92 {
            let code = a[i];
            i += 1;
            d[used] = if code == 110 {
                10
            } else if code == 116 {
                9
            } else if code == 98 {
                8
            } else if code == 114 {
                13
            } else if code == 102 {
                12
            } else {
                code
            };
        } else {
            d[used] = if c == 34 { 0 } else { c };
        }
        used += 1;
    }
}

fn encode_scalar(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut value = 0u32;
        for j in 0usize..4 {
            let c = u32::from(a[i * 6 + 2 + j]);
            let digit = if c <= 57 { c - 48 } else { c - 55 };
            value = value * 16 + digit;
        }
        d[i * 3] = as8(224 | (value >> 12));
        d[i * 3 + 1] = as8(128 | ((value >> 6) & 63));
        d[i * 3 + 2] = as8(128 | (value & 63));
    }
}

fn encode_surrogate(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut value = 0u32;
        for j in 0usize..4 {
            let c = u32::from(a[i * 6 + 2 + j]);
            let digit = if c <= 57 { c - 48 } else { c - 55 };
            value = value * 16 + digit;
        }
        d[i * 3] = as8(224 | (value >> 12));
        d[i * 3 + 1] = as8(128 | ((value >> 6) & 63));
        d[i * 3 + 2] = as8(128 | (value & 63));
    }
}

fn literal_tape(a: &[u8], d: &mut [u64], n: usize) {
    let count = long32(as_word(n));
    if a[0] != 91 {
        return;
    }
    for i in 0usize..n {
        let x = 1 + 5 * i;
        if a[x] == 116 && a[x + 1] == 114 && a[x + 2] == 117 && a[x + 3] == 101 {
            d[i + 2] = 116u64 << 56;
        } else if a[x] == 110 && a[x + 1] == 117 && a[x + 2] == 108 && a[x + 3] == 108 {
            d[i + 2] = 110u64 << 56;
        } else {
            return;
        }
        let end = if i + 1 == n { 93u8 } else { 44 };
        if a[x + 4] != end {
            return;
        }
    }
    d[n + 2] = (93u64 << 56) | 1;
    d[1] = (91u64 << 56) | (count << 32) | (count + 3);
    d[n + 3] = 114u64 << 56;
    d[0] = (114u64 << 56) | (count + 4);
}

fn erode_row(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut best = a[i];
        let v0 = a[i + 1];
        if v0 < best {
            best = v0;
        }
        let v1 = a[i + 2];
        if v1 < best {
            best = v1;
        }
        let v2 = a[i + 3];
        if v2 < best {
            best = v2;
        }
        let v3 = a[i + 4];
        if v3 < best {
            best = v3;
        }
        d[i] = best;
    }
}

fn erode_column(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut best = a[i];
        let v0 = a[1 * (n + 4) + i];
        if v0 < best {
            best = v0;
        }
        let v1 = a[2 * (n + 4) + i];
        if v1 < best {
            best = v1;
        }
        let v2 = a[3 * (n + 4) + i];
        if v2 < best {
            best = v2;
        }
        let v3 = a[4 * (n + 4) + i];
        if v3 < best {
            best = v3;
        }
        d[i] = best;
    }
}

fn erode_cross(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut best = a[i + 1];
        let v0 = a[1 * (n + 4) + i];
        if v0 < best {
            best = v0;
        }
        let v1 = a[1 * (n + 4) + i + 1];
        if v1 < best {
            best = v1;
        }
        let v2 = a[1 * (n + 4) + i + 2];
        if v2 < best {
            best = v2;
        }
        let v3 = a[2 * (n + 4) + i + 1];
        if v3 < best {
            best = v3;
        }
        d[i] = best;
    }
}

fn dilate_row(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut best = a[i];
        let v0 = a[i + 1];
        if v0 > best {
            best = v0;
        }
        let v1 = a[i + 2];
        if v1 > best {
            best = v1;
        }
        let v2 = a[i + 3];
        if v2 > best {
            best = v2;
        }
        let v3 = a[i + 4];
        if v3 > best {
            best = v3;
        }
        d[i] = best;
    }
}

fn dilate_column(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut best = a[i];
        let v0 = a[1 * (n + 4) + i];
        if v0 > best {
            best = v0;
        }
        let v1 = a[2 * (n + 4) + i];
        if v1 > best {
            best = v1;
        }
        let v2 = a[3 * (n + 4) + i];
        if v2 > best {
            best = v2;
        }
        let v3 = a[4 * (n + 4) + i];
        if v3 > best {
            best = v3;
        }
        d[i] = best;
    }
}

fn dilate_cross(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut best = a[i + 1];
        let v0 = a[1 * (n + 4) + i];
        if v0 > best {
            best = v0;
        }
        let v1 = a[1 * (n + 4) + i + 1];
        if v1 > best {
            best = v1;
        }
        let v2 = a[1 * (n + 4) + i + 2];
        if v2 > best {
            best = v2;
        }
        let v3 = a[2 * (n + 4) + i + 1];
        if v3 > best {
            best = v3;
        }
        d[i] = best;
    }
}

fn box_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let sum = u32::from(a[i])
            + u32::from(a[i + 1])
            + u32::from(a[i + 2])
            + u32::from(a[1 * (n + 4) + i])
            + u32::from(a[1 * (n + 4) + i + 1])
            + u32::from(a[1 * (n + 4) + i + 2])
            + u32::from(a[2 * (n + 4) + i])
            + u32::from(a[2 * (n + 4) + i + 1])
            + u32::from(a[2 * (n + 4) + i + 2]);
        d[i] = as8((sum + 4) / 9);
    }
}

fn row_sum_3(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i]) + u32::from(a[i + 1]) + u32::from(a[i + 2]);
    }
}

fn row_square_3(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i]) * u32::from(a[i])
            + u32::from(a[i + 1]) * u32::from(a[i + 1])
            + u32::from(a[i + 2]) * u32::from(a[i + 2]);
    }
}

fn column_sum_3(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i]) + u32::from(a[1 * (n + 4) + i]) + u32::from(a[2 * (n + 4) + i]);
    }
}

fn box_5(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let sum = u32::from(a[i])
            + u32::from(a[i + 1])
            + u32::from(a[i + 2])
            + u32::from(a[i + 3])
            + u32::from(a[i + 4])
            + u32::from(a[1 * (n + 4) + i])
            + u32::from(a[1 * (n + 4) + i + 1])
            + u32::from(a[1 * (n + 4) + i + 2])
            + u32::from(a[1 * (n + 4) + i + 3])
            + u32::from(a[1 * (n + 4) + i + 4])
            + u32::from(a[2 * (n + 4) + i])
            + u32::from(a[2 * (n + 4) + i + 1])
            + u32::from(a[2 * (n + 4) + i + 2])
            + u32::from(a[2 * (n + 4) + i + 3])
            + u32::from(a[2 * (n + 4) + i + 4])
            + u32::from(a[3 * (n + 4) + i])
            + u32::from(a[3 * (n + 4) + i + 1])
            + u32::from(a[3 * (n + 4) + i + 2])
            + u32::from(a[3 * (n + 4) + i + 3])
            + u32::from(a[3 * (n + 4) + i + 4])
            + u32::from(a[4 * (n + 4) + i])
            + u32::from(a[4 * (n + 4) + i + 1])
            + u32::from(a[4 * (n + 4) + i + 2])
            + u32::from(a[4 * (n + 4) + i + 3])
            + u32::from(a[4 * (n + 4) + i + 4]);
        d[i] = as8((sum + 12) / 25);
    }
}

fn row_sum_5(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i])
            + u32::from(a[i + 1])
            + u32::from(a[i + 2])
            + u32::from(a[i + 3])
            + u32::from(a[i + 4]);
    }
}

fn row_square_5(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i]) * u32::from(a[i])
            + u32::from(a[i + 1]) * u32::from(a[i + 1])
            + u32::from(a[i + 2]) * u32::from(a[i + 2])
            + u32::from(a[i + 3]) * u32::from(a[i + 3])
            + u32::from(a[i + 4]) * u32::from(a[i + 4]);
    }
}

fn column_sum_5(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i])
            + u32::from(a[1 * (n + 4) + i])
            + u32::from(a[2 * (n + 4) + i])
            + u32::from(a[3 * (n + 4) + i])
            + u32::from(a[4 * (n + 4) + i]);
    }
}

fn rolling_sum(a: &[u8], d: &mut [u32], n: usize) {
    let mut sum = 0u32;
    for i in 0usize..15 {
        sum += u32::from(a[i]);
    }
    for i in 0usize..n {
        d[i] = sum;
        sum = sum - (u32::from(a[i])) + (u32::from(a[i + 15]));
    }
}

fn rolling_squares(a: &[u8], d: &mut [u32], n: usize) {
    let mut sum = 0u32;
    for i in 0usize..15 {
        sum += u32::from(a[i]) * u32::from(a[i]);
    }
    for i in 0usize..n {
        d[i] = sum;
        sum = sum - (u32::from(a[i]) * u32::from(a[i]))
            + (u32::from(a[i + 15]) * u32::from(a[i + 15]));
    }
}

fn integral_gray(a: &[u32], d: &mut [u32], n: usize) {
    let mut sum = 0u32;
    for i in 0usize..n {
        let value = a[i];
        sum += value;
        d[i] = sum + a[n + i];
    }
}

fn integral_moments(a: &[u32], d: &mut [u32], n: usize) {
    let mut sum = 0u32;
    let mut squares = 0u32;
    for i in 0usize..n {
        let value = a[i];
        sum += value;
        d[i] = sum + a[n + i];
        squares += value * value;
        d[n + i] = squares + a[n * 2 + i];
    }
}

fn median_3(a: &[u8], d: &mut [u8], n: usize) {
    let mut sorted = [0i32; 64];
    for i in 0usize..n {
        for j in 0usize..9 {
            let v = signed(u32::from(a[(j / 3) * (n + 4) + i + j % 3]));
            let mut at = j;
            while at > 0 && sorted[at - 1] > v {
                sorted[at] = sorted[at - 1];
                at -= 1;
            }
            sorted[at] = v;
        }
        d[i] = byte(sorted[4]);
    }
}

fn median_5(a: &[u8], d: &mut [u8], n: usize) {
    let mut sorted = [0i32; 64];
    for i in 0usize..n {
        for j in 0usize..25 {
            let v = signed(u32::from(a[(j / 5) * (n + 4) + i + j % 5]));
            let mut at = j;
            while at > 0 && sorted[at - 1] > v {
                sorted[at] = sorted[at - 1];
                at -= 1;
            }
            sorted[at] = v;
        }
        d[i] = byte(sorted[12]);
    }
}

fn multiply_alpha(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let alpha = u32::from(a[i * 4 + 3]);
        d[i * 4] = as8((u32::from(a[i * 4]) * alpha + 127) / 255);
        d[i * 4 + 1] = as8((u32::from(a[i * 4 + 1]) * alpha + 127) / 255);
        d[i * 4 + 2] = as8((u32::from(a[i * 4 + 2]) * alpha + 127) / 255);
        d[i * 4 + 3] = a[i * 4 + 3];
    }
}

fn straight_color(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let alpha = u32::from(a[i * 4 + 3]);
        d[i * 4] = if alpha == 0 {
            0
        } else {
            clip((u32::from(a[i * 4]) * 255 + alpha / 2) / alpha)
        };
        d[i * 4 + 1] = if alpha == 0 {
            0
        } else {
            clip((u32::from(a[i * 4 + 1]) * 255 + alpha / 2) / alpha)
        };
        d[i * 4 + 2] = if alpha == 0 {
            0
        } else {
            clip((u32::from(a[i * 4 + 2]) * 255 + alpha / 2) / alpha)
        };
        d[i * 4 + 3] = a[i * 4 + 3];
    }
}

fn expand_565_gray(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p = u32::from(a[i]);
        let b = (p & 31) << 3;
        let g = (p >> 3) & 252;
        let r = (p >> 8) & 248;
        d[i] = as8((b * 3735 + g * 19235 + r * 9798 + 16384) >> 15);
    }
}

fn expand_565_rgb(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p = u32::from(a[i]);
        let b = (p & 31) << 3;
        let g = (p >> 3) & 252;
        let r = (p >> 8) & 248;
        d[i * 3] = as8(b);
        d[i * 3 + 1] = as8(g);
        d[i * 3 + 2] = as8(r);
    }
}

fn gray_565(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = u32::from(a[i]);
        d[i] = as16((x >> 3) | ((x & 252) << 3) | ((x & 248) << 8));
    }
}

fn full_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = signed(u32::from(a[i * 3]));
        let g = signed(u32::from(a[i * 3 + 1]));
        let r = signed(u32::from(a[i * 3 + 2]));
        let y = (4899 * r + 9617 * g + 1868 * b + 8192) >> 14;
        d[i * 3] = byte(y);
        d[i * 3 + 1] = byte(128 + (((b - y) * 8061 + 8192) >> 14));
        d[i * 3 + 2] = byte(128 + (((r - y) * 14369 + 8192) >> 14));
    }
}

fn from_full_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let y = signed(u32::from(a[i * 3]));
        let p = signed(u32::from(a[i * 3 + 1]));
        let q = signed(u32::from(a[i * 3 + 2]));
        let u = p - 128;
        let v = q - 128;
        d[i * 3] = byte(y + ((33292 * u + 8192) >> 14));
        d[i * 3 + 1] = byte(y + ((0 - 6472 * u - 9519 * v + 8192) >> 14));
        d[i * 3 + 2] = byte(y + ((18678 * v + 8192) >> 14));
    }
}

fn full_red_blue(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = signed(u32::from(a[i * 3]));
        let g = signed(u32::from(a[i * 3 + 1]));
        let r = signed(u32::from(a[i * 3 + 2]));
        let y = (4899 * r + 9617 * g + 1868 * b + 8192) >> 14;
        d[i * 3] = byte(y);
        d[i * 3 + 1] = byte(128 + (((r - y) * 11682 + 8192) >> 14));
        d[i * 3 + 2] = byte(128 + (((b - y) * 9241 + 8192) >> 14));
    }
}

fn from_full_red_blue(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let y = signed(u32::from(a[i * 3]));
        let p = signed(u32::from(a[i * 3 + 1]));
        let q = signed(u32::from(a[i * 3 + 2]));
        let u = q - 128;
        let v = p - 128;
        d[i * 3] = byte(y + ((29049 * u + 8192) >> 14));
        d[i * 3 + 1] = byte(y + ((0 - 5636 * u - 11698 * v + 8192) >> 14));
        d[i * 3 + 2] = byte(y + ((22987 * v + 8192) >> 14));
    }
}

fn decode_packed(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[4 * i + 1])) - 128;
        let v = signed(u32::from(a[4 * i + 3])) - 128;
        let y0 = signed(u32::from(a[4 * i])) - 16;
        let lum0 = if y0 < 0 { 0 } else { y0 * 1220542 };
        d[6 * i] = byte((lum0 + u * 2116026 + 524288) >> 20);
        d[6 * i + 1] = byte((lum0 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * i + 2] = byte((lum0 + v * 1673527 + 524288) >> 20);
        let y1 = signed(u32::from(a[4 * i + 2])) - 16;
        let lum1 = if y1 < 0 { 0 } else { y1 * 1220542 };
        d[6 * i + 3] = byte((lum1 + u * 2116026 + 524288) >> 20);
        d[6 * i + 3 + 1] = byte((lum1 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * i + 3 + 2] = byte((lum1 + v * 1673527 + 524288) >> 20);
    }
}

fn encode_packed(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b0 = signed(u32::from(a[6 * i]));
        let g0 = signed(u32::from(a[6 * i + 1]));
        let r0 = signed(u32::from(a[6 * i + 2]));
        d[4 * i] = byte(16 + ((4211 * r0 + 8258 * g0 + 1606 * b0 + 8192) >> 14));
        let b1 = signed(u32::from(a[6 * i + 3]));
        let g1 = signed(u32::from(a[6 * i + 3 + 1]));
        let r1 = signed(u32::from(a[6 * i + 3 + 2]));
        d[4 * i + 2] = byte(16 + ((4211 * r1 + 8258 * g1 + 1606 * b1 + 8192) >> 14));
        let r = r0 + r1;
        let g = g0 + g1;
        let b = b0 + b1;
        d[4 * i + 1] = byte(128 + ((3596 * b - 1212 * r - 2384 * g + 8192) >> 14));
        d[4 * i + 3] = byte(128 + ((3596 * r - 3015 * g - 582 * b + 8192) >> 14));
    }
}

fn decode_semi(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[4 * n + 2 * i])) - 128;
        let v = signed(u32::from(a[4 * n + 2 * i + 1])) - 128;
        let y0 = signed(u32::from(a[2 * i])) - 16;
        let lum0 = if y0 < 0 { 0 } else { y0 * 1220542 };
        d[6 * i] = byte((lum0 + u * 2116026 + 524288) >> 20);
        d[6 * i + 1] = byte((lum0 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * i + 2] = byte((lum0 + v * 1673527 + 524288) >> 20);
        let y1 = signed(u32::from(a[2 * i + 1])) - 16;
        let lum1 = if y1 < 0 { 0 } else { y1 * 1220542 };
        d[6 * i + 3] = byte((lum1 + u * 2116026 + 524288) >> 20);
        d[6 * i + 3 + 1] = byte((lum1 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * i + 3 + 2] = byte((lum1 + v * 1673527 + 524288) >> 20);
        let y2 = signed(u32::from(a[2 * n + 2 * i])) - 16;
        let lum2 = if y2 < 0 { 0 } else { y2 * 1220542 };
        d[6 * n + 6 * i] = byte((lum2 + u * 2116026 + 524288) >> 20);
        d[6 * n + 6 * i + 1] = byte((lum2 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * n + 6 * i + 2] = byte((lum2 + v * 1673527 + 524288) >> 20);
        let y3 = signed(u32::from(a[2 * n + 2 * i + 1])) - 16;
        let lum3 = if y3 < 0 { 0 } else { y3 * 1220542 };
        d[6 * n + 6 * i + 3] = byte((lum3 + u * 2116026 + 524288) >> 20);
        d[6 * n + 6 * i + 3 + 1] = byte((lum3 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * n + 6 * i + 3 + 2] = byte((lum3 + v * 1673527 + 524288) >> 20);
    }
}

fn encode_semi(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b0 = signed(u32::from(a[6 * i]));
        let g0 = signed(u32::from(a[6 * i + 1]));
        let r0 = signed(u32::from(a[6 * i + 2]));
        d[2 * i] = byte(16 + ((269484 * r0 + 528482 * g0 + 102760 * b0 + 524288) >> 20));
        let b1 = signed(u32::from(a[6 * i + 3]));
        let g1 = signed(u32::from(a[6 * i + 3 + 1]));
        let r1 = signed(u32::from(a[6 * i + 3 + 2]));
        d[2 * i + 1] = byte(16 + ((269484 * r1 + 528482 * g1 + 102760 * b1 + 524288) >> 20));
        let b2 = signed(u32::from(a[6 * n + 6 * i]));
        let g2 = signed(u32::from(a[6 * n + 6 * i + 1]));
        let r2 = signed(u32::from(a[6 * n + 6 * i + 2]));
        d[2 * n + 2 * i] = byte(16 + ((269484 * r2 + 528482 * g2 + 102760 * b2 + 524288) >> 20));
        let b3 = signed(u32::from(a[6 * n + 6 * i + 3]));
        let g3 = signed(u32::from(a[6 * n + 6 * i + 3 + 1]));
        let r3 = signed(u32::from(a[6 * n + 6 * i + 3 + 2]));
        d[2 * n + 2 * i + 1] =
            byte(16 + ((269484 * r3 + 528482 * g3 + 102760 * b3 + 524288) >> 20));
        d[4 * n + 2 * i] = byte(128 + ((460324 * b0 - 155188 * r0 - 305135 * g0 + 524288) >> 20));
        d[4 * n + 2 * i + 1] =
            byte(128 + ((460324 * r0 - 385875 * g0 - 74448 * b0 + 524288) >> 20));
    }
}

fn decode_planar(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[4 * n + i])) - 128;
        let v = signed(u32::from(a[5 * n + i])) - 128;
        let y0 = signed(u32::from(a[2 * i])) - 16;
        let lum0 = if y0 < 0 { 0 } else { y0 * 1220542 };
        d[6 * i] = byte((lum0 + u * 2116026 + 524288) >> 20);
        d[6 * i + 1] = byte((lum0 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * i + 2] = byte((lum0 + v * 1673527 + 524288) >> 20);
        let y1 = signed(u32::from(a[2 * i + 1])) - 16;
        let lum1 = if y1 < 0 { 0 } else { y1 * 1220542 };
        d[6 * i + 3] = byte((lum1 + u * 2116026 + 524288) >> 20);
        d[6 * i + 3 + 1] = byte((lum1 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * i + 3 + 2] = byte((lum1 + v * 1673527 + 524288) >> 20);
        let y2 = signed(u32::from(a[2 * n + 2 * i])) - 16;
        let lum2 = if y2 < 0 { 0 } else { y2 * 1220542 };
        d[6 * n + 6 * i] = byte((lum2 + u * 2116026 + 524288) >> 20);
        d[6 * n + 6 * i + 1] = byte((lum2 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * n + 6 * i + 2] = byte((lum2 + v * 1673527 + 524288) >> 20);
        let y3 = signed(u32::from(a[2 * n + 2 * i + 1])) - 16;
        let lum3 = if y3 < 0 { 0 } else { y3 * 1220542 };
        d[6 * n + 6 * i + 3] = byte((lum3 + u * 2116026 + 524288) >> 20);
        d[6 * n + 6 * i + 3 + 1] = byte((lum3 - u * 409993 - v * 852492 + 524288) >> 20);
        d[6 * n + 6 * i + 3 + 2] = byte((lum3 + v * 1673527 + 524288) >> 20);
    }
}

fn encode_planar(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b0 = signed(u32::from(a[6 * i]));
        let g0 = signed(u32::from(a[6 * i + 1]));
        let r0 = signed(u32::from(a[6 * i + 2]));
        d[2 * i] = byte(16 + ((269484 * r0 + 528482 * g0 + 102760 * b0 + 524288) >> 20));
        let b1 = signed(u32::from(a[6 * i + 3]));
        let g1 = signed(u32::from(a[6 * i + 3 + 1]));
        let r1 = signed(u32::from(a[6 * i + 3 + 2]));
        d[2 * i + 1] = byte(16 + ((269484 * r1 + 528482 * g1 + 102760 * b1 + 524288) >> 20));
        let b2 = signed(u32::from(a[6 * n + 6 * i]));
        let g2 = signed(u32::from(a[6 * n + 6 * i + 1]));
        let r2 = signed(u32::from(a[6 * n + 6 * i + 2]));
        d[2 * n + 2 * i] = byte(16 + ((269484 * r2 + 528482 * g2 + 102760 * b2 + 524288) >> 20));
        let b3 = signed(u32::from(a[6 * n + 6 * i + 3]));
        let g3 = signed(u32::from(a[6 * n + 6 * i + 3 + 1]));
        let r3 = signed(u32::from(a[6 * n + 6 * i + 3 + 2]));
        d[2 * n + 2 * i + 1] =
            byte(16 + ((269484 * r3 + 528482 * g3 + 102760 * b3 + 524288) >> 20));
        d[4 * n + i] = byte(128 + ((460324 * b0 - 155188 * r0 - 305135 * g0 + 524288) >> 20));
        d[5 * n + i] = byte(128 + ((460324 * r0 - 385875 * g0 - 74448 * b0 + 524288) >> 20));
    }
}

fn to_xyz(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = signed(u32::from(a[i * 3]));
        let y = signed(u32::from(a[i * 3 + 1]));
        let z = signed(u32::from(a[i * 3 + 2]));
        d[i * 3] = byte((2048 + 1689 * x + 1465 * y + 739 * z) >> 12);
        d[i * 3 + 1] = byte((2048 + 871 * x + 2929 * y + 296 * z) >> 12);
        d[i * 3 + 2] = byte((2048 + 79 * x + 488 * y + 3892 * z) >> 12);
    }
}

fn from_xyz(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = signed(u32::from(a[i * 3]));
        let y = signed(u32::from(a[i * 3 + 1]));
        let z = signed(u32::from(a[i * 3 + 2]));
        d[i * 3] = byte((2048 + 13273 * x - 6296 * y - 2042 * z) >> 12);
        d[i * 3 + 1] = byte((2048 - 3970 * x + 7684 * y + 170 * z) >> 12);
        d[i * 3 + 2] = byte((2048 + 228 * x - 836 * y + 4331 * z) >> 12);
    }
}

fn hue_value(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let b = signed(u32::from(a[i * 3]));
        let g = signed(u32::from(a[i * 3 + 1]));
        let r = signed(u32::from(a[i * 3 + 2]));
        let larger = if r > g { r } else { g };
        let smaller = if r < g { r } else { g };
        let high = if larger > b { larger } else { b };
        let low = if smaller < b { smaller } else { b };
        let span = high - low;
        let raw = if high == r {
            g - b
        } else if high == g {
            b - r + 2 * span
        } else {
            r - g + 4 * span
        };
        let hs = if span == 0 {
            0
        } else {
            (122880 + span / 2) / span
        };
        let ss = if high == 0 {
            0
        } else {
            (1044480 + high / 2) / high
        };
        let hue = (raw * hs + 2048) >> 12;
        d[i * 3] = if hue < 0 { byte(hue + 180) } else { byte(hue) };
        d[i * 3 + 1] = byte((span * ss + 2048) >> 12);
        d[i * 3 + 2] = byte(high);
    }
}

fn hue_lightness(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let b = a[i * 3];
        let g = a[i * 3 + 1];
        let r = a[i * 3 + 2];
        let larger = if r > g { r } else { g };
        let smaller = if r < g { r } else { g };
        let high = if larger > b { larger } else { b };
        let low = if smaller < b { smaller } else { b };
        let span = high - low;
        let light = (high + low) * 0.5f32;
        let mut hue = 0.0f32;
        let mut sat = 0.0f32;
        if span > 0.00000011920928955078125f32 {
            sat = if light < 0.5f32 {
                span / (high + low)
            } else {
                span / (2.0f32 - high - low)
            };
            let factor = 60.0f32 / span;
            hue = if high <= r {
                (g - b) * factor
            } else if high <= g {
                (b - r) * factor + 120.0f32
            } else {
                (r - g) * factor + 240.0f32
            };
            if hue < 0.0f32 {
                hue += 360.0f32;
            }
        }
        d[i * 3] = hue;
        d[i * 3 + 1] = light;
        d[i * 3 + 2] = sat;
    }
}

fn from_value(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let h = a[i * 3] * (6.0f32 / 360.0f32);
        let sector = integer(h);
        let part = h - as_float(sector);
        let s = a[i * 3 + 1];
        let high = a[i * 3 + 2];
        let low = high * (1.0f32 - s);
        let down = high * (1.0f32 - s * part);
        let up = high * (1.0f32 - s * (1.0f32 - part));
        d[i * 3] = if sector < 2 {
            low
        } else if sector == 2 {
            up
        } else if sector == 5 {
            down
        } else {
            high
        };
        d[i * 3 + 1] = if sector == 0 {
            up
        } else if sector < 3 {
            high
        } else if sector == 3 {
            down
        } else {
            low
        };
        d[i * 3 + 2] = if sector == 0 || sector == 5 {
            high
        } else if sector == 1 {
            down
        } else if sector == 4 {
            up
        } else {
            low
        };
    }
}

fn from_lightness(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let h = a[i * 3] * (6.0f32 / 360.0f32);
        let sector = integer(h);
        let part = h - as_float(sector);
        let l = a[i * 3 + 1];
        let s = a[i * 3 + 2];
        let high = if l <= 0.5f32 {
            l * (1.0f32 + s)
        } else {
            l + s - l * s
        };
        let low = 2.0f32 * l - high;
        let down = low + (high - low) * (1.0f32 - part);
        let up = low + (high - low) * part;
        d[i * 3] = if sector < 2 {
            low
        } else if sector == 2 {
            up
        } else if sector == 5 {
            down
        } else {
            high
        };
        d[i * 3 + 1] = if sector == 0 {
            up
        } else if sector < 3 {
            high
        } else if sector == 3 {
            down
        } else {
            low
        };
        d[i * 3 + 2] = if sector == 0 || sector == 5 {
            high
        } else if sector == 1 {
            down
        } else if sector == 4 {
            up
        } else {
            low
        };
    }
}

fn affine_nearest_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn affine_nearest_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn affine_nearest_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn affine_nearest_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn affine_nearest_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn affine_nearest_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn affine_nearest_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn affine_nearest_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn affine_nearest_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn affine_linear_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = real(u32::from(a[base]));
        let q = real(u32::from(a[base + 1]));
        let r = real(u32::from(a[base + 64]));
        let s = real(u32::from(a[base + 65]));
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = rounded(upper + dy * (lower - upper));
    }
}

fn affine_linear_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 3]));
            let r = real(u32::from(a[base + channel + 192]));
            let s = real(u32::from(a[base + channel + 195]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] = rounded(upper + dy * (lower - upper));
        }
    }
}

fn affine_linear_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 4]));
            let r = real(u32::from(a[base + channel + 256]));
            let s = real(u32::from(a[base + channel + 260]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] = rounded(upper + dy * (lower - upper));
        }
    }
}

fn affine_linear_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = real(u32::from(a[base]));
        let q = real(u32::from(a[base + 1]));
        let r = real(u32::from(a[base + 64]));
        let s = real(u32::from(a[base + 65]));
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
    }
}

fn affine_linear_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 3]));
            let r = real(u32::from(a[base + channel + 192]));
            let s = real(u32::from(a[base + channel + 195]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] =
                word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
        }
    }
}

fn affine_linear_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 4]));
            let r = real(u32::from(a[base + channel + 256]));
            let s = real(u32::from(a[base + channel + 260]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] =
                word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
        }
    }
}

fn affine_linear_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = a[base];
        let q = a[base + 1];
        let r = a[base + 64];
        let s = a[base + 65];
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = upper + dy * (lower - upper);
    }
}

fn affine_linear_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = a[base + channel];
            let q = a[base + channel + 3];
            let r = a[base + channel + 192];
            let s = a[base + channel + 195];
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] = upper + dy * (lower - upper);
        }
    }
}

fn affine_linear_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let x = column * 0.0546875f32 + 1.75f32;
        let y = column * 0.03125f32 + 6.125f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = a[base + channel];
            let q = a[base + channel + 4];
            let r = a[base + channel + 256];
            let s = a[base + channel + 260];
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] = upper + dy * (lower - upper);
        }
    }
}

fn perspective_nearest_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn perspective_nearest_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn perspective_nearest_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn perspective_nearest_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn perspective_nearest_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn perspective_nearest_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn perspective_nearest_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn perspective_nearest_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn perspective_nearest_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn perspective_linear_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = real(u32::from(a[base]));
        let q = real(u32::from(a[base + 1]));
        let r = real(u32::from(a[base + 64]));
        let s = real(u32::from(a[base + 65]));
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = rounded(upper + dy * (lower - upper));
    }
}

fn perspective_linear_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 3]));
            let r = real(u32::from(a[base + channel + 192]));
            let s = real(u32::from(a[base + channel + 195]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] = rounded(upper + dy * (lower - upper));
        }
    }
}

fn perspective_linear_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 4]));
            let r = real(u32::from(a[base + channel + 256]));
            let s = real(u32::from(a[base + channel + 260]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] = rounded(upper + dy * (lower - upper));
        }
    }
}

fn perspective_linear_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = real(u32::from(a[base]));
        let q = real(u32::from(a[base + 1]));
        let r = real(u32::from(a[base + 64]));
        let s = real(u32::from(a[base + 65]));
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
    }
}

fn perspective_linear_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 3]));
            let r = real(u32::from(a[base + channel + 192]));
            let s = real(u32::from(a[base + channel + 195]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] =
                word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
        }
    }
}

fn perspective_linear_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 4]));
            let r = real(u32::from(a[base + channel + 256]));
            let s = real(u32::from(a[base + channel + 260]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] =
                word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
        }
    }
}

fn perspective_linear_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = a[base];
        let q = a[base + 1];
        let r = a[base + 64];
        let s = a[base + 65];
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = upper + dy * (lower - upper);
    }
}

fn perspective_linear_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = a[base + channel];
            let q = a[base + channel + 3];
            let r = a[base + channel + 192];
            let s = a[base + channel + 195];
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] = upper + dy * (lower - upper);
        }
    }
}

fn perspective_linear_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let column = real(as_word(i));
        let w = 1.0f32 + column * 0.000244140625f32;
        let x = (column * 0.0546875f32 + 1.75f32) / w;
        let y = (column * 0.03125f32 + 6.125f32) / w;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = a[base + channel];
            let q = a[base + channel + 4];
            let r = a[base + channel + 256];
            let s = a[base + channel + 260];
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] = upper + dy * (lower - upper);
        }
    }
}

fn mapped_nearest_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[4096 + 2 * i])) * 0.2421875f32;
        let y = real(u32::from(a[4096 + 2 * i + 1])) * 0.2421875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn mapped_nearest_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[12288 + 2 * i])) * 0.2421875f32;
        let y = real(u32::from(a[12288 + 2 * i + 1])) * 0.2421875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn mapped_nearest_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[16384 + 2 * i])) * 0.2421875f32;
        let y = real(u32::from(a[16384 + 2 * i + 1])) * 0.2421875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn mapped_nearest_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[4096 + 2 * i])) * 0.000946044921875f32;
        let y = real(u32::from(a[4096 + 2 * i + 1])) * 0.000946044921875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn mapped_nearest_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[12288 + 2 * i])) * 0.000946044921875f32;
        let y = real(u32::from(a[12288 + 2 * i + 1])) * 0.000946044921875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn mapped_nearest_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[16384 + 2 * i])) * 0.000946044921875f32;
        let y = real(u32::from(a[16384 + 2 * i + 1])) * 0.000946044921875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn mapped_nearest_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[4096 + 2 * i] * 0.000946044921875f32;
        let y = a[4096 + 2 * i + 1] * 0.000946044921875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        d[i] = a[base];
    }
}

fn mapped_nearest_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[12288 + 2 * i] * 0.000946044921875f32;
        let y = a[12288 + 2 * i + 1] * 0.000946044921875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        for channel in 0usize..3 {
            d[i * 3 + channel] = a[base + channel];
        }
    }
}

fn mapped_nearest_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[16384 + 2 * i] * 0.000946044921875f32;
        let y = a[16384 + 2 * i + 1] * 0.000946044921875f32;
        let x0 = f32::round_ties_even(x);
        let y0 = f32::round_ties_even(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        for channel in 0usize..4 {
            d[i * 4 + channel] = a[base + channel];
        }
    }
}

fn mapped_linear_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[4096 + 2 * i])) * 0.2421875f32;
        let y = real(u32::from(a[4096 + 2 * i + 1])) * 0.2421875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = real(u32::from(a[base]));
        let q = real(u32::from(a[base + 1]));
        let r = real(u32::from(a[base + 64]));
        let s = real(u32::from(a[base + 65]));
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = rounded(upper + dy * (lower - upper));
    }
}

fn mapped_linear_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[12288 + 2 * i])) * 0.2421875f32;
        let y = real(u32::from(a[12288 + 2 * i + 1])) * 0.2421875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 3]));
            let r = real(u32::from(a[base + channel + 192]));
            let s = real(u32::from(a[base + channel + 195]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] = rounded(upper + dy * (lower - upper));
        }
    }
}

fn mapped_linear_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[16384 + 2 * i])) * 0.2421875f32;
        let y = real(u32::from(a[16384 + 2 * i + 1])) * 0.2421875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 4]));
            let r = real(u32::from(a[base + channel + 256]));
            let s = real(u32::from(a[base + channel + 260]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] = rounded(upper + dy * (lower - upper));
        }
    }
}

fn mapped_linear_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[4096 + 2 * i])) * 0.000946044921875f32;
        let y = real(u32::from(a[4096 + 2 * i + 1])) * 0.000946044921875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = real(u32::from(a[base]));
        let q = real(u32::from(a[base + 1]));
        let r = real(u32::from(a[base + 64]));
        let s = real(u32::from(a[base + 65]));
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
    }
}

fn mapped_linear_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[12288 + 2 * i])) * 0.000946044921875f32;
        let y = real(u32::from(a[12288 + 2 * i + 1])) * 0.000946044921875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 3]));
            let r = real(u32::from(a[base + channel + 192]));
            let s = real(u32::from(a[base + channel + 195]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] =
                word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
        }
    }
}

fn mapped_linear_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[16384 + 2 * i])) * 0.000946044921875f32;
        let y = real(u32::from(a[16384 + 2 * i + 1])) * 0.000946044921875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = real(u32::from(a[base + channel]));
            let q = real(u32::from(a[base + channel + 4]));
            let r = real(u32::from(a[base + channel + 256]));
            let s = real(u32::from(a[base + channel + 260]));
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] =
                word16(integer(f32::round_ties_even(upper + dy * (lower - upper))));
        }
    }
}

fn mapped_linear_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[4096 + 2 * i] * 0.000946044921875f32;
        let y = a[4096 + 2 * i + 1] * 0.000946044921875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)));
        let dx = x - x0;
        let dy = y - y0;
        let p = a[base];
        let q = a[base + 1];
        let r = a[base + 64];
        let s = a[base + 65];
        let upper = p + dx * (q - p);
        let lower = r + dx * (s - r);
        d[i] = upper + dy * (lower - upper);
    }
}

fn mapped_linear_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[12288 + 2 * i] * 0.000946044921875f32;
        let y = a[12288 + 2 * i + 1] * 0.000946044921875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 3;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..3 {
            let p = a[base + channel];
            let q = a[base + channel + 3];
            let r = a[base + channel + 192];
            let s = a[base + channel + 195];
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 3 + channel] = upper + dy * (lower - upper);
        }
    }
}

fn mapped_linear_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[16384 + 2 * i] * 0.000946044921875f32;
        let y = a[16384 + 2 * i + 1] * 0.000946044921875f32;
        let x0 = f32::floor(x);
        let y0 = f32::floor(y);
        let base = (index32(positive(integer(y0))) * 64 + index32(positive(integer(x0)))) * 4;
        let dx = x - x0;
        let dy = y - y0;
        for channel in 0usize..4 {
            let p = a[base + channel];
            let q = a[base + channel + 4];
            let r = a[base + channel + 256];
            let s = a[base + channel + 260];
            let upper = p + dx * (q - p);
            let lower = r + dx * (s - r);
            d[i * 4 + channel] = upper + dy * (lower - upper);
        }
    }
}

fn first_nonzero(a: &[u8], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        if a[i] != 0 {
            d[0] = as_word(i);
            break;
        }
    }
}

fn first_zero(a: &[u8], d: &mut [u32], n: usize) {
    d[0] = as_word(n);
    for i in 0usize..n {
        if a[i] == 0 {
            d[0] = as_word(i);
            break;
        }
    }
}

fn radii_points(a: &[f32], d: &mut [f32], n: usize) {
    let mut used = 0usize;
    for i in 0usize..n {
        let x = a[i * 2];
        let y = a[i * 2 + 1];
        let dx = x - 30.5f32;
        let dy = y - 31.5f32;
        let dist = dx * dx + dy * dy;
        if dist >= 25.0f32 && dist <= 625.0f32 {
            d[used] = dist;
            used += 1;
        }
    }
    d[n] = real(as_word(used));
}

fn radii_grid(a: &[f32], d: &mut [f32], n: usize) {
    let mut used = 0usize;
    for i in 0usize..n {
        let x = real(as_word(i % 64));
        let y = real(as_word(i / 64));
        let dx = x - 30.5f32;
        let dy = y - 31.5f32;
        let dist = dx * dx + dy * dy;
        if a[i] > 28.0f32 && dist >= 25.0f32 && dist <= 625.0f32 {
            d[used] = dist;
            used += 1;
        }
    }
    d[n] = real(as_word(used));
}

fn edge_strength(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let dx = signed(u32::from(a[i])) - 1024;
        let dy = signed(u32::from(a[n + i])) - 1024;
        d[i] = positive(i32::abs(dx) + i32::abs(dy));
    }
}

fn edge_energy(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let dx = signed(u32::from(a[i])) - 1024;
        let dy = signed(u32::from(a[n + i])) - 1024;
        d[i] = positive(dx * dx + dy * dy);
    }
}

fn edge_mask(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if a[i] == 2 { 255 } else { 0 };
    }
}

fn sobel_pair(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let p00 = signed(u32::from(a[i]));
        let p01 = signed(u32::from(a[i + 1]));
        let p02 = signed(u32::from(a[i + 2]));
        let p10 = signed(u32::from(a[1 * (n + 4) + i]));
        let p12 = signed(u32::from(a[1 * (n + 4) + i + 2]));
        let p20 = signed(u32::from(a[2 * (n + 4) + i]));
        let p21 = signed(u32::from(a[2 * (n + 4) + i + 1]));
        let p22 = signed(u32::from(a[2 * (n + 4) + i + 2]));
        let dx = p02 - p00 + 2 * (p12 - p10) + p22 - p20;
        let dy = p20 - p00 + 2 * (p21 - p01) + p22 - p02;
        d[i] = word16(dx);
        d[n + i] = word16(dy);
    }
}

fn gradient_tensor(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        d[3 * i] = x * x;
        d[3 * i + 1] = x * y;
        d[3 * i + 2] = y * y;
    }
}

fn corner_min(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i * 3];
        let y = a[i * 3 + 1];
        let z = a[i * 3 + 2];
        let delta = (x - z) * 0.5f32;
        d[i] = (x + z) * 0.5f32 - f32::sqrt(delta * delta + y * y);
    }
}

fn corner_harris(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i * 3];
        let y = a[i * 3 + 1];
        let z = a[i * 3 + 2];
        d[i] = x * z - y * y - 0.04f32 * (x + z) * (x + z);
    }
}

fn corner_curvature(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i];
        let y = a[n + i];
        let xy = a[2 * n + i];
        d[i] = (x * x * a[3 * n + i] + y * y * a[4 * n + i] - 2.0f32 * x * y * xy) * 0.015625f32;
    }
}

fn mosaic_gray(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p00 = u32::from(a[2 * i]);
        let p01 = u32::from(a[2 * i + 1]);
        let p02 = u32::from(a[2 * i + 2]);
        let p10 = u32::from(a[1 * (2 * n + 2) + 2 * i]);
        let p11 = u32::from(a[1 * (2 * n + 2) + 2 * i + 1]);
        let p12 = u32::from(a[1 * (2 * n + 2) + 2 * i + 2]);
        let p13 = u32::from(a[1 * (2 * n + 2) + 2 * i + 3]);
        let p20 = u32::from(a[2 * (2 * n + 2) + 2 * i]);
        let p21 = u32::from(a[2 * (2 * n + 2) + 2 * i + 1]);
        let p22 = u32::from(a[2 * (2 * n + 2) + 2 * i + 2]);
        let diagonal = p00 + p02 + p20 + p22;
        let horizontal = p10 + p12;
        let vertical = p01 + p21;
        let red = p02 + p22;
        let blue = p11 + p13;
        d[2 * i] =
            as8((diagonal * 4899 + (horizontal + vertical) * 9617 + p11 * 7472 + 32768) >> 16);
        d[2 * i + 1] = as8((red * 4899 + p12 * 19234 + blue * 1868 + 16384) >> 15);
    }
}

fn mosaic_rgb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p00 = u32::from(a[2 * i]);
        let p01 = u32::from(a[2 * i + 1]);
        let p02 = u32::from(a[2 * i + 2]);
        let p10 = u32::from(a[1 * (2 * n + 2) + 2 * i]);
        let p11 = u32::from(a[1 * (2 * n + 2) + 2 * i + 1]);
        let p12 = u32::from(a[1 * (2 * n + 2) + 2 * i + 2]);
        let p13 = u32::from(a[1 * (2 * n + 2) + 2 * i + 3]);
        let p20 = u32::from(a[2 * (2 * n + 2) + 2 * i]);
        let p21 = u32::from(a[2 * (2 * n + 2) + 2 * i + 1]);
        let p22 = u32::from(a[2 * (2 * n + 2) + 2 * i + 2]);
        let diagonal = p00 + p02 + p20 + p22;
        let horizontal = p10 + p12;
        let vertical = p01 + p21;
        let red = p02 + p22;
        let blue = p11 + p13;
        let green = (horizontal + vertical + 2) >> 2;
        d[i * 6] = as8(p11);
        d[i * 6 + 1] = as8(green);
        d[i * 6 + 2] = as8((diagonal + 2) >> 2);
        d[i * 6 + 3] = as8((blue + 1) >> 1);
        d[i * 6 + 4] = as8(p12);
        d[i * 6 + 5] = as8((red + 1) >> 1);
    }
}

fn mosaic_rgba(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p00 = u32::from(a[2 * i]);
        let p01 = u32::from(a[2 * i + 1]);
        let p02 = u32::from(a[2 * i + 2]);
        let p10 = u32::from(a[1 * (2 * n + 2) + 2 * i]);
        let p11 = u32::from(a[1 * (2 * n + 2) + 2 * i + 1]);
        let p12 = u32::from(a[1 * (2 * n + 2) + 2 * i + 2]);
        let p13 = u32::from(a[1 * (2 * n + 2) + 2 * i + 3]);
        let p20 = u32::from(a[2 * (2 * n + 2) + 2 * i]);
        let p21 = u32::from(a[2 * (2 * n + 2) + 2 * i + 1]);
        let p22 = u32::from(a[2 * (2 * n + 2) + 2 * i + 2]);
        let diagonal = p00 + p02 + p20 + p22;
        let horizontal = p10 + p12;
        let vertical = p01 + p21;
        let red = p02 + p22;
        let blue = p11 + p13;
        let green = (horizontal + vertical + 2) >> 2;
        d[i * 8] = as8(p11);
        d[i * 8 + 1] = as8(green);
        d[i * 8 + 2] = as8((diagonal + 2) >> 2);
        d[i * 8 + 3] = 255;
        d[i * 8 + 4] = as8((blue + 1) >> 1);
        d[i * 8 + 5] = as8(p12);
        d[i * 8 + 6] = as8((red + 1) >> 1);
        d[i * 8 + 7] = 255;
    }
}

fn mosaic_rgb_ea(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p00 = u32::from(a[2 * i]);
        let p01 = u32::from(a[2 * i + 1]);
        let p02 = u32::from(a[2 * i + 2]);
        let p10 = u32::from(a[1 * (2 * n + 2) + 2 * i]);
        let p11 = u32::from(a[1 * (2 * n + 2) + 2 * i + 1]);
        let p12 = u32::from(a[1 * (2 * n + 2) + 2 * i + 2]);
        let p13 = u32::from(a[1 * (2 * n + 2) + 2 * i + 3]);
        let p20 = u32::from(a[2 * (2 * n + 2) + 2 * i]);
        let p21 = u32::from(a[2 * (2 * n + 2) + 2 * i + 1]);
        let p22 = u32::from(a[2 * (2 * n + 2) + 2 * i + 2]);
        let diagonal = p00 + p02 + p20 + p22;
        let horizontal = p10 + p12;
        let vertical = p01 + p21;
        let red = p02 + p22;
        let blue = p11 + p13;
        let dx = i32::abs(signed(p10) - signed(p12));
        let dy = i32::abs(signed(p01) - signed(p21));
        let green = if dx > dy {
            (vertical + 1) >> 1
        } else {
            (horizontal + 1) >> 1
        };
        d[i * 6] = as8(p11);
        d[i * 6 + 1] = as8(green);
        d[i * 6 + 2] = as8((diagonal + 2) >> 2);
        d[i * 6 + 3] = as8((blue + 1) >> 1);
        d[i * 6 + 4] = as8(p12);
        d[i * 6 + 5] = as8((red + 1) >> 1);
    }
}

fn horizontal_3n121(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) * 64 + u32::from(a[i + 1]) * 128 + u32::from(a[i + 2]) * 64);
    }
}

fn horizontal_3naba(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(u32::from(a[i]) * 72 + u32::from(a[i + 1]) * 112 + u32::from(a[i + 2]) * 72);
    }
}

fn horizontal_5n14641(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            u32::from(a[i]) * 16
                + u32::from(a[i + 1]) * 64
                + u32::from(a[i + 2]) * 96
                + u32::from(a[i + 3]) * 64
                + u32::from(a[i + 4]) * 16,
        );
    }
}

fn horizontal_5nabcba(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            u32::from(a[i]) * 20
                + u32::from(a[i + 1]) * 60
                + u32::from(a[i + 2]) * 96
                + u32::from(a[i + 3]) * 60
                + u32::from(a[i + 4]) * 20,
        );
    }
}

fn horizontal_ona_yzy_a(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            u32::from(a[i]) * 8
                + u32::from(a[i + 1]) * 28
                + u32::from(a[i + 2]) * 56
                + u32::from(a[i + 3]) * 72
                + u32::from(a[i + 4]) * 56
                + u32::from(a[i + 5]) * 28
                + u32::from(a[i + 6]) * 8,
        );
    }
}

fn vertical_3n121(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * 64
            + u32::from(a[i + 1 * n]) * 128
            + u32::from(a[i + 2 * n]) * 64
            + 32768)
            >> 16);
    }
}

fn vertical_3n(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * 72
            + u32::from(a[i + 1 * n]) * 112
            + u32::from(a[i + 2 * n]) * 72
            + 32768)
            >> 16);
    }
}

fn vertical_5n14641(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * 16
            + u32::from(a[i + 1 * n]) * 64
            + u32::from(a[i + 2 * n]) * 96
            + u32::from(a[i + 3 * n]) * 64
            + u32::from(a[i + 4 * n]) * 16
            + 32768)
            >> 16);
    }
}

fn vertical_5n(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * 20
            + u32::from(a[i + 1 * n]) * 60
            + u32::from(a[i + 2 * n]) * 96
            + u32::from(a[i + 3 * n]) * 60
            + u32::from(a[i + 4 * n]) * 20
            + 32768)
            >> 16);
    }
}

fn vertical_ona_yzy_a(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) * 8
            + u32::from(a[i + 1 * n]) * 28
            + u32::from(a[i + 2 * n]) * 56
            + u32::from(a[i + 3 * n]) * 72
            + u32::from(a[i + 4 * n]) * 56
            + u32::from(a[i + 5 * n]) * 28
            + u32::from(a[i + 6 * n]) * 8
            + 32768)
            >> 16);
    }
}

fn kernel_row(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * 0.25f32
            + a[i + 1] * 0.125f32
            + a[i + 2] * 0.5f32
            + a[i + 3] * 0.03125f32
            + a[i + 4] * 0.09375f32;
    }
}

fn kernel_row_symmetric(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] =
            (a[i] + a[i + 4]) * 0.125f32 + (a[i + 1] + a[i + 3]) * 0.1875f32 + a[i + 2] * 0.375f32;
    }
}

fn kernel_column(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * 0.25f32
            + a[1 * (n + 4) + i] * 0.125f32
            + a[2 * (n + 4) + i] * 0.5f32
            + a[3 * (n + 4) + i] * 0.03125f32
            + a[4 * (n + 4) + i] * 0.09375f32;
    }
}

fn kernel_column_symmetric(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = (a[i] + a[4 * (n + 4) + i]) * 0.125f32
            + (a[1 * (n + 4) + i] + a[3 * (n + 4) + i]) * 0.1875f32
            + a[2 * (n + 4) + i] * 0.375f32;
    }
}

fn kernel_full(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * 0.0625f32
            + a[i + 1] * 0.125f32
            + a[i + 2] * 0.0625f32
            + a[1 * (n + 4) + i] * 0.125f32
            + a[1 * (n + 4) + i + 1] * 0.25f32
            + a[1 * (n + 4) + i + 2] * 0.125f32
            + a[2 * (n + 4) + i] * 0.0625f32
            + a[2 * (n + 4) + i + 1] * 0.125f32
            + a[2 * (n + 4) + i + 2] * 0.0625f32;
    }
}

fn decimate_1(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = as16(
            u32::from(a[i * 2])
                + u32::from(a[i * 2 + 1]) * 4
                + u32::from(a[i * 2 + 2]) * 6
                + u32::from(a[i * 2 + 3]) * 4
                + u32::from(a[i * 2 + 4]),
        );
    }
}

fn decimate_2(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 2] = as16(
            u32::from(a[i * 4])
                + u32::from(a[i * 4 + 2]) * 4
                + u32::from(a[i * 4 + 4]) * 6
                + u32::from(a[i * 4 + 6]) * 4
                + u32::from(a[i * 4 + 8]),
        );
        d[i * 2 + 1] = as16(
            u32::from(a[i * 4 + 1])
                + u32::from(a[i * 4 + 3]) * 4
                + u32::from(a[i * 4 + 5]) * 6
                + u32::from(a[i * 4 + 7]) * 4
                + u32::from(a[i * 4 + 9]),
        );
    }
}

fn decimate_3(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 3] = as16(
            u32::from(a[i * 6])
                + u32::from(a[i * 6 + 3]) * 4
                + u32::from(a[i * 6 + 6]) * 6
                + u32::from(a[i * 6 + 9]) * 4
                + u32::from(a[i * 6 + 12]),
        );
        d[i * 3 + 1] = as16(
            u32::from(a[i * 6 + 1])
                + u32::from(a[i * 6 + 4]) * 4
                + u32::from(a[i * 6 + 7]) * 6
                + u32::from(a[i * 6 + 10]) * 4
                + u32::from(a[i * 6 + 13]),
        );
        d[i * 3 + 2] = as16(
            u32::from(a[i * 6 + 2])
                + u32::from(a[i * 6 + 5]) * 4
                + u32::from(a[i * 6 + 8]) * 6
                + u32::from(a[i * 6 + 11]) * 4
                + u32::from(a[i * 6 + 14]),
        );
    }
}

fn decimate_4(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 4] = as16(
            u32::from(a[i * 8])
                + u32::from(a[i * 8 + 4]) * 4
                + u32::from(a[i * 8 + 8]) * 6
                + u32::from(a[i * 8 + 12]) * 4
                + u32::from(a[i * 8 + 16]),
        );
        d[i * 4 + 1] = as16(
            u32::from(a[i * 8 + 1])
                + u32::from(a[i * 8 + 5]) * 4
                + u32::from(a[i * 8 + 9]) * 6
                + u32::from(a[i * 8 + 13]) * 4
                + u32::from(a[i * 8 + 17]),
        );
        d[i * 4 + 2] = as16(
            u32::from(a[i * 8 + 2])
                + u32::from(a[i * 8 + 6]) * 4
                + u32::from(a[i * 8 + 10]) * 6
                + u32::from(a[i * 8 + 14]) * 4
                + u32::from(a[i * 8 + 18]),
        );
        d[i * 4 + 3] = as16(
            u32::from(a[i * 8 + 3])
                + u32::from(a[i * 8 + 7]) * 4
                + u32::from(a[i * 8 + 11]) * 6
                + u32::from(a[i * 8 + 15]) * 4
                + u32::from(a[i * 8 + 19]),
        );
    }
}

fn decimate_vertical(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i])
            + 4 * u32::from(a[n + i])
            + 6 * u32::from(a[n * 2 + i])
            + 4 * u32::from(a[n * 3 + i])
            + u32::from(a[n * 4 + i])
            + 128)
            >> 8);
    }
}

fn insert_horizontal(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let x = u32::from(a[i]);
        let y = u32::from(a[i + 1]);
        let z = u32::from(a[i + 2]);
        d[2 * i] = x + 6 * y + z;
        d[2 * i + 1] = 4 * (y + z);
    }
}

fn insert_vertical(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let y = a[n + i];
        let z = a[2 * n + i];
        d[i] = as8((a[i] + 6 * y + z + 32) >> 6);
        d[n + i] = as8((y + z + 8) >> 4);
    }
}

fn insert_vertical_single(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let y = a[n + i];
        let z = a[2 * n + i];
        d[i] = as8((a[i] + 6 * y + z + 32) >> 6);
    }
}

fn sample_patch(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let upper = real(u32::from(a[i])) * 0.1875f32 + real(u32::from(a[i + 1])) * 0.0625f32;
        let lower =
            real(u32::from(a[n + 1 + i])) * 0.5625f32 + real(u32::from(a[n + 2 + i])) * 0.1875f32;
        d[i] = upper + lower;
    }
}

fn triangle_row(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) + 2 * u32::from(a[i + 1]) + u32::from(a[i + 2])) >> 2);
    }
}

fn triangle_column(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = as8((u32::from(a[i]) + 2 * u32::from(a[n + i]) + u32::from(a[2 * n + i])) >> 2);
    }
}

fn histogram_bins(a: &[u16], d: &mut [u32], n: usize) {
    for j in 0usize..256 {
        d[j] = 0;
    }
    for i in 0usize..n {
        let bin = index32(u32::from(a[i]) >> 8);
        d[bin] += 1;
    }
}

fn bins_chi(a: &[f32], d: &mut [f32], n: usize) {
    let mut total = 0.0f64;
    for i in 0usize..n {
        let x = f64::from(a[i]);
        let y = f64::from(a[n + i]);
        let divisor = x;
        if divisor > 0.0f64 {
            total += (x - y) * (x - y) / divisor;
        }
    }
    d[0] = to_single(total);
}

fn bins_chi_alt(a: &[f32], d: &mut [f32], n: usize) {
    let mut total = 0.0f64;
    for i in 0usize..n {
        let x = f64::from(a[i]);
        let y = f64::from(a[n + i]);
        let divisor = x + y;
        if divisor > 0.0f64 {
            total += (x - y) * (x - y) / divisor;
        }
    }
    d[0] = to_single(2.0f64 * total);
}

fn bins_correlation(a: &[f32], d: &mut [f32], n: usize) {
    let mut total = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    let mut xx = 0.0f64;
    let mut yy = 0.0f64;
    for i in 0usize..n {
        let x = f64::from(a[i]);
        let y = f64::from(a[n + i]);
        sx += x;
        sy += y;
        xx += x * x;
        yy += y * y;
        total += x * y;
    }
    let scale = 1.0f64 / f64::from(real(as_word(n)));
    d[0] = to_single(
        (total - sx * sy * scale) / f64::sqrt((xx - sx * sx * scale) * (yy - sy * sy * scale)),
    );
}

fn bins_intersection(a: &[f32], d: &mut [f32], n: usize) {
    let mut total = 0.0f64;
    for i in 0usize..n {
        let x = f64::from(a[i]);
        let y = f64::from(a[n + i]);
        total += if x < y { x } else { y };
    }
    d[0] = to_single(total);
}

fn bins_bhattacharyya(a: &[f32], d: &mut [f32], n: usize) {
    let mut total = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    for i in 0usize..n {
        let x = f64::from(a[i]);
        let y = f64::from(a[n + i]);
        sx += x;
        sy += y;
        total += f64::sqrt(x * y);
    }
    d[0] = to_single(f64::sqrt(1.0f64 - total / f64::sqrt(sx * sy)));
}

fn range_weights(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(real(as_word(i)));
        d[i] = to_single(f64::exp(x * x * (-0.00048828125f64))) * a[n];
    }
}

fn bilateral_bytes(a: &[f32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let center = a[n + 5 + i];
        let mut sum = center;
        let mut weight = 1.0f32;
        for j in 0usize..4 {
            let offset = if j == 0 {
                1 + 0usize
            } else if j == 1 {
                n + 4
            } else if j == 2 {
                n + 6
            } else {
                2 * n + 9
            };
            let v = a[offset + i];
            let delta = f32::abs(center - v);
            let bin = integer(delta);
            let base = 3 * (n + 4) + index32(positive(bin));
            let color = a[base];
            let w = 0.60653067f32 * color;
            sum += w * v;
            weight += w;
        }
        d[i] = rounded(sum / weight);
    }
}

fn bilateral_float(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let center = a[n + 5 + i];
        let mut sum = center;
        let mut weight = 1.0f32;
        for j in 0usize..4 {
            let offset = if j == 0 {
                1 + 0usize
            } else if j == 1 {
                n + 4
            } else if j == 2 {
                n + 6
            } else {
                2 * n + 9
            };
            let v = a[offset + i];
            let delta = f32::abs(center - v);
            let bin = integer(delta);
            let base = 3 * (n + 4) + index32(positive(bin));
            let fraction = delta - as_float(bin);
            let color = a[base] + fraction * (a[base + 1] - a[base]);
            let w = 0.60653067f32 * color;
            sum += w * v;
            weight += w;
        }
        d[i] = sum / weight;
    }
}

fn hann_outer(a: &[f32], d: &mut [f32], n: usize) {
    let row = f64::from(a[0]) / 65535.0f64;
    let step = 6.283185307179586f64 / f64::from(real(as_word(n - 1)));
    for i in 0usize..n {
        let x = f64::from(real(as_word(i)));
        let value = 0.5f64 * (1.0f64 - f64::cos(x * step));
        d[i] = f32::sqrt(to_single(value * row));
    }
}

fn chamfer_3(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut best = a[2 * (n + 4) + i + 2];
        let t0 = a[1 * (n + 4) + i + 1] + 89738;
        if t0 < best {
            best = t0;
        }
        let t1 = a[1 * (n + 4) + i + 2] + 62587;
        if t1 < best {
            best = t1;
        }
        let t2 = a[1 * (n + 4) + i + 3] + 89738;
        if t2 < best {
            best = t2;
        }
        d[i] = best;
    }
}

fn chamfer_5(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let mut best = a[2 * (n + 4) + i + 2];
        let t0 = a[i + 1] + 143976;
        if t0 < best {
            best = t0;
        }
        let t1 = a[i + 3] + 143976;
        if t1 < best {
            best = t1;
        }
        let t2 = a[1 * (n + 4) + i] + 143976;
        if t2 < best {
            best = t2;
        }
        let t3 = a[1 * (n + 4) + i + 1] + 91750;
        if t3 < best {
            best = t3;
        }
        let t4 = a[1 * (n + 4) + i + 2] + 65536;
        if t4 < best {
            best = t4;
        }
        let t5 = a[1 * (n + 4) + i + 3] + 91750;
        if t5 < best {
            best = t5;
        }
        let t6 = a[1 * (n + 4) + i + 4] + 143976;
        if t6 < best {
            best = t6;
        }
        d[i] = best;
    }
}

fn distance_float(a: &[u32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = real(a[i]) * 0.0000152587890625f32;
    }
}

fn transpose_wide_pixels(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for j in 0usize..8 {
            for c in 0usize..3 {
                d[(i * 8 + j) * 3 + c] = a[(j * n + i) * 3 + c];
            }
        }
    }
}

fn reverse_rows(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for col in 0usize..64 {
            d[i * 64 + col] = a[(n - 1 - i) * 64 + col];
        }
    }
}

fn locations(a: &[u8], d: &mut [u32], n: usize) {
    let mut used = 0usize;
    for i in 0usize..n {
        if a[i] != 0 {
            d[used * 2] = as_word(i % 64);
            d[used * 2 + 1] = as_word(i / 64);
            used += 1;
        }
    }
    d[n * 2] = as_word(used);
}

fn occupied_1(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = a[i];
        total += u8::count_ones(x);
    }
    d[0] = total;
}

fn occupied_2(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = a[i];
        let pairs = x | (x >> 1);
        total += u8::count_ones(pairs & 85);
    }
    d[0] = total;
}

fn occupied_4(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = a[i];
        let pairs = x | (x >> 1);
        total += u8::count_ones((pairs | (pairs >> 2)) & 17);
    }
    d[0] = total;
}

fn different_2(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = a[i] ^ a[n + i];
        let pairs = x | (x >> 1);
        total += u8::count_ones(pairs & 85);
    }
    d[0] = total;
}

fn different_4(a: &[u8], d: &mut [u32], n: usize) {
    let mut total = 0u32;
    for i in 0usize..n {
        let x = a[i] ^ a[n + i];
        let pairs = x | (x >> 1);
        total += u8::count_ones((pairs | (pairs >> 2)) & 17);
    }
    d[0] = total;
}

fn byte_cube(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let x = u32::from(a[i]);
        d[i] = clip(x * x * x);
    }
}

fn positive_part(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let v = a[i] - 32768.0f32;
        d[i] = if v < 0.0f32 { 0.0f32 } else { v };
    }
}

fn math_exp(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 8192.0f64 - 4.0f64;
        d[i] = to_single(f64::exp(x));
    }
}

fn math_ln(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 8192.0f64 + 1.0f64;
        d[i] = to_single(f64::ln(x));
    }
}

fn math_sin(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 8192.0f64 - 4.0f64;
        d[i] = to_single(f64::sin(x));
    }
}

fn math_cos(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 8192.0f64 - 4.0f64;
        d[i] = to_single(f64::cos(x));
    }
}

fn math_tanh(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 8192.0f64 - 4.0f64;
        d[i] = to_single(f64::tanh(x));
    }
}

fn rotate_pair(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i] * 0.8f32 + a[n + i] * 0.6f32;
        let y = a[n + i] * 0.8f32 - a[i] * 0.6f32;
        d[i] = x;
        d[n + i] = y;
    }
}

fn rotate_norms(a: &[f32], d: &mut [f32], n: usize) {
    let mut xx = 0.0f64;
    let mut yy = 0.0f64;
    for i in 0usize..n {
        let x = a[i] * 0.8f32 + a[n + i] * 0.6f32;
        let y = a[n + i] * 0.8f32 - a[i] * 0.6f32;
        d[i] = x;
        d[n + i] = y;
        xx += f64::from(x) * f64::from(x);
        yy += f64::from(y) * f64::from(y);
    }
    d[2 * n] = to_single(xx);
    d[2 * n + 1] = to_single(yy);
}

fn dot_double(a: &[f32], d: &mut [f32], n: usize) {
    let mut sum = 0.0f64;
    for i in 0usize..n {
        sum += f64::from(a[i]) * f64::from(a[n + i]);
    }
    d[0] = to_single(sum);
}

fn matrix_inverse_two(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i * 4] + 65536.0f32;
        let y = a[i * 4 + 1];
        let z = a[i * 4 + 2];
        let w = a[i * 4 + 3] + 65536.0f32;
        let determinant = f64::from(x) * f64::from(w) - f64::from(y) * f64::from(z);
        let scale = to_single(1.0f64 / determinant);
        d[i * 4] = scale * w;
        d[i * 4 + 1] = -scale * y;
        d[i * 4 + 2] = -scale * z;
        d[i * 4 + 3] = scale * x;
    }
}

fn widen_real_8(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = real(u32::from(a[i]));
    }
}

fn rounded_8(a: &[f32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = rounded(a[i] / 128.0f32);
    }
}

fn widen_real_16(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = real(u32::from(a[i]));
    }
}

fn rounded_16(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = word16(integer(f32::round_ties_even(a[i] * 0.75f32)));
    }
}

fn add_bias(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] + a[n + i % 3];
    }
}

fn encode_half(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let bits = f32::to_bits(a[i]);
        let sign = (bits >> 16) & 32768;
        let mag = bits & 0x7fffffff;
        let mut result_bits: u32;
        if mag < 947912704 {
            let unit = f32::from_bits(mag) * 16777216.0f32;
            result_bits = positive(integer(f32::round_ties_even(unit)));
        } else {
            result_bits = ((mag + 4095 + ((mag >> 13) & 1)) >> 13) - 114688;
            if result_bits > 31743 {
                result_bits = 31743;
            }
        }
        d[i] = as16(sign | result_bits);
    }
}

fn decode_half(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let bits = u32::from(a[i]);
        let mag = bits & 32767;
        let sign = (bits & 32768) << 16;
        let value: u32;
        if mag < 1024 {
            value = f32::to_bits(real(mag) / 16777216.0f32);
        } else {
            value = (mag << 13) + 939524096;
        }
        d[i] = f32::from_bits(sign | value);
    }
}

fn encode_bfloat(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let bits = f32::to_bits(a[i]);
        d[i] = as16((bits + 32767 + ((bits >> 16) & 1)) >> 16);
    }
}

fn decode_bfloat(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = bf(a[i]);
    }
}

fn encode_tiny(a: &[f32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let bits = f32::to_bits(a[i]);
        let sign = (bits >> 24) & 128;
        let mag = bits & 0x7fffffff;
        let mut result_bits: u32;
        if mag < 1015021568 {
            let unit = f32::from_bits(mag) * 512.0f32;
            result_bits = positive(integer(f32::round_ties_even(unit)));
        } else {
            result_bits = ((mag + 524287 + ((mag >> 20) & 1)) >> 20) - 960;
            if result_bits > 126 {
                result_bits = 126;
            }
        }
        d[i] = as8(sign | result_bits);
    }
}

fn decode_tiny(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let bits = u32::from(a[i]);
        let mag = bits & 127;
        let sign = (bits & 128) << 24;
        let value: u32;
        if mag < 8 {
            value = f32::to_bits(real(mag) / 512.0f32);
        } else {
            value = (mag << 20) + 1006632960;
        }
        d[i] = f32::from_bits(sign | value);
    }
}

fn encode_tiny_unsigned_zero(a: &[f32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let bits = f32::to_bits(a[i]);
        let sign = (bits >> 24) & 128;
        let mag = bits & 0x7fffffff;
        let mut result_bits: u32;
        if mag < 1006632960 {
            let unit = f32::from_bits(mag) * 1024.0f32;
            result_bits = positive(integer(f32::round_ties_even(unit)));
        } else {
            result_bits = ((mag + 524287 + ((mag >> 20) & 1)) >> 20) - 952;
            if result_bits > 127 {
                result_bits = 127;
            }
        }
        d[i] = if result_bits == 0 {
            0
        } else {
            as8(sign | result_bits)
        };
    }
}

fn decode_tiny_unsigned_zero(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let bits = u32::from(a[i]);
        let mag = bits & 127;
        let sign = (bits & 128) << 24;
        let value: u32;
        if mag < 8 {
            value = f32::to_bits(real(mag) / 1024.0f32);
        } else {
            value = (mag << 20) + 998244352;
        }
        d[i] = f32::from_bits(sign | value);
    }
}

fn dot_u8(a: &[u8], d: &mut [u64], n: usize) {
    let mut sum = 0u64;
    for i in 0usize..n {
        sum += long32(u32::from(a[i]) * u32::from(a[n + i]));
    }
    d[0] = sum;
}

fn dot_u16(a: &[u16], d: &mut [u64], n: usize) {
    let mut sum = 0u64;
    for i in 0usize..n {
        sum += long32(u32::from(a[i]) * u32::from(a[n + i]));
    }
    d[0] = sum;
}

fn points_diag(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[2 * i];
        let y = a[2 * i + 1];
        d[2 * i] = x * 0.75f32 + 2.0f32;
        d[2 * i + 1] = y * 0.625f32 + 3.0f32;
    }
}

fn points_full(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[2 * i];
        let y = a[2 * i + 1];
        d[2 * i] = x * 0.75f32 + y * 0.25f32 + 2.0f32;
        d[2 * i + 1] = y * 0.625f32 + x * 0.125f32 + 3.0f32;
    }
}

fn points_perspective(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[2 * i];
        let y = a[2 * i + 1];
        let inv = 1.0f32 / (x * 0.001f32 + y * 0.002f32 + 1.0f32);
        d[2 * i] = (x * 0.75f32 + y * 0.25f32 + 2.0f32) * inv;
        d[2 * i + 1] = (y * 0.625f32 + x * 0.125f32 + 3.0f32) * inv;
    }
}

fn matrix_real(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        for col in 0usize..16 {
            let mut total = 0.0f64;
            for j in 0usize..31 {
                let x = 31 * i + j;
                let y = 31 * n + 16 * j + col;
                let left = f64::from(a[x]);
                let right = f64::from(a[y]);
                total += left * right;
            }
            d[i * 16 + col] = to_single(total);
        }
    }
}

fn matrix_complex(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        for col in 0usize..16 {
            let mut total = 0.0f64;
            let mut imag = 0.0f64;
            for j in 0usize..31 {
                let x = (31 * i + j) * 2;
                let y = (31 * n + 16 * j + col) * 2;
                let left = f64::from(a[x]);
                let right = f64::from(a[y]);
                let li = f64::from(a[x + 1]);
                let ri = f64::from(a[y + 1]);
                total += left * right - li * ri;
                imag += left * ri + li * right;
            }
            d[i * 32 + col * 2] = to_single(total);
            d[i * 32 + col * 2 + 1] = to_single(imag);
        }
    }
}

fn gram_rows(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        for col in i..n {
            let mut total = 0.0f64;
            for j in 0usize..n {
                total += f64::from(a[i * 32 + j]) * f64::from(a[col * 32 + j]);
            }
            let result_value = to_single(total);
            d[i * n + col] = result_value;
            d[col * n + i] = result_value;
        }
    }
}

fn gram_columns(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        for col in i..n {
            let mut total = 0.0f64;
            for j in 0usize..n {
                total += f64::from(a[j * 32 + i]) * f64::from(a[j * 32 + col]);
            }
            let result_value = to_single(total);
            d[i * n + col] = result_value;
            d[col * n + i] = result_value;
        }
    }
}

fn quadratic_distance(a: &[f32], d: &mut [f32], n: usize) {
    let mut total = 0.0f64;
    for i in 0usize..n {
        let mut product = 0.0f64;
        for j in 0usize..n {
            let delta = f64::from(a[j] - a[n + j]);
            product += delta * f64::from(a[2 * n + i * n + j]);
        }
        total += product * f64::from(a[i] - a[n + i]);
    }
    d[0] = to_single(total);
}

fn map_planes_rounded(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = positive(integer(f32::round_ties_even(a[i] * 0.015625f32)));
        let y = positive(integer(f32::round_ties_even(a[n + i] * 0.015625f32)));
        d[2 * i] = as16(x);
        d[2 * i + 1] = as16(y);
    }
}

fn map_planes_fixed(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = positive(integer(f32::round_ties_even(a[i] * 0.5f32)));
        let y = positive(integer(f32::round_ties_even(a[n + i] * 0.5f32)));
        d[2 * i] = as16(x >> 5);
        d[2 * i + 1] = as16(y >> 5);
        d[2 * n + i] = as16((x & 31) | ((y & 31) << 5));
    }
}

fn map_pairs_rounded(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = positive(integer(f32::round_ties_even(a[2 * i] * 0.015625f32)));
        let y = positive(integer(f32::round_ties_even(a[2 * i + 1] * 0.015625f32)));
        d[2 * i] = as16(x);
        d[2 * i + 1] = as16(y);
    }
}

fn map_pairs_fixed(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = positive(integer(f32::round_ties_even(a[2 * i] * 0.5f32)));
        let y = positive(integer(f32::round_ties_even(a[2 * i + 1] * 0.5f32)));
        d[2 * i] = as16(x >> 5);
        d[2 * i + 1] = as16(y >> 5);
        d[2 * n + i] = as16((x & 31) | ((y & 31) << 5));
    }
}

fn restore_map_planes(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let alpha = u32::from(a[2 * n + i]);
        d[i] = real(u32::from(a[2 * i])) + real(alpha & 31) * 0.03125f32;
        d[n + i] = real(u32::from(a[2 * i + 1])) + real((alpha >> 5) & 31) * 0.03125f32;
    }
}

fn restore_map_pairs(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let alpha = u32::from(a[2 * n + i]);
        d[2 * i] = real(u32::from(a[2 * i])) + real(alpha & 31) * 0.03125f32;
        d[2 * i + 1] = real(u32::from(a[2 * i + 1])) + real((alpha >> 5) & 31) * 0.03125f32;
    }
}

fn project_affine_round(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = (a[i] + 50368) >> 10;
        let y = (a[n + i] + 10336) >> 10;
        d[i * 2] = as16(x);
        d[i * 2 + 1] = as16(y);
    }
}

fn project_affine_grid(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = (a[i] + 50368) >> 5;
        let y = (a[n + i] + 10336) >> 5;
        d[i * 2] = as16(x >> 5);
        d[i * 2 + 1] = as16(y >> 5);
        d[2 * n + i] = as16((x & 31) | ((y & 31) << 5));
    }
}

fn project_rational_round(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = f64::from(real(as_word(i)));
        let w = 1.0f64 / (1.0f64 + 0.0009765625f64 * column);
        let x = positive(integer(to_single(f64::round_ties_even(
            (f64::from(a[0]) + 0.5f64 * column) * w,
        ))));
        let y = positive(integer(to_single(f64::round_ties_even(
            (f64::from(a[1]) + 0.75f64 * column) * w,
        ))));
        d[i * 2] = as16(x);
        d[i * 2 + 1] = as16(y);
    }
}

fn project_rational_grid(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let column = f64::from(real(as_word(i)));
        let w = 32.0f64 / (1.0f64 + 0.0009765625f64 * column);
        let x = positive(integer(to_single(f64::round_ties_even(
            (f64::from(a[0]) + 0.5f64 * column) * w,
        ))));
        let y = positive(integer(to_single(f64::round_ties_even(
            (f64::from(a[1]) + 0.75f64 * column) * w,
        ))));
        d[i * 2] = as16(x >> 5);
        d[i * 2 + 1] = as16(y >> 5);
        d[2 * n + i] = as16((x & 31) | ((y & 31) << 5));
    }
}

fn distortion(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 32768.0f64 - 1.0f64;
        let y = f64::from(a[n + i]) / 32768.0f64 - 1.0f64;
        let r = x * x + y * y;
        let radial =
            (1.0f64 + r * (0.25f64 + r * (0.125f64 + r * 0.0625f64))) / (1.0f64 + r * 0.03125f64);
        let u = x * radial + x * y * 0.02f64 + (r + 2.0f64 * x * x) * 0.005f64;
        let v = y * radial + x * y * 0.01f64 + (r + 2.0f64 * y * y) * 0.01f64;
        d[i * 2] = to_single(320.0f64 + 200.0f64 * u);
        d[i * 2 + 1] = to_single(240.0f64 + 200.0f64 * v);
    }
}

fn sample_column_2(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * (0.75f32) + a[1 * n + i] * (0.25f32);
    }
}

fn sample_grid_2(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let base = index32(positive(integer(a[4096 + i]))) % 3584;
        d[i] = a[base] * (0.5625f32)
            + a[base + 1] * (0.1875f32)
            + a[base + 64] * (0.1875f32)
            + a[base + 65] * (0.0625f32);
    }
}

fn sample_column_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * (-0.09375f32)
            + a[1 * n + i] * (0.59375f32)
            + a[2 * n + i] * (0.59375f32)
            + a[3 * n + i] * (-0.09375f32);
    }
}

fn sample_column_8(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * (-0.012630151512143304f32)
            + a[1 * n + i] * (0.059764090827869085f32)
            + a[2 * n + i] * (-0.16601136341074746f32)
            + a[3 * n + i] * (0.6188774240950218f32)
            + a[4 * n + i] * (0.6188774240950218f32)
            + a[5 * n + i] * (-0.16601136341074746f32)
            + a[6 * n + i] * (0.059764090827869085f32)
            + a[7 * n + i] * (-0.012630151512143304f32);
    }
}

fn sample_grid_8(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let base = index32(positive(integer(a[4096 + i]))) % 3584;
        d[i] = a[base] * (0.0001595207272196958f32)
            + a[base + 1] * (-0.0007548295221414805f32)
            + a[base + 2] * (0.0020967486726152238f32)
            + a[base + 3] * (-0.007816515633765092f32)
            + a[base + 4] * (-0.007816515633765092f32)
            + a[base + 5] * (0.0020967486726152238f32)
            + a[base + 6] * (-0.0007548295221414805f32)
            + a[base + 7] * (0.0001595207272196958f32)
            + a[base + 64] * (-0.0007548295221414805f32)
            + a[base + 65] * (0.003571746552481786f32)
            + a[base + 66] * (-0.009921518201338294f32)
            + a[base + 67] * (0.03698664658493254f32)
            + a[base + 68] * (0.03698664658493254f32)
            + a[base + 69] * (-0.009921518201338294f32)
            + a[base + 70] * (0.003571746552481786f32)
            + a[base + 71] * (-0.0007548295221414805f32)
            + a[base + 128] * (0.0020967486726152238f32)
            + a[base + 129] * (-0.009921518201338294f32)
            + a[base + 130] * (0.02755977278149526f32)
            + a[base + 131] * (-0.10274068495814594f32)
            + a[base + 132] * (-0.10274068495814594f32)
            + a[base + 133] * (0.02755977278149526f32)
            + a[base + 134] * (-0.009921518201338294f32)
            + a[base + 135] * (0.0020967486726152238f32)
            + a[base + 192] * (-0.007816515633765092f32)
            + a[base + 193] * (0.03698664658493254f32)
            + a[base + 194] * (-0.10274068495814594f32)
            + a[base + 195] * (0.38300926605448943f32)
            + a[base + 196] * (0.38300926605448943f32)
            + a[base + 197] * (-0.10274068495814594f32)
            + a[base + 198] * (0.03698664658493254f32)
            + a[base + 199] * (-0.007816515633765092f32)
            + a[base + 256] * (-0.007816515633765092f32)
            + a[base + 257] * (0.03698664658493254f32)
            + a[base + 258] * (-0.10274068495814594f32)
            + a[base + 259] * (0.38300926605448943f32)
            + a[base + 260] * (0.38300926605448943f32)
            + a[base + 261] * (-0.10274068495814594f32)
            + a[base + 262] * (0.03698664658493254f32)
            + a[base + 263] * (-0.007816515633765092f32)
            + a[base + 320] * (0.0020967486726152238f32)
            + a[base + 321] * (-0.009921518201338294f32)
            + a[base + 322] * (0.02755977278149526f32)
            + a[base + 323] * (-0.10274068495814594f32)
            + a[base + 324] * (-0.10274068495814594f32)
            + a[base + 325] * (0.02755977278149526f32)
            + a[base + 326] * (-0.009921518201338294f32)
            + a[base + 327] * (0.0020967486726152238f32)
            + a[base + 384] * (-0.0007548295221414805f32)
            + a[base + 385] * (0.003571746552481786f32)
            + a[base + 386] * (-0.009921518201338294f32)
            + a[base + 387] * (0.03698664658493254f32)
            + a[base + 388] * (0.03698664658493254f32)
            + a[base + 389] * (-0.009921518201338294f32)
            + a[base + 390] * (0.003571746552481786f32)
            + a[base + 391] * (-0.0007548295221414805f32)
            + a[base + 448] * (0.0001595207272196958f32)
            + a[base + 449] * (-0.0007548295221414805f32)
            + a[base + 450] * (0.0020967486726152238f32)
            + a[base + 451] * (-0.007816515633765092f32)
            + a[base + 452] * (-0.007816515633765092f32)
            + a[base + 453] * (0.0020967486726152238f32)
            + a[base + 454] * (-0.0007548295221414805f32)
            + a[base + 455] * (0.0001595207272196958f32);
    }
}

fn sample_row_float(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let base = index32(positive(integer(a[256 + i]))) % 255;
        d[i] = a[base] * 0.75f32 + a[base + 1] * 0.25f32;
    }
}

fn sample_row_byte(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let base = index8(a[256 + i]) % 255;
        d[i] = u32::from(a[base]) * 1536 + u32::from(a[base + 1]) * 512;
    }
}

fn split_complex(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2];
        d[n + i] = a[i * 2 + 1];
    }
}

fn join_complex(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i] * 0.125f32;
        d[i * 2 + 1] = a[n + i] * (-0.125f32);
    }
}

fn real_output(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i] * 0.125f32;
    }
}

fn even_reverse_odd(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = a[2 * i];
        d[2 * n - 1 - i] = a[2 * i + 1];
    }
}

fn undo_cosine_order(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let j = 2 * n - 1 - i;
        d[4 * i] = a[i];
        d[4 * i + 1] = -a[2 * n + j];
        d[4 * i + 2] = -a[2 * n + i];
        d[4 * i + 3] = a[j];
    }
}

fn input_butterfly_2(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i * 4];
        let im0 = a[i * 4 + 1];
        let re1 = a[i * 4 + 2];
        let im1 = a[i * 4 + 3];
        let vtr0 = re1;
        let vti0 = im1;
        let vr0 = re0 + vtr0;
        let vi0 = im0 + vti0;
        let vr1 = re0 - vtr0;
        let vi1 = im0 - vti0;
        d[i] = vr0;
        d[2 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[3 * n + i] = vi1;
    }
}

fn input_butterfly_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i * 6];
        let im0 = a[i * 6 + 1];
        let re1 = a[i * 6 + 2];
        let im1 = a[i * 6 + 3];
        let re2 = a[i * 6 + 4];
        let im2 = a[i * 6 + 5];
        let vsumr1 = re1 + re2;
        let vsumi1 = im1 + im2;
        let vdifr1 = re1 - re2;
        let vdifi1 = im1 - im2;
        let vr0 = re0 + vsumr1;
        let vi0 = im0 + vsumi1;
        let vr1 = re0 + vsumr1 * (-0.500000000000f32) + vdifi1 * (0.866025403784f32);
        let vi1 = im0 + vsumi1 * (-0.500000000000f32) + vdifr1 * (-0.866025403784f32);
        let vr2 = re0 + vsumr1 * (-0.500000000000f32) + vdifi1 * (-0.866025403784f32);
        let vi2 = im0 + vsumi1 * (-0.500000000000f32) + vdifr1 * (0.866025403784f32);
        d[i] = vr0;
        d[3 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[4 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[5 * n + i] = vi2;
    }
}

fn input_butterfly_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i * 8];
        let im0 = a[i * 8 + 1];
        let re1 = a[i * 8 + 2];
        let im1 = a[i * 8 + 3];
        let re2 = a[i * 8 + 4];
        let im2 = a[i * 8 + 5];
        let re3 = a[i * 8 + 6];
        let im3 = a[i * 8 + 7];
        let vetr0 = re2;
        let veti0 = im2;
        let ver0 = re0 + vetr0;
        let vei0 = im0 + veti0;
        let ver1 = re0 - vetr0;
        let vei1 = im0 - veti0;
        let votr0 = re3;
        let voti0 = im3;
        let vor0 = re1 + votr0;
        let voi0 = im1 + voti0;
        let vor1 = re1 - votr0;
        let voi1 = im1 - voti0;
        let vtr0 = vor0;
        let vti0 = voi0;
        let vtr1 = voi1;
        let vti1 = -vor1;
        let vr0 = ver0 + vtr0;
        let vi0 = vei0 + vti0;
        let vr1 = ver1 + vtr1;
        let vi1 = vei1 + vti1;
        let vr2 = ver0 - vtr0;
        let vi2 = vei0 - vti0;
        let vr3 = ver1 - vtr1;
        let vi3 = vei1 - vti1;
        d[i] = vr0;
        d[4 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[5 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[6 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[7 * n + i] = vi3;
    }
}

fn input_butterfly_5(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i * 10];
        let im0 = a[i * 10 + 1];
        let re1 = a[i * 10 + 2];
        let im1 = a[i * 10 + 3];
        let re2 = a[i * 10 + 4];
        let im2 = a[i * 10 + 5];
        let re3 = a[i * 10 + 6];
        let im3 = a[i * 10 + 7];
        let re4 = a[i * 10 + 8];
        let im4 = a[i * 10 + 9];
        let vsumr1 = re1 + re4;
        let vsumi1 = im1 + im4;
        let vdifr1 = re1 - re4;
        let vdifi1 = im1 - im4;
        let vsumr2 = re2 + re3;
        let vsumi2 = im2 + im3;
        let vdifr2 = re2 - re3;
        let vdifi2 = im2 - im3;
        let vr0 = re0 + vsumr1 + vsumr2;
        let vi0 = im0 + vsumi1 + vsumi2;
        let vr1 = re0
            + vsumr1 * (0.309016994375f32)
            + vdifi1 * (0.951056516295f32)
            + vsumr2 * (-0.809016994375f32)
            + vdifi2 * (0.587785252292f32);
        let vi1 = im0
            + vsumi1 * (0.309016994375f32)
            + vdifr1 * (-0.951056516295f32)
            + vsumi2 * (-0.809016994375f32)
            + vdifr2 * (-0.587785252292f32);
        let vr2 = re0
            + vsumr1 * (-0.809016994375f32)
            + vdifi1 * (0.587785252292f32)
            + vsumr2 * (0.309016994375f32)
            + vdifi2 * (-0.951056516295f32);
        let vi2 = im0
            + vsumi1 * (-0.809016994375f32)
            + vdifr1 * (-0.587785252292f32)
            + vsumi2 * (0.309016994375f32)
            + vdifr2 * (0.951056516295f32);
        let vr3 = re0
            + vsumr1 * (-0.809016994375f32)
            + vdifi1 * (-0.587785252292f32)
            + vsumr2 * (0.309016994375f32)
            + vdifi2 * (0.951056516295f32);
        let vi3 = im0
            + vsumi1 * (-0.809016994375f32)
            + vdifr1 * (0.587785252292f32)
            + vsumi2 * (0.309016994375f32)
            + vdifr2 * (-0.951056516295f32);
        let vr4 = re0
            + vsumr1 * (0.309016994375f32)
            + vdifi1 * (-0.951056516295f32)
            + vsumr2 * (-0.809016994375f32)
            + vdifi2 * (-0.587785252292f32);
        let vi4 = im0
            + vsumi1 * (0.309016994375f32)
            + vdifr1 * (0.951056516295f32)
            + vsumi2 * (-0.809016994375f32)
            + vdifr2 * (0.587785252292f32);
        d[i] = vr0;
        d[5 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[6 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[7 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[8 * n + i] = vi3;
        d[4 * n + i] = vr4;
        d[9 * n + i] = vi4;
    }
}

fn input_butterfly_8(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i * 16];
        let im0 = a[i * 16 + 1];
        let re1 = a[i * 16 + 2];
        let im1 = a[i * 16 + 3];
        let re2 = a[i * 16 + 4];
        let im2 = a[i * 16 + 5];
        let re3 = a[i * 16 + 6];
        let im3 = a[i * 16 + 7];
        let re4 = a[i * 16 + 8];
        let im4 = a[i * 16 + 9];
        let re5 = a[i * 16 + 10];
        let im5 = a[i * 16 + 11];
        let re6 = a[i * 16 + 12];
        let im6 = a[i * 16 + 13];
        let re7 = a[i * 16 + 14];
        let im7 = a[i * 16 + 15];
        let veetr0 = re4;
        let veeti0 = im4;
        let veer0 = re0 + veetr0;
        let veei0 = im0 + veeti0;
        let veer1 = re0 - veetr0;
        let veei1 = im0 - veeti0;
        let veotr0 = re6;
        let veoti0 = im6;
        let veor0 = re2 + veotr0;
        let veoi0 = im2 + veoti0;
        let veor1 = re2 - veotr0;
        let veoi1 = im2 - veoti0;
        let vetr0 = veor0;
        let veti0 = veoi0;
        let vetr1 = veoi1;
        let veti1 = -veor1;
        let ver0 = veer0 + vetr0;
        let vei0 = veei0 + veti0;
        let ver1 = veer1 + vetr1;
        let vei1 = veei1 + veti1;
        let ver2 = veer0 - vetr0;
        let vei2 = veei0 - veti0;
        let ver3 = veer1 - vetr1;
        let vei3 = veei1 - veti1;
        let voetr0 = re5;
        let voeti0 = im5;
        let voer0 = re1 + voetr0;
        let voei0 = im1 + voeti0;
        let voer1 = re1 - voetr0;
        let voei1 = im1 - voeti0;
        let vootr0 = re7;
        let vooti0 = im7;
        let voor0 = re3 + vootr0;
        let vooi0 = im3 + vooti0;
        let voor1 = re3 - vootr0;
        let vooi1 = im3 - vooti0;
        let votr0 = voor0;
        let voti0 = vooi0;
        let votr1 = vooi1;
        let voti1 = -voor1;
        let vor0 = voer0 + votr0;
        let voi0 = voei0 + voti0;
        let vor1 = voer1 + votr1;
        let voi1 = voei1 + voti1;
        let vor2 = voer0 - votr0;
        let voi2 = voei0 - voti0;
        let vor3 = voer1 - votr1;
        let voi3 = voei1 - voti1;
        let vtr0 = vor0;
        let vti0 = voi0;
        let vtr1 = vor1 * (0.707106781187f32) + voi1 * (0.707106781187f32);
        let vti1 = vor1 * (-0.707106781187f32) + voi1 * (0.707106781187f32);
        let vtr2 = voi2;
        let vti2 = -vor2;
        let vtr3 = vor3 * (-0.707106781187f32) + voi3 * (0.707106781187f32);
        let vti3 = vor3 * (-0.707106781187f32) + voi3 * (-0.707106781187f32);
        let vr0 = ver0 + vtr0;
        let vi0 = vei0 + vti0;
        let vr1 = ver1 + vtr1;
        let vi1 = vei1 + vti1;
        let vr2 = ver2 + vtr2;
        let vi2 = vei2 + vti2;
        let vr3 = ver3 + vtr3;
        let vi3 = vei3 + vti3;
        let vr4 = ver0 - vtr0;
        let vi4 = vei0 - vti0;
        let vr5 = ver1 - vtr1;
        let vi5 = vei1 - vti1;
        let vr6 = ver2 - vtr2;
        let vi6 = vei2 - vti2;
        let vr7 = ver3 - vtr3;
        let vi7 = vei3 - vti3;
        d[i] = vr0;
        d[8 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[9 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[10 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[11 * n + i] = vi3;
        d[4 * n + i] = vr4;
        d[12 * n + i] = vi4;
        d[5 * n + i] = vr5;
        d[13 * n + i] = vi5;
        d[6 * n + i] = vr6;
        d[14 * n + i] = vi6;
        d[7 * n + i] = vr7;
        d[15 * n + i] = vi7;
    }
}

fn middle_butterfly_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[3 * n + i];
        let re1 = a[1 * n + i] * a[6 * n + i] - a[4 * n + i] * a[8 * n + i];
        let im1 = a[1 * n + i] * a[8 * n + i] + a[4 * n + i] * a[6 * n + i];
        let re2 = a[2 * n + i] * a[7 * n + i] - a[5 * n + i] * a[9 * n + i];
        let im2 = a[2 * n + i] * a[9 * n + i] + a[5 * n + i] * a[7 * n + i];
        let vsumr1 = re1 + re2;
        let vsumi1 = im1 + im2;
        let vdifr1 = re1 - re2;
        let vdifi1 = im1 - im2;
        let vr0 = re0 + vsumr1;
        let vi0 = im0 + vsumi1;
        let vr1 = re0 + vsumr1 * (-0.500000000000f32) + vdifi1 * (0.866025403784f32);
        let vi1 = im0 + vsumi1 * (-0.500000000000f32) + vdifr1 * (-0.866025403784f32);
        let vr2 = re0 + vsumr1 * (-0.500000000000f32) + vdifi1 * (-0.866025403784f32);
        let vi2 = im0 + vsumi1 * (-0.500000000000f32) + vdifr1 * (0.866025403784f32);
        d[i] = vr0;
        d[3 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[4 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[5 * n + i] = vi2;
    }
}

fn middle_butterfly_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[4 * n + i];
        let re1 = a[1 * n + i] * a[8 * n + i] - a[5 * n + i] * a[11 * n + i];
        let im1 = a[1 * n + i] * a[11 * n + i] + a[5 * n + i] * a[8 * n + i];
        let re2 = a[2 * n + i] * a[9 * n + i] - a[6 * n + i] * a[12 * n + i];
        let im2 = a[2 * n + i] * a[12 * n + i] + a[6 * n + i] * a[9 * n + i];
        let re3 = a[3 * n + i] * a[10 * n + i] - a[7 * n + i] * a[13 * n + i];
        let im3 = a[3 * n + i] * a[13 * n + i] + a[7 * n + i] * a[10 * n + i];
        let vetr0 = re2;
        let veti0 = im2;
        let ver0 = re0 + vetr0;
        let vei0 = im0 + veti0;
        let ver1 = re0 - vetr0;
        let vei1 = im0 - veti0;
        let votr0 = re3;
        let voti0 = im3;
        let vor0 = re1 + votr0;
        let voi0 = im1 + voti0;
        let vor1 = re1 - votr0;
        let voi1 = im1 - voti0;
        let vtr0 = vor0;
        let vti0 = voi0;
        let vtr1 = voi1;
        let vti1 = -vor1;
        let vr0 = ver0 + vtr0;
        let vi0 = vei0 + vti0;
        let vr1 = ver1 + vtr1;
        let vi1 = vei1 + vti1;
        let vr2 = ver0 - vtr0;
        let vi2 = vei0 - vti0;
        let vr3 = ver1 - vtr1;
        let vi3 = vei1 - vti1;
        d[i] = vr0;
        d[4 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[5 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[6 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[7 * n + i] = vi3;
    }
}

fn middle_butterfly_5(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[5 * n + i];
        let re1 = a[1 * n + i] * a[10 * n + i] - a[6 * n + i] * a[14 * n + i];
        let im1 = a[1 * n + i] * a[14 * n + i] + a[6 * n + i] * a[10 * n + i];
        let re2 = a[2 * n + i] * a[11 * n + i] - a[7 * n + i] * a[15 * n + i];
        let im2 = a[2 * n + i] * a[15 * n + i] + a[7 * n + i] * a[11 * n + i];
        let re3 = a[3 * n + i] * a[12 * n + i] - a[8 * n + i] * a[16 * n + i];
        let im3 = a[3 * n + i] * a[16 * n + i] + a[8 * n + i] * a[12 * n + i];
        let re4 = a[4 * n + i] * a[13 * n + i] - a[9 * n + i] * a[17 * n + i];
        let im4 = a[4 * n + i] * a[17 * n + i] + a[9 * n + i] * a[13 * n + i];
        let vsumr1 = re1 + re4;
        let vsumi1 = im1 + im4;
        let vdifr1 = re1 - re4;
        let vdifi1 = im1 - im4;
        let vsumr2 = re2 + re3;
        let vsumi2 = im2 + im3;
        let vdifr2 = re2 - re3;
        let vdifi2 = im2 - im3;
        let vr0 = re0 + vsumr1 + vsumr2;
        let vi0 = im0 + vsumi1 + vsumi2;
        let vr1 = re0
            + vsumr1 * (0.309016994375f32)
            + vdifi1 * (0.951056516295f32)
            + vsumr2 * (-0.809016994375f32)
            + vdifi2 * (0.587785252292f32);
        let vi1 = im0
            + vsumi1 * (0.309016994375f32)
            + vdifr1 * (-0.951056516295f32)
            + vsumi2 * (-0.809016994375f32)
            + vdifr2 * (-0.587785252292f32);
        let vr2 = re0
            + vsumr1 * (-0.809016994375f32)
            + vdifi1 * (0.587785252292f32)
            + vsumr2 * (0.309016994375f32)
            + vdifi2 * (-0.951056516295f32);
        let vi2 = im0
            + vsumi1 * (-0.809016994375f32)
            + vdifr1 * (-0.587785252292f32)
            + vsumi2 * (0.309016994375f32)
            + vdifr2 * (0.951056516295f32);
        let vr3 = re0
            + vsumr1 * (-0.809016994375f32)
            + vdifi1 * (-0.587785252292f32)
            + vsumr2 * (0.309016994375f32)
            + vdifi2 * (0.951056516295f32);
        let vi3 = im0
            + vsumi1 * (-0.809016994375f32)
            + vdifr1 * (0.587785252292f32)
            + vsumi2 * (0.309016994375f32)
            + vdifr2 * (-0.951056516295f32);
        let vr4 = re0
            + vsumr1 * (0.309016994375f32)
            + vdifi1 * (-0.951056516295f32)
            + vsumr2 * (-0.809016994375f32)
            + vdifi2 * (-0.587785252292f32);
        let vi4 = im0
            + vsumi1 * (0.309016994375f32)
            + vdifr1 * (0.951056516295f32)
            + vsumi2 * (-0.809016994375f32)
            + vdifr2 * (0.587785252292f32);
        d[i] = vr0;
        d[5 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[6 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[7 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[8 * n + i] = vi3;
        d[4 * n + i] = vr4;
        d[9 * n + i] = vi4;
    }
}

fn middle_butterfly_7(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[7 * n + i];
        let re1 = a[1 * n + i] * a[14 * n + i] - a[8 * n + i] * a[20 * n + i];
        let im1 = a[1 * n + i] * a[20 * n + i] + a[8 * n + i] * a[14 * n + i];
        let re2 = a[2 * n + i] * a[15 * n + i] - a[9 * n + i] * a[21 * n + i];
        let im2 = a[2 * n + i] * a[21 * n + i] + a[9 * n + i] * a[15 * n + i];
        let re3 = a[3 * n + i] * a[16 * n + i] - a[10 * n + i] * a[22 * n + i];
        let im3 = a[3 * n + i] * a[22 * n + i] + a[10 * n + i] * a[16 * n + i];
        let re4 = a[4 * n + i] * a[17 * n + i] - a[11 * n + i] * a[23 * n + i];
        let im4 = a[4 * n + i] * a[23 * n + i] + a[11 * n + i] * a[17 * n + i];
        let re5 = a[5 * n + i] * a[18 * n + i] - a[12 * n + i] * a[24 * n + i];
        let im5 = a[5 * n + i] * a[24 * n + i] + a[12 * n + i] * a[18 * n + i];
        let re6 = a[6 * n + i] * a[19 * n + i] - a[13 * n + i] * a[25 * n + i];
        let im6 = a[6 * n + i] * a[25 * n + i] + a[13 * n + i] * a[19 * n + i];
        let vsumr1 = re1 + re6;
        let vsumi1 = im1 + im6;
        let vdifr1 = re1 - re6;
        let vdifi1 = im1 - im6;
        let vsumr2 = re2 + re5;
        let vsumi2 = im2 + im5;
        let vdifr2 = re2 - re5;
        let vdifi2 = im2 - im5;
        let vsumr3 = re3 + re4;
        let vsumi3 = im3 + im4;
        let vdifr3 = re3 - re4;
        let vdifi3 = im3 - im4;
        let vr0 = re0 + vsumr1 + vsumr2 + vsumr3;
        let vi0 = im0 + vsumi1 + vsumi2 + vsumi3;
        let vr1 = re0
            + vsumr1 * (0.623489801859f32)
            + vdifi1 * (0.781831482468f32)
            + vsumr2 * (-0.222520933956f32)
            + vdifi2 * (0.974927912182f32)
            + vsumr3 * (-0.900968867902f32)
            + vdifi3 * (0.433883739118f32);
        let vi1 = im0
            + vsumi1 * (0.623489801859f32)
            + vdifr1 * (-0.781831482468f32)
            + vsumi2 * (-0.222520933956f32)
            + vdifr2 * (-0.974927912182f32)
            + vsumi3 * (-0.900968867902f32)
            + vdifr3 * (-0.433883739118f32);
        let vr2 = re0
            + vsumr1 * (-0.222520933956f32)
            + vdifi1 * (0.974927912182f32)
            + vsumr2 * (-0.900968867902f32)
            + vdifi2 * (-0.433883739118f32)
            + vsumr3 * (0.623489801859f32)
            + vdifi3 * (-0.781831482468f32);
        let vi2 = im0
            + vsumi1 * (-0.222520933956f32)
            + vdifr1 * (-0.974927912182f32)
            + vsumi2 * (-0.900968867902f32)
            + vdifr2 * (0.433883739118f32)
            + vsumi3 * (0.623489801859f32)
            + vdifr3 * (0.781831482468f32);
        let vr3 = re0
            + vsumr1 * (-0.900968867902f32)
            + vdifi1 * (0.433883739118f32)
            + vsumr2 * (0.623489801859f32)
            + vdifi2 * (-0.781831482468f32)
            + vsumr3 * (-0.222520933956f32)
            + vdifi3 * (0.974927912182f32);
        let vi3 = im0
            + vsumi1 * (-0.900968867902f32)
            + vdifr1 * (-0.433883739118f32)
            + vsumi2 * (0.623489801859f32)
            + vdifr2 * (0.781831482468f32)
            + vsumi3 * (-0.222520933956f32)
            + vdifr3 * (-0.974927912182f32);
        let vr4 = re0
            + vsumr1 * (-0.900968867902f32)
            + vdifi1 * (-0.433883739118f32)
            + vsumr2 * (0.623489801859f32)
            + vdifi2 * (0.781831482468f32)
            + vsumr3 * (-0.222520933956f32)
            + vdifi3 * (-0.974927912182f32);
        let vi4 = im0
            + vsumi1 * (-0.900968867902f32)
            + vdifr1 * (0.433883739118f32)
            + vsumi2 * (0.623489801859f32)
            + vdifr2 * (-0.781831482468f32)
            + vsumi3 * (-0.222520933956f32)
            + vdifr3 * (0.974927912182f32);
        let vr5 = re0
            + vsumr1 * (-0.222520933956f32)
            + vdifi1 * (-0.974927912182f32)
            + vsumr2 * (-0.900968867902f32)
            + vdifi2 * (0.433883739118f32)
            + vsumr3 * (0.623489801859f32)
            + vdifi3 * (0.781831482468f32);
        let vi5 = im0
            + vsumi1 * (-0.222520933956f32)
            + vdifr1 * (0.974927912182f32)
            + vsumi2 * (-0.900968867902f32)
            + vdifr2 * (-0.433883739118f32)
            + vsumi3 * (0.623489801859f32)
            + vdifr3 * (-0.781831482468f32);
        let vr6 = re0
            + vsumr1 * (0.623489801859f32)
            + vdifi1 * (-0.781831482468f32)
            + vsumr2 * (-0.222520933956f32)
            + vdifi2 * (-0.974927912182f32)
            + vsumr3 * (-0.900968867902f32)
            + vdifi3 * (-0.433883739118f32);
        let vi6 = im0
            + vsumi1 * (0.623489801859f32)
            + vdifr1 * (0.781831482468f32)
            + vsumi2 * (-0.222520933956f32)
            + vdifr2 * (0.974927912182f32)
            + vsumi3 * (-0.900968867902f32)
            + vdifr3 * (0.433883739118f32);
        d[i] = vr0;
        d[7 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[8 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[9 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[10 * n + i] = vi3;
        d[4 * n + i] = vr4;
        d[11 * n + i] = vi4;
        d[5 * n + i] = vr5;
        d[12 * n + i] = vi5;
        d[6 * n + i] = vr6;
        d[13 * n + i] = vi6;
    }
}

fn middle_butterfly_8(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[8 * n + i];
        let re1 = a[1 * n + i] * a[16 * n + i] - a[9 * n + i] * a[23 * n + i];
        let im1 = a[1 * n + i] * a[23 * n + i] + a[9 * n + i] * a[16 * n + i];
        let re2 = a[2 * n + i] * a[17 * n + i] - a[10 * n + i] * a[24 * n + i];
        let im2 = a[2 * n + i] * a[24 * n + i] + a[10 * n + i] * a[17 * n + i];
        let re3 = a[3 * n + i] * a[18 * n + i] - a[11 * n + i] * a[25 * n + i];
        let im3 = a[3 * n + i] * a[25 * n + i] + a[11 * n + i] * a[18 * n + i];
        let re4 = a[4 * n + i] * a[19 * n + i] - a[12 * n + i] * a[26 * n + i];
        let im4 = a[4 * n + i] * a[26 * n + i] + a[12 * n + i] * a[19 * n + i];
        let re5 = a[5 * n + i] * a[20 * n + i] - a[13 * n + i] * a[27 * n + i];
        let im5 = a[5 * n + i] * a[27 * n + i] + a[13 * n + i] * a[20 * n + i];
        let re6 = a[6 * n + i] * a[21 * n + i] - a[14 * n + i] * a[28 * n + i];
        let im6 = a[6 * n + i] * a[28 * n + i] + a[14 * n + i] * a[21 * n + i];
        let re7 = a[7 * n + i] * a[22 * n + i] - a[15 * n + i] * a[29 * n + i];
        let im7 = a[7 * n + i] * a[29 * n + i] + a[15 * n + i] * a[22 * n + i];
        let veetr0 = re4;
        let veeti0 = im4;
        let veer0 = re0 + veetr0;
        let veei0 = im0 + veeti0;
        let veer1 = re0 - veetr0;
        let veei1 = im0 - veeti0;
        let veotr0 = re6;
        let veoti0 = im6;
        let veor0 = re2 + veotr0;
        let veoi0 = im2 + veoti0;
        let veor1 = re2 - veotr0;
        let veoi1 = im2 - veoti0;
        let vetr0 = veor0;
        let veti0 = veoi0;
        let vetr1 = veoi1;
        let veti1 = -veor1;
        let ver0 = veer0 + vetr0;
        let vei0 = veei0 + veti0;
        let ver1 = veer1 + vetr1;
        let vei1 = veei1 + veti1;
        let ver2 = veer0 - vetr0;
        let vei2 = veei0 - veti0;
        let ver3 = veer1 - vetr1;
        let vei3 = veei1 - veti1;
        let voetr0 = re5;
        let voeti0 = im5;
        let voer0 = re1 + voetr0;
        let voei0 = im1 + voeti0;
        let voer1 = re1 - voetr0;
        let voei1 = im1 - voeti0;
        let vootr0 = re7;
        let vooti0 = im7;
        let voor0 = re3 + vootr0;
        let vooi0 = im3 + vooti0;
        let voor1 = re3 - vootr0;
        let vooi1 = im3 - vooti0;
        let votr0 = voor0;
        let voti0 = vooi0;
        let votr1 = vooi1;
        let voti1 = -voor1;
        let vor0 = voer0 + votr0;
        let voi0 = voei0 + voti0;
        let vor1 = voer1 + votr1;
        let voi1 = voei1 + voti1;
        let vor2 = voer0 - votr0;
        let voi2 = voei0 - voti0;
        let vor3 = voer1 - votr1;
        let voi3 = voei1 - voti1;
        let vtr0 = vor0;
        let vti0 = voi0;
        let vtr1 = vor1 * (0.707106781187f32) + voi1 * (0.707106781187f32);
        let vti1 = vor1 * (-0.707106781187f32) + voi1 * (0.707106781187f32);
        let vtr2 = voi2;
        let vti2 = -vor2;
        let vtr3 = vor3 * (-0.707106781187f32) + voi3 * (0.707106781187f32);
        let vti3 = vor3 * (-0.707106781187f32) + voi3 * (-0.707106781187f32);
        let vr0 = ver0 + vtr0;
        let vi0 = vei0 + vti0;
        let vr1 = ver1 + vtr1;
        let vi1 = vei1 + vti1;
        let vr2 = ver2 + vtr2;
        let vi2 = vei2 + vti2;
        let vr3 = ver3 + vtr3;
        let vi3 = vei3 + vti3;
        let vr4 = ver0 - vtr0;
        let vi4 = vei0 - vti0;
        let vr5 = ver1 - vtr1;
        let vi5 = vei1 - vti1;
        let vr6 = ver2 - vtr2;
        let vi6 = vei2 - vti2;
        let vr7 = ver3 - vtr3;
        let vi7 = vei3 - vti3;
        d[i] = vr0;
        d[8 * n + i] = vi0;
        d[1 * n + i] = vr1;
        d[9 * n + i] = vi1;
        d[2 * n + i] = vr2;
        d[10 * n + i] = vi2;
        d[3 * n + i] = vr3;
        d[11 * n + i] = vi3;
        d[4 * n + i] = vr4;
        d[12 * n + i] = vi4;
        d[5 * n + i] = vr5;
        d[13 * n + i] = vi5;
        d[6 * n + i] = vr6;
        d[14 * n + i] = vi6;
        d[7 * n + i] = vr7;
        d[15 * n + i] = vi7;
    }
}

fn last_butterfly_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[4 * n + i];
        let re1 = a[1 * n + i] * a[8 * n + i] - a[5 * n + i] * a[11 * n + i];
        let im1 = a[1 * n + i] * a[11 * n + i] + a[5 * n + i] * a[8 * n + i];
        let re2 = a[2 * n + i] * a[9 * n + i] - a[6 * n + i] * a[12 * n + i];
        let im2 = a[2 * n + i] * a[12 * n + i] + a[6 * n + i] * a[9 * n + i];
        let re3 = a[3 * n + i] * a[10 * n + i] - a[7 * n + i] * a[13 * n + i];
        let im3 = a[3 * n + i] * a[13 * n + i] + a[7 * n + i] * a[10 * n + i];
        let vetr0 = re2;
        let veti0 = im2;
        let ver0 = re0 + vetr0;
        let vei0 = im0 + veti0;
        let ver1 = re0 - vetr0;
        let vei1 = im0 - veti0;
        let votr0 = re3;
        let voti0 = im3;
        let vor0 = re1 + votr0;
        let voi0 = im1 + voti0;
        let vor1 = re1 - votr0;
        let voi1 = im1 - voti0;
        let vtr0 = vor0;
        let vti0 = voi0;
        let vtr1 = voi1;
        let vti1 = -vor1;
        let vr0 = ver0 + vtr0;
        let vi0 = vei0 + vti0;
        let vr1 = ver1 + vtr1;
        let vi1 = vei1 + vti1;
        let vr2 = ver0 - vtr0;
        let vi2 = vei0 - vti0;
        let vr3 = ver1 - vtr1;
        let vi3 = vei1 - vti1;
        d[i * 8] = vr0 * 0.125f32;
        d[i * 8 + 1] = vi0 * 0.125f32;
        d[i * 8 + 2] = vr1 * 0.125f32;
        d[i * 8 + 3] = vi1 * 0.125f32;
        d[i * 8 + 4] = vr2 * 0.125f32;
        d[i * 8 + 5] = vi2 * 0.125f32;
        d[i * 8 + 6] = vr3 * 0.125f32;
        d[i * 8 + 7] = vi3 * 0.125f32;
    }
}

fn last_butterfly_8(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let re0 = a[i];
        let im0 = a[8 * n + i];
        let re1 = a[1 * n + i] * a[16 * n + i] - a[9 * n + i] * a[23 * n + i];
        let im1 = a[1 * n + i] * a[23 * n + i] + a[9 * n + i] * a[16 * n + i];
        let re2 = a[2 * n + i] * a[17 * n + i] - a[10 * n + i] * a[24 * n + i];
        let im2 = a[2 * n + i] * a[24 * n + i] + a[10 * n + i] * a[17 * n + i];
        let re3 = a[3 * n + i] * a[18 * n + i] - a[11 * n + i] * a[25 * n + i];
        let im3 = a[3 * n + i] * a[25 * n + i] + a[11 * n + i] * a[18 * n + i];
        let re4 = a[4 * n + i] * a[19 * n + i] - a[12 * n + i] * a[26 * n + i];
        let im4 = a[4 * n + i] * a[26 * n + i] + a[12 * n + i] * a[19 * n + i];
        let re5 = a[5 * n + i] * a[20 * n + i] - a[13 * n + i] * a[27 * n + i];
        let im5 = a[5 * n + i] * a[27 * n + i] + a[13 * n + i] * a[20 * n + i];
        let re6 = a[6 * n + i] * a[21 * n + i] - a[14 * n + i] * a[28 * n + i];
        let im6 = a[6 * n + i] * a[28 * n + i] + a[14 * n + i] * a[21 * n + i];
        let re7 = a[7 * n + i] * a[22 * n + i] - a[15 * n + i] * a[29 * n + i];
        let im7 = a[7 * n + i] * a[29 * n + i] + a[15 * n + i] * a[22 * n + i];
        let veetr0 = re4;
        let veeti0 = im4;
        let veer0 = re0 + veetr0;
        let veei0 = im0 + veeti0;
        let veer1 = re0 - veetr0;
        let veei1 = im0 - veeti0;
        let veotr0 = re6;
        let veoti0 = im6;
        let veor0 = re2 + veotr0;
        let veoi0 = im2 + veoti0;
        let veor1 = re2 - veotr0;
        let veoi1 = im2 - veoti0;
        let vetr0 = veor0;
        let veti0 = veoi0;
        let vetr1 = veoi1;
        let veti1 = -veor1;
        let ver0 = veer0 + vetr0;
        let vei0 = veei0 + veti0;
        let ver1 = veer1 + vetr1;
        let vei1 = veei1 + veti1;
        let ver2 = veer0 - vetr0;
        let vei2 = veei0 - veti0;
        let ver3 = veer1 - vetr1;
        let vei3 = veei1 - veti1;
        let voetr0 = re5;
        let voeti0 = im5;
        let voer0 = re1 + voetr0;
        let voei0 = im1 + voeti0;
        let voer1 = re1 - voetr0;
        let voei1 = im1 - voeti0;
        let vootr0 = re7;
        let vooti0 = im7;
        let voor0 = re3 + vootr0;
        let vooi0 = im3 + vooti0;
        let voor1 = re3 - vootr0;
        let vooi1 = im3 - vooti0;
        let votr0 = voor0;
        let voti0 = vooi0;
        let votr1 = vooi1;
        let voti1 = -voor1;
        let vor0 = voer0 + votr0;
        let voi0 = voei0 + voti0;
        let vor1 = voer1 + votr1;
        let voi1 = voei1 + voti1;
        let vor2 = voer0 - votr0;
        let voi2 = voei0 - voti0;
        let vor3 = voer1 - votr1;
        let voi3 = voei1 - voti1;
        let vtr0 = vor0;
        let vti0 = voi0;
        let vtr1 = vor1 * (0.707106781187f32) + voi1 * (0.707106781187f32);
        let vti1 = vor1 * (-0.707106781187f32) + voi1 * (0.707106781187f32);
        let vtr2 = voi2;
        let vti2 = -vor2;
        let vtr3 = vor3 * (-0.707106781187f32) + voi3 * (0.707106781187f32);
        let vti3 = vor3 * (-0.707106781187f32) + voi3 * (-0.707106781187f32);
        let vr0 = ver0 + vtr0;
        let vi0 = vei0 + vti0;
        let vr1 = ver1 + vtr1;
        let vi1 = vei1 + vti1;
        let vr2 = ver2 + vtr2;
        let vi2 = vei2 + vti2;
        let vr3 = ver3 + vtr3;
        let vi3 = vei3 + vti3;
        let vr4 = ver0 - vtr0;
        let vi4 = vei0 - vti0;
        let vr5 = ver1 - vtr1;
        let vi5 = vei1 - vti1;
        let vr6 = ver2 - vtr2;
        let vi6 = vei2 - vti2;
        let vr7 = ver3 - vtr3;
        let vi7 = vei3 - vti3;
        d[i * 16] = vr0 * 0.125f32;
        d[i * 16 + 1] = vi0 * 0.125f32;
        d[i * 16 + 2] = vr1 * 0.125f32;
        d[i * 16 + 3] = vi1 * 0.125f32;
        d[i * 16 + 4] = vr2 * 0.125f32;
        d[i * 16 + 5] = vi2 * 0.125f32;
        d[i * 16 + 6] = vr3 * 0.125f32;
        d[i * 16 + 7] = vi3 * 0.125f32;
        d[i * 16 + 8] = vr4 * 0.125f32;
        d[i * 16 + 9] = vi4 * 0.125f32;
        d[i * 16 + 10] = vr5 * 0.125f32;
        d[i * 16 + 11] = vi5 * 0.125f32;
        d[i * 16 + 12] = vr6 * 0.125f32;
        d[i * 16 + 13] = vi6 * 0.125f32;
        d[i * 16 + 14] = vr7 * 0.125f32;
        d[i * 16 + 15] = vi7 * 0.125f32;
    }
}

fn forward_spectrum_mix(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let j = 2 * n - 1 - i;
        let c = a[4 * n + i];
        let s = a[5 * n + i];
        let x = (a[i] + a[j]) * 0.5f32;
        let y = (a[2 * n + i] - a[2 * n + j]) * 0.5f32;
        let u = (a[2 * n + i] + a[2 * n + j]) * 0.5f32;
        let v = (a[j] - a[i]) * 0.5f32;
        let p = c * u - s * v;
        let q = c * v + s * u;
        d[2 * i] = x + p;
        d[2 * i + 1] = y + q;
        d[2 * j] = x - p;
        d[2 * j + 1] = q - y;
    }
}

fn forward_cosine_mix(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let j = 2 * n - 1 - i;
        let c = a[4 * n + i];
        let s = a[5 * n + i];
        let x = (a[i] + a[j]) * 0.5f32;
        let y = (a[2 * n + i] - a[2 * n + j]) * 0.5f32;
        let u = (a[2 * n + i] + a[2 * n + j]) * 0.5f32;
        let v = (a[j] - a[i]) * 0.5f32;
        let p = c * u - s * v;
        let q = c * v + s * u;
        d[i] = (x + p) * a[6 * n + i] - (y + q) * a[8 * n + i];
        d[4 * n - 1 - i] = -((x + p) * a[8 * n + i] + (y + q) * a[6 * n + i]);
        d[j] = (x - p) * a[6 * n + j] - (q - y) * a[8 * n + j];
        d[4 * n - 1 - j] = -((x - p) * a[8 * n + j] + (q - y) * a[6 * n + j]);
    }
}

fn inverse_spectrum_mix(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let j = 2 * n - 1 - i;
        let c = a[4 * n + i];
        let s = a[5 * n + i];
        let x = a[2 * i];
        let y = a[2 * i + 1];
        let u = a[2 * j];
        let v = a[2 * j + 1];
        let real_part = c * (x - u) + s * (y + v);
        let imag_part = c * (y + v) - s * (x - u);
        d[2 * i] = x + u - imag_part;
        d[2 * i + 1] = y - v + real_part;
        d[2 * j] = x + u + imag_part;
        d[2 * j + 1] = real_part - (y - v);
    }
}

fn inverse_cosine_mix(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let j = 2 * n - 1 - i;
        let c = a[4 * n + i];
        let s = a[5 * n + i];
        let x = a[6 * n + i] * a[i] - a[8 * n + i] * a[4 * n - 1 - i];
        let y = -a[6 * n + i] * a[4 * n - 1 - i] - a[8 * n + i] * a[i];
        let u = a[6 * n + j] * a[j] - a[8 * n + j] * a[4 * n - 1 - j];
        let v = -a[6 * n + j] * a[4 * n - 1 - j] - a[8 * n + j] * a[j];
        let real_part = c * (x - u) + s * (y + v);
        let imag_part = c * (y + v) - s * (x - u);
        d[2 * i] = x + u - imag_part;
        d[2 * i + 1] = y - v + real_part;
        d[2 * j] = x + u + imag_part;
        d[2 * j + 1] = real_part - (y - v);
    }
}

fn unit_roots(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let theta =
            -6.283185307179586f64 * f64::from(real(as_word(i))) / f64::from(real(as_word(n)));
        d[i] = to_single(f64::cos(theta)) * a[n];
        d[n + i] = to_single(f64::sin(theta)) * a[n];
    }
}

fn lower_bound_search(a: &[u16], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        let key = a[n + i];
        let mut low = 0usize;
        let mut high = n;
        while low < high {
            let mid = low + (high - low) / 2;
            if a[mid] < key {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let found = low < n && a[low] == key;
        d[i] = if found { as_word(low) } else { !as_word(low) };
    }
}

fn member_search(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let key = a[n + i];
        let mut low = 0usize;
        let mut high = n;
        while low < high {
            let mid = low + (high - low) / 2;
            if a[mid] < key {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let found = low < n && a[low] == key;
        d[i] = if found { 1 } else { 0 };
    }
}

fn is_ordered(a: &[u16], d: &mut [u8], n: usize) {
    d[0] = 1;
    for i in 0usize..n - 1 {
        if a[i + 1] < a[i] {
            d[0] = 0;
            break;
        }
    }
}

fn key_length(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut length = 0u8;
        while a[i * 64 + index8(length)] != 34 {
            length += 1;
        }
        d[i] = length;
    }
}

fn match_key(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut same = true;
        let length = index8(a[n * 64 + i]);
        for j in 0usize..length {
            if a[64 * i + j] != a[64 * i + 32 + j] {
                same = false;
                break;
            }
        }
        d[i] = if same { 1 } else { 0 };
    }
}

fn broadcast_pixel(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i % 3];
    }
}

fn swap_outer_16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 3 + 2];
        d[i * 3 + 1] = a[i * 3 + 1];
        d[i * 3 + 2] = a[i * 3];
    }
}

fn swap_outer_32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i * 3 + 2];
        d[i * 3 + 1] = a[i * 3 + 1];
        d[i * 3 + 2] = a[i * 3];
    }
}

fn resize_gather_2(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[index32(u32::from(a[256 + i]) & 255)];
    }
}

fn resize_gather_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let j = 3 * index8(a[768 + i]);
        d[i * 3] = a[j];
        d[i * 3 + 1] = a[j + 1];
        d[i * 3 + 2] = a[j + 2];
    }
}

fn phase_degrees(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i] - 32768.0f32;
        let y = a[n + i] - 32768.0f32;
        let ax = f32::abs(x);
        let ay = f32::abs(y);
        let major = if ax >= ay { ax } else { ay };
        let minor = if ax >= ay { ay } else { ax };
        let t = minor / (major + 2.220446e-16f32);
        let square = t * t;
        let degrees = 57.29578f32;
        let approx = ((((-0.044326556f32 * degrees) * square + 0.15557866f32 * degrees) * square
            - 0.3258084f32 * degrees)
            * square
            + 0.99978787f32 * degrees)
            * t;
        let acute = if ax >= ay { approx } else { 90.0f32 - approx };
        let half = if x < 0.0f32 { 180.0f32 - acute } else { acute };
        d[i] = if y < 0.0f32 { 360.0f32 - half } else { half };
    }
}

fn radius_angle(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = a[i] - 32768.0f32;
        let y = a[n + i] - 32768.0f32;
        let ax = f32::abs(x);
        let ay = f32::abs(y);
        let major = if ax >= ay { ax } else { ay };
        let minor = if ax >= ay { ay } else { ax };
        let t = minor / (major + 2.220446e-16f32);
        let square = t * t;
        let degrees = 57.29578f32;
        let approx = ((((-0.044326556f32 * degrees) * square + 0.15557866f32 * degrees) * square
            - 0.3258084f32 * degrees)
            * square
            + 0.99978787f32 * degrees)
            * t;
        let acute = if ax >= ay { approx } else { 90.0f32 - approx };
        let half = if x < 0.0f32 { 180.0f32 - acute } else { acute };
        d[i] = if y < 0.0f32 { 360.0f32 - half } else { half };
        d[n + i] = f32::sqrt(x * x + y * y);
    }
}

fn sine_cosine(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let angle = f64::from(a[i]) / 8192.0f64;
        let r = 1.0f32;
        d[i] = to_single(f64::cos(angle)) * r;
        d[n + i] = to_single(f64::sin(angle)) * r;
    }
}

fn cartesian(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let angle = f64::from(a[i]) / 8192.0f64;
        let r = a[n + i];
        d[i] = to_single(f64::cos(angle)) * r;
        d[n + i] = to_single(f64::sin(angle)) * r;
    }
}

fn sanitize_half(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let v = a[i];
        d[i] = if (v & 32767) > 31744 { 0 } else { v };
    }
}

fn all_finite_half_1(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i] & 32767) >= 31744 { 0 } else { 255 };
    }
}

fn all_finite_half_2(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 2] & 32767) >= 31744 || (a[i * 2 + 1] & 32767) >= 31744 {
            0
        } else {
            255
        };
    }
}

fn all_finite_half_3(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 3] & 32767) >= 31744
            || (a[i * 3 + 1] & 32767) >= 31744
            || (a[i * 3 + 2] & 32767) >= 31744
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_half_4(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 4] & 32767) >= 31744
            || (a[i * 4 + 1] & 32767) >= 31744
            || (a[i * 4 + 2] & 32767) >= 31744
            || (a[i * 4 + 3] & 32767) >= 31744
        {
            0
        } else {
            255
        };
    }
}

fn sanitize_bfloat(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let v = a[i];
        d[i] = if (v & 32767) > 32640 { 0 } else { v };
    }
}

fn all_finite_bfloat_1(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i] & 32767) >= 32640 { 0 } else { 255 };
    }
}

fn all_finite_bfloat_2(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 2] & 32767) >= 32640 || (a[i * 2 + 1] & 32767) >= 32640 {
            0
        } else {
            255
        };
    }
}

fn all_finite_bfloat_3(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 3] & 32767) >= 32640
            || (a[i * 3 + 1] & 32767) >= 32640
            || (a[i * 3 + 2] & 32767) >= 32640
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_bfloat_4(a: &[u16], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 4] & 32767) >= 32640
            || (a[i * 4 + 1] & 32767) >= 32640
            || (a[i * 4 + 2] & 32767) >= 32640
            || (a[i * 4 + 3] & 32767) >= 32640
        {
            0
        } else {
            255
        };
    }
}

fn sanitize_tiny(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let v = a[i];
        d[i] = if (v & 127) == 127 { 0 } else { v };
    }
}

fn all_finite_tiny_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i] & 127) == 127 { 0 } else { 255 };
    }
}

fn all_finite_tiny_2(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 2] & 127) == 127 || (a[i * 2 + 1] & 127) == 127 {
            0
        } else {
            255
        };
    }
}

fn all_finite_tiny_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 3] & 127) == 127
            || (a[i * 3 + 1] & 127) == 127
            || (a[i * 3 + 2] & 127) == 127
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_tiny_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 4] & 127) == 127
            || (a[i * 4 + 1] & 127) == 127
            || (a[i * 4 + 2] & 127) == 127
            || (a[i * 4 + 3] & 127) == 127
        {
            0
        } else {
            255
        };
    }
}

fn sanitize_tiny_unsigned_zero(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let v = a[i];
        d[i] = if (v & 255) == 128 { 0 } else { v };
    }
}

fn all_finite_tiny_unsigned_zero_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i] & 255) == 128 { 0 } else { 255 };
    }
}

fn all_finite_tiny_unsigned_zero_2(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 2] & 255) == 128 || (a[i * 2 + 1] & 255) == 128 {
            0
        } else {
            255
        };
    }
}

fn all_finite_tiny_unsigned_zero_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 3] & 255) == 128
            || (a[i * 3 + 1] & 255) == 128
            || (a[i * 3 + 2] & 255) == 128
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_tiny_unsigned_zero_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 4] & 255) == 128
            || (a[i * 4 + 1] & 255) == 128
            || (a[i * 4 + 2] & 255) == 128
            || (a[i * 4 + 3] & 255) == 128
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_single_2(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 2] & 2147483647) >= 2139095040 || (a[i * 2 + 1] & 2147483647) >= 2139095040
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_single_3(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 3] & 2147483647) >= 2139095040
            || (a[i * 3 + 1] & 2147483647) >= 2139095040
            || (a[i * 3 + 2] & 2147483647) >= 2139095040
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_single_4(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 4] & 2147483647) >= 2139095040
            || (a[i * 4 + 1] & 2147483647) >= 2139095040
            || (a[i * 4 + 2] & 2147483647) >= 2139095040
            || (a[i * 4 + 3] & 2147483647) >= 2139095040
        {
            0
        } else {
            255
        };
    }
}

fn sanitize_double(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        let v = a[i];
        d[i] = if (v & 9223372036854775807) > 9218868437227405312 {
            0
        } else {
            v
        };
    }
}

fn all_finite_double_1(a: &[u64], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i] & 9223372036854775807) >= 9218868437227405312 {
            0
        } else {
            255
        };
    }
}

fn all_finite_double_2(a: &[u64], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 2] & 9223372036854775807) >= 9218868437227405312
            || (a[i * 2 + 1] & 9223372036854775807) >= 9218868437227405312
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_double_3(a: &[u64], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 3] & 9223372036854775807) >= 9218868437227405312
            || (a[i * 3 + 1] & 9223372036854775807) >= 9218868437227405312
            || (a[i * 3 + 2] & 9223372036854775807) >= 9218868437227405312
        {
            0
        } else {
            255
        };
    }
}

fn all_finite_double_4(a: &[u64], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if (a[i * 4] & 9223372036854775807) >= 9218868437227405312
            || (a[i * 4 + 1] & 9223372036854775807) >= 9218868437227405312
            || (a[i * 4 + 2] & 9223372036854775807) >= 9218868437227405312
            || (a[i * 4 + 3] & 9223372036854775807) >= 9218868437227405312
        {
            0
        } else {
            255
        };
    }
}

fn linear_to_lab(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let r = a[i * 3];
        let g = a[i * 3 + 1];
        let b = a[i * 3 + 2];
        let x = r * 0.412453f32 + g * 0.35758f32 + b * 0.180423f32;
        let y = r * 0.212671f32 + g * 0.71516f32 + b * 0.072169f32;
        let z = r * 0.019334f32 + g * 0.119193f32 + b * 0.950227f32;
        let tx = x / 0.950456f32;
        let fx = if tx > 0.008856452f32 {
            to_single(f64::cbrt(f64::from(tx)))
        } else {
            7.787037f32 * tx + 0.13793103f32
        };
        let ty = y;
        let fy = if ty > 0.008856452f32 {
            to_single(f64::cbrt(f64::from(ty)))
        } else {
            7.787037f32 * ty + 0.13793103f32
        };
        let tz = z / 1.088754f32;
        let fz = if tz > 0.008856452f32 {
            to_single(f64::cbrt(f64::from(tz)))
        } else {
            7.787037f32 * tz + 0.13793103f32
        };
        let lightness = 116.0f32 * fy - 16.0f32;
        d[3 * i] = lightness;
        d[3 * i + 1] = 500.0f32 * (fx - fy);
        d[3 * i + 2] = 200.0f32 * (fy - fz);
    }
}

fn lab_to_linear(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let light = a[3 * i];
        let p = a[3 * i + 1];
        let q = a[3 * i + 2];
        let fy = (light + 16.0f32) / 116.0f32;
        let y = if light > 8.0f32 {
            fy * fy * fy
        } else {
            light / 903.2963f32
        };
        let fx = fy + p / 500.0f32;
        let fz = fy - q / 200.0f32;
        let tx = if fx > 0.20689655f32 {
            fx * fx * fx
        } else {
            (fx - 0.13793103f32) / 7.787037f32
        };
        let tz = if fz > 0.20689655f32 {
            fz * fz * fz
        } else {
            (fz - 0.13793103f32) / 7.787037f32
        };
        let x = 0.950456f32 * tx;
        let z = 1.088754f32 * tz;
        let r = x * 3.240479f32 - y * 1.53715f32 - z * 0.498535f32;
        let g = y * 1.875991f32 - x * 0.969256f32 + z * 0.041556f32;
        let b = x * 0.055648f32 - y * 0.204043f32 + z * 1.057311f32;
        d[i * 3] = if r < 0.0f32 {
            0.0f32
        } else if r > 1.0f32 {
            1.0f32
        } else {
            r
        };
        d[i * 3 + 1] = if g < 0.0f32 {
            0.0f32
        } else if g > 1.0f32 {
            1.0f32
        } else {
            g
        };
        d[i * 3 + 2] = if b < 0.0f32 {
            0.0f32
        } else if b > 1.0f32 {
            1.0f32
        } else {
            b
        };
    }
}

fn linear_to_luv(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let r = a[i * 3];
        let g = a[i * 3 + 1];
        let b = a[i * 3 + 2];
        let x = r * 0.412453f32 + g * 0.35758f32 + b * 0.180423f32;
        let y = r * 0.212671f32 + g * 0.71516f32 + b * 0.072169f32;
        let z = r * 0.019334f32 + g * 0.119193f32 + b * 0.950227f32;
        let ty = y;
        let fy = if ty > 0.008856452f32 {
            to_single(f64::cbrt(f64::from(ty)))
        } else {
            7.787037f32 * ty + 0.13793103f32
        };
        let lightness = 116.0f32 * fy - 16.0f32;
        d[3 * i] = lightness;
        let norm = x + 15.0f32 * y + 3.0f32 * z;
        let denom = if norm > 0.00000011920929f32 {
            norm
        } else {
            0.00000011920929f32
        };
        d[3 * i + 1] = 13.0f32 * lightness * (4.0f32 * x / denom - 0.19783983f32);
        d[3 * i + 2] = 13.0f32 * lightness * (9.0f32 * y / denom - 0.4683363f32);
    }
}

fn luv_to_linear(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let light = a[3 * i];
        let p = a[3 * i + 1];
        let q = a[3 * i + 2];
        let fy = (light + 16.0f32) / 116.0f32;
        let y = if light > 8.0f32 {
            fy * fy * fy
        } else {
            light / 903.2963f32
        };
        let u = p / (13.0f32 * light) + 0.19783983f32;
        let v = q / (13.0f32 * light) + 0.4683363f32;
        let x = 2.25f32 * y * u / v;
        let z = y * (12.0f32 - 3.0f32 * u - 20.0f32 * v) / (4.0f32 * v);
        let r = x * 3.240479f32 - y * 1.53715f32 - z * 0.498535f32;
        let g = y * 1.875991f32 - x * 0.969256f32 + z * 0.041556f32;
        let b = x * 0.055648f32 - y * 0.204043f32 + z * 1.057311f32;
        d[i * 3] = if r < 0.0f32 {
            0.0f32
        } else if r > 1.0f32 {
            1.0f32
        } else {
            r
        };
        d[i * 3 + 1] = if g < 0.0f32 {
            0.0f32
        } else if g > 1.0f32 {
            1.0f32
        } else {
            g
        };
        d[i * 3 + 2] = if b < 0.0f32 {
            0.0f32
        } else if b > 1.0f32 {
            1.0f32
        } else {
            b
        };
    }
}

fn error_function(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let x = f64::from(a[i]) / 32768.0f64 - 1.0f64;
        let mut term = x;
        let mut sum = x;
        for j in 0usize..19 {
            let order = f64::from(real(as_word(j + 1)));
            term = -term * x * x / order;
            sum += term / (2.0f64 * order + 1.0f64);
        }
        d[i] = to_single(1.1283791670955126f64 * sum);
    }
}

fn mosaic_gradients(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let p11 = signed(u32::from(a[1 * (n + 4) + i + 1]));
        let p12 = signed(u32::from(a[1 * (n + 4) + i + 2]));
        let p13 = signed(u32::from(a[1 * (n + 4) + i + 3]));
        let p21 = signed(u32::from(a[2 * (n + 4) + i + 1]));
        let p23 = signed(u32::from(a[2 * (n + 4) + i + 3]));
        let p31 = signed(u32::from(a[3 * (n + 4) + i + 1]));
        let p32 = signed(u32::from(a[3 * (n + 4) + i + 2]));
        let p33 = signed(u32::from(a[3 * (n + 4) + i + 3]));
        d[i] = word16(i32::abs(p11 - p31) + 2 * i32::abs(p12 - p32) + i32::abs(p13 - p33));
        d[1 * n + i] = word16(i32::abs(p11 - p13) + 2 * i32::abs(p21 - p23) + i32::abs(p31 - p33));
        d[2 * n + i] = word16(2 * i32::abs(p13 - p31));
        d[3 * n + i] = word16(2 * i32::abs(p11 - p33));
        d[4 * n + i] = word16(2 * i32::abs(p13 - p31) + i32::abs(p12 - p21) + i32::abs(p32 - p23));
        d[5 * n + i] = word16(2 * i32::abs(p11 - p33) + i32::abs(p12 - p23) + i32::abs(p32 - p21));
        d[6 * n + i] = word16((p23 + p21 + p12 + p32) >> 1);
    }
}

fn adaptive_red(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p00 = signed(u32::from(a[i]));
        let p01 = signed(u32::from(a[i + 1]));
        let p02 = signed(u32::from(a[i + 2]));
        let p03 = signed(u32::from(a[i + 3]));
        let p04 = signed(u32::from(a[i + 4]));
        let p10 = signed(u32::from(a[1 * (n + 4) + i]));
        let p11 = signed(u32::from(a[1 * (n + 4) + i + 1]));
        let p12 = signed(u32::from(a[1 * (n + 4) + i + 2]));
        let p13 = signed(u32::from(a[1 * (n + 4) + i + 3]));
        let p14 = signed(u32::from(a[1 * (n + 4) + i + 4]));
        let p20 = signed(u32::from(a[2 * (n + 4) + i]));
        let p21 = signed(u32::from(a[2 * (n + 4) + i + 1]));
        let p22 = signed(u32::from(a[2 * (n + 4) + i + 2]));
        let p23 = signed(u32::from(a[2 * (n + 4) + i + 3]));
        let p24 = signed(u32::from(a[2 * (n + 4) + i + 4]));
        let p30 = signed(u32::from(a[3 * (n + 4) + i]));
        let p31 = signed(u32::from(a[3 * (n + 4) + i + 1]));
        let p32 = signed(u32::from(a[3 * (n + 4) + i + 2]));
        let p33 = signed(u32::from(a[3 * (n + 4) + i + 3]));
        let p34 = signed(u32::from(a[3 * (n + 4) + i + 4]));
        let p40 = signed(u32::from(a[4 * (n + 4) + i]));
        let p41 = signed(u32::from(a[4 * (n + 4) + i + 1]));
        let p42 = signed(u32::from(a[4 * (n + 4) + i + 2]));
        let p43 = signed(u32::from(a[4 * (n + 4) + i + 3]));
        let p44 = signed(u32::from(a[4 * (n + 4) + i + 4]));
        let g0 = i32::abs(p11 - p13)
            + 2 * i32::abs(p21 - p23)
            + i32::abs(p31 - p33)
            + i32::abs(p12 - p14)
            + 2 * i32::abs(p22 - p24)
            + i32::abs(p32 - p34);
        let mut low = g0;
        let mut high = g0;
        let g1 = i32::abs(p33 - p31)
            + 2 * i32::abs(p23 - p21)
            + i32::abs(p13 - p11)
            + i32::abs(p32 - p30)
            + 2 * i32::abs(p22 - p20)
            + i32::abs(p12 - p10);
        if g1 < low {
            low = g1;
        }
        if g1 > high {
            high = g1;
        }
        let g2 = i32::abs(p11 - p31)
            + 2 * i32::abs(p12 - p32)
            + i32::abs(p13 - p33)
            + i32::abs(p21 - p41)
            + 2 * i32::abs(p22 - p42)
            + i32::abs(p23 - p43);
        if g2 < low {
            low = g2;
        }
        if g2 > high {
            high = g2;
        }
        let g3 = i32::abs(p33 - p13)
            + 2 * i32::abs(p32 - p12)
            + i32::abs(p31 - p11)
            + i32::abs(p23 - p03)
            + 2 * i32::abs(p22 - p02)
            + i32::abs(p21 - p01);
        if g3 < low {
            low = g3;
        }
        if g3 > high {
            high = g3;
        }
        let g4 = 2 * i32::abs(p11 - p33)
            + i32::abs(p12 - p23)
            + i32::abs(p32 - p21)
            + 2 * i32::abs(p22 - p44)
            + i32::abs(p23 - p34)
            + i32::abs(p43 - p32);
        if g4 < low {
            low = g4;
        }
        if g4 > high {
            high = g4;
        }
        let g5 = 2 * i32::abs(p13 - p31)
            + i32::abs(p12 - p21)
            + i32::abs(p32 - p23)
            + 2 * i32::abs(p22 - p40)
            + i32::abs(p21 - p30)
            + i32::abs(p41 - p32);
        if g5 < low {
            low = g5;
        }
        if g5 > high {
            high = g5;
        }
        let g6 = 2 * i32::abs(p31 - p13)
            + i32::abs(p32 - p23)
            + i32::abs(p12 - p21)
            + 2 * i32::abs(p22 - p04)
            + i32::abs(p23 - p14)
            + i32::abs(p03 - p12);
        if g6 < low {
            low = g6;
        }
        if g6 > high {
            high = g6;
        }
        let g7 = 2 * i32::abs(p33 - p11)
            + i32::abs(p32 - p21)
            + i32::abs(p12 - p23)
            + 2 * i32::abs(p22 - p00)
            + i32::abs(p21 - p10)
            + i32::abs(p01 - p12);
        if g7 < low {
            low = g7;
        }
        if g7 > high {
            high = g7;
        }
        let limit = low + (if high < 2 { 1 } else { high / 2 });
        let mut accepted = 0i32;
        let mut r = 0i32;
        let mut g = 0i32;
        let mut b = 0i32;
        if g0 < limit {
            accepted += 1;
            r += p24 + p22;
            g += 2 * p23;
            b += p33 + p13;
        }
        if g1 < limit {
            accepted += 1;
            r += p20 + p22;
            g += 2 * p21;
            b += p11 + p31;
        }
        if g2 < limit {
            accepted += 1;
            r += p42 + p22;
            g += 2 * p32;
            b += p33 + p31;
        }
        if g3 < limit {
            accepted += 1;
            r += p02 + p22;
            g += 2 * p12;
            b += p11 + p13;
        }
        if g4 < limit {
            accepted += 1;
            r += p44 + p22;
            g += (p34 + p32 + p23 + p43) >> 1;
            b += 2 * p33;
        }
        if g5 < limit {
            accepted += 1;
            r += p40 + p22;
            g += (p32 + p30 + p21 + p41) >> 1;
            b += 2 * p31;
        }
        if g6 < limit {
            accepted += 1;
            r += p04 + p22;
            g += (p14 + p12 + p03 + p23) >> 1;
            b += 2 * p13;
        }
        if g7 < limit {
            accepted += 1;
            r += p00 + p22;
            g += (p12 + p10 + p01 + p21) >> 1;
            b += 2 * p11;
        }
        let scale = if accepted == 7 {
            0.0714286f32
        } else {
            0.5f32 / as_float(accepted)
        };
        d[3 * i] = byte(p22 + integer(f32::round_ties_even(as_float(b - r) * scale)));
        d[3 * i + 1] = byte(p22 + integer(f32::round_ties_even(as_float(g - r) * scale)));
        d[3 * i + 2] = byte(p22);
    }
}

fn adaptive_green(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let p00 = signed(u32::from(a[i]));
        let p01 = signed(u32::from(a[i + 1]));
        let p02 = signed(u32::from(a[i + 2]));
        let p03 = signed(u32::from(a[i + 3]));
        let p04 = signed(u32::from(a[i + 4]));
        let p10 = signed(u32::from(a[1 * (n + 4) + i]));
        let p11 = signed(u32::from(a[1 * (n + 4) + i + 1]));
        let p12 = signed(u32::from(a[1 * (n + 4) + i + 2]));
        let p13 = signed(u32::from(a[1 * (n + 4) + i + 3]));
        let p14 = signed(u32::from(a[1 * (n + 4) + i + 4]));
        let p20 = signed(u32::from(a[2 * (n + 4) + i]));
        let p21 = signed(u32::from(a[2 * (n + 4) + i + 1]));
        let p22 = signed(u32::from(a[2 * (n + 4) + i + 2]));
        let p23 = signed(u32::from(a[2 * (n + 4) + i + 3]));
        let p24 = signed(u32::from(a[2 * (n + 4) + i + 4]));
        let p30 = signed(u32::from(a[3 * (n + 4) + i]));
        let p31 = signed(u32::from(a[3 * (n + 4) + i + 1]));
        let p32 = signed(u32::from(a[3 * (n + 4) + i + 2]));
        let p33 = signed(u32::from(a[3 * (n + 4) + i + 3]));
        let p34 = signed(u32::from(a[3 * (n + 4) + i + 4]));
        let p40 = signed(u32::from(a[4 * (n + 4) + i]));
        let p41 = signed(u32::from(a[4 * (n + 4) + i + 1]));
        let p42 = signed(u32::from(a[4 * (n + 4) + i + 2]));
        let p43 = signed(u32::from(a[4 * (n + 4) + i + 3]));
        let p44 = signed(u32::from(a[4 * (n + 4) + i + 4]));
        let g0 = i32::abs(p11 - p13)
            + 2 * i32::abs(p21 - p23)
            + i32::abs(p31 - p33)
            + i32::abs(p12 - p14)
            + 2 * i32::abs(p22 - p24)
            + i32::abs(p32 - p34);
        let mut low = g0;
        let mut high = g0;
        let g1 = i32::abs(p33 - p31)
            + 2 * i32::abs(p23 - p21)
            + i32::abs(p13 - p11)
            + i32::abs(p32 - p30)
            + 2 * i32::abs(p22 - p20)
            + i32::abs(p12 - p10);
        if g1 < low {
            low = g1;
        }
        if g1 > high {
            high = g1;
        }
        let g2 = i32::abs(p11 - p31)
            + 2 * i32::abs(p12 - p32)
            + i32::abs(p13 - p33)
            + i32::abs(p21 - p41)
            + 2 * i32::abs(p22 - p42)
            + i32::abs(p23 - p43);
        if g2 < low {
            low = g2;
        }
        if g2 > high {
            high = g2;
        }
        let g3 = i32::abs(p33 - p13)
            + 2 * i32::abs(p32 - p12)
            + i32::abs(p31 - p11)
            + i32::abs(p23 - p03)
            + 2 * i32::abs(p22 - p02)
            + i32::abs(p21 - p01);
        if g3 < low {
            low = g3;
        }
        if g3 > high {
            high = g3;
        }
        let g4 = 2 * i32::abs(p11 - p33)
            + 2 * i32::abs(p22 - p44)
            + 2 * i32::abs(p21 - p43)
            + 2 * i32::abs(p12 - p34);
        if g4 < low {
            low = g4;
        }
        if g4 > high {
            high = g4;
        }
        let g5 = 2 * i32::abs(p13 - p31)
            + 2 * i32::abs(p22 - p40)
            + 2 * i32::abs(p23 - p41)
            + 2 * i32::abs(p12 - p30);
        if g5 < low {
            low = g5;
        }
        if g5 > high {
            high = g5;
        }
        let g6 = 2 * i32::abs(p31 - p13)
            + 2 * i32::abs(p22 - p04)
            + 2 * i32::abs(p21 - p03)
            + 2 * i32::abs(p32 - p14);
        if g6 < low {
            low = g6;
        }
        if g6 > high {
            high = g6;
        }
        let g7 = 2 * i32::abs(p33 - p11)
            + 2 * i32::abs(p22 - p00)
            + 2 * i32::abs(p23 - p01)
            + 2 * i32::abs(p32 - p10);
        if g7 < low {
            low = g7;
        }
        if g7 > high {
            high = g7;
        }
        let limit = low + (if high < 2 { 1 } else { high / 2 });
        let mut accepted = 0i32;
        let mut r = 0i32;
        let mut g = 0i32;
        let mut b = 0i32;
        if g0 < limit {
            accepted += 1;
            r += 2 * p23;
            g += p24 + p22;
            b += p14 + p34;
        }
        if g1 < limit {
            accepted += 1;
            r += 2 * p21;
            g += p20 + p22;
            b += p10 + p30;
        }
        if g2 < limit {
            accepted += 1;
            r += p41 + p43;
            g += p42 + p22;
            b += 2 * p32;
        }
        if g3 < limit {
            accepted += 1;
            r += p01 + p03;
            g += p02 + p22;
            b += 2 * p12;
        }
        if g4 < limit {
            accepted += 1;
            r += p23 + p43;
            g += 2 * p33;
            b += p32 + p34;
        }
        if g5 < limit {
            accepted += 1;
            r += p21 + p41;
            g += 2 * p31;
            b += p32 + p30;
        }
        if g6 < limit {
            accepted += 1;
            r += p23 + p03;
            g += 2 * p13;
            b += p12 + p14;
        }
        if g7 < limit {
            accepted += 1;
            r += p21 + p01;
            g += 2 * p11;
            b += p12 + p10;
        }
        let scale = if accepted == 7 {
            0.0714286f32
        } else {
            0.5f32 / as_float(accepted)
        };
        d[3 * i] = byte(p22 + integer(f32::round_ties_even(as_float(b - g) * scale)));
        d[3 * i + 1] = byte(p22);
        d[3 * i + 2] = byte(p22 + integer(f32::round_ties_even(as_float(r - g) * scale)));
    }
}

fn decode_half_column(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let bits = u32::from(a[i * 16]);
        let mag = bits & 32767;
        let sign = (bits & 32768) << 16;
        let value: u32;
        if mag < 1024 {
            value = f32::to_bits(real(mag) / 16777216.0f32);
        } else {
            value = (mag << 13) + 939524096;
        }
        d[i] = f32::from_bits(sign | value);
    }
}

fn unit_half(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let x = real(u32::from(a[i]));
        d[i] = as16(f32::to_bits(x * f32::from_bits(0x07800000)) >> 13);
    }
}

fn decimate_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[2 * i] = a[8 * i];
        d[2 * i + 1] = a[8 * i + 1];
    }
}

fn transpose_rgb_4_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..4 {
            let x = (y * n + i) * 3;
            d[(i * 4 + y) * 3] = a[x];
            d[(i * 4 + y) * 3 + 1] = a[x + 1];
            d[(i * 4 + y) * 3 + 2] = a[x + 2];
        }
    }
}

fn transpose_rgb_8_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..8 {
            let x = (y * n + i) * 3;
            d[(i * 8 + y) * 3] = a[x];
            d[(i * 8 + y) * 3 + 1] = a[x + 1];
            d[(i * 8 + y) * 3 + 2] = a[x + 2];
        }
    }
}

fn transpose_rgb_16_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..16 {
            let x = (y * n + i) * 3;
            d[(i * 16 + y) * 3] = a[x];
            d[(i * 16 + y) * 3 + 1] = a[x + 1];
            d[(i * 16 + y) * 3 + 2] = a[x + 2];
        }
    }
}

fn transpose_uv_7_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..7 {
            let x = (y * n + i) * 2;
            d[i * 7 + y] = a[x];
            d[n * 7 + i * 7 + y] = a[x + 1];
        }
    }
}

fn transpose_16_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for y in 0usize..16 {
            let x = y * n + i;
            d[i * 16 + y] = a[x];
        }
    }
}

fn transpose_32_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for y in 0usize..32 {
            let x = y * n + i;
            d[i * 32 + y] = a[x];
        }
    }
}

fn transpose_8_u32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        for y in 0usize..8 {
            let x = y * n + i;
            d[i * 8 + y] = a[x];
        }
    }
}

fn transpose_16_u32(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        for y in 0usize..16 {
            let x = y * n + i;
            d[i * 16 + y] = a[x];
        }
    }
}

fn transpose_7_u8(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        for y in 0usize..7 {
            let x = y * n + i;
            d[i * 7 + y] = a[x];
        }
    }
}

fn transpose_7_u16(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        for y in 0usize..7 {
            let x = y * n + i;
            d[i * 7 + y] = a[x];
        }
    }
}

fn red_first_to_uv(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let r = (u32::from(a[i * 6])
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
        let b = (u32::from(a[i * 6 + 2])
            + u32::from(a[i * 6 + 5])
            + u32::from(a[n * 6 + i * 6 + 2])
            + u32::from(a[n * 6 + i * 6 + 5])
            + 2)
            >> 2;
        d[i] = as8((32768 + 112 * b - 74 * g - 38 * r) >> 8);
        d[n + i] = as8((32768 + 112 * r - 94 * g - 18 * b) >> 8);
    }
}

fn nv12_two_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[2 * n + (i / 2) * 2])) - 128;
        let v = signed(u32::from(a[2 * n + (i / 2) * 2 + 1])) - 128;
        let blue = u * 128;
        let green = u * 25 + v * 52;
        let red = v * 102;
        for row in 0usize..2 {
            let index = row * n + i;
            let y = signed((u32::from(a[index]) * 257 * 18997) >> 16) - 1160;
            d[index * 4] = byte((y + blue) >> 6);
            d[index * 4 + 1] = byte((y - green) >> 6);
            d[index * 4 + 2] = byte((y + red) >> 6);
            d[index * 4 + 3] = 255;
        }
    }
}

fn nv12_two_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[2 * n + (i / 2) * 2])) - 128;
        let v = signed(u32::from(a[2 * n + (i / 2) * 2 + 1])) - 128;
        let blue = u * 128;
        let green = u * 25 + v * 52;
        let red = v * 102;
        for row in 0usize..2 {
            let index = row * n + i;
            let y = signed((u32::from(a[index]) * 257 * 18997) >> 16) - 1160;
            d[index * 3] = byte((y + blue) >> 6);
            d[index * 3 + 1] = byte((y - green) >> 6);
            d[index * 3 + 2] = byte((y + red) >> 6);
        }
    }
}

fn nv21_two_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[2 * n + (i / 2) * 2 + 1])) - 128;
        let v = signed(u32::from(a[2 * n + (i / 2) * 2])) - 128;
        let blue = u * 128;
        let green = u * 25 + v * 52;
        let red = v * 102;
        for row in 0usize..2 {
            let index = row * n + i;
            let y = signed((u32::from(a[index]) * 257 * 18997) >> 16) - 1160;
            d[index * 4] = byte((y + blue) >> 6);
            d[index * 4 + 1] = byte((y - green) >> 6);
            d[index * 4 + 2] = byte((y + red) >> 6);
            d[index * 4 + 3] = 255;
        }
    }
}

fn nv21_two_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[2 * n + (i / 2) * 2 + 1])) - 128;
        let v = signed(u32::from(a[2 * n + (i / 2) * 2])) - 128;
        let blue = u * 128;
        let green = u * 25 + v * 52;
        let red = v * 102;
        for row in 0usize..2 {
            let index = row * n + i;
            let y = signed((u32::from(a[index]) * 257 * 18997) >> 16) - 1160;
            d[index * 3] = byte((y + blue) >> 6);
            d[index * 3 + 1] = byte((y - green) >> 6);
            d[index * 3 + 2] = byte((y + red) >> 6);
        }
    }
}

fn i422_two_argb(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[2 * n + i / 2])) - 128;
        let v = signed(u32::from(a[2 * n + n / 2 + i / 2])) - 128;
        let blue = u * 128;
        let green = u * 25 + v * 52;
        let red = v * 102;
        for row in 0usize..2 {
            let index = row * n + i;
            let y = signed((u32::from(a[index]) * 257 * 18997) >> 16) - 1160;
            d[index * 4] = byte((y + blue) >> 6);
            d[index * 4 + 1] = byte((y - green) >> 6);
            d[index * 4 + 2] = byte((y + red) >> 6);
            d[index * 4 + 3] = 255;
        }
    }
}

fn i422_two_rgb24(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[2 * n + i / 2])) - 128;
        let v = signed(u32::from(a[2 * n + n / 2 + i / 2])) - 128;
        let blue = u * 128;
        let green = u * 25 + v * 52;
        let red = v * 102;
        for row in 0usize..2 {
            let index = row * n + i;
            let y = signed((u32::from(a[index]) * 257 * 18997) >> 16) - 1160;
            d[index * 3] = byte((y + blue) >> 6);
            d[index * 3 + 1] = byte((y - green) >> 6);
            d[index * 3 + 2] = byte((y + red) >> 6);
        }
    }
}

fn ycc_to_565(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let u = signed(u32::from(a[n + i])) - 128;
        let v = signed(u32::from(a[n * 2 + i])) - 128;
        let red = (91881 * v + 32768) >> 16;
        let green = (32768 - 22554 * u - 46802 * v) >> 16;
        let blue = (116130 * u + 32768) >> 16;
        let y0 = signed(u32::from(a[i]));
        let r = u32::from(byte(y0 + red));
        let g = u32::from(byte(y0 + green));
        let b = u32::from(byte(y0 + blue));
        d[i] = as16(((r & 248) << 8) | ((g & 252) << 3) | (b >> 3));
    }
}

fn sort_u16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_sort(a, d, n, before_u16_up);
}

fn partial_u16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_partial(a, d, n, before_u16_up);
}

fn select_u16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_select(a, d, n, before_u16_up);
}

fn sort_u16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_sort(a, d, n, before_u16_down);
}

fn partial_u16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_partial(a, d, n, before_u16_down);
}

fn select_u16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_select(a, d, n, before_u16_down);
}

fn sort_u32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_sort(a, d, n, before_u32_down);
}

fn partial_u32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_partial(a, d, n, before_u32_down);
}

fn select_u32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_select(a, d, n, before_u32_down);
}

fn sort_u64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_sort(a, d, n, before_u64_up);
}

fn partial_u64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_partial(a, d, n, before_u64_up);
}

fn select_u64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_select(a, d, n, before_u64_up);
}

fn sort_u64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_sort(a, d, n, before_u64_down);
}

fn partial_u64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_partial(a, d, n, before_u64_down);
}

fn select_u64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_select(a, d, n, before_u64_down);
}

fn sort_i16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_sort(a, d, n, before_i16_up);
}

fn partial_i16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_partial(a, d, n, before_i16_up);
}

fn select_i16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_select(a, d, n, before_i16_up);
}

fn sort_i16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_sort(a, d, n, before_i16_down);
}

fn partial_i16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_partial(a, d, n, before_i16_down);
}

fn select_i16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_select(a, d, n, before_i16_down);
}

fn sort_i32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_sort(a, d, n, before_i32_up);
}

fn partial_i32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_partial(a, d, n, before_i32_up);
}

fn select_i32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_select(a, d, n, before_i32_up);
}

fn sort_i32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_sort(a, d, n, before_i32_down);
}

fn partial_i32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_partial(a, d, n, before_i32_down);
}

fn select_i32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_select(a, d, n, before_i32_down);
}

fn sort_i64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_sort(a, d, n, before_i64_up);
}

fn partial_i64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_partial(a, d, n, before_i64_up);
}

fn select_i64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_select(a, d, n, before_i64_up);
}

fn sort_i64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_sort(a, d, n, before_i64_down);
}

fn partial_i64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_partial(a, d, n, before_i64_down);
}

fn select_i64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_select(a, d, n, before_i64_down);
}

fn sort_f16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_sort(a, d, n, before_f16_up);
}

fn partial_f16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_partial(a, d, n, before_f16_up);
}

fn select_f16_up(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_select(a, d, n, before_f16_up);
}

fn sort_f16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_sort(a, d, n, before_f16_down);
}

fn partial_f16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_partial(a, d, n, before_f16_down);
}

fn select_f16_down(a: &[u16], d: &mut [u16], n: usize) {
    partition_keys_select(a, d, n, before_f16_down);
}

fn sort_f32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_sort(a, d, n, before_f32_up);
}

fn partial_f32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_partial(a, d, n, before_f32_up);
}

fn select_f32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_select(a, d, n, before_f32_up);
}

fn sort_f32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_sort(a, d, n, before_f32_down);
}

fn partial_f32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_partial(a, d, n, before_f32_down);
}

fn select_f32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_keys_select(a, d, n, before_f32_down);
}

fn sort_f64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_sort(a, d, n, before_f64_up);
}

fn partial_f64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_partial(a, d, n, before_f64_up);
}

fn select_f64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_select(a, d, n, before_f64_up);
}

fn sort_f64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_sort(a, d, n, before_f64_down);
}

fn partial_f64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_partial(a, d, n, before_f64_down);
}

fn select_f64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_keys_select(a, d, n, before_f64_down);
}

fn sort_k32v32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_records_sort(a, d, n, before_k32v32_up);
}

fn partial_k32v32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_records_partial(a, d, n, before_k32v32_up);
}

fn select_k32v32_up(a: &[u32], d: &mut [u32], n: usize) {
    partition_records_select(a, d, n, before_k32v32_up);
}

fn sort_k32v32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_records_sort(a, d, n, before_k32v32_down);
}

fn partial_k32v32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_records_partial(a, d, n, before_k32v32_down);
}

fn select_k32v32_down(a: &[u32], d: &mut [u32], n: usize) {
    partition_records_select(a, d, n, before_k32v32_down);
}

fn sort_k64v64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_sort(a, d, n, before_k64v64_up);
}

fn partial_k64v64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_partial(a, d, n, before_k64v64_up);
}

fn select_k64v64_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_select(a, d, n, before_k64v64_up);
}

fn sort_k64v64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_sort(a, d, n, before_k64v64_down);
}

fn partial_k64v64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_partial(a, d, n, before_k64v64_down);
}

fn select_k64v64_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_select(a, d, n, before_k64v64_down);
}

fn sort_u128_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_sort(a, d, n, before_u128_up);
}

fn partial_u128_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_partial(a, d, n, before_u128_up);
}

fn select_u128_up(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_select(a, d, n, before_u128_up);
}

fn sort_u128_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_sort(a, d, n, before_u128_down);
}

fn partial_u128_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_partial(a, d, n, before_u128_down);
}

fn select_u128_down(a: &[u64], d: &mut [u64], n: usize) {
    partition_records_select(a, d, n, before_u128_down);
}

fn panel_4_12(a: &[f32], d: &mut [f32], n: usize) {
    for j in 0usize..48 {
        d[j] = 0.0f32;
    }
    for i in 0usize..n {
        for row in 0usize..4 {
            let x = a[i * 4 + row];
            for col in 0usize..12 {
                let dst = row * 12 + col;
                d[dst] += x * a[n * 4 + i * 12 + col];
            }
        }
    }
}

fn panel_8_12(a: &[f32], d: &mut [f32], n: usize) {
    for j in 0usize..96 {
        d[j] = 0.0f32;
    }
    for i in 0usize..n {
        for row in 0usize..8 {
            let x = a[i * 8 + row];
            for col in 0usize..12 {
                let dst = row * 12 + col;
                d[dst] += x * a[n * 8 + i * 12 + col];
            }
        }
    }
}

fn panel_8_8(a: &[f32], d: &mut [f32], n: usize) {
    for j in 0usize..64 {
        d[j] = 0.0f32;
    }
    for i in 0usize..n {
        for row in 0usize..8 {
            let x = a[i * 8 + row];
            for col in 0usize..8 {
                let dst = row * 8 + col;
                d[dst] += x * a[n * 8 + i * 8 + col];
            }
        }
    }
}

fn panel_4_16(a: &[f32], d: &mut [f32], n: usize) {
    for j in 0usize..64 {
        d[j] = 0.0f32;
    }
    for i in 0usize..n {
        for row in 0usize..4 {
            let x = a[i * 4 + row];
            for col in 0usize..16 {
                let dst = row * 16 + col;
                d[dst] += x * a[n * 4 + i * 16 + col];
            }
        }
    }
}

fn panel_dot(a: &[f32], d: &mut [f32], n: usize) {
    for row in 0usize..4 {
        for col in 0usize..8 {
            let mut sum = 0.0f32;
            for j in 0usize..n {
                sum += a[row * n + j] * a[4 * n + col * n + j];
            }
            d[row * 8 + col] = sum;
        }
    }
}

fn panel_small(a: &[f32], d: &mut [f32], n: usize) {
    for row in 0usize..4 {
        for col in 0usize..8 {
            let mut sum = 0.0f32;
            for j in 0usize..n {
                sum += a[row * n + j] * a[4 * n + j * 8 + col];
            }
            d[row * 8 + col] = sum;
        }
    }
}

fn pack_left_panel(a: &[f32], d: &mut [f32], n: usize) {
    for block in 0usize..4 {
        for i in 0usize..n {
            for j in 0usize..8 {
                d[(block * n + i) * 8 + j] = a[(block * 8 + j) * n + i];
            }
        }
    }
}

fn pack_right_panel(a: &[f32], d: &mut [f32], n: usize) {
    for block in 0usize..4 {
        for i in 0usize..n {
            for j in 0usize..12 {
                d[(block * n + i) * 12 + j] = a[i * 48 + block * 12 + j];
            }
        }
    }
}

fn combine_product(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        for j in 0usize..12 {
            let dst = i * 12 + j;
            d[dst] = 0.75f32 * a[dst] + 0.25f32 * a[12 * n + dst];
        }
    }
}

fn batch_product(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let base = 32 * i;
        for row in 0usize..4 {
            for col in 0usize..4 {
                let mut total = 0.0f32;
                for j in 0usize..4 {
                    total += a[base + row * 4 + j] * a[base + 16 + j * 4 + col];
                }
                d[i * 16 + row * 4 + col] = total;
            }
        }
    }
}

fn cubic_u8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let slot = index8(a[4096 + i]);
        let base = (slot % 61) + ((slot / 61) % 61) * 64;
        let mut sum = 0.0f32;
        sum += (real(u32::from(a[base])) * (-0.09375f32)
            + real(u32::from(a[base + 1])) * 0.59375f32
            + real(u32::from(a[base + 2])) * 0.59375f32
            + real(u32::from(a[base + 3])) * (-0.09375f32))
            * (-0.09375f32);
        sum += (real(u32::from(a[base + 64])) * (-0.09375f32)
            + real(u32::from(a[base + 65])) * 0.59375f32
            + real(u32::from(a[base + 66])) * 0.59375f32
            + real(u32::from(a[base + 67])) * (-0.09375f32))
            * 0.59375f32;
        sum += (real(u32::from(a[base + 128])) * (-0.09375f32)
            + real(u32::from(a[base + 129])) * 0.59375f32
            + real(u32::from(a[base + 130])) * 0.59375f32
            + real(u32::from(a[base + 131])) * (-0.09375f32))
            * 0.59375f32;
        sum += (real(u32::from(a[base + 192])) * (-0.09375f32)
            + real(u32::from(a[base + 193])) * 0.59375f32
            + real(u32::from(a[base + 194])) * 0.59375f32
            + real(u32::from(a[base + 195])) * (-0.09375f32))
            * (-0.09375f32);
        d[i] = rounded(sum);
    }
}

fn cubic_u8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let slot = index8(a[4096 * 3 + i]);
        let base = ((slot % 61) + ((slot / 61) % 61) * 64) * 3;
        for channel in 0usize..3 {
            let mut sum = 0.0f32;
            sum += (real(u32::from(a[base + channel])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 3])) * 0.59375f32
                + real(u32::from(a[base + channel + 6])) * 0.59375f32
                + real(u32::from(a[base + channel + 9])) * (-0.09375f32))
                * (-0.09375f32);
            sum += (real(u32::from(a[base + channel + 192])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 195])) * 0.59375f32
                + real(u32::from(a[base + channel + 198])) * 0.59375f32
                + real(u32::from(a[base + channel + 201])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 384])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 387])) * 0.59375f32
                + real(u32::from(a[base + channel + 390])) * 0.59375f32
                + real(u32::from(a[base + channel + 393])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 576])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 579])) * 0.59375f32
                + real(u32::from(a[base + channel + 582])) * 0.59375f32
                + real(u32::from(a[base + channel + 585])) * (-0.09375f32))
                * (-0.09375f32);
            d[i * 3 + channel] = rounded(sum);
        }
    }
}

fn cubic_u8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let slot = index8(a[4096 * 4 + i]);
        let base = ((slot % 61) + ((slot / 61) % 61) * 64) * 4;
        for channel in 0usize..4 {
            let mut sum = 0.0f32;
            sum += (real(u32::from(a[base + channel])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 4])) * 0.59375f32
                + real(u32::from(a[base + channel + 8])) * 0.59375f32
                + real(u32::from(a[base + channel + 12])) * (-0.09375f32))
                * (-0.09375f32);
            sum += (real(u32::from(a[base + channel + 256])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 260])) * 0.59375f32
                + real(u32::from(a[base + channel + 264])) * 0.59375f32
                + real(u32::from(a[base + channel + 268])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 512])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 516])) * 0.59375f32
                + real(u32::from(a[base + channel + 520])) * 0.59375f32
                + real(u32::from(a[base + channel + 524])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 768])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 772])) * 0.59375f32
                + real(u32::from(a[base + channel + 776])) * 0.59375f32
                + real(u32::from(a[base + channel + 780])) * (-0.09375f32))
                * (-0.09375f32);
            d[i * 4 + channel] = rounded(sum);
        }
    }
}

fn cubic_u16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let slot = index32(u32::from(a[4096 + i]));
        let base = (slot % 61) + ((slot / 61) % 61) * 64;
        let mut sum = 0.0f32;
        sum += (real(u32::from(a[base])) * (-0.09375f32)
            + real(u32::from(a[base + 1])) * 0.59375f32
            + real(u32::from(a[base + 2])) * 0.59375f32
            + real(u32::from(a[base + 3])) * (-0.09375f32))
            * (-0.09375f32);
        sum += (real(u32::from(a[base + 64])) * (-0.09375f32)
            + real(u32::from(a[base + 65])) * 0.59375f32
            + real(u32::from(a[base + 66])) * 0.59375f32
            + real(u32::from(a[base + 67])) * (-0.09375f32))
            * 0.59375f32;
        sum += (real(u32::from(a[base + 128])) * (-0.09375f32)
            + real(u32::from(a[base + 129])) * 0.59375f32
            + real(u32::from(a[base + 130])) * 0.59375f32
            + real(u32::from(a[base + 131])) * (-0.09375f32))
            * 0.59375f32;
        sum += (real(u32::from(a[base + 192])) * (-0.09375f32)
            + real(u32::from(a[base + 193])) * 0.59375f32
            + real(u32::from(a[base + 194])) * 0.59375f32
            + real(u32::from(a[base + 195])) * (-0.09375f32))
            * (-0.09375f32);
        let clipped = if sum < 0.0f32 {
            0.0f32
        } else if sum > 65535.0f32 {
            65535.0f32
        } else {
            sum
        };
        d[i] = word16(integer(f32::round_ties_even(clipped)));
    }
}

fn cubic_u16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let slot = index32(u32::from(a[4096 * 3 + i]));
        let base = ((slot % 61) + ((slot / 61) % 61) * 64) * 3;
        for channel in 0usize..3 {
            let mut sum = 0.0f32;
            sum += (real(u32::from(a[base + channel])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 3])) * 0.59375f32
                + real(u32::from(a[base + channel + 6])) * 0.59375f32
                + real(u32::from(a[base + channel + 9])) * (-0.09375f32))
                * (-0.09375f32);
            sum += (real(u32::from(a[base + channel + 192])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 195])) * 0.59375f32
                + real(u32::from(a[base + channel + 198])) * 0.59375f32
                + real(u32::from(a[base + channel + 201])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 384])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 387])) * 0.59375f32
                + real(u32::from(a[base + channel + 390])) * 0.59375f32
                + real(u32::from(a[base + channel + 393])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 576])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 579])) * 0.59375f32
                + real(u32::from(a[base + channel + 582])) * 0.59375f32
                + real(u32::from(a[base + channel + 585])) * (-0.09375f32))
                * (-0.09375f32);
            let clipped = if sum < 0.0f32 {
                0.0f32
            } else if sum > 65535.0f32 {
                65535.0f32
            } else {
                sum
            };
            d[i * 3 + channel] = word16(integer(f32::round_ties_even(clipped)));
        }
    }
}

fn cubic_u16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let slot = index32(u32::from(a[4096 * 4 + i]));
        let base = ((slot % 61) + ((slot / 61) % 61) * 64) * 4;
        for channel in 0usize..4 {
            let mut sum = 0.0f32;
            sum += (real(u32::from(a[base + channel])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 4])) * 0.59375f32
                + real(u32::from(a[base + channel + 8])) * 0.59375f32
                + real(u32::from(a[base + channel + 12])) * (-0.09375f32))
                * (-0.09375f32);
            sum += (real(u32::from(a[base + channel + 256])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 260])) * 0.59375f32
                + real(u32::from(a[base + channel + 264])) * 0.59375f32
                + real(u32::from(a[base + channel + 268])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 512])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 516])) * 0.59375f32
                + real(u32::from(a[base + channel + 520])) * 0.59375f32
                + real(u32::from(a[base + channel + 524])) * (-0.09375f32))
                * 0.59375f32;
            sum += (real(u32::from(a[base + channel + 768])) * (-0.09375f32)
                + real(u32::from(a[base + channel + 772])) * 0.59375f32
                + real(u32::from(a[base + channel + 776])) * 0.59375f32
                + real(u32::from(a[base + channel + 780])) * (-0.09375f32))
                * (-0.09375f32);
            let clipped = if sum < 0.0f32 {
                0.0f32
            } else if sum > 65535.0f32 {
                65535.0f32
            } else {
                sum
            };
            d[i * 4 + channel] = word16(integer(f32::round_ties_even(clipped)));
        }
    }
}

fn cubic_f32_1(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let slot = index32(positive(integer(a[4096 + i])));
        let base = (slot % 61) + ((slot / 61) % 61) * 64;
        let mut sum = 0.0f32;
        sum += (a[base] * (-0.09375f32)
            + a[base + 1] * 0.59375f32
            + a[base + 2] * 0.59375f32
            + a[base + 3] * (-0.09375f32))
            * (-0.09375f32);
        sum += (a[base + 64] * (-0.09375f32)
            + a[base + 65] * 0.59375f32
            + a[base + 66] * 0.59375f32
            + a[base + 67] * (-0.09375f32))
            * 0.59375f32;
        sum += (a[base + 128] * (-0.09375f32)
            + a[base + 129] * 0.59375f32
            + a[base + 130] * 0.59375f32
            + a[base + 131] * (-0.09375f32))
            * 0.59375f32;
        sum += (a[base + 192] * (-0.09375f32)
            + a[base + 193] * 0.59375f32
            + a[base + 194] * 0.59375f32
            + a[base + 195] * (-0.09375f32))
            * (-0.09375f32);
        d[i] = sum;
    }
}

fn cubic_f32_3(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let slot = index32(positive(integer(a[4096 * 3 + i])));
        let base = ((slot % 61) + ((slot / 61) % 61) * 64) * 3;
        for channel in 0usize..3 {
            let mut sum = 0.0f32;
            sum += (a[base + channel] * (-0.09375f32)
                + a[base + channel + 3] * 0.59375f32
                + a[base + channel + 6] * 0.59375f32
                + a[base + channel + 9] * (-0.09375f32))
                * (-0.09375f32);
            sum += (a[base + channel + 192] * (-0.09375f32)
                + a[base + channel + 195] * 0.59375f32
                + a[base + channel + 198] * 0.59375f32
                + a[base + channel + 201] * (-0.09375f32))
                * 0.59375f32;
            sum += (a[base + channel + 384] * (-0.09375f32)
                + a[base + channel + 387] * 0.59375f32
                + a[base + channel + 390] * 0.59375f32
                + a[base + channel + 393] * (-0.09375f32))
                * 0.59375f32;
            sum += (a[base + channel + 576] * (-0.09375f32)
                + a[base + channel + 579] * 0.59375f32
                + a[base + channel + 582] * 0.59375f32
                + a[base + channel + 585] * (-0.09375f32))
                * (-0.09375f32);
            d[i * 3 + channel] = sum;
        }
    }
}

fn cubic_f32_4(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        let slot = index32(positive(integer(a[4096 * 4 + i])));
        let base = ((slot % 61) + ((slot / 61) % 61) * 64) * 4;
        for channel in 0usize..4 {
            let mut sum = 0.0f32;
            sum += (a[base + channel] * (-0.09375f32)
                + a[base + channel + 4] * 0.59375f32
                + a[base + channel + 8] * 0.59375f32
                + a[base + channel + 12] * (-0.09375f32))
                * (-0.09375f32);
            sum += (a[base + channel + 256] * (-0.09375f32)
                + a[base + channel + 260] * 0.59375f32
                + a[base + channel + 264] * 0.59375f32
                + a[base + channel + 268] * (-0.09375f32))
                * 0.59375f32;
            sum += (a[base + channel + 512] * (-0.09375f32)
                + a[base + channel + 516] * 0.59375f32
                + a[base + channel + 520] * 0.59375f32
                + a[base + channel + 524] * (-0.09375f32))
                * 0.59375f32;
            sum += (a[base + channel + 768] * (-0.09375f32)
                + a[base + channel + 772] * 0.59375f32
                + a[base + channel + 776] * 0.59375f32
                + a[base + channel + 780] * (-0.09375f32))
                * (-0.09375f32);
            d[i * 4 + channel] = sum;
        }
    }
}

fn area_float(a: &[f32], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = (a[2 * i] + a[2 * i + 1] + a[n * 2 + 2 * i] + a[n * 2 + 2 * i + 1]) * 0.25f32;
    }
}

fn area_signed(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = word16(
            ((signed(u32::from(a[2 * i])) - 32768)
                + (signed(u32::from(a[2 * i + 1])) - 32768)
                + (signed(u32::from(a[n * 2 + 2 * i])) - 32768)
                + (signed(u32::from(a[n * 2 + 2 * i + 1])) - 32768)
                + 2)
                >> 2,
        );
    }
}

fn area_3_by_5(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut sum = 0u32;
        for j in 0usize..3 {
            let mut column = 0u32;
            for y in 0usize..5 {
                column += u32::from(a[y * n * 3 + i * 3 + j]);
            }
            sum += column;
        }
        d[i] = rounded(real(sum) * (1.0f32 / 15.0f32));
    }
}

fn nearest_byte(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[index8(a[256 + i])];
    }
}

fn adaptive_mask(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if u32::from(a[i]) + 7 > u32::from(a[n + i]) {
            255
        } else {
            0
        };
    }
}

fn adaptive_mask_inverse(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = if u32::from(a[i]) + 7 <= u32::from(a[n + i]) {
            255
        } else {
            0
        };
    }
}

fn ascii_pair(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let mut high = 0u8;
        for j in 0usize..64 {
            high = high | a[i * 128 + j] | a[i * 128 + j + 64];
        }
        d[i] = if high < 128 { 1 } else { 0 };
    }
}

fn copy_mask_8_1(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        if (a[n + i] & 1) != 0 {
            d[i] = a[i];
        }
    }
}

fn copy_mask_8_3(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        if (a[n * 3 + i] & 1) != 0 {
            d[i * 3] = a[i * 3];
            d[i * 3 + 1] = a[i * 3 + 1];
            d[i * 3 + 2] = a[i * 3 + 2];
        }
    }
}

fn copy_mask_16_1(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        if (a[n + i] & 1) != 0 {
            d[i] = a[i];
        }
    }
}

fn copy_mask_16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        if (a[n * 3 + i] & 1) != 0 {
            d[i * 3] = a[i * 3];
            d[i * 3 + 1] = a[i * 3 + 1];
            d[i * 3 + 2] = a[i * 3 + 2];
        }
    }
}

fn copy_mask_32_1(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        if (a[n + i] & 1) != 0 {
            d[i] = a[i];
        }
    }
}

fn split_8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4];
        d[1 * n + i] = a[i * 4 + 1];
        d[2 * n + i] = a[i * 4 + 2];
        d[3 * n + i] = a[i * 4 + 3];
    }
}

fn split_16_2(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2];
        d[1 * n + i] = a[i * 2 + 1];
    }
}

fn split_16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 3];
        d[1 * n + i] = a[i * 3 + 1];
        d[2 * n + i] = a[i * 3 + 2];
    }
}

fn split_16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4];
        d[1 * n + i] = a[i * 4 + 1];
        d[2 * n + i] = a[i * 4 + 2];
        d[3 * n + i] = a[i * 4 + 3];
    }
}

fn split_32_2(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2];
        d[1 * n + i] = a[i * 2 + 1];
    }
}

fn split_32_3(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 3];
        d[1 * n + i] = a[i * 3 + 1];
        d[2 * n + i] = a[i * 3 + 2];
    }
}

fn split_32_4(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4];
        d[1 * n + i] = a[i * 4 + 1];
        d[2 * n + i] = a[i * 4 + 2];
        d[3 * n + i] = a[i * 4 + 3];
    }
}

fn split_64_2(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 2];
        d[1 * n + i] = a[i * 2 + 1];
    }
}

fn split_64_3(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 3];
        d[1 * n + i] = a[i * 3 + 1];
        d[2 * n + i] = a[i * 3 + 2];
    }
}

fn split_64_4(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        d[i] = a[i * 4];
        d[1 * n + i] = a[i * 4 + 1];
        d[2 * n + i] = a[i * 4 + 2];
        d[3 * n + i] = a[i * 4 + 3];
    }
}

fn merge_8_4(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i];
        d[i * 4 + 1] = a[1 * n + i];
        d[i * 4 + 2] = a[2 * n + i];
        d[i * 4 + 3] = a[3 * n + i];
    }
}

fn merge_16_2(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[1 * n + i];
    }
}

fn merge_16_3(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i];
        d[i * 3 + 1] = a[1 * n + i];
        d[i * 3 + 2] = a[2 * n + i];
    }
}

fn merge_16_4(a: &[u16], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i];
        d[i * 4 + 1] = a[1 * n + i];
        d[i * 4 + 2] = a[2 * n + i];
        d[i * 4 + 3] = a[3 * n + i];
    }
}

fn merge_32_2(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[1 * n + i];
    }
}

fn merge_32_3(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i];
        d[i * 3 + 1] = a[1 * n + i];
        d[i * 3 + 2] = a[2 * n + i];
    }
}

fn merge_32_4(a: &[u32], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i];
        d[i * 4 + 1] = a[1 * n + i];
        d[i * 4 + 2] = a[2 * n + i];
        d[i * 4 + 3] = a[3 * n + i];
    }
}

fn merge_64_2(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        d[i * 2] = a[i];
        d[i * 2 + 1] = a[1 * n + i];
    }
}

fn merge_64_3(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        d[i * 3] = a[i];
        d[i * 3 + 1] = a[1 * n + i];
        d[i * 3 + 2] = a[2 * n + i];
    }
}

fn merge_64_4(a: &[u64], d: &mut [u64], n: usize) {
    for i in 0usize..n {
        d[i * 4] = a[i];
        d[i * 4 + 1] = a[1 * n + i];
        d[i * 4 + 2] = a[2 * n + i];
        d[i * 4 + 3] = a[3 * n + i];
    }
}

fn separable_8u32s(a: &[u8], d: &mut [u32], n: usize) {
    for i in 0usize..n {
        d[i] = u32::from(a[i])
            + u32::from(a[i + 1]) * 3
            + u32::from(a[i + 2]) * 5
            + u32::from(a[i + 3]) * 4
            + u32::from(a[i + 4]) * 2;
    }
}

fn separable_8u32f(a: &[u8], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = real(u32::from(a[i])) * 1.0f32
            + real(u32::from(a[i + 1])) * 3.0f32
            + real(u32::from(a[i + 2])) * 5.0f32
            + real(u32::from(a[i + 3])) * 4.0f32
            + real(u32::from(a[i + 4])) * 2.0f32;
    }
}

fn separable_16s32f(a: &[u16], d: &mut [f32], n: usize) {
    for i in 0usize..n {
        d[i] = as_float(signed(u32::from(a[i])) - 32768) * 1.0f32
            + as_float(signed(u32::from(a[i + 1])) - 32768) * 3.0f32
            + as_float(signed(u32::from(a[i + 2])) - 32768) * 5.0f32
            + as_float(signed(u32::from(a[i + 3])) - 32768) * 4.0f32
            + as_float(signed(u32::from(a[i + 4])) - 32768) * 2.0f32;
    }
}

fn symmetric_32s8u(a: &[u32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let sum = a[i] + a[n * 2 + i] + 2 * a[n + i];
        d[i] = clip((sum + 8) >> 4);
    }
}

fn symmetric_32f8u(a: &[f32], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let sum = (a[i] + a[n * 2 + i]) * 0.25f32 + a[n + i] * 0.5f32;
        d[i] = rounded(sum / 128.0f32);
    }
}

fn symmetric_32s16s(a: &[u32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let sum = a[i] + a[n * 2 + i] + 2 * a[n + i];
        d[i] = word16(signed(sum) - 8192);
    }
}

fn symmetric_32f16s(a: &[f32], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let sum = (a[i] + a[n * 2 + i]) * 0.25f32 + a[n + i] * 0.5f32;
        d[i] = word16(integer(f32::round_ties_even(sum - 32768.0f32)));
    }
}

fn sharpen_8u(a: &[u8], d: &mut [u8], n: usize) {
    for i in 0usize..n {
        let value = signed(u32::from(a[1 * (n + 4) + i + 1])) * 5
            - signed(u32::from(a[i + 1]))
            - signed(u32::from(a[1 * (n + 4) + i]))
            - signed(u32::from(a[1 * (n + 4) + i + 2]))
            - signed(u32::from(a[2 * (n + 4) + i + 1]));
        d[i] = byte(value);
    }
}

fn sharpen_8u16s(a: &[u8], d: &mut [u16], n: usize) {
    for i in 0usize..n {
        let value = signed(u32::from(a[1 * (n + 4) + i + 1])) * 5
            - signed(u32::from(a[i + 1]))
            - signed(u32::from(a[1 * (n + 4) + i]))
            - signed(u32::from(a[1 * (n + 4) + i + 2]))
            - signed(u32::from(a[2 * (n + 4) + i + 1]));
        d[i] = word16(value);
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
        print!("sample2_u8\t1901\nbox2_u8\t632\nsample4_u8\t2026\nbox4_u8\t49\ncenter_four_u8\t522\nthree_of_4_u8\t933\nthree_of_8_u8\t919\nquarter_three_of_four_u8\t174\nhalf_three_of_four_u8\t174\nbox_three_of_eight_h2_u8\t185\nbox_three_of_eight_h3_u8\t132\npair_u8\t1013\nlinear2_u8\t684\nbilinear2_u8\t156\nrepeat2_u8\t1222\nnearest_u8\t1056\nlinear_cols_u8\t440\nsample2_uv_u8\t1119\nbox2_uv_u8\t357\nbox4_uv_u8\t76\nsample6_uv_u8\t1150\nbox6_uv_u8\t360\npair_uv_u8\t694\nlinear2_uv_u8\t312\nbilinear2_uv_u8\t73\nrepeat2_uv_u8\t437\nnearest_uv_u8\t435\nlinear_cols_uv_u8\t171\nsample2_argb_u8\t420\nbox2_argb_u8\t107\nbox4_argb_u8\t24\nsample6_argb_u8\t397\nbox6_argb_u8\t104\nrepeat2_argb_u8\t209\nnearest_argb_u8\t255\nlinear_cols_argb_u8\t104\nvertical_mean_u8\t649\nvertical_mix_u8\t527\naccumulate_u8\t1079\nsample2_u16\t1248\nbox2_u16\t384\nsample4_u16\t1293\nbox4_u16\t91\ncenter_four_u16\t327\nthree_of_4_u16\t515\nthree_of_8_u16\t519\nquarter_three_of_four_u16\t98\nhalf_three_of_four_u16\t78\nbox_three_of_eight_h2_u16\t106\nbox_three_of_eight_h3_u16\t82\npair_u16\t643\nlinear2_u16\t234\nbilinear2_u16\t75\nrepeat2_u16\t1372\nnearest_u16\t776\nlinear_cols_u16\t254\nbox2_uv_u16\t201\nbox4_uv_u16\t23\nbox6_uv_u16\t202\npair_uv_u16\t437\nlinear2_uv_u16\t174\nbilinear2_uv_u16\t51\nvertical_mean_u16\t828\nvertical_mix_u16\t624\naccumulate_u16\t1367\ncolumns_5_u8\t451\ncolumns_varying_u8\t121\ncolumns_3_u8\t712\ncolumns_4_u8\t560\ncolumns_wide_u8\t110\ncolumns_5_u16\t411\ncolumns_varying_u16\t119\ncolumns_wide_u16\t118\ncolumns_varying_uv_u8\t54\ncolumns_3_uv_u8\t211\ncolumns_varying_uv_u16\t58\nsum_tall_rows\t42\ntranspose_8_u8\t324\ntranspose_16_u8\t139\ntranspose_uv_8_u8\t227\ntranspose_uv_16_u8\t74\ntranspose_8_u16\t296\ntranspose_4_u32\t905\ntranspose_7_u32\t538\ntranspose_rgb_7_u8\t99\nmean_merge_uv_1\t259\nmean_merge_uv_2\t172\nreduce_depth_1\t390\nreduce_depth_2\t374\nexpand_bgr\t388\nexpand_rgb\t391\nalpha_first\t406\nswap_rgb\t536\ndrop_alpha\t647\nreverse_drop_alpha\t540\ngray_to_bgra\t463\nswap_uv\t649\ncopy_alpha\t1322\nextract_alpha\t1220\nset_alpha\t1172\nextract_luma\t1035\neven_bytes\t1059\nodd_bytes\t1023\nshuffle_4\t199\nshuffle_8\t101\nunpack_565\t232\npack_565\t450\ndither_565\t133\nunpack_1555\t130\npack_1555\t240\nunpack_4444\t178\npack_4444\t401\nexpand_channels\t333\nreduce_channels\t421\nunpack_1010102\t414\npack_1010102\t296\nexpand_channels_swap\t346\nreduce_channels_swap\t377\nunpack_1010102_swap\t440\npack_1010102_swap\t262\nswap_10bit\t519\nsplit_uv\t487\nmerge_uv\t739\nsplit_rgb\t235\nmerge_rgb\t237\nsplit_argb\t197\nmerge_argb\t79\nsplit_xrgb\t250\nmerge_xrgb\t194\nsplit_high10\t542\nmerge_high10\t436\nmerge_xr64\t234\nmerge_ar64\t185\nmerge_xrgb16to8\t244\nmerge_argb16to8\t163\nmerge_xr30\t258\ncopy_u8\t13726\ndetile_u8\t711\ncopy_u16\t10441\ndetile_u16\t744\nmirror_1_u8\t905\nmirror_1_u16\t1122\nmirror_2_u8\t439\nmirror_4_u8\t300\nmirror_3_u8\t332\nreverse_split\t444\ndetile_split\t307\ndetile_interleave\t70\nunpack_tile\t31\nfill_u8\t15662\nfill_u32\t5831\nmultiply_low\t8633\nmultiply_high\t1171\nclamp_depth\t776\nhigh_byte\t1379\nreplicate_10\t867\nvideo_range\t1024\nor_pixel\t4032\ninterleave_yuy2\t132\nchroma_yuy2\t576\nchroma_yuy2_mean\t274\nchroma_pairs\t226\ninterleave_uyvy\t128\nchroma_uyvy\t620\nchroma_uyvy_mean\t284\nchroma_box_uv\t205\nchroma_box_vu\t215\nexpand_chroma\t220\nargb_to_y\t442\nargb_to_uv\t109\nargb_to_uv444\t260\nrgb_to_y\t313\nrgb_to_uv\t114\nrgb_to_uv444\t235\nrgb565_to_y\t240\nrgb565_to_uv\t59\nargb1555_to_y\t214\nargb1555_to_uv\t53\nargb4444_to_y\t237\nargb4444_to_uv\t58\ni444_to_argb\t69\ni444_to_rgb24\t72\ni422_to_argb\t56\ni210_to_argb\t62\ni410_to_argb\t72\ni210_alpha_to_argb\t62\ni410_alpha_to_argb\t60\ni212_to_argb\t58\ni210_to_ar30\t63\ni210_to_ab4h\t48\ni212_to_ar30\t62\ni410_to_ar30\t63\np210_to_argb\t71\np410_to_argb\t78\np210_to_ar30\t74\np410_to_ar30\t71\ni422_to_ar30\t72\ni444_alpha_to_argb\t70\ni422_alpha_to_argb\t65\ni422_to_rgb24\t71\ni422_to_argb4444\t95\ni422_to_argb1555\t99\ni422_to_rgb565\t99\nnv12_to_argb\t96\nnv21_to_argb\t74\nnv12_to_rgb24\t71\nnv21_to_rgb24\t67\nnv12_to_rgb565\t75\nyuy2_to_argb\t66\nuyvy_to_argb\t74\ni422_to_rgba\t66\ni400_to_argb\t194\nadd_channels\t319\nsubtract_channels\t735\nmultiply_channels\t671\nedge_x\t160\nedge_y\t209\ngradient_gray\t284\ngradient_xy\t266\ngradient_plane\t338\nluminance\t324\nsepia\t156\nquantize_channels\t292\nshade\t224\ncolor_matrix\t100\nmap_3\t282\nmap_4\t227\nmap_luma\t182\npremultiply\t275\nunpremultiply\t101\nover_opaque\t130\nblend_plane\t357\nover_alpha\t75\nintegral_row\t311\nintegral_average\t136\ncubic_channels\t134\nscale_half\t601\nscale_float\t774\ngauss_vertical_float\t280\ngauss_vertical\t278\ngauss_horizontal_float\t354\ngauss_horizontal\t238\nhamming\t788\nsquared_error\t672\nhash_33\t775\nalpha_position\t711\ntile_statistics\t46\nwindow_similarity\t61\nbitmap_or_count\t2629\nbitmap_or_size\t2814\nbitmap_or\t8927\nbitmap_and_count\t2514\nbitmap_and_size\t3349\nbitmap_and\t7757\nbitmap_xor_count\t2742\nbitmap_xor_size\t3072\nbitmap_xor\t8118\nbitmap_andnot_count\t2758\nbitmap_andnot_size\t3005\nbitmap_andnot\t7321\nbitmap_size\t4164\nbitmap_runs_until\t2546\nbitmap_runs\t2612\nbitmap_equal\t4890\nbytes_equal\t402\npositions_u16\t55\npositions_u32\t46\npositions_intersection\t91\nscatter_set\t805\nscatter_set_count\t319\nscatter_clear_count\t334\nscatter_flip\t843\nscatter_flip_count\t318\nsum_runs\t1005\nexpand_runs\t70\nadd_base\t1301\narray_runs_until\t595\narray_runs\t561\nsorted_and\t162\nsorted_or\t99\nsorted_xor\t95\nsorted_subtract\t102\nsorted_size\t162\nsorted_inplace\t158\nsorted_any\t261\nfirst\t4567\nlast\t807\nfirst_if\t1057\nlast_if\t793\nany_high\t935\nall_low\t1028\nno_high\t1135\ndistinct_adjacent\t875\nequal_ranges\t642\nfirst_difference\t3284\nunrolled_search\t1232\ncompact_neighbors\t278\nadler\t725\nadler_copy\t616\nslide_window\t25\ncommon_prefix_256\t617\nalternating_mean_1\t604\nalternating_mean_2\t336\nreplicate_square\t346\ntriangle_horizontal\t291\ntriangle_vertical\t325\ntriangle_square\t74\nrgb_to_gray\t415\nrgb_to_ycc\t161\nycc_to_rgb\t82\nmerged_1_to_rgb\t38\nmerged_2_to_rgb\t21\nrgbx_to_gray\t491\nrgbx_to_ycc\t185\nycc_to_rgbx\t84\nmerged_1_to_rgbx\t39\nmerged_2_to_rgbx\t20\nbgr_to_gray\t424\nbgr_to_ycc\t165\nycc_to_bgr\t89\nmerged_1_to_bgr\t40\nmerged_2_to_bgr\t21\nbgrx_to_gray\t491\nbgrx_to_ycc\t190\nycc_to_bgrx\t77\nmerged_1_to_bgrx\t37\nmerged_2_to_bgrx\t20\nxbgr_to_gray\t453\nxbgr_to_ycc\t182\nycc_to_xbgr\t77\nmerged_1_to_xbgr\t39\nmerged_2_to_xbgr\t21\nxrgb_to_gray\t431\nxrgb_to_ycc\t177\nycc_to_xrgb\t84\nmerged_1_to_xrgb\t40\nmerged_2_to_xrgb\t22\ncenter_samples\t1366\ncenter_float\t736\nquantize_signed\t95\nquantize_float\t261\nforward_q13\t35\nforward_scaled_q8\t113\nforward_scaled_float\t134\ninverse_q13\t55\ninverse_scaled_q8\t89\ninverse_scaled_float\t69\ninverse_four\t161\ninverse_two\t484\nbyte_and\t17704\nbyte_or\t17451\nbyte_xor\t10859\ncomplement\t23049\nsaturate_product\t961\nbyte_min\t1292\nbyte_max\t1207\nabsolute_difference\t838\nweighted_bytes\t227\ndivide_bytes\t219\nmask_eq\t1338\nmask_ne\t1384\nmask_gt\t1122\nmask_ge\t1314\nmask_lt\t1370\nmask_le\t1118\ninclusive_range\t417\nclamp_band\t568\nselect_mask\t421\nbyte_lookup\t1749\nword_lookup\t1469\nabsolute_scale\t246\nscale_add\t4212\nsquare_root\t574\ninverse_root\t284\nmagnitude\t572\npower_three\t5017\nreplace_nan_bits\t1191\nfinite_bits\t1289\ncount_nonzero\t1488\nany_nonzero\t1685\nsum_bytes\t1718\nmoments\t1025\nmasked_sum_bytes\t469\nmasked_moments\t438\ndistance_l1\t815\ndistance_inf\t684\nnorm_l1\t1826\nnorm_l2_squared\t1354\nnorm_inf\t940\nmin_max_indices\t408\ncolumns_sum\t176\ncolumns_sum_squares\t160\ncolumns_min\t163\ncolumns_max\t122\nrows_sum\t1504\nrows_sum_squares\t148\nrows_min\t130\nrows_max\t123\nrow_arg_min\t56\nrow_arg_max\t49\ntranspose_square\t359\nthreshold_binary\t1259\nthreshold_binary_inv\t1252\nthreshold_trunc\t1319\nthreshold_tozero\t1281\nthreshold_tozero_inv\t1280\naccumulate_float\t1334\naccumulate_float_masked\t441\naccumulate_square\t1043\naccumulate_square_masked\t385\naccumulate_product\t704\naccumulate_product_masked\t424\naccumulate_weighted\t919\naccumulate_weighted_masked\t365\nlinear_two_pass\t240\ngather_pixels\t1308\ngray_q15\t748\nblend_linear\t509\ncomposite_over\t140\ncomposite_dest_over\t143\ncomposite_in\t270\ncomposite_dest_in\t275\ncomposite_out\t267\ncomposite_dest_out\t258\ncomposite_atop\t92\ncomposite_dest_atop\t88\ncomposite_xor\t87\ncomposite_plus\t268\narea_round_even\t103\nclear_pixels\t24931\npack_1_in_8\t935\nunpack_1_from_8\t870\npack_2_in_8\t104\nunpack_2_from_8\t877\npack_3_in_8\t151\nunpack_3_from_8\t488\npack_4_in_8\t160\nunpack_4_from_8\t870\npack_5_in_8\t458\nunpack_5_from_8\t584\npack_6_in_8\t542\nunpack_6_from_8\t139\npack_7_in_8\t574\nunpack_7_from_8\t298\npack_8_in_8\t785\nunpack_8_from_8\t775\npack_1_in_16\t84\nunpack_1_from_16\t145\npack_2_in_16\t162\nunpack_2_from_16\t146\npack_3_in_16\t171\nunpack_3_from_16\t143\npack_4_in_16\t224\nunpack_4_from_16\t273\npack_5_in_16\t265\nunpack_5_from_16\t113\npack_6_in_16\t113\nunpack_6_from_16\t311\npack_7_in_16\t238\nunpack_7_from_16\t135\npack_8_in_16\t156\nunpack_8_from_16\t151\npack_9_in_16\t157\nunpack_9_from_16\t134\npack_10_in_16\t150\nunpack_10_from_16\t132\npack_11_in_16\t112\nunpack_11_from_16\t105\npack_12_in_16\t136\nunpack_12_from_16\t132\npack_13_in_16\t101\nunpack_13_from_16\t87\npack_14_in_16\t100\nunpack_14_from_16\t99\npack_15_in_16\t153\nunpack_15_from_16\t97\npack_16_in_16\t115\nunpack_16_from_16\t117\npack_stream_32\t208\nunpack_stream_32\t158\npack_stream_32_base\t202\nunpack_stream_32_base\t166\npack_stream_64\t103\nunpack_stream_64\t78\npack_stream_64_base\t96\nunpack_stream_64_base\t72\nmatvec_float\t202\nmatvec_float_bias\t203\nmatvec_mixed\t133\nmatvec_mixed_bias\t127\nmatvec_bfloat\t136\nmatvec_bfloat_bias\t133\nkey_sort\t29\nkey_partial\t67\nkey_select\t174\nindex_sort\t25\nindex_partial\t57\nindex_select\t156\nstable_index_sort\t19\nstable_index_partial\t45\nstable_index_select\t158\nsparse_probe_values\t562\nsparse_probe_cardinality\t985\nsparse_probe_nonempty\t1042\nchecksum\t292\nchecksum_copy\t299\nrepeat_previous\t1361\ninflate_fixed\t105\nhash_chain\t29\nhash_chain_slow_roll\t14\nhash_chain_slow_knuth\t70\ntoken_masks\t34\nascii_block\t1459\ncontinuation\t186\nparity_mask\t358\ncompact_block\t50\nescape_pairs\t259\nstring_spans\t155\ntoken_starts\t61\nremove_spaces\t184\nstructural_offsets\t79\nstrip_annotations\t161\nvalid_encoding\t918\nencoding_pairs\t190\nencoding_lengths\t251\nunfinished_sequence\t5812\ndecimal_four\t1047\ndigits_only_four\t836\ndecimal_eight\t523\ndigits_only_eight\t433\nnon_digit_bits\t305\ncopy_and_mark\t256\nunescape_short\t568\nencode_scalar\t2789\nencode_surrogate\t2790\nliteral_tape\t201\nerode_row\t500\nerode_column\t188\nerode_cross\t292\ndilate_row\t392\ndilate_column\t167\ndilate_cross\t250\nbox_3\t253\nrow_sum_3\t880\nrow_square_3\t556\ncolumn_sum_3\t475\nbox_5\t72\nrow_sum_5\t639\nrow_square_5\t426\ncolumn_sum_5\t216\nrolling_sum\t764\nrolling_squares\t645\nintegral_gray\t616\nintegral_moments\t313\nmedian_3\t67\nmedian_5\t15\nmultiply_alpha\t287\nstraight_color\t52\nexpand_565_gray\t323\nexpand_565_rgb\t422\ngray_565\t596\nfull_uv\t147\nfrom_full_uv\t73\nfull_red_blue\t134\nfrom_full_red_blue\t70\ndecode_packed\t147\nencode_packed\t280\ndecode_semi\t71\nencode_semi\t232\ndecode_planar\t68\nencode_planar\t167\nto_xyz\t177\nfrom_xyz\t69\nhue_value\t52\nhue_lightness\t52\nfrom_value\t42\nfrom_lightness\t37\naffine_nearest_u8_1\t281\naffine_nearest_u8_3\t217\naffine_nearest_u8_4\t209\naffine_nearest_u16_1\t281\naffine_nearest_u16_3\t219\naffine_nearest_u16_4\t211\naffine_nearest_f32_1\t280\naffine_nearest_f32_3\t220\naffine_nearest_f32_4\t207\naffine_linear_u8_1\t142\naffine_linear_u8_3\t66\naffine_linear_u8_4\t54\naffine_linear_u16_1\t144\naffine_linear_u16_3\t68\naffine_linear_u16_4\t54\naffine_linear_f32_1\t195\naffine_linear_f32_3\t128\naffine_linear_f32_4\t117\nperspective_nearest_u8_1\t237\nperspective_nearest_u8_3\t187\nperspective_nearest_u8_4\t178\nperspective_nearest_u16_1\t229\nperspective_nearest_u16_3\t191\nperspective_nearest_u16_4\t185\nperspective_nearest_f32_1\t229\nperspective_nearest_f32_3\t191\nperspective_nearest_f32_4\t187\nperspective_linear_u8_1\t130\nperspective_linear_u8_3\t61\nperspective_linear_u8_4\t51\nperspective_linear_u16_1\t134\nperspective_linear_u16_3\t64\nperspective_linear_u16_4\t55\nperspective_linear_f32_1\t170\nperspective_linear_f32_3\t116\nperspective_linear_f32_4\t106\nmapped_nearest_u8_1\t230\nmapped_nearest_u8_3\t186\nmapped_nearest_u8_4\t181\nmapped_nearest_u16_1\t243\nmapped_nearest_u16_3\t182\nmapped_nearest_u16_4\t175\nmapped_nearest_f32_1\t271\nmapped_nearest_f32_3\t205\nmapped_nearest_f32_4\t189\nmapped_linear_u8_1\t130\nmapped_linear_u8_3\t63\nmapped_linear_u8_4\t52\nmapped_linear_u16_1\t137\nmapped_linear_u16_3\t64\nmapped_linear_u16_4\t54\nmapped_linear_f32_1\t187\nmapped_linear_f32_3\t116\nmapped_linear_f32_4\t107\nfirst_nonzero\t1121\nfirst_zero\t11156\nradii_points\t217\nradii_grid\t231\nedge_strength\t373\nedge_energy\t450\nedge_mask\t1132\nsobel_pair\t158\ngradient_tensor\t423\ncorner_min\t271\ncorner_harris\t391\ncorner_curvature\t231\nmosaic_gray\t111\nmosaic_rgb\t89\nmosaic_rgba\t88\nmosaic_rgb_ea\t70\nhorizontal_3n121\t672\nhorizontal_3naba\t609\nhorizontal_5n14641\t461\nhorizontal_5nabcba\t363\nhorizontal_ona_yzy_a\t284\nvertical_3n121\t369\nvertical_3n\t335\nvertical_5n14641\t257\nvertical_5n\t245\nvertical_ona_yzy_a\t178\nkernel_row\t357\nkernel_row_symmetric\t372\nkernel_column\t140\nkernel_column_symmetric\t161\nkernel_full\t157\ndecimate_1\t569\ndecimate_2\t481\ndecimate_3\t254\ndecimate_4\t252\ndecimate_vertical\t249\ninsert_horizontal\t514\ninsert_vertical\t280\ninsert_vertical_single\t353\nsample_patch\t211\ntriangle_row\t590\ntriangle_column\t486\nhistogram_bins\t922\nbins_chi\t392\nbins_chi_alt\t343\nbins_correlation\t496\nbins_intersection\t741\nbins_bhattacharyya\t355\nrange_weights\t1227\nbilateral_bytes\t16\nbilateral_float\t15\nhann_outer\t38\nchamfer_3\t289\nchamfer_5\t149\ndistance_float\t701\ntranspose_wide_pixels\t202\nreverse_rows\t1803\nlocations\t266\noccupied_1\t1202\noccupied_2\t722\noccupied_4\t592\ndifferent_2\t545\ndifferent_4\t506\nbyte_cube\t773\npositive_part\t976\nmath_exp\t88\nmath_ln\t42\nmath_sin\t37\nmath_cos\t37\nmath_tanh\t26\nrotate_pair\t1641\nrotate_norms\t258\ndot_double\t769\nmatrix_inverse_two\t107\nwiden_real_8\t1036\nrounded_8\t131\nwiden_real_16\t1041\nrounded_16\t302\nadd_bias\t412\nencode_half\t308\ndecode_half\t309\nencode_bfloat\t621\ndecode_bfloat\t832\nencode_tiny\t302\ndecode_tiny\t338\nencode_tiny_unsigned_zero\t240\ndecode_tiny_unsigned_zero\t341\ndot_u8\t874\ndot_u16\t850\npoints_diag\t461\npoints_full\t279\npoints_perspective\t154\nmatrix_real\t59\nmatrix_complex\t25\ngram_rows\t125\ngram_columns\t123\nquadratic_distance\t553\nmap_planes_rounded\t78\nmap_planes_fixed\t91\nmap_pairs_rounded\t130\nmap_pairs_fixed\t89\nrestore_map_planes\t205\nrestore_map_pairs\t204\nproject_affine_round\t499\nproject_affine_grid\t273\nproject_rational_round\t46\nproject_rational_grid\t42\ndistortion\t59\nsample_column_2\t1769\nsample_grid_2\t536\nsample_column_4\t350\nsample_column_8\t133\nsample_grid_8\t66\nsample_row_float\t188\nsample_row_byte\t560\nsplit_complex\t2426\njoin_complex\t1844\nreal_output\t16378\neven_reverse_odd\t1515\nundo_cosine_order\t833\ninput_butterfly_2\t2558\ninput_butterfly_3\t1370\ninput_butterfly_4\t1319\ninput_butterfly_5\t564\ninput_butterfly_8\t391\nmiddle_butterfly_3\t751\nmiddle_butterfly_4\t683\nmiddle_butterfly_5\t386\nmiddle_butterfly_7\t201\nmiddle_butterfly_8\t237\nlast_butterfly_4\t596\nlast_butterfly_8\t248\nforward_spectrum_mix\t467\nforward_cosine_mix\t285\ninverse_spectrum_mix\t711\ninverse_cosine_mix\t461\nunit_roots\t28\nlower_bound_search\t13\nmember_search\t14\nis_ordered\t2356\nkey_length\t156\nmatch_key\t155\nbroadcast_pixel\t1003\nswap_outer_16\t944\nswap_outer_32\t919\nresize_gather_2\t1660\nresize_gather_3\t672\nphase_degrees\t77\nradius_angle\t75\nsine_cosine\t26\ncartesian\t15\nsanitize_half\t1152\nall_finite_half_1\t1276\nall_finite_half_2\t668\nall_finite_half_3\t472\nall_finite_half_4\t369\nsanitize_bfloat\t1192\nall_finite_bfloat_1\t1271\nall_finite_bfloat_2\t818\nall_finite_bfloat_3\t645\nall_finite_bfloat_4\t448\nsanitize_tiny\t1282\nall_finite_tiny_1\t1275\nall_finite_tiny_2\t794\nall_finite_tiny_3\t150\nall_finite_tiny_4\t564\nsanitize_tiny_unsigned_zero\t1383\nall_finite_tiny_unsigned_zero_1\t1440\nall_finite_tiny_unsigned_zero_2\t885\nall_finite_tiny_unsigned_zero_3\t547\nall_finite_tiny_unsigned_zero_4\t536\nall_finite_single_2\t667\nall_finite_single_3\t651\nall_finite_single_4\t510\nsanitize_double\t1176\nall_finite_double_1\t1302\nall_finite_double_2\t782\nall_finite_double_3\t147\nall_finite_double_4\t136\nlinear_to_lab\t7\nlab_to_linear\t43\nlinear_to_luv\t16\nluv_to_linear\t31\nerror_function\t4\nmosaic_gradients\t23\nadaptive_red\t86\nadaptive_green\t98\ndecode_half_column\t1920\nunit_half\t998\ndecimate_uv\t1115\ntranspose_rgb_4_u8\t981\ntranspose_rgb_8_u8\t300\ntranspose_rgb_16_u8\t158\ntranspose_uv_7_u8\t743\ntranspose_16_u16\t679\ntranspose_32_u16\t368\ntranspose_8_u32\t901\ntranspose_16_u32\t637\ntranspose_7_u8\t827\ntranspose_7_u16\t2007\nred_first_to_uv\t335\nnv12_two_argb\t110\nnv12_two_rgb24\t107\nnv21_two_argb\t111\nnv21_two_rgb24\t106\ni422_two_argb\t104\ni422_two_rgb24\t106\nycc_to_565\t51\nsort_u16_up\t18\npartial_u16_up\t48\nselect_u16_up\t110\nsort_u16_down\t35\npartial_u16_down\t81\nselect_u16_down\t206\nsort_u32_down\t35\npartial_u32_down\t104\nselect_u32_down\t418\nsort_u64_up\t35\npartial_u64_up\t82\nselect_u64_up\t212\nsort_u64_down\t35\npartial_u64_down\t102\nselect_u64_down\t418\nsort_i16_up\t34\npartial_i16_up\t74\nselect_i16_up\t166\nsort_i16_down\t34\npartial_i16_down\t83\nselect_i16_down\t195\nsort_i32_up\t34\npartial_i32_up\t81\nselect_i32_up\t184\nsort_i32_down\t34\npartial_i32_down\t73\nselect_i32_down\t174\nsort_i64_up\t34\npartial_i64_up\t82\nselect_i64_up\t190\nsort_i64_down\t35\npartial_i64_down\t74\nselect_i64_down\t179\nsort_f16_up\t35\npartial_f16_up\t95\nselect_f16_up\t282\nsort_f16_down\t36\npartial_f16_down\t105\nselect_f16_down\t296\nsort_f32_up\t36\npartial_f32_up\t114\nselect_f32_up\t411\nsort_f32_down\t35\npartial_f32_down\t92\nselect_f32_down\t251\nsort_f64_up\t36\npartial_f64_up\t114\nselect_f64_up\t526\nsort_f64_down\t36\npartial_f64_down\t93\nselect_f64_down\t293\nsort_k32v32_up\t30\npartial_k32v32_up\t66\nselect_k32v32_up\t180\nsort_k32v32_down\t29\npartial_k32v32_down\t77\nselect_k32v32_down\t256\nsort_k64v64_up\t29\npartial_k64v64_up\t64\nselect_k64v64_up\t184\nsort_k64v64_down\t29\npartial_k64v64_down\t76\nselect_k64v64_down\t252\nsort_u128_up\t30\npartial_u128_up\t63\nselect_u128_up\t158\nsort_u128_down\t29\npartial_u128_down\t73\nselect_u128_down\t219\npanel_4_12\t331\npanel_8_12\t168\npanel_8_8\t203\npanel_4_16\t656\npanel_dot\t502\npanel_small\t472\npack_left_panel\t627\npack_right_panel\t648\ncombine_product\t439\nbatch_product\t115\ncubic_u8_1\t228\ncubic_u8_3\t77\ncubic_u8_4\t61\ncubic_u16_1\t229\ncubic_u16_3\t74\ncubic_u16_4\t60\ncubic_f32_1\t288\ncubic_f32_3\t129\ncubic_f32_4\t109\narea_float\t544\narea_signed\t402\narea_3_by_5\t161\nnearest_byte\t1864\nadaptive_mask\t1016\nadaptive_mask_inverse\t1018\nascii_pair\t240\ncopy_mask_8_1\t426\ncopy_mask_8_3\t318\ncopy_mask_16_1\t424\ncopy_mask_16_3\t371\ncopy_mask_32_1\t488\nsplit_8_4\t605\nsplit_16_2\t1445\nsplit_16_3\t1111\nsplit_16_4\t735\nsplit_32_2\t2507\nsplit_32_3\t1099\nsplit_32_4\t751\nsplit_64_2\t2119\nsplit_64_3\t1145\nsplit_64_4\t769\nmerge_8_4\t443\nmerge_16_2\t2179\nmerge_16_3\t914\nmerge_16_4\t875\nmerge_32_2\t2121\nmerge_32_3\t1105\nmerge_32_4\t807\nmerge_64_2\t2130\nmerge_64_3\t1150\nmerge_64_4\t796\nseparable_8u32s\t607\nseparable_8u32f\t310\nseparable_16s32f\t264\nsymmetric_32s8u\t502\nsymmetric_32f8u\t69\nsymmetric_32s16s\t514\nsymmetric_32f16s\t280\nsharpen_8u\t265\nsharpen_8u16s\t454\n");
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
        "sparse_probe_values" => run(
            rounds,
            8192,
            8320,
            129,
            4294967295,
            false,
            Some(uneven_matches),
            sparse_probe_values,
            |s| s as u16,
        ),
        "sparse_probe_cardinality" => run(
            rounds,
            8192,
            8320,
            1,
            4294967295,
            false,
            Some(uneven_matches),
            sparse_probe_cardinality,
            |s| s as u16,
        ),
        "sparse_probe_nonempty" => run(
            rounds,
            8192,
            8320,
            1,
            4294967295,
            false,
            Some(uneven_sets),
            sparse_probe_nonempty,
            |s| s as u16,
        ),
        "checksum" => run(
            rounds,
            4093,
            4349,
            1,
            4294967295,
            false,
            Some(polynomial),
            checksum,
            |s| s as u32,
        ),
        "checksum_copy" => run(
            rounds,
            4093,
            4349,
            4094,
            4294967295,
            false,
            Some(polynomial),
            checksum_copy,
            |s| s as u32,
        ),
        "repeat_previous" => run(
            rounds,
            4093,
            13,
            4106,
            4294967295,
            false,
            None,
            repeat_previous,
            |s| s as u8,
        ),
        "inflate_fixed" => run(
            rounds,
            4095,
            4351,
            20475,
            4294967295,
            false,
            Some(fixed_codes),
            inflate_fixed,
            |s| s as u8,
        ),
        "hash_chain" => run(
            rounds,
            4093,
            12540,
            4093,
            4294967295,
            false,
            Some(chain),
            hash_chain,
            |s| s as u32,
        ),
        "hash_chain_slow_roll" => run(
            rounds,
            4093,
            12540,
            4093,
            4294967295,
            false,
            Some(chain_slow_roll),
            hash_chain_slow_roll,
            |s| s as u32,
        ),
        "hash_chain_slow_knuth" => run(
            rounds,
            4093,
            12540,
            4093,
            4294967295,
            false,
            Some(chain_slow_knuth),
            hash_chain_slow_knuth,
            |s| s as u32,
        ),
        "token_masks" => run(
            rounds,
            251,
            16064,
            502,
            4294967295,
            false,
            None,
            token_masks,
            |s| s as u8,
        ),
        "ascii_block" => run(
            rounds,
            251,
            16064,
            251,
            4294967295,
            false,
            None,
            ascii_block,
            |s| s as u8,
        ),
        "continuation" => run(
            rounds,
            4093,
            4094,
            4093,
            4294967295,
            false,
            None,
            continuation,
            |s| s as u8,
        ),
        "parity_mask" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            parity_mask,
            |s| s as u64,
        ),
        "compact_block" => run(
            rounds,
            251,
            18072,
            16064,
            4294967295,
            false,
            None,
            compact_block,
            |s| s as u8,
        ),
        "escape_pairs" => run(
            rounds,
            6720,
            6720,
            6720,
            4294967295,
            false,
            Some(documents),
            escape_pairs,
            |s| s as u8,
        ),
        "string_spans" => run(
            rounds,
            6720,
            6720,
            6720,
            4294967295,
            false,
            Some(documents),
            string_spans,
            |s| s as u8,
        ),
        "token_starts" => run(
            rounds,
            6720,
            6720,
            6720,
            4294967295,
            false,
            Some(documents),
            token_starts,
            |s| s as u8,
        ),
        "remove_spaces" => run(
            rounds,
            6720,
            6720,
            6720,
            4294967295,
            false,
            Some(documents),
            remove_spaces,
            |s| s as u8,
        ),
        "structural_offsets" => run(
            rounds,
            6720,
            6720,
            6721,
            4294967295,
            false,
            Some(documents),
            structural_offsets,
            |s| s as u8,
        ),
        "strip_annotations" => run(
            rounds,
            5120,
            5120,
            5120,
            4294967295,
            false,
            Some(comments),
            strip_annotations,
            |s| s as u8,
        ),
        "valid_encoding" => run(
            rounds,
            1920,
            1920,
            1,
            4294967295,
            false,
            Some(multilingual),
            valid_encoding,
            |s| s as u8,
        ),
        "encoding_pairs" => run(
            rounds,
            4093,
            4094,
            4093,
            4294967295,
            false,
            None,
            encoding_pairs,
            |s| s as u8,
        ),
        "encoding_lengths" => run(
            rounds,
            4093,
            8188,
            4093,
            4294967295,
            false,
            None,
            encoding_lengths,
            |s| s as u8,
        ),
        "unfinished_sequence" => run(
            rounds,
            251,
            16064,
            251,
            4294967295,
            false,
            None,
            unfinished_sequence,
            |s| s as u8,
        ),
        "decimal_four" => run(
            rounds,
            1023,
            4092,
            1023,
            4294967295,
            false,
            Some(digits_four),
            decimal_four,
            |s| s as u8,
        ),
        "digits_only_four" => run(
            rounds,
            1023,
            4092,
            1023,
            4294967295,
            false,
            Some(almost_four),
            digits_only_four,
            |s| s as u8,
        ),
        "decimal_eight" => run(
            rounds,
            1023,
            8184,
            1023,
            4294967295,
            false,
            Some(digits_eight),
            decimal_eight,
            |s| s as u8,
        ),
        "digits_only_eight" => run(
            rounds,
            1023,
            8184,
            1023,
            4294967295,
            false,
            Some(almost_eight),
            digits_only_eight,
            |s| s as u8,
        ),
        "non_digit_bits" => run(
            rounds,
            1023,
            8184,
            1023,
            4294967295,
            false,
            Some(almost_eight),
            non_digit_bits,
            |s| s as u8,
        ),
        "copy_and_mark" => run(
            rounds,
            251,
            8032,
            10040,
            4294967295,
            false,
            None,
            copy_and_mark,
            |s| s as u8,
        ),
        "unescape_short" => run(
            rounds,
            3840,
            3840,
            3840,
            4294967295,
            false,
            Some(escaped_text),
            unescape_short,
            |s| s as u8,
        ),
        "encode_scalar" => run(
            rounds,
            160,
            960,
            480,
            4294967295,
            false,
            Some(encode_scalar_text),
            encode_scalar,
            |s| s as u8,
        ),
        "encode_surrogate" => run(
            rounds,
            160,
            960,
            480,
            4294967295,
            false,
            Some(encode_surrogate_text),
            encode_surrogate,
            |s| s as u8,
        ),
        "literal_tape" => run(
            rounds,
            4093,
            20466,
            4097,
            4294967295,
            false,
            Some(literal_array),
            literal_tape,
            |s| s as u8,
        ),
        "erode_row" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            erode_row,
            |s| s as u8,
        ),
        "erode_column" => run(
            rounds,
            4093,
            20485,
            4093,
            4294967295,
            false,
            None,
            erode_column,
            |s| s as u8,
        ),
        "erode_cross" => run(
            rounds,
            4093,
            12291,
            4093,
            4294967295,
            false,
            None,
            erode_cross,
            |s| s as u8,
        ),
        "dilate_row" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            dilate_row,
            |s| s as u8,
        ),
        "dilate_column" => run(
            rounds,
            4093,
            20485,
            4093,
            4294967295,
            false,
            None,
            dilate_column,
            |s| s as u8,
        ),
        "dilate_cross" => run(
            rounds,
            4093,
            12291,
            4093,
            4294967295,
            false,
            None,
            dilate_cross,
            |s| s as u8,
        ),
        "box_3" => run(
            rounds,
            4093,
            12291,
            4093,
            4294967295,
            false,
            None,
            box_3,
            |s| s as u8,
        ),
        "row_sum_3" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            row_sum_3,
            |s| s as u8,
        ),
        "row_square_3" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            row_square_3,
            |s| s as u8,
        ),
        "column_sum_3" => run(
            rounds,
            4093,
            12291,
            4093,
            4294967295,
            false,
            None,
            column_sum_3,
            |s| s as u8,
        ),
        "box_5" => run(
            rounds,
            4093,
            20485,
            4093,
            4294967295,
            false,
            None,
            box_5,
            |s| s as u8,
        ),
        "row_sum_5" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            row_sum_5,
            |s| s as u8,
        ),
        "row_square_5" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            row_square_5,
            |s| s as u8,
        ),
        "column_sum_5" => run(
            rounds,
            4093,
            20485,
            4093,
            4294967295,
            false,
            None,
            column_sum_5,
            |s| s as u8,
        ),
        "rolling_sum" => run(
            rounds,
            4093,
            4108,
            4093,
            4294967295,
            false,
            None,
            rolling_sum,
            |s| s as u8,
        ),
        "rolling_squares" => run(
            rounds,
            4093,
            4108,
            4093,
            4294967295,
            false,
            None,
            rolling_squares,
            |s| s as u8,
        ),
        "integral_gray" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            Some(integral_inputs),
            integral_gray,
            |s| s as u32,
        ),
        "integral_moments" => run(
            rounds,
            4093,
            12279,
            8186,
            4294967295,
            false,
            Some(integral_inputs),
            integral_moments,
            |s| s as u32,
        ),
        "median_3" => run(
            rounds,
            509,
            1539,
            509,
            4294967295,
            false,
            None,
            median_3,
            |s| s as u8,
        ),
        "median_5" => run(
            rounds,
            509,
            2565,
            509,
            4294967295,
            false,
            None,
            median_5,
            |s| s as u8,
        ),
        "multiply_alpha" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            multiply_alpha,
            |s| s as u8,
        ),
        "straight_color" => run(
            rounds,
            4093,
            16372,
            16372,
            4294967295,
            false,
            None,
            straight_color,
            |s| s as u8,
        ),
        "expand_565_gray" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            expand_565_gray,
            |s| s as u16,
        ),
        "expand_565_rgb" => run(
            rounds,
            4093,
            4093,
            12279,
            4294967295,
            false,
            None,
            expand_565_rgb,
            |s| s as u16,
        ),
        "gray_565" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            gray_565,
            |s| s as u8,
        ),
        "full_uv" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            full_uv,
            |s| s as u8,
        ),
        "from_full_uv" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            from_full_uv,
            |s| s as u8,
        ),
        "full_red_blue" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            full_red_blue,
            |s| s as u8,
        ),
        "from_full_red_blue" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            from_full_red_blue,
            |s| s as u8,
        ),
        "decode_packed" => run(
            rounds,
            1021,
            4084,
            6126,
            4294967295,
            false,
            None,
            decode_packed,
            |s| s as u8,
        ),
        "encode_packed" => run(
            rounds,
            1021,
            6126,
            4084,
            4294967295,
            false,
            None,
            encode_packed,
            |s| s as u8,
        ),
        "decode_semi" => run(
            rounds,
            1021,
            6126,
            12252,
            4294967295,
            false,
            None,
            decode_semi,
            |s| s as u8,
        ),
        "encode_semi" => run(
            rounds,
            1021,
            12252,
            6126,
            4294967295,
            false,
            None,
            encode_semi,
            |s| s as u8,
        ),
        "decode_planar" => run(
            rounds,
            1021,
            6126,
            12252,
            4294967295,
            false,
            None,
            decode_planar,
            |s| s as u8,
        ),
        "encode_planar" => run(
            rounds,
            1021,
            12252,
            6126,
            4294967295,
            false,
            None,
            encode_planar,
            |s| s as u8,
        ),
        "to_xyz" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            to_xyz,
            |s| s as u8,
        ),
        "from_xyz" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            from_xyz,
            |s| s as u8,
        ),
        "hue_value" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            hue_value,
            |s| s as u8,
        ),
        "hue_lightness" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(unit_pixels),
            hue_lightness,
            |s| s as f32,
        ),
        "from_value" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(hue_pixels),
            from_value,
            |s| s as f32,
        ),
        "from_lightness" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(hue_pixels),
            from_lightness,
            |s| s as f32,
        ),
        "affine_nearest_u8_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            affine_nearest_u8_1,
            |s| s as u8,
        ),
        "affine_nearest_u8_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            affine_nearest_u8_3,
            |s| s as u8,
        ),
        "affine_nearest_u8_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            affine_nearest_u8_4,
            |s| s as u8,
        ),
        "affine_nearest_u16_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            affine_nearest_u16_1,
            |s| s as u16,
        ),
        "affine_nearest_u16_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            affine_nearest_u16_3,
            |s| s as u16,
        ),
        "affine_nearest_u16_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            affine_nearest_u16_4,
            |s| s as u16,
        ),
        "affine_nearest_f32_1" => run(
            rounds,
            1019,
            4096,
            1019,
            65535,
            false,
            None,
            affine_nearest_f32_1,
            |s| s as f32,
        ),
        "affine_nearest_f32_3" => run(
            rounds,
            1019,
            12288,
            3057,
            65535,
            false,
            None,
            affine_nearest_f32_3,
            |s| s as f32,
        ),
        "affine_nearest_f32_4" => run(
            rounds,
            1019,
            16384,
            4076,
            65535,
            false,
            None,
            affine_nearest_f32_4,
            |s| s as f32,
        ),
        "affine_linear_u8_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            affine_linear_u8_1,
            |s| s as u8,
        ),
        "affine_linear_u8_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            affine_linear_u8_3,
            |s| s as u8,
        ),
        "affine_linear_u8_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            affine_linear_u8_4,
            |s| s as u8,
        ),
        "affine_linear_u16_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            affine_linear_u16_1,
            |s| s as u16,
        ),
        "affine_linear_u16_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            affine_linear_u16_3,
            |s| s as u16,
        ),
        "affine_linear_u16_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            affine_linear_u16_4,
            |s| s as u16,
        ),
        "affine_linear_f32_1" => run(
            rounds,
            1019,
            4096,
            1019,
            65535,
            false,
            None,
            affine_linear_f32_1,
            |s| s as f32,
        ),
        "affine_linear_f32_3" => run(
            rounds,
            1019,
            12288,
            3057,
            65535,
            false,
            None,
            affine_linear_f32_3,
            |s| s as f32,
        ),
        "affine_linear_f32_4" => run(
            rounds,
            1019,
            16384,
            4076,
            65535,
            false,
            None,
            affine_linear_f32_4,
            |s| s as f32,
        ),
        "perspective_nearest_u8_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            perspective_nearest_u8_1,
            |s| s as u8,
        ),
        "perspective_nearest_u8_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            perspective_nearest_u8_3,
            |s| s as u8,
        ),
        "perspective_nearest_u8_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            perspective_nearest_u8_4,
            |s| s as u8,
        ),
        "perspective_nearest_u16_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            perspective_nearest_u16_1,
            |s| s as u16,
        ),
        "perspective_nearest_u16_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            perspective_nearest_u16_3,
            |s| s as u16,
        ),
        "perspective_nearest_u16_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            perspective_nearest_u16_4,
            |s| s as u16,
        ),
        "perspective_nearest_f32_1" => run(
            rounds,
            1019,
            4096,
            1019,
            65535,
            false,
            None,
            perspective_nearest_f32_1,
            |s| s as f32,
        ),
        "perspective_nearest_f32_3" => run(
            rounds,
            1019,
            12288,
            3057,
            65535,
            false,
            None,
            perspective_nearest_f32_3,
            |s| s as f32,
        ),
        "perspective_nearest_f32_4" => run(
            rounds,
            1019,
            16384,
            4076,
            65535,
            false,
            None,
            perspective_nearest_f32_4,
            |s| s as f32,
        ),
        "perspective_linear_u8_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            perspective_linear_u8_1,
            |s| s as u8,
        ),
        "perspective_linear_u8_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            perspective_linear_u8_3,
            |s| s as u8,
        ),
        "perspective_linear_u8_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            perspective_linear_u8_4,
            |s| s as u8,
        ),
        "perspective_linear_u16_1" => run(
            rounds,
            1019,
            4096,
            1019,
            4294967295,
            false,
            None,
            perspective_linear_u16_1,
            |s| s as u16,
        ),
        "perspective_linear_u16_3" => run(
            rounds,
            1019,
            12288,
            3057,
            4294967295,
            false,
            None,
            perspective_linear_u16_3,
            |s| s as u16,
        ),
        "perspective_linear_u16_4" => run(
            rounds,
            1019,
            16384,
            4076,
            4294967295,
            false,
            None,
            perspective_linear_u16_4,
            |s| s as u16,
        ),
        "perspective_linear_f32_1" => run(
            rounds,
            1019,
            4096,
            1019,
            65535,
            false,
            None,
            perspective_linear_f32_1,
            |s| s as f32,
        ),
        "perspective_linear_f32_3" => run(
            rounds,
            1019,
            12288,
            3057,
            65535,
            false,
            None,
            perspective_linear_f32_3,
            |s| s as f32,
        ),
        "perspective_linear_f32_4" => run(
            rounds,
            1019,
            16384,
            4076,
            65535,
            false,
            None,
            perspective_linear_f32_4,
            |s| s as f32,
        ),
        "mapped_nearest_u8_1" => run(
            rounds,
            1019,
            6134,
            1019,
            4294967295,
            false,
            None,
            mapped_nearest_u8_1,
            |s| s as u8,
        ),
        "mapped_nearest_u8_3" => run(
            rounds,
            1019,
            14326,
            3057,
            4294967295,
            false,
            None,
            mapped_nearest_u8_3,
            |s| s as u8,
        ),
        "mapped_nearest_u8_4" => run(
            rounds,
            1019,
            18422,
            4076,
            4294967295,
            false,
            None,
            mapped_nearest_u8_4,
            |s| s as u8,
        ),
        "mapped_nearest_u16_1" => run(
            rounds,
            1019,
            6134,
            1019,
            4294967295,
            false,
            None,
            mapped_nearest_u16_1,
            |s| s as u16,
        ),
        "mapped_nearest_u16_3" => run(
            rounds,
            1019,
            14326,
            3057,
            4294967295,
            false,
            None,
            mapped_nearest_u16_3,
            |s| s as u16,
        ),
        "mapped_nearest_u16_4" => run(
            rounds,
            1019,
            18422,
            4076,
            4294967295,
            false,
            None,
            mapped_nearest_u16_4,
            |s| s as u16,
        ),
        "mapped_nearest_f32_1" => run(
            rounds,
            1019,
            6134,
            1019,
            65535,
            false,
            None,
            mapped_nearest_f32_1,
            |s| s as f32,
        ),
        "mapped_nearest_f32_3" => run(
            rounds,
            1019,
            14326,
            3057,
            65535,
            false,
            None,
            mapped_nearest_f32_3,
            |s| s as f32,
        ),
        "mapped_nearest_f32_4" => run(
            rounds,
            1019,
            18422,
            4076,
            65535,
            false,
            None,
            mapped_nearest_f32_4,
            |s| s as f32,
        ),
        "mapped_linear_u8_1" => run(
            rounds,
            1019,
            6134,
            1019,
            4294967295,
            false,
            None,
            mapped_linear_u8_1,
            |s| s as u8,
        ),
        "mapped_linear_u8_3" => run(
            rounds,
            1019,
            14326,
            3057,
            4294967295,
            false,
            None,
            mapped_linear_u8_3,
            |s| s as u8,
        ),
        "mapped_linear_u8_4" => run(
            rounds,
            1019,
            18422,
            4076,
            4294967295,
            false,
            None,
            mapped_linear_u8_4,
            |s| s as u8,
        ),
        "mapped_linear_u16_1" => run(
            rounds,
            1019,
            6134,
            1019,
            4294967295,
            false,
            None,
            mapped_linear_u16_1,
            |s| s as u16,
        ),
        "mapped_linear_u16_3" => run(
            rounds,
            1019,
            14326,
            3057,
            4294967295,
            false,
            None,
            mapped_linear_u16_3,
            |s| s as u16,
        ),
        "mapped_linear_u16_4" => run(
            rounds,
            1019,
            18422,
            4076,
            4294967295,
            false,
            None,
            mapped_linear_u16_4,
            |s| s as u16,
        ),
        "mapped_linear_f32_1" => run(
            rounds,
            1019,
            6134,
            1019,
            65535,
            false,
            None,
            mapped_linear_f32_1,
            |s| s as f32,
        ),
        "mapped_linear_f32_3" => run(
            rounds,
            1019,
            14326,
            3057,
            65535,
            false,
            None,
            mapped_linear_f32_3,
            |s| s as f32,
        ),
        "mapped_linear_f32_4" => run(
            rounds,
            1019,
            18422,
            4076,
            65535,
            false,
            None,
            mapped_linear_f32_4,
            |s| s as f32,
        ),
        "first_nonzero" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            Some(sparse_tail),
            first_nonzero,
            |s| s as u8,
        ),
        "first_zero" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            Some(dense_tail),
            first_zero,
            |s| s as u8,
        ),
        "radii_points" => run(
            rounds,
            4096,
            8192,
            4097,
            63,
            false,
            None,
            radii_points,
            |s| s as f32,
        ),
        "radii_grid" => run(rounds, 4096, 4096, 4097, 63, false, None, radii_grid, |s| {
            s as f32
        }),
        "edge_strength" => run(
            rounds,
            4093,
            8186,
            4093,
            2047,
            false,
            None,
            edge_strength,
            |s| s as u16,
        ),
        "edge_energy" => run(
            rounds,
            4093,
            8186,
            4093,
            2047,
            false,
            None,
            edge_energy,
            |s| s as u16,
        ),
        "edge_mask" => run(rounds, 4093, 4093, 4093, 3, false, None, edge_mask, |s| {
            s as u8
        }),
        "sobel_pair" => run(
            rounds,
            4093,
            12291,
            8186,
            4294967295,
            false,
            None,
            sobel_pair,
            |s| s as u8,
        ),
        "gradient_tensor" => run(
            rounds,
            4093,
            8186,
            12279,
            65535,
            false,
            None,
            gradient_tensor,
            |s| s as f32,
        ),
        "corner_min" => run(
            rounds,
            4093,
            12279,
            4093,
            65535,
            false,
            None,
            corner_min,
            |s| s as f32,
        ),
        "corner_harris" => run(
            rounds,
            4093,
            12279,
            4093,
            65535,
            false,
            None,
            corner_harris,
            |s| s as f32,
        ),
        "corner_curvature" => run(
            rounds,
            4093,
            20465,
            4093,
            65535,
            false,
            None,
            corner_curvature,
            |s| s as f32,
        ),
        "mosaic_gray" => run(
            rounds,
            4093,
            24564,
            8186,
            4294967295,
            false,
            None,
            mosaic_gray,
            |s| s as u8,
        ),
        "mosaic_rgb" => run(
            rounds,
            4093,
            24564,
            24558,
            4294967295,
            false,
            None,
            mosaic_rgb,
            |s| s as u8,
        ),
        "mosaic_rgba" => run(
            rounds,
            4093,
            24564,
            32744,
            4294967295,
            false,
            None,
            mosaic_rgba,
            |s| s as u8,
        ),
        "mosaic_rgb_ea" => run(
            rounds,
            4093,
            24564,
            24558,
            4294967295,
            false,
            None,
            mosaic_rgb_ea,
            |s| s as u8,
        ),
        "horizontal_3n121" => run(
            rounds,
            4093,
            4095,
            4093,
            4294967295,
            false,
            None,
            horizontal_3n121,
            |s| s as u8,
        ),
        "horizontal_3naba" => run(
            rounds,
            4093,
            4095,
            4093,
            4294967295,
            false,
            None,
            horizontal_3naba,
            |s| s as u8,
        ),
        "horizontal_5n14641" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            horizontal_5n14641,
            |s| s as u8,
        ),
        "horizontal_5nabcba" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            horizontal_5nabcba,
            |s| s as u8,
        ),
        "horizontal_ona_yzy_a" => run(
            rounds,
            4093,
            4099,
            4093,
            4294967295,
            false,
            None,
            horizontal_ona_yzy_a,
            |s| s as u8,
        ),
        "vertical_3n121" => run(
            rounds,
            4093,
            12279,
            4093,
            65279,
            false,
            None,
            vertical_3n121,
            |s| s as u16,
        ),
        "vertical_3n" => run(
            rounds,
            4093,
            12279,
            4093,
            65279,
            false,
            None,
            vertical_3n,
            |s| s as u16,
        ),
        "vertical_5n14641" => run(
            rounds,
            4093,
            20465,
            4093,
            65279,
            false,
            None,
            vertical_5n14641,
            |s| s as u16,
        ),
        "vertical_5n" => run(
            rounds,
            4093,
            20465,
            4093,
            65279,
            false,
            None,
            vertical_5n,
            |s| s as u16,
        ),
        "vertical_ona_yzy_a" => run(
            rounds,
            4093,
            28651,
            4093,
            65279,
            false,
            None,
            vertical_ona_yzy_a,
            |s| s as u16,
        ),
        "kernel_row" => run(
            rounds,
            4093,
            4097,
            4093,
            65535,
            false,
            None,
            kernel_row,
            |s| s as f32,
        ),
        "kernel_row_symmetric" => run(
            rounds,
            4093,
            4097,
            4093,
            65535,
            false,
            None,
            kernel_row_symmetric,
            |s| s as f32,
        ),
        "kernel_column" => run(
            rounds,
            4093,
            20485,
            4093,
            65535,
            false,
            None,
            kernel_column,
            |s| s as f32,
        ),
        "kernel_column_symmetric" => run(
            rounds,
            4093,
            20485,
            4093,
            65535,
            false,
            None,
            kernel_column_symmetric,
            |s| s as f32,
        ),
        "kernel_full" => run(
            rounds,
            4093,
            12291,
            4093,
            65535,
            false,
            None,
            kernel_full,
            |s| s as f32,
        ),
        "decimate_1" => run(
            rounds,
            2047,
            4097,
            2047,
            4294967295,
            false,
            None,
            decimate_1,
            |s| s as u8,
        ),
        "decimate_2" => run(
            rounds,
            2047,
            8194,
            4094,
            4294967295,
            false,
            None,
            decimate_2,
            |s| s as u8,
        ),
        "decimate_3" => run(
            rounds,
            2047,
            12291,
            6141,
            4294967295,
            false,
            None,
            decimate_3,
            |s| s as u8,
        ),
        "decimate_4" => run(
            rounds,
            2047,
            16388,
            8188,
            4294967295,
            false,
            None,
            decimate_4,
            |s| s as u8,
        ),
        "decimate_vertical" => run(
            rounds,
            4093,
            20465,
            4093,
            4095,
            false,
            None,
            decimate_vertical,
            |s| s as u16,
        ),
        "insert_horizontal" => run(
            rounds,
            4093,
            4095,
            8186,
            4294967295,
            false,
            None,
            insert_horizontal,
            |s| s as u8,
        ),
        "insert_vertical" => run(
            rounds,
            4093,
            12279,
            8186,
            2040,
            false,
            None,
            insert_vertical,
            |s| s as u32,
        ),
        "insert_vertical_single" => run(
            rounds,
            4093,
            12279,
            4093,
            2040,
            false,
            None,
            insert_vertical_single,
            |s| s as u32,
        ),
        "sample_patch" => run(
            rounds,
            4093,
            8188,
            4093,
            4294967295,
            false,
            None,
            sample_patch,
            |s| s as u8,
        ),
        "triangle_row" => run(
            rounds,
            4093,
            4095,
            4093,
            4294967295,
            false,
            None,
            triangle_row,
            |s| s as u8,
        ),
        "triangle_column" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            triangle_column,
            |s| s as u8,
        ),
        "histogram_bins" => run(
            rounds,
            4093,
            4093,
            256,
            4294967295,
            false,
            None,
            histogram_bins,
            |s| s as u16,
        ),
        "bins_chi" => run(rounds, 4093, 8186, 1, 65535, false, None, bins_chi, |s| {
            s as f32
        }),
        "bins_chi_alt" => run(
            rounds,
            4093,
            8186,
            1,
            65535,
            false,
            None,
            bins_chi_alt,
            |s| s as f32,
        ),
        "bins_correlation" => run(
            rounds,
            4093,
            8186,
            1,
            65535,
            false,
            None,
            bins_correlation,
            |s| s as f32,
        ),
        "bins_intersection" => run(
            rounds,
            4093,
            8186,
            1,
            65535,
            false,
            None,
            bins_intersection,
            |s| s as f32,
        ),
        "bins_bhattacharyya" => run(
            rounds,
            4093,
            8186,
            1,
            65535,
            false,
            None,
            bins_bhattacharyya,
            |s| s as f32,
        ),
        "range_weights" => run(
            rounds,
            256,
            257,
            256,
            65535,
            false,
            None,
            range_weights,
            |s| s as f32,
        ),
        "bilateral_bytes" => run(
            rounds,
            4093,
            12548,
            4093,
            65535,
            false,
            Some(bilateral_bytes_input),
            bilateral_bytes,
            |s| s as f32,
        ),
        "bilateral_float" => run(
            rounds,
            4093,
            12548,
            4093,
            65535,
            false,
            Some(bilateral_float_input),
            bilateral_float,
            |s| s as f32,
        ),
        "hann_outer" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            hann_outer,
            |s| s as f32,
        ),
        "chamfer_3" => run(
            rounds,
            4093,
            12291,
            4093,
            16777215,
            false,
            None,
            chamfer_3,
            |s| s as u32,
        ),
        "chamfer_5" => run(
            rounds,
            4093,
            12291,
            4093,
            16777215,
            false,
            None,
            chamfer_5,
            |s| s as u32,
        ),
        "distance_float" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            distance_float,
            |s| s as u32,
        ),
        "transpose_wide_pixels" => run(
            rounds,
            509,
            12216,
            12216,
            4294967295,
            false,
            None,
            transpose_wide_pixels,
            |s| s as u16,
        ),
        "reverse_rows" => run(
            rounds,
            251,
            16064,
            16064,
            4294967295,
            false,
            None,
            reverse_rows,
            |s| s as u8,
        ),
        "locations" => run(rounds, 4093, 4093, 8187, 1, false, None, locations, |s| {
            s as u8
        }),
        "occupied_1" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            occupied_1,
            |s| s as u8,
        ),
        "occupied_2" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            occupied_2,
            |s| s as u8,
        ),
        "occupied_4" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            None,
            occupied_4,
            |s| s as u8,
        ),
        "different_2" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            different_2,
            |s| s as u8,
        ),
        "different_4" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            different_4,
            |s| s as u8,
        ),
        "byte_cube" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            byte_cube,
            |s| s as u8,
        ),
        "positive_part" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            positive_part,
            |s| s as f32,
        ),
        "math_exp" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            math_exp,
            |s| s as f32,
        ),
        "math_ln" => run(rounds, 4093, 4093, 4093, 65535, false, None, math_ln, |s| {
            s as f32
        }),
        "math_sin" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            math_sin,
            |s| s as f32,
        ),
        "math_cos" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            math_cos,
            |s| s as f32,
        ),
        "math_tanh" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            math_tanh,
            |s| s as f32,
        ),
        "rotate_pair" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            rotate_pair,
            |s| s as f32,
        ),
        "rotate_norms" => run(
            rounds,
            4093,
            8186,
            8188,
            65535,
            false,
            None,
            rotate_norms,
            |s| s as f32,
        ),
        "dot_double" => run(rounds, 4093, 8186, 1, 65535, false, None, dot_double, |s| {
            s as f32
        }),
        "matrix_inverse_two" => run(
            rounds,
            4093,
            16372,
            16372,
            65535,
            false,
            None,
            matrix_inverse_two,
            |s| s as f32,
        ),
        "widen_real_8" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            widen_real_8,
            |s| s as u8,
        ),
        "rounded_8" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            rounded_8,
            |s| s as f32,
        ),
        "widen_real_16" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            widen_real_16,
            |s| s as u16,
        ),
        "rounded_16" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            rounded_16,
            |s| s as f32,
        ),
        "add_bias" => run(
            rounds,
            4093,
            4096,
            4093,
            65535,
            false,
            None,
            add_bias,
            |s| s as f32,
        ),
        "encode_half" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            Some(signed_reals),
            encode_half,
            |s| s as f32,
        ),
        "decode_half" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            Some(finite_half),
            decode_half,
            |s| s as u16,
        ),
        "encode_bfloat" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            Some(signed_reals),
            encode_bfloat,
            |s| s as f32,
        ),
        "decode_bfloat" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            Some(finite_bfloat),
            decode_bfloat,
            |s| s as u16,
        ),
        "encode_tiny" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            Some(small_reals),
            encode_tiny,
            |s| s as f32,
        ),
        "decode_tiny" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            Some(finite_tiny),
            decode_tiny,
            |s| s as u8,
        ),
        "encode_tiny_unsigned_zero" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            Some(small_reals),
            encode_tiny_unsigned_zero,
            |s| s as f32,
        ),
        "decode_tiny_unsigned_zero" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            Some(finite_tiny_unsigned_zero),
            decode_tiny_unsigned_zero,
            |s| s as u8,
        ),
        "dot_u8" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            dot_u8,
            |s| s as u8,
        ),
        "dot_u16" => run(
            rounds,
            4093,
            8186,
            1,
            4294967295,
            false,
            None,
            dot_u16,
            |s| s as u16,
        ),
        "points_diag" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            points_diag,
            |s| s as f32,
        ),
        "points_full" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            points_full,
            |s| s as f32,
        ),
        "points_perspective" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            points_perspective,
            |s| s as f32,
        ),
        "matrix_real" => run(
            rounds,
            63,
            2449,
            1008,
            65535,
            false,
            None,
            matrix_real,
            |s| s as f32,
        ),
        "matrix_complex" => run(
            rounds,
            63,
            4898,
            2016,
            65535,
            false,
            None,
            matrix_complex,
            |s| s as f32,
        ),
        "gram_rows" => run(rounds, 32, 1024, 1024, 65535, false, None, gram_rows, |s| {
            s as f32
        }),
        "gram_columns" => run(
            rounds,
            32,
            1024,
            1024,
            65535,
            false,
            None,
            gram_columns,
            |s| s as f32,
        ),
        "quadratic_distance" => run(
            rounds,
            63,
            4095,
            1,
            65535,
            false,
            None,
            quadratic_distance,
            |s| s as f32,
        ),
        "map_planes_rounded" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            map_planes_rounded,
            |s| s as f32,
        ),
        "map_planes_fixed" => run(
            rounds,
            4093,
            8186,
            12279,
            65535,
            false,
            None,
            map_planes_fixed,
            |s| s as f32,
        ),
        "map_pairs_rounded" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            map_pairs_rounded,
            |s| s as f32,
        ),
        "map_pairs_fixed" => run(
            rounds,
            4093,
            8186,
            12279,
            65535,
            false,
            None,
            map_pairs_fixed,
            |s| s as f32,
        ),
        "restore_map_planes" => run(
            rounds,
            4093,
            12279,
            8186,
            1023,
            false,
            None,
            restore_map_planes,
            |s| s as u16,
        ),
        "restore_map_pairs" => run(
            rounds,
            4093,
            12279,
            8186,
            1023,
            false,
            None,
            restore_map_pairs,
            |s| s as u16,
        ),
        "project_affine_round" => run(
            rounds,
            4093,
            8186,
            8186,
            1048575,
            false,
            None,
            project_affine_round,
            |s| s as u32,
        ),
        "project_affine_grid" => run(
            rounds,
            4093,
            8186,
            12279,
            1048575,
            false,
            None,
            project_affine_grid,
            |s| s as u32,
        ),
        "project_rational_round" => run(
            rounds,
            4093,
            2,
            8186,
            255,
            false,
            None,
            project_rational_round,
            |s| s as f32,
        ),
        "project_rational_grid" => run(
            rounds,
            4093,
            2,
            12279,
            255,
            false,
            None,
            project_rational_grid,
            |s| s as f32,
        ),
        "distortion" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            distortion,
            |s| s as f32,
        ),
        "sample_column_2" => run(
            rounds,
            4093,
            8186,
            4093,
            65535,
            false,
            None,
            sample_column_2,
            |s| s as f32,
        ),
        "sample_grid_2" => run(
            rounds,
            1021,
            5117,
            1021,
            65535,
            false,
            None,
            sample_grid_2,
            |s| s as f32,
        ),
        "sample_column_4" => run(
            rounds,
            4093,
            16372,
            4093,
            65535,
            false,
            None,
            sample_column_4,
            |s| s as f32,
        ),
        "sample_column_8" => run(
            rounds,
            4093,
            32744,
            4093,
            65535,
            false,
            None,
            sample_column_8,
            |s| s as f32,
        ),
        "sample_grid_8" => run(
            rounds,
            1021,
            5117,
            1021,
            65535,
            false,
            None,
            sample_grid_8,
            |s| s as f32,
        ),
        "sample_row_float" => run(
            rounds,
            4093,
            4349,
            4093,
            65535,
            false,
            None,
            sample_row_float,
            |s| s as f32,
        ),
        "sample_row_byte" => run(
            rounds,
            4093,
            4349,
            4093,
            4294967295,
            false,
            None,
            sample_row_byte,
            |s| s as u8,
        ),
        "split_complex" => run(
            rounds,
            1021,
            2042,
            2042,
            65535,
            false,
            None,
            split_complex,
            |s| s as f32,
        ),
        "join_complex" => run(
            rounds,
            1021,
            2042,
            2042,
            65535,
            false,
            None,
            join_complex,
            |s| s as f32,
        ),
        "real_output" => run(
            rounds,
            1021,
            1021,
            1021,
            65535,
            false,
            None,
            real_output,
            |s| s as f32,
        ),
        "even_reverse_odd" => run(
            rounds,
            1021,
            2042,
            2042,
            65535,
            false,
            None,
            even_reverse_odd,
            |s| s as f32,
        ),
        "undo_cosine_order" => run(
            rounds,
            1021,
            4084,
            4084,
            65535,
            false,
            None,
            undo_cosine_order,
            |s| s as f32,
        ),
        "input_butterfly_2" => run(
            rounds,
            251,
            1004,
            1004,
            65535,
            false,
            None,
            input_butterfly_2,
            |s| s as f32,
        ),
        "input_butterfly_3" => run(
            rounds,
            251,
            1506,
            1506,
            65535,
            false,
            None,
            input_butterfly_3,
            |s| s as f32,
        ),
        "input_butterfly_4" => run(
            rounds,
            251,
            2008,
            2008,
            65535,
            false,
            None,
            input_butterfly_4,
            |s| s as f32,
        ),
        "input_butterfly_5" => run(
            rounds,
            251,
            2510,
            2510,
            65535,
            false,
            None,
            input_butterfly_5,
            |s| s as f32,
        ),
        "input_butterfly_8" => run(
            rounds,
            251,
            4016,
            4016,
            65535,
            false,
            None,
            input_butterfly_8,
            |s| s as f32,
        ),
        "middle_butterfly_3" => run(
            rounds,
            251,
            2510,
            1506,
            65535,
            false,
            Some(roots_3),
            middle_butterfly_3,
            |s| s as f32,
        ),
        "middle_butterfly_4" => run(
            rounds,
            251,
            3514,
            2008,
            65535,
            false,
            Some(roots_4),
            middle_butterfly_4,
            |s| s as f32,
        ),
        "middle_butterfly_5" => run(
            rounds,
            251,
            4518,
            2510,
            65535,
            false,
            Some(roots_5),
            middle_butterfly_5,
            |s| s as f32,
        ),
        "middle_butterfly_7" => run(
            rounds,
            251,
            6526,
            3514,
            65535,
            false,
            Some(roots_7),
            middle_butterfly_7,
            |s| s as f32,
        ),
        "middle_butterfly_8" => run(
            rounds,
            251,
            7530,
            4016,
            65535,
            false,
            Some(roots_8),
            middle_butterfly_8,
            |s| s as f32,
        ),
        "last_butterfly_4" => run(
            rounds,
            251,
            3514,
            2008,
            65535,
            false,
            Some(roots_4),
            last_butterfly_4,
            |s| s as f32,
        ),
        "last_butterfly_8" => run(
            rounds,
            251,
            7530,
            4016,
            65535,
            false,
            Some(roots_8),
            last_butterfly_8,
            |s| s as f32,
        ),
        "forward_spectrum_mix" => run(
            rounds,
            1021,
            10210,
            4084,
            65535,
            false,
            Some(mix_roots),
            forward_spectrum_mix,
            |s| s as f32,
        ),
        "forward_cosine_mix" => run(
            rounds,
            1021,
            10210,
            4084,
            65535,
            false,
            Some(mix_roots),
            forward_cosine_mix,
            |s| s as f32,
        ),
        "inverse_spectrum_mix" => run(
            rounds,
            1021,
            10210,
            4084,
            65535,
            false,
            Some(mix_roots),
            inverse_spectrum_mix,
            |s| s as f32,
        ),
        "inverse_cosine_mix" => run(
            rounds,
            1021,
            10210,
            4084,
            65535,
            false,
            Some(mix_roots),
            inverse_cosine_mix,
            |s| s as f32,
        ),
        "unit_roots" => run(
            rounds,
            4093,
            4094,
            8186,
            65535,
            false,
            None,
            unit_roots,
            |s| s as f32,
        ),
        "lower_bound_search" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            Some(probe_inputs),
            lower_bound_search,
            |s| s as u16,
        ),
        "member_search" => run(
            rounds,
            4096,
            8192,
            4096,
            4294967295,
            false,
            Some(probe_inputs),
            member_search,
            |s| s as u16,
        ),
        "is_ordered" => run(
            rounds,
            4093,
            4093,
            1,
            4294967295,
            false,
            Some(sorted_values),
            is_ordered,
            |s| s as u16,
        ),
        "key_length" => run(
            rounds,
            1009,
            65585,
            1009,
            4294967295,
            false,
            Some(object_keys),
            key_length,
            |s| s as u8,
        ),
        "match_key" => run(
            rounds,
            1009,
            65585,
            1009,
            4294967295,
            false,
            Some(object_keys),
            match_key,
            |s| s as u8,
        ),
        "broadcast_pixel" => run(
            rounds,
            4093,
            3,
            4093,
            4294967295,
            false,
            None,
            broadcast_pixel,
            |s| s as u8,
        ),
        "swap_outer_16" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            swap_outer_16,
            |s| s as u16,
        ),
        "swap_outer_32" => run(
            rounds,
            4093,
            12279,
            12279,
            4294967295,
            false,
            None,
            swap_outer_32,
            |s| s as u32,
        ),
        "resize_gather_2" => run(
            rounds,
            4093,
            4349,
            4093,
            4294967295,
            false,
            None,
            resize_gather_2,
            |s| s as u16,
        ),
        "resize_gather_3" => run(
            rounds,
            4093,
            4861,
            12279,
            4294967295,
            false,
            None,
            resize_gather_3,
            |s| s as u8,
        ),
        "phase_degrees" => run(
            rounds,
            4093,
            8186,
            4093,
            65535,
            false,
            None,
            phase_degrees,
            |s| s as f32,
        ),
        "radius_angle" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            radius_angle,
            |s| s as f32,
        ),
        "sine_cosine" => run(
            rounds,
            4093,
            4093,
            8186,
            65535,
            false,
            None,
            sine_cosine,
            |s| s as f32,
        ),
        "cartesian" => run(
            rounds,
            4093,
            8186,
            8186,
            65535,
            false,
            None,
            cartesian,
            |s| s as f32,
        ),
        "sanitize_half" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            sanitize_half,
            |s| s as u16,
        ),
        "all_finite_half_1" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            all_finite_half_1,
            |s| s as u16,
        ),
        "all_finite_half_2" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            all_finite_half_2,
            |s| s as u16,
        ),
        "all_finite_half_3" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            all_finite_half_3,
            |s| s as u16,
        ),
        "all_finite_half_4" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            all_finite_half_4,
            |s| s as u16,
        ),
        "sanitize_bfloat" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            sanitize_bfloat,
            |s| s as u16,
        ),
        "all_finite_bfloat_1" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            all_finite_bfloat_1,
            |s| s as u16,
        ),
        "all_finite_bfloat_2" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            all_finite_bfloat_2,
            |s| s as u16,
        ),
        "all_finite_bfloat_3" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            all_finite_bfloat_3,
            |s| s as u16,
        ),
        "all_finite_bfloat_4" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            all_finite_bfloat_4,
            |s| s as u16,
        ),
        "sanitize_tiny" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            sanitize_tiny,
            |s| s as u8,
        ),
        "all_finite_tiny_1" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_1,
            |s| s as u8,
        ),
        "all_finite_tiny_2" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_2,
            |s| s as u8,
        ),
        "all_finite_tiny_3" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_3,
            |s| s as u8,
        ),
        "all_finite_tiny_4" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_4,
            |s| s as u8,
        ),
        "sanitize_tiny_unsigned_zero" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            sanitize_tiny_unsigned_zero,
            |s| s as u8,
        ),
        "all_finite_tiny_unsigned_zero_1" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_unsigned_zero_1,
            |s| s as u8,
        ),
        "all_finite_tiny_unsigned_zero_2" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_unsigned_zero_2,
            |s| s as u8,
        ),
        "all_finite_tiny_unsigned_zero_3" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_unsigned_zero_3,
            |s| s as u8,
        ),
        "all_finite_tiny_unsigned_zero_4" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            all_finite_tiny_unsigned_zero_4,
            |s| s as u8,
        ),
        "all_finite_single_2" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            all_finite_single_2,
            |s| s as u32,
        ),
        "all_finite_single_3" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            all_finite_single_3,
            |s| s as u32,
        ),
        "all_finite_single_4" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            all_finite_single_4,
            |s| s as u32,
        ),
        "sanitize_double" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            sanitize_double,
            |s| s as u64,
        ),
        "all_finite_double_1" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            all_finite_double_1,
            |s| s as u64,
        ),
        "all_finite_double_2" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            all_finite_double_2,
            |s| s as u64,
        ),
        "all_finite_double_3" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            all_finite_double_3,
            |s| s as u64,
        ),
        "all_finite_double_4" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            all_finite_double_4,
            |s| s as u64,
        ),
        "linear_to_lab" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(unit_pixels),
            linear_to_lab,
            |s| s as f32,
        ),
        "lab_to_linear" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(light_values),
            lab_to_linear,
            |s| s as f32,
        ),
        "linear_to_luv" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(unit_pixels),
            linear_to_luv,
            |s| s as f32,
        ),
        "luv_to_linear" => run(
            rounds,
            4093,
            12279,
            12279,
            65535,
            false,
            Some(light_values),
            luv_to_linear,
            |s| s as f32,
        ),
        "error_function" => run(
            rounds,
            4093,
            4093,
            4093,
            65535,
            false,
            None,
            error_function,
            |s| s as f32,
        ),
        "mosaic_gradients" => run(
            rounds,
            4093,
            20485,
            28651,
            4294967295,
            false,
            None,
            mosaic_gradients,
            |s| s as u8,
        ),
        "adaptive_red" => run(
            rounds,
            509,
            2565,
            1527,
            4294967295,
            false,
            None,
            adaptive_red,
            |s| s as u8,
        ),
        "adaptive_green" => run(
            rounds,
            509,
            2565,
            1527,
            4294967295,
            false,
            None,
            adaptive_green,
            |s| s as u8,
        ),
        "decode_half_column" => run(
            rounds,
            1021,
            16336,
            1021,
            4294967295,
            false,
            Some(finite_column),
            decode_half_column,
            |s| s as u16,
        ),
        "unit_half" => run(
            rounds,
            4093,
            4093,
            4093,
            4294967295,
            false,
            None,
            unit_half,
            |s| s as u16,
        ),
        "decimate_uv" => run(
            rounds,
            4093,
            32744,
            8186,
            4294967295,
            false,
            None,
            decimate_uv,
            |s| s as u8,
        ),
        "transpose_rgb_4_u8" => run(
            rounds,
            509,
            6108,
            6108,
            4294967295,
            false,
            None,
            transpose_rgb_4_u8,
            |s| s as u8,
        ),
        "transpose_rgb_8_u8" => run(
            rounds,
            509,
            12216,
            12216,
            4294967295,
            false,
            None,
            transpose_rgb_8_u8,
            |s| s as u8,
        ),
        "transpose_rgb_16_u8" => run(
            rounds,
            509,
            24432,
            24432,
            4294967295,
            false,
            None,
            transpose_rgb_16_u8,
            |s| s as u8,
        ),
        "transpose_uv_7_u8" => run(
            rounds,
            509,
            7126,
            7126,
            4294967295,
            false,
            None,
            transpose_uv_7_u8,
            |s| s as u8,
        ),
        "transpose_16_u16" => run(
            rounds,
            509,
            8144,
            8144,
            4294967295,
            false,
            None,
            transpose_16_u16,
            |s| s as u16,
        ),
        "transpose_32_u16" => run(
            rounds,
            509,
            16288,
            16288,
            4294967295,
            false,
            None,
            transpose_32_u16,
            |s| s as u16,
        ),
        "transpose_8_u32" => run(
            rounds,
            509,
            4072,
            4072,
            4294967295,
            false,
            None,
            transpose_8_u32,
            |s| s as u32,
        ),
        "transpose_16_u32" => run(
            rounds,
            509,
            8144,
            8144,
            4294967295,
            false,
            None,
            transpose_16_u32,
            |s| s as u32,
        ),
        "transpose_7_u8" => run(
            rounds,
            509,
            3563,
            3563,
            4294967295,
            false,
            None,
            transpose_7_u8,
            |s| s as u8,
        ),
        "transpose_7_u16" => run(
            rounds,
            509,
            3563,
            3563,
            4294967295,
            false,
            None,
            transpose_7_u16,
            |s| s as u16,
        ),
        "red_first_to_uv" => run(
            rounds,
            2047,
            24564,
            4094,
            4294967295,
            false,
            None,
            red_first_to_uv,
            |s| s as u8,
        ),
        "nv12_two_argb" => run(
            rounds,
            2048,
            6144,
            16384,
            4294967295,
            false,
            None,
            nv12_two_argb,
            |s| s as u8,
        ),
        "nv12_two_rgb24" => run(
            rounds,
            2048,
            6144,
            12288,
            4294967295,
            false,
            None,
            nv12_two_rgb24,
            |s| s as u8,
        ),
        "nv21_two_argb" => run(
            rounds,
            2048,
            6144,
            16384,
            4294967295,
            false,
            None,
            nv21_two_argb,
            |s| s as u8,
        ),
        "nv21_two_rgb24" => run(
            rounds,
            2048,
            6144,
            12288,
            4294967295,
            false,
            None,
            nv21_two_rgb24,
            |s| s as u8,
        ),
        "i422_two_argb" => run(
            rounds,
            2048,
            6144,
            16384,
            4294967295,
            false,
            None,
            i422_two_argb,
            |s| s as u8,
        ),
        "i422_two_rgb24" => run(
            rounds,
            2048,
            6144,
            12288,
            4294967295,
            false,
            None,
            i422_two_rgb24,
            |s| s as u8,
        ),
        "ycc_to_565" => run(
            rounds,
            4093,
            12279,
            4093,
            4294967295,
            false,
            None,
            ycc_to_565,
            |s| s as u8,
        ),
        "sort_u16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_u16_up,
            |s| s as u16,
        ),
        "partial_u16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_u16_up,
            |s| s as u16,
        ),
        "select_u16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_u16_up,
            |s| s as u16,
        ),
        "sort_u16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_u16_down,
            |s| s as u16,
        ),
        "partial_u16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_u16_down,
            |s| s as u16,
        ),
        "select_u16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_u16_down,
            |s| s as u16,
        ),
        "sort_u32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_u32_down,
            |s| s as u32,
        ),
        "partial_u32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_u32_down,
            |s| s as u32,
        ),
        "select_u32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_u32_down,
            |s| s as u32,
        ),
        "sort_u64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_u64_up,
            |s| s as u64,
        ),
        "partial_u64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_u64_up,
            |s| s as u64,
        ),
        "select_u64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_u64_up,
            |s| s as u64,
        ),
        "sort_u64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_u64_down,
            |s| s as u64,
        ),
        "partial_u64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_u64_down,
            |s| s as u64,
        ),
        "select_u64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_u64_down,
            |s| s as u64,
        ),
        "sort_i16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_i16_up,
            |s| s as u16,
        ),
        "partial_i16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_i16_up,
            |s| s as u16,
        ),
        "select_i16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_i16_up,
            |s| s as u16,
        ),
        "sort_i16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_i16_down,
            |s| s as u16,
        ),
        "partial_i16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_i16_down,
            |s| s as u16,
        ),
        "select_i16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_i16_down,
            |s| s as u16,
        ),
        "sort_i32_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_i32_up,
            |s| s as u32,
        ),
        "partial_i32_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_i32_up,
            |s| s as u32,
        ),
        "select_i32_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_i32_up,
            |s| s as u32,
        ),
        "sort_i32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_i32_down,
            |s| s as u32,
        ),
        "partial_i32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_i32_down,
            |s| s as u32,
        ),
        "select_i32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_i32_down,
            |s| s as u32,
        ),
        "sort_i64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_i64_up,
            |s| s as u64,
        ),
        "partial_i64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_i64_up,
            |s| s as u64,
        ),
        "select_i64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_i64_up,
            |s| s as u64,
        ),
        "sort_i64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            sort_i64_down,
            |s| s as u64,
        ),
        "partial_i64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            partial_i64_down,
            |s| s as u64,
        ),
        "select_i64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            None,
            select_i64_down,
            |s| s as u64,
        ),
        "sort_f16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f16),
            sort_f16_up,
            |s| s as u16,
        ),
        "partial_f16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f16),
            partial_f16_up,
            |s| s as u16,
        ),
        "select_f16_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f16),
            select_f16_up,
            |s| s as u16,
        ),
        "sort_f16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f16),
            sort_f16_down,
            |s| s as u16,
        ),
        "partial_f16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f16),
            partial_f16_down,
            |s| s as u16,
        ),
        "select_f16_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f16),
            select_f16_down,
            |s| s as u16,
        ),
        "sort_f32_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f32),
            sort_f32_up,
            |s| s as u32,
        ),
        "partial_f32_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f32),
            partial_f32_up,
            |s| s as u32,
        ),
        "select_f32_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f32),
            select_f32_up,
            |s| s as u32,
        ),
        "sort_f32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f32),
            sort_f32_down,
            |s| s as u32,
        ),
        "partial_f32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f32),
            partial_f32_down,
            |s| s as u32,
        ),
        "select_f32_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f32),
            select_f32_down,
            |s| s as u32,
        ),
        "sort_f64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f64),
            sort_f64_up,
            |s| s as u64,
        ),
        "partial_f64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f64),
            partial_f64_up,
            |s| s as u64,
        ),
        "select_f64_up" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f64),
            select_f64_up,
            |s| s as u64,
        ),
        "sort_f64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f64),
            sort_f64_down,
            |s| s as u64,
        ),
        "partial_f64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f64),
            partial_f64_down,
            |s| s as u64,
        ),
        "select_f64_down" => run(
            rounds,
            2047,
            2047,
            2047,
            4294967295,
            false,
            Some(ordered_f64),
            select_f64_down,
            |s| s as u64,
        ),
        "sort_k32v32_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            sort_k32v32_up,
            |s| s as u32,
        ),
        "partial_k32v32_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            partial_k32v32_up,
            |s| s as u32,
        ),
        "select_k32v32_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            select_k32v32_up,
            |s| s as u32,
        ),
        "sort_k32v32_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            sort_k32v32_down,
            |s| s as u32,
        ),
        "partial_k32v32_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            partial_k32v32_down,
            |s| s as u32,
        ),
        "select_k32v32_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            select_k32v32_down,
            |s| s as u32,
        ),
        "sort_k64v64_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            sort_k64v64_up,
            |s| s as u64,
        ),
        "partial_k64v64_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            partial_k64v64_up,
            |s| s as u64,
        ),
        "select_k64v64_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            select_k64v64_up,
            |s| s as u64,
        ),
        "sort_k64v64_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            sort_k64v64_down,
            |s| s as u64,
        ),
        "partial_k64v64_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            partial_k64v64_down,
            |s| s as u64,
        ),
        "select_k64v64_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            select_k64v64_down,
            |s| s as u64,
        ),
        "sort_u128_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            sort_u128_up,
            |s| s as u64,
        ),
        "partial_u128_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            partial_u128_up,
            |s| s as u64,
        ),
        "select_u128_up" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            select_u128_up,
            |s| s as u64,
        ),
        "sort_u128_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            sort_u128_down,
            |s| s as u64,
        ),
        "partial_u128_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            partial_u128_down,
            |s| s as u64,
        ),
        "select_u128_down" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            select_u128_down,
            |s| s as u64,
        ),
        "panel_4_12" => run(rounds, 251, 4016, 48, 63, false, None, panel_4_12, |s| {
            s as f32
        }),
        "panel_8_12" => run(rounds, 251, 5020, 96, 63, false, None, panel_8_12, |s| {
            s as f32
        }),
        "panel_8_8" => run(rounds, 251, 4016, 64, 63, false, None, panel_8_8, |s| {
            s as f32
        }),
        "panel_4_16" => run(rounds, 251, 5020, 64, 63, false, None, panel_4_16, |s| {
            s as f32
        }),
        "panel_dot" => run(rounds, 251, 3012, 32, 63, false, None, panel_dot, |s| {
            s as f32
        }),
        "panel_small" => run(rounds, 251, 3012, 32, 63, false, None, panel_small, |s| {
            s as f32
        }),
        "pack_left_panel" => run(
            rounds,
            251,
            8032,
            8032,
            65535,
            false,
            None,
            pack_left_panel,
            |s| s as f32,
        ),
        "pack_right_panel" => run(
            rounds,
            251,
            12048,
            12048,
            65535,
            false,
            None,
            pack_right_panel,
            |s| s as f32,
        ),
        "combine_product" => run(
            rounds,
            509,
            12216,
            6108,
            65535,
            false,
            None,
            combine_product,
            |s| s as f32,
        ),
        "batch_product" => run(
            rounds,
            509,
            16288,
            8144,
            63,
            false,
            None,
            batch_product,
            |s| s as f32,
        ),
        "cubic_u8_1" => run(
            rounds,
            1021,
            5117,
            1021,
            4294967295,
            false,
            None,
            cubic_u8_1,
            |s| s as u8,
        ),
        "cubic_u8_3" => run(
            rounds,
            1021,
            13309,
            3063,
            4294967295,
            false,
            None,
            cubic_u8_3,
            |s| s as u8,
        ),
        "cubic_u8_4" => run(
            rounds,
            1021,
            17405,
            4084,
            4294967295,
            false,
            None,
            cubic_u8_4,
            |s| s as u8,
        ),
        "cubic_u16_1" => run(
            rounds,
            1021,
            5117,
            1021,
            4294967295,
            false,
            None,
            cubic_u16_1,
            |s| s as u16,
        ),
        "cubic_u16_3" => run(
            rounds,
            1021,
            13309,
            3063,
            4294967295,
            false,
            None,
            cubic_u16_3,
            |s| s as u16,
        ),
        "cubic_u16_4" => run(
            rounds,
            1021,
            17405,
            4084,
            4294967295,
            false,
            None,
            cubic_u16_4,
            |s| s as u16,
        ),
        "cubic_f32_1" => run(
            rounds,
            1021,
            5117,
            1021,
            65535,
            false,
            None,
            cubic_f32_1,
            |s| s as f32,
        ),
        "cubic_f32_3" => run(
            rounds,
            1021,
            13309,
            3063,
            65535,
            false,
            None,
            cubic_f32_3,
            |s| s as f32,
        ),
        "cubic_f32_4" => run(
            rounds,
            1021,
            17405,
            4084,
            65535,
            false,
            None,
            cubic_f32_4,
            |s| s as f32,
        ),
        "area_float" => run(
            rounds,
            4093,
            16372,
            4093,
            65535,
            false,
            None,
            area_float,
            |s| s as f32,
        ),
        "area_signed" => run(
            rounds,
            4093,
            16372,
            4093,
            4294967295,
            false,
            None,
            area_signed,
            |s| s as u16,
        ),
        "area_3_by_5" => run(
            rounds,
            1021,
            15315,
            1021,
            4294967295,
            false,
            None,
            area_3_by_5,
            |s| s as u8,
        ),
        "nearest_byte" => run(
            rounds,
            4093,
            4349,
            4093,
            4294967295,
            false,
            None,
            nearest_byte,
            |s| s as u8,
        ),
        "adaptive_mask" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            adaptive_mask,
            |s| s as u8,
        ),
        "adaptive_mask_inverse" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            adaptive_mask_inverse,
            |s| s as u8,
        ),
        "ascii_pair" => run(
            rounds,
            251,
            32128,
            251,
            4294967295,
            false,
            None,
            ascii_pair,
            |s| s as u8,
        ),
        "copy_mask_8_1" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            copy_mask_8_1,
            |s| s as u8,
        ),
        "copy_mask_8_3" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            copy_mask_8_3,
            |s| s as u8,
        ),
        "copy_mask_16_1" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            copy_mask_16_1,
            |s| s as u16,
        ),
        "copy_mask_16_3" => run(
            rounds,
            4093,
            16372,
            12279,
            4294967295,
            false,
            None,
            copy_mask_16_3,
            |s| s as u16,
        ),
        "copy_mask_32_1" => run(
            rounds,
            4093,
            8186,
            4093,
            4294967295,
            false,
            None,
            copy_mask_32_1,
            |s| s as u32,
        ),
        "split_8_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            split_8_4,
            |s| s as u8,
        ),
        "split_16_2" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            split_16_2,
            |s| s as u16,
        ),
        "split_16_3" => run(
            rounds,
            2047,
            6141,
            6141,
            4294967295,
            false,
            None,
            split_16_3,
            |s| s as u16,
        ),
        "split_16_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            split_16_4,
            |s| s as u16,
        ),
        "split_32_2" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            split_32_2,
            |s| s as u32,
        ),
        "split_32_3" => run(
            rounds,
            2047,
            6141,
            6141,
            4294967295,
            false,
            None,
            split_32_3,
            |s| s as u32,
        ),
        "split_32_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            split_32_4,
            |s| s as u32,
        ),
        "split_64_2" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            split_64_2,
            |s| s as u64,
        ),
        "split_64_3" => run(
            rounds,
            2047,
            6141,
            6141,
            4294967295,
            false,
            None,
            split_64_3,
            |s| s as u64,
        ),
        "split_64_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            split_64_4,
            |s| s as u64,
        ),
        "merge_8_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            merge_8_4,
            |s| s as u8,
        ),
        "merge_16_2" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            merge_16_2,
            |s| s as u16,
        ),
        "merge_16_3" => run(
            rounds,
            2047,
            6141,
            6141,
            4294967295,
            false,
            None,
            merge_16_3,
            |s| s as u16,
        ),
        "merge_16_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            merge_16_4,
            |s| s as u16,
        ),
        "merge_32_2" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            merge_32_2,
            |s| s as u32,
        ),
        "merge_32_3" => run(
            rounds,
            2047,
            6141,
            6141,
            4294967295,
            false,
            None,
            merge_32_3,
            |s| s as u32,
        ),
        "merge_32_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            merge_32_4,
            |s| s as u32,
        ),
        "merge_64_2" => run(
            rounds,
            2047,
            4094,
            4094,
            4294967295,
            false,
            None,
            merge_64_2,
            |s| s as u64,
        ),
        "merge_64_3" => run(
            rounds,
            2047,
            6141,
            6141,
            4294967295,
            false,
            None,
            merge_64_3,
            |s| s as u64,
        ),
        "merge_64_4" => run(
            rounds,
            2047,
            8188,
            8188,
            4294967295,
            false,
            None,
            merge_64_4,
            |s| s as u64,
        ),
        "separable_8u32s" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            separable_8u32s,
            |s| s as u8,
        ),
        "separable_8u32f" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            separable_8u32f,
            |s| s as u8,
        ),
        "separable_16s32f" => run(
            rounds,
            4093,
            4097,
            4093,
            4294967295,
            false,
            None,
            separable_16s32f,
            |s| s as u16,
        ),
        "symmetric_32s8u" => run(
            rounds,
            4093,
            12279,
            4093,
            4095,
            false,
            None,
            symmetric_32s8u,
            |s| s as u32,
        ),
        "symmetric_32f8u" => run(
            rounds,
            4093,
            12279,
            4093,
            65535,
            false,
            None,
            symmetric_32f8u,
            |s| s as f32,
        ),
        "symmetric_32s16s" => run(
            rounds,
            4093,
            12279,
            4093,
            4095,
            false,
            None,
            symmetric_32s16s,
            |s| s as u32,
        ),
        "symmetric_32f16s" => run(
            rounds,
            4093,
            12279,
            4093,
            65535,
            false,
            None,
            symmetric_32f16s,
            |s| s as f32,
        ),
        "sharpen_8u" => run(
            rounds,
            4093,
            12291,
            4093,
            4294967295,
            false,
            None,
            sharpen_8u,
            |s| s as u8,
        ),
        "sharpen_8u16s" => run(
            rounds,
            4093,
            12291,
            4093,
            4294967295,
            false,
            None,
            sharpen_8u16s,
            |s| s as u8,
        ),
        _ => std::process::exit(2),
    };
    println!("{name}\t{ps}\t{digest:016x}");
}
